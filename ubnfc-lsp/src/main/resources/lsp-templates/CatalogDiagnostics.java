package __PACKAGE__;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import __PACKAGE__.Protocol.Diagnostic;
import __PACKAGE__.Protocol.DiagnosticSeverity;
import __PACKAGE__.Protocol.Range;

/** @catalog の context と明示指定した UTF-8 ファイルを照合する。自動探索や暗黙の既定値はない。 */
public final class CatalogDiagnostics {
    private record Binding(Path path, String context) {}
    private record Entry(String head, int minSuffix) {
        boolean matches(String text) { return text.startsWith(head) && text.length() - head.length() >= minSuffix; }
    }
    /** 綴りの一致は集合で引く（値の数 × 一覧の長さにしない、#280）。 */
    private record Names(Set<String> exact, List<Entry> prefixes) {
        boolean contains(String text) { return exact.contains(text) || prefixes.stream().anyMatch(name -> name.matches(text)); }
    }
    private Map<String, Binding> paths = Map.of();
    private boolean invalid;

    /** initializationOptions と didChangeConfiguration.settings の共通形式: {catalogs:{context:絶対パス}}。 */
    public void configure(Object settings) {
        var next = new TreeMap<String, Binding>();
        invalid = false;
        try {
            // null の項目は、無いものとして扱う。
            for (var entry : Json.object(Json.object(settings).get("catalogs")).entrySet()) {
                if (entry.getValue() == null) continue;
                var value = entry.getValue() instanceof String file ? Json.of("path", file) : Json.object(entry.getValue());
                Path path = Path.of(Json.required(value, "path"));
                if (!path.isAbsolute() || !path.toString().endsWith(".tecatalog")) throw new IllegalArgumentException();
                next.put(entry.getKey(), new Binding(path.normalize(), Json.text(value, "context")));
            }
            paths = next;
        } catch (RuntimeException error) {
            paths = Map.of(); invalid = true;
        }
    }

    public List<Diagnostic> of(Analysis analysis) {
        if (invalid) return List.of(problem(analysis, "catalog-config", Messages.CATALOG_CONFIG));
        if (paths.isEmpty()) return List.of();
        var out = new ArrayList<Diagnostic>();
        var captures = analysis.catalogs();
        for (var entry : paths.entrySet()) {
            String context = entry.getKey();
            Names names;
            try {
                names = read(entry.getValue().path(), entry.getValue().context());
            } catch (NoSuchFileException error) {
                out.add(problem(analysis, "catalog-missing", Messages.CATALOG_MISSING, context)); continue;
            } catch (IOException error) {
                out.add(problem(analysis, "catalog-io", Messages.CATALOG_IO, context)); continue;
            } catch (IllegalArgumentException error) {
                out.add(problem(analysis, "catalog-invalid", Messages.CATALOG_INVALID, context)); continue;
            }
            // 成功した全文、または Analysis が保証する成功した前半の capture だけを使う。
            for (var capture : captures.getOrDefault(context, List.of())) {
                var span = capture.span();
                String text = analysis.positions().slice(span.start(), span.end()).strip();
                if (!names.contains(text)) {
                    String message = Messages.CATALOG_UNKNOWN.in(analysis.locale(), text, context);
                    out.add(problem(analysis.positions().rangeOf(span.start(), span.end()),
                        analysis.scopedIsPrefix() ? "catalog-prefix" : "catalog-unknown",
                        analysis.scopedIsPrefix() ? Messages.BEFORE_ERROR.in(analysis.locale(), message) : message));
                }
            }
        }
        return out;
    }

    /** canonical v1 の exact / prefixWithSuffix。IR の context と行の用途分類は別物。 */
    private static Names read(Path path, String context) throws IOException {
        if (Files.size(path) > 1_048_576) throw new IllegalArgumentException();
        var lines = Files.readAllLines(path);
        if (lines.isEmpty() || !lines.get(0).equals("tinyexpression-catalog-v1")) throw new IllegalArgumentException();
        var names = new Names(new HashSet<>(), new ArrayList<>());
        for (String line : lines.subList(1, lines.size())) {
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] fields = line.split("\\|", -1);
            boolean prefix = fields[0].equals("prefixWithSuffix");
            if (fields.length < 3 || fields[1].isBlank()
                    || (prefix ? fields.length != 6 : !fields[0].equals("exact") || fields.length > 4))
                throw new IllegalArgumentException();
            String rowContext = prefix ? fields[5].strip() : fields.length == 4 ? fields[3].strip() : "";
            int minSuffix = prefix ? Integer.parseInt(fields[3]) : 0;
            if (minSuffix < 0) throw new IllegalArgumentException();
            if (context == null || rowContext.isBlank() || rowContext.equals(context))
                if (prefix) names.prefixes().add(new Entry(fields[1].strip() + fields[2], minSuffix));
                else names.exact().add(fields[1].strip());
        }
        return names;
    }

    private static Diagnostic problem(Analysis analysis, String code, Messages message, Object... args) {
        return problem(analysis.positions().rangeOf(0, 0), code, message.in(analysis.locale(), args));
    }

    private static Diagnostic problem(Range range, String code, String message) {
        return new Diagnostic(range, DiagnosticSeverity.Warning, code, "ubnfc-catalog", message);
    }
}
