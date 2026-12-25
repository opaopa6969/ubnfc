package __PACKAGE__;

import java.io.IOException;
import java.net.URI;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.concurrent.TimeUnit;
import __PACKAGE__.Protocol.Diagnostic;
import __PACKAGE__.Protocol.DiagnosticSeverity;

/** 起動時に明示指定した front を呼ぶ。検査規則を JVM 側へ複製しない。 */
public final class FrontValidation {
    private FrontValidation() {}

    public static List<Diagnostic> of(Analysis analysis, Path executable) {
        if (executable == null) return List.of();
        Path work = null;
        Process process = null;
        try {
            work = Files.createTempDirectory("ubnfc-validation-");
            Path source = snapshot(work.resolve("source"), analysis);
            Path output = work.resolve("report.json");
            process = new ProcessBuilder(executable.toString(), "validate", "--grammar", source.toString(),
                "--format", "json").redirectOutput(output.toFile()).redirectError(ProcessBuilder.Redirect.DISCARD).start();
            if (!process.waitFor(10, TimeUnit.SECONDS))
                return List.of(problem(analysis, "front-timeout", Messages.FRONT_TIMEOUT));
            // validate は意味エラーでも JSON を返す（終了値 1）。I/O エラー等は JSON と混ぜない。
            if (process.exitValue() != 0 && process.exitValue() != 1 || Files.size(output) > 1_048_576)
                return List.of(problem(analysis, "front-failed", Messages.FRONT_FAILED));
            var report = Json.object(Json.read(Files.readString(output)));
            if (!(report.get("issues") instanceof List<?> issues)) throw new IllegalArgumentException("issues がありません");
            var out = new ArrayList<Diagnostic>();
            for (var value : issues) {
                var issue = Json.object(value);
                String message = Json.required(issue, "message");
                String hint = Json.required(issue, "hint");
                if (!hint.isBlank()) message = Messages.FRONT_HINT.in(analysis.locale(), message, hint);
                // front の公開 JSON には span がない。推測した規則位置を返さず文書先頭に集約する。
                out.add(problem(analysis, "WARNING".equals(Json.required(issue, "severity"))
                    ? DiagnosticSeverity.Warning : DiagnosticSeverity.Error, Json.required(issue, "code"), message));
            }
            return out;
        } catch (InterruptedException error) {
            Thread.currentThread().interrupt();
            return List.of(problem(analysis, "front-cancelled", Messages.FRONT_CANCELLED));
        } catch (IOException | RuntimeException error) {
            return List.of(problem(analysis, "front-unavailable", Messages.FRONT_UNAVAILABLE));
        } finally {
            if (process != null && process.isAlive()) process.destroyForcibly();
            if (work != null) {
                // 元文書・import 先には書き込まない。
                try (var paths = Files.walk(work)) {
                    for (Path path : paths.sorted(Comparator.reverseOrder()).toList()) Files.deleteIfExists(path);
                } catch (IOException ignored) { /* 一時領域の削除失敗で診断を隠さない。 */ }
            }
        }
    }

    /** import の STRING 終端だけを絶対パスへ写す。ディレクトリ全体の複製・探索はしない。 */
    private static Path snapshot(Path root, Analysis analysis) throws IOException {
        Files.createDirectories(root);
        URI uri = URI.create(analysis.uri());
        var text = new StringBuilder(analysis.text());
        if ("file".equals(uri.getScheme())) {
            Path parent = Path.of(uri).toAbsolutePath().normalize().getParent();
            var imports = analysis.lexical().stream()
                .filter(item -> "UBNF::ImportDecl".equals(item.ruleId()) && item.token() != null
                    && (item.token().startsWith("'") || item.token().startsWith("\"")))
                .sorted(Comparator.comparingInt((__API_PACKAGE__.ParseResult.Lexical item) -> item.span().start()).reversed()).toList();
            for (var item : imports) {
                String path = Json.unquote(item.token());
                if (!path.startsWith("pkg:") && Path.of(path).isAbsolute()) continue;
                String absolute;
                if (path.startsWith("pkg:")) {
                    String id = path.substring(4);
                    if (java.util.Arrays.stream(id.split("/", -1)).anyMatch(part -> part.isEmpty()
                            || part.equals(".") || part.equals("..") || part.contains("\\") || part.contains(":"))) continue;
                    // front の公開仮想パス。元文書の manifest / lock / hash 検査をそのまま使う。
                    absolute = parent.resolve(".ubnf-packages").resolve(id).toString();
                } else absolute = parent.resolve(path).normalize().toString();
                String quoted = "'" + absolute.replace("\\", "\\\\").replace("'", "\\'") + "'";
                int start = analysis.text().offsetByCodePoints(0, item.span().start());
                int end = analysis.text().offsetByCodePoints(0, item.span().end());
                text.replace(start, end, quoted);
            }
        }
        Path source = root.resolve("document.ubnf");
        Files.writeString(source, text);
        return source;
    }

    private static Diagnostic problem(Analysis analysis, String code, Messages message) {
        return problem(analysis, DiagnosticSeverity.Error, code, message.in(analysis.locale()));
    }

    private static Diagnostic problem(Analysis analysis, DiagnosticSeverity severity, String code, String message) {
        return new Diagnostic(analysis.positions().rangeOf(0, 0), severity, code, "ubnfc-front", message);
    }
}
