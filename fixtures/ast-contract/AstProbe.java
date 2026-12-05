package target.contract;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import target.api.Json;
import target.api.ParseOptions;
import target.api.ParseResult;
import target.api.SourceName;
import target.api.Span;
import target.api.TokenScanner;
import target.internal.Session;
import ubnfc.scanners.Registry;

public final class AstProbe {
    public static void main(String[] args) throws Exception {
        var cases = Json.array(Json.read(Files.readString(Path.of(args[1]))));
        System.out.println(Json.write(run(args[0], cases)));
    }

    public static List<Map<String, Object>> run(String grammar, List<?> cases) throws Exception {
        var parser = Class.forName("target." + grammar + "Parser");
        var parse = parser.getMethod("parseEntry", String.class, String.class, CharSequence.class, ParseOptions.class);
        var defaults = new ParseOptions(true, true, false, true, scanners(grammar));
        var options = defaults.withValueSpans(true);
        var rows = new ArrayList<Map<String, Object>>();
        boolean defaultMode = Session.directAst;
        try {
            for (Object value : cases) {
                var test = Json.object(value);
                Session.directAst = true;
                var direct = (ParseResult<?>) parse.invoke(null, grammar, test.get("entry"), test.get("input"), options);
                var off = (ParseResult<?>) parse.invoke(null, grammar, test.get("entry"), test.get("input"), defaults);
                if (!off.valueSpans().isEmpty() || !Json.canonical(direct).equals(Json.canonical(off))
                    || !nativeSpans(direct).equals(nativeSpans(off))) {
                    throw new AssertionError("Value span observation changes the AST or node spans: " + test);
                }
                Session.directAst = false;
                var recipe = (ParseResult<?>) parse.invoke(null, grammar, test.get("entry"), test.get("input"), options);
                var observed = observation(direct);
                if (!observed.equals(observation(recipe)) || !nativeSpans(direct).equals(nativeSpans(recipe))) {
                    throw new AssertionError("Direct and Recipe projections differ: " + test);
                }
                rows.add(observed);
            }
        } finally {
            Session.directAst = defaultMode;
        }
        return rows;
    }

    private static Map<String, TokenScanner> scanners(String grammar) {
        if (!grammar.equals("TinyExpressionP4")) return Map.of();
        var scanners = Registry.scanners();
        return Map.of("TinyExpressionP4::STRING", scanners.get("StringLiteralParser"),
            "TinyExpressionP4::CODE_START", scanners.get("CodeStartParser"),
            "TinyExpressionP4::CODE_END", scanners.get("CodeEndParser"));
    }

    private static List<String> nativeSpans(ParseResult<?> parsed) {
        return parsed.nodeSpans().entrySet().stream()
            .map(entry -> entry.getKey().getClass().getName() + " " + entry.getValue()).sorted().toList();
    }

    private static Map<String, Object> observation(ParseResult<?> parsed) throws Exception {
        var rows = new ArrayList<Object>();
        steps(parsed.ast().orElse(null), parsed.nodeSpans(), rows, 0, -1);
        var stringSpans = parsed.nodeSpans().entrySet().stream()
            .filter(entry -> entry.getKey() instanceof String)
            .map(Map.Entry::getValue).sorted(Comparator.comparingInt(Span::start).thenComparingInt(Span::end))
            .map(AstProbe::span).toList();
        return object("ok", parsed.ok(), "consumed", parsed.consumedCp(), "matched", parsed.matchedCp(),
            "ast", Json.canonicalValue(parsed), "steps", rows, "javaStringNodeSpans", stringSpans,
            "valueSpans", parsed.valueSpans().stream().map(value -> object(
                "path", value.path(), "span", span(value.span()), "text", value.text())).toList(),
            "recoveries", parsed.recoveries().stream().map(recovery -> object(
                "ruleId", recovery.ruleId(), "mode", recovery.mode(), "span", span(recovery.span()),
                "syncSpan", span(recovery.syncSpan()), "captureOccurrences", recovery.captureOccurrences())).toList());
    }

    private static void steps(Object value, Map<Object, Span> spans, List<Object> out, int depth, int parent) throws Exception {
        if (value instanceof Optional<?> optional) {
            steps(optional.orElse(null), spans, out, depth, parent);
        } else if (value instanceof List<?> list) {
            for (Object child : list) steps(child, spans, out, depth, parent);
        } else if (value != null && (value.getClass().isRecord() || value instanceof Enum<?>)) {
            Class<?> type = value.getClass();
            var name = type.getAnnotation(SourceName.class);
            int index = out.size();
            Span extent = spans.get(value);
            if (extent == null) throw new AssertionError("Missing node span: " + type);
            out.add(List.of(name == null ? type.getSimpleName() : name.value(), span(extent), depth, parent));
            if (type.isRecord()) {
                for (var component : type.getRecordComponents()) {
                    steps(component.getAccessor().invoke(value), spans, out, depth + 1, index);
                }
            }
        }
    }

    private static List<Integer> span(Span span) {
        return span == null ? null : List.of(span.start(), span.end());
    }

    private static Map<String, Object> object(Object... pairs) {
        var object = new LinkedHashMap<String, Object>();
        for (int i = 0; i < pairs.length; i += 2) object.put((String) pairs[i], pairs[i + 1]);
        return object;
    }
}
