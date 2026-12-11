package generated.driver;

import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.regex.Pattern;
import generated.__AST__;
import generated.__PARSER__;
import generated.api.*;
import generated.rt.ScopeStore;

/** Standalone UTF-8 JSON Lines harness driver. stdout contains only responses. */
public final class Driver {
    private Driver() {}
    private static final Set<Class<?>> OPERATOR_TYPES = Set.of(__OPERATOR_TYPES__);
    private static final Map<String, String> BINDINGS = __BINDINGS__;
    private static final Map<String, String> RULE_BODIES = __RULE_BODIES__;
    private static final Set<String> TOKEN_EXPRESSIONS = __TOKEN_EXPRESSIONS__;
    /** D-025: `@catalog` の静的表。入力に依存しない grammar metadata。 */
    private static final List<Object> CATALOGS = __CATALOGS__;
    /** D-025: 文法が宣言した scope mode（観測されたイベントの mode ではない）。 */
    private static final List<String> SCOPE_MODES = __SCOPE_MODES__;
    private static final Pattern NUMBER = Pattern.compile("[+-]?(?:[0-9]+(?:\\.[0-9]*)?|\\.[0-9]+)(?:[eE][+-]?[0-9]+)?");

    private static final Map<String, String> EXTERN_CLASSES = __EXTERN_CLASSES__;
    private static Map<String, TokenScanner> scanners = Map.of();
    /** D-080: 起動時の走査スイッチ（{@code -Dubnfc.scan}）。{@code options.scan} の無い要求はこれに戻す。 */
    private static final boolean SCAN_DEFAULT = generated.internal.Session.scanning;
    private static java.net.URLClassLoader scannerLoader;

    // registry は対象生成物の api.TokenScanner でコンパイルする。クラス名から論理 ID に結び直す。
    private static Map<String, TokenScanner> loadScanners(String[] args) throws java.io.IOException {
        String path = System.getenv("UBNFC_SCANNERS");
        for (int i = 0; i < args.length; i++) {
            if (!args[i].equals("--scanners") || ++i == args.length)
                throw new IllegalArgumentException("--scanners <dir|jar> が必要です");
            path = args[i];
        }
        if (path == null || path.isBlank()) return Map.of();
        try {
            scannerLoader = new java.net.URLClassLoader(new java.net.URL[]{java.nio.file.Path.of(path).toUri().toURL()}, Driver.class.getClassLoader());
            Object registry = scannerLoader.loadClass("ubnfc.scanners.Registry").getMethod("scanners").invoke(null);
            if (!(registry instanceof Map<?, ?> entries)) throw new IllegalArgumentException("scanner registry は Map が必要です");
            var result = new LinkedHashMap<String, TokenScanner>();
            for (var binding : EXTERN_CLASSES.entrySet()) {
                Object scanner = entries.get(binding.getValue());
                if (scanner == null) throw new IllegalArgumentException("未登録の Extern クラス: " + binding.getValue());
                if (!(scanner instanceof TokenScanner typed)) throw new IllegalArgumentException("不正な TokenScanner: " + binding.getValue());
                result.put(binding.getKey(), typed);
            }
            return Map.copyOf(result);
        } catch (ReflectiveOperationException error) {
            throw new java.io.IOException("scanner registry をロードできません", error);
        }
    }
    public static void main(String[] args) throws java.io.IOException {
        scanners = loadScanners(args);
        var input = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        var output = new PrintWriter(new OutputStreamWriter(System.out, StandardCharsets.UTF_8));
        for (String line; (line = input.readLine()) != null;) {
            Object id = null;
            String response;
            try {
                Map<String, Object> request = Json.object(Json.read(line));
                id = request.get("id");
                if (!request.containsKey("id")) throw new IllegalArgumentException("Missing id");
                response = Json.write(execute(request));
            } catch (RuntimeException error) {
                response = Json.write(object("id", id, "error", error.toString()));
            }
            output.println(response);
            output.flush();
            if (output.checkError()) throw new java.io.IOException("Cannot write stdout");
        }
    }
    private static String string(Map<?, ?> request, String key) {
        if (request.get(key) instanceof String value) return value;
        throw new IllegalArgumentException(key + " must be a string");
    }
    private static boolean flag(Map<?, ?> options, String key) {
        if (options.get(key) instanceof Boolean value) return value;
        throw new IllegalArgumentException(key + " must be a boolean");
    }
    private static Map<String, Object> object(Object... fields) {
        var map = new LinkedHashMap<String, Object>();
        for (int i = 0; i < fields.length; i += 2) map.put((String) fields[i], fields[i + 1]);
        return map;
    }
    private static Object editorCst(String input, Map<String, Object> request, ParseOptions base) {
        var completions = new ArrayList<String>();
        for (Object value : Json.array(request.get("completions"))) {
            if (!(value instanceof String text)) throw new IllegalArgumentException("invalid editorCst");
            completions.add(text);
        }
        var defaults = generated.api.EditorCst.Options.DEFAULT;
        var limits = new generated.api.EditorCst.Options(limit(request, "maxFragments", defaults.maxFragments()), limit(request, "maxAttempts", defaults.maxAttempts()));
        return Json.read(__PARSER__.parseEditorCst(input, completions, limits,
            base.withObservations(true, Boolean.TRUE.equals(request.get("diagnostics")))).canonicalJson());
    }
    private static int limit(Map<String, Object> request, String key, int value) {
        if (!request.containsKey(key)) return value;
        if (request.get(key) instanceof java.math.BigDecimal number) return number.intValueExact();
        throw new IllegalArgumentException("invalid editorCst");
    }
    private static Object execute(Map<String, Object> request) {
        String grammar = string(request, "grammar"), input = string(request, "input");
        if (!request.containsKey("entry")) throw new IllegalArgumentException("Missing entry");
        String entry = request.get("entry") == null ? null : string(request, "entry");
        Map<String, Object> options = Json.object(request.get("options"));
        boolean lexical = flag(options, "lexical"), scope = flag(options, "scope");
        // D-072 / D-080 の A/B 用の任意キー（Rust 生成 driver と同じ意味）。`options.scan` があるときは
        // 「fast mode（診断・出現表なし、lexical は false 扱い）で走らせて一括走査だけを切り替える」。
        // 走査は fast mode でしか効かないので、同じ条件で 2 度測る。キーが無ければ従来どおり。
        boolean scanAb = options.containsKey("scan");
        generated.internal.Session.scanning = scanAb ? flag(options, "scan") : SCAN_DEFAULT;
        boolean ll1Ab = options.containsKey("ll1");
        boolean ll1 = ll1Ab && flag(options, "ll1");
        if (scanAb || ll1Ab) lexical = false;
        Map<String, Object> observations = request.get("observations") instanceof Map<?, ?> ? Json.object(request.get("observations")) : Map.of();
        int maxDepth = ParseOptions.DEFAULT_MAX_DEPTH;
        if (options.containsKey("maxDepth")) {
            if (!(options.get("maxDepth") instanceof java.math.BigDecimal number))
                throw new IllegalArgumentException("invalid maxDepth");
            maxDepth = number.intValueExact();
        }
        boolean memo = !options.containsKey("memo") || flag(options, "memo");
        // #164: custom ADAPTER の context が読む parse bindings（string → 順序付き string 列）。
        // ParseOptions が不変の snapshot にし、prefix・全入力・診断の再解析に同じものを渡す。
        Map<String, List<String>> bindings = new java.util.LinkedHashMap<>();
        Object rawBindings = options.get("bindings");
        if (rawBindings instanceof Map<?, ?> raw) {
            for (var binding : raw.entrySet()) {
                if (!(binding.getValue() instanceof List<?> list)) throw new IllegalArgumentException("invalid bindings");
                var values = new java.util.ArrayList<String>();
                for (Object value : list) {
                    if (!(value instanceof String text)) throw new IllegalArgumentException("invalid bindings");
                    values.add(text);
                }
                bindings.put((String) binding.getKey(), values);
            }
        } else if (rawBindings != null) {
            throw new IllegalArgumentException("invalid bindings");
        }
        /*__PREDICATE_SETUP__*/
        var lexingMode = ParseOptions.LexingMode.valueOf((String) options.getOrDefault("lexingMode", "DIRECT"));
        var prefixOptions = new ParseOptions(false, false, lexical, memo, scanners, maxDepth).withBindings(bindings).withLexingMode(lexingMode);
        var fullOptions = new ParseOptions(true, true, lexical, memo, scanners, maxDepth).withBindings(bindings).withLexingMode(lexingMode);
        if (scanAb || ll1Ab) {
            prefixOptions = prefixOptions.withObservations(false, false).withLl1(ll1);
            fullOptions = fullOptions.withObservations(false, false);
        }
        if (Boolean.TRUE.equals(options.get("lexemes"))) { prefixOptions = prefixOptions.withLexemes(!Boolean.FALSE.equals(options.get("preserveTrivia"))); fullOptions = fullOptions.withLexemes(!Boolean.FALSE.equals(options.get("preserveTrivia"))); }
        var prefix = __PARSER__.parseEntry(grammar, entry, input, prefixOptions/*__PREDICATE_ARG__*/);
        ParseResult<?> result;
        MappingException failureDuringMapping = null;
        try {
            result = __PARSER__.parseEntry(grammar, entry, input, fullOptions/*__PREDICATE_ARG__*/);
        } catch (MappingException error) {
            result = error.syntax();
            failureDuringMapping = error;
        }
        Object ast = Json.canonicalValue(result);
        Object value;
        boolean evaluationError = false;
        try { value = evaluate(ast, observations.get("family"), result.ast().isPresent()
            && OPERATOR_TYPES.contains(result.ast().get().getClass())); }
        catch (IllegalArgumentException error) {
            if (!observations.containsKey("family")) throw error;
            value = UNOBSERVED; evaluationError = true;
        }
        if (ast == null && result.ok()) value = UNOBSERVED;
        var diagnostics = new ArrayList<Object>();
        for (int recoveryId = 0; recoveryId < result.recoveries().size(); recoveryId++) {
            var recovery = result.recoveries().get(recoveryId);
            Diagnostic d = recovery.diagnostic();
            diagnostics.add(object("kind", d.kind(), "offset", d.offset(), "length", d.length(), "severity", d.severity(),
                "origin", d.origin(), "ruleId", recovery.ruleId(), "recoveryId", recoveryId, "expected", d.expected(),
                "farthestOffset", d.farthestCp(), "farthestExpected", d.farthestExpected()));
        }
        Diagnostic diagnostic = result.diagnostics();
        String primaryKind = diagnostic.kind().equals("none") ? "syntax" : diagnostic.kind();
        // D-026: 全入力解析が成功したなら、成功経路内の投機的失敗は診断ではない（hints の領分）。
        boolean speculative = result.ok() && (primaryKind.equals("syntax") || primaryKind.equals("trailing_input"));
        if (!speculative
            && (!diagnostic.kind().equals("none") || result.recoveries().isEmpty() && !diagnostic.expected().isEmpty())
            && (diagnostic.farthestCp() >= 0 || !diagnostic.expected().isEmpty()))
            diagnostics.add(primaryKind.equals("unresolved_name") || primaryKind.startsWith("name_") || primaryKind.startsWith("predicate_")
                // #180: 名前の失敗は trim 後の名前の CP 範囲（Classic の nameSpan）の長さも返す（#179 の述語の失敗も候補の範囲）。
                ? object("kind", primaryKind, "offset", diagnostic.offset(), "length", diagnostic.length(),
                    "expected", diagnostic.expected(), "farthestOffset", diagnostic.farthestCp(), "farthestExpected", diagnostic.farthestExpected(), "origin", "Mapper.diagnose")
                : object("kind", primaryKind,
                "offset", diagnostic.offset() < 0 ? diagnostic.farthestCp() : diagnostic.offset(),
                "expected", diagnostic.expected(), "farthestOffset", diagnostic.farthestCp(), "farthestExpected", diagnostic.farthestExpected(), "origin", "Mapper.diagnose"));
        for (var diagnosticEvent : result.scope().diagnostics())
            diagnostics.add(object("kind", diagnosticEvent.severity().name(), "offset", diagnosticEvent.offset(), "expected", List.of(),
                "message", diagnosticEvent.msg(), "length", diagnosticEvent.len(), "severity", diagnosticEvent.severity().name(), "origin", "ScopeStore"));
        var response = object("id", request.get("id"), "accepted", prefix.ok(), "allConsumed", result.ok(),
            "consumed", prefix.consumedCp(), "matched", prefix.matchedCp(),
            // D-024: allConsumed は全入力解析の成否。prefix 側の consumed からは導けない。
            "fullConsumed", result.consumedCp(), "fullMatched", result.matchedCp(), "ast", ast,
            "diagnostics", diagnostics, "mappingError", null, "parsedStatus", prefix.ok() ? "succeeded" : "failed",
            "catalogs", CATALOGS);
        /*__PREDICATE_RESPONSE__*/
        if (result.lexing() != null) {
            var session = result.lexing();
            response.put("lexemes", session.lexemes().stream().map(part -> object("kind", part.kind(), "name", part.name(), "span", List.of(part.span().start(), part.span().end()), "text", session.text(part))).toList());
            response.put("lexingSource", session.source());
        }
        if (value != UNOBSERVED) response.put("value", value);
        if (evaluationError) response.put("evaluationError", true);
        if (failureDuringMapping != null) {
            var error = failureDuringMapping;
            var cause = error.getCause();
            response.put("mappingError", cause == null ? error.getMessage() : cause.toString());
            response.put("mappingErrorKind", (cause == null ? error : cause).getClass().getName());
            response.put("mappingMessage", error.getMessage());
            response.put("mappingFailure", object("span", List.of(error.span().start(), error.span().end()),
                "message", error.publicMessage()));
        }
        var failure = prefix.nativeFailure();
        if (failure != null) response.put("nativeFailure", object("offset", failure.offset(), "consumed", failure.consumed(),
            "matched", failure.matched(), "expected", failure.expected()));
        response.put("recoveries", result.recoveries().stream().map(r -> object("ruleId", r.ruleId(), "mode", r.mode(),
            "span", List.of(r.span().start(), r.span().end()), "syncPattern", r.syncPattern(),
            "skippedSpan", List.of(r.skippedSpan().start(), r.skippedSpan().end()),
            "syncSpan", r.syncSpan() == null ? null : List.of(r.syncSpan().start(), r.syncSpan().end()),
            "captureOccurrences", r.captureOccurrences())).toList());
        // #186: エディタ用の CST（`options.editorCst` を渡した要求だけ。既定の入口を解析する）。
        if (options.containsKey("editorCst"))
            response.put("editorCst", editorCst(input, Json.object(options.get("editorCst")), fullOptions));
        if (lexical) {
            response.put("captures", captures(result, input, observations.containsKey("captureNames"), "oracle".equals(observations.get("family"))));
            response.put("prefixCaptures", captures(prefix, input, false, true));
            response.put("occurrences", result.ok() ? occurrences(result.lexical()) : List.of());
            response.put("catalogOccurrences", result.ok() ? catalogOccurrences(result) : List.of());
            response.put("lexical", result.lexical().stream().map(item -> object("occurrenceId", item.occurrenceId(),
                "parentOccurrenceId", item.parentOccurrenceId(), "ruleId", item.ruleId(), "exprId", item.exprId(),
                "span", List.of(item.span().start(), item.span().end()), "completionOrder", item.completionOrder(), "token", item.token())).toList());
        }
        if (scope) {
            Map<String, Object> state = scope(result, observations);
            response.put("declarations", state.get("declarations"));
            response.put("references", state.get("references"));
            response.put("scope", state);
            response.put("scopeDepth", result.scope().depth());
            if (Boolean.TRUE.equals(observations.get("parentRollback"))) {
                var rolled = __PARSER__.parseEntryRollback(grammar, entry, input, new ParseOptions(false, false, lexical, memo, scanners, maxDepth).withBindings(bindings)/*__PREDICATE_ARG__*/);
                var rollbackScope = scope(rolled, observations); rollbackScope.remove("events"); rollbackScope.remove("mode"); rollbackScope.remove("resolutions");
                response.put("rollback", object("cursor", List.of(rolled.consumedCp(), rolled.matchedCp()), "scope", rollbackScope));
            }
        }
        // #172: nested capture の境界の木（Classic の `boundary` と同じ形）。無い文法では出さない。
        if (!result.captureBoundaries().isEmpty())
            response.put("captureBoundaries", result.captureBoundaries().stream().map(b -> boundary(b, input)).toList());
        if (ast != null) {
            var nodes = new ArrayList<Object>();
            collectNodes(ast, nodes);
            response.put("nodes", nodes);
            var texts = new ArrayList<Object>();
            collectTexts(result.ast().orElse(null), result.nodeSpans(), texts);
            response.put("texts", texts);
            if (observations.containsKey("captureNames")) { response.put("valueSpans", List.of()); response.put("retainedValueSpans", List.of()); }
            if (observations.get("valueSpanField") instanceof String field && ast instanceof Map<?, ?> node && node.get("fields") instanceof Map<?, ?> fields) {
                Object root = result.ast().orElse(null);
                var selected = new ArrayList<Object>(values(field(root, field)));
                if (observations.get("valueSpanListField") instanceof String listField) selected.addAll(values(field(root, listField)));
                var valueSpans = new ArrayList<Object>();
                for (Object selectedValue : selected) {
                    Span span = result.nodeSpans().get(selectedValue);
                    if (span != null) valueSpans.add(List.of(span.start(), span.end()));
                }
                response.put("valueSpans", valueSpans); response.put("retainedValueSpans", valueSpans);
            }
        }
        return response;
    }
    private static Object boundary(ParseResult.CaptureBoundary b, String input) {
        return object("name", b.name(), "kind", b.kind(), "span", List.of(b.span().start(), b.span().end()),
            "text", input.substring(input.offsetByCodePoints(0, b.span().start()), input.offsetByCodePoints(0, b.span().end())),
            "children", b.children().stream().map(c -> boundary(c, input)).toList());
    }
    private static List<Object> captures(ParseResult<?> result, String input, boolean ruleCompletion, boolean bindings) {
        var captures = new ArrayList<Object>();
        var selected = ruleCompletion ? result.captures().stream().sorted(java.util.Comparator.comparingLong(Capture::ruleCompletionOrder)).toList() : result.captures();
        for (Capture capture : selected) {
            var item = object("name", capture.name(), "span", List.of(capture.span().start(), capture.span().end()),
                "text", input.substring(input.offsetByCodePoints(0, capture.span().start()), input.offsetByCodePoints(0, capture.span().end())));
            if (bindings) item.put("binding", BINDINGS.get(capture.siteId()));
            captures.add(item);
        }
        return captures;
    }
    private static List<Object> occurrences(List<ParseResult.Lexical> traces) {
        var byId = new ParseResult.Lexical[traces.size()];
        var ruleIds = new Integer[traces.size()];
        int next = 0;
        for (var trace : traces) {
            int index = Math.toIntExact(trace.occurrenceId());
            byId[index] = trace;
            if (TOKEN_EXPRESSIONS.contains(trace.exprId())) next++;
            if (trace.exprId().equals(RULE_BODIES.get(trace.ruleId()))) ruleIds[index] = next++;
        }
        // 生の trace は式を含む。入口順に、直近の公開 rule を求める。
        var parents = new Integer[traces.size()];
        var nearestRules = new Integer[traces.size()];
        for (int i = 0; i < byId.length; i++) {
            long parent = byId[i].parentOccurrenceId();
            parents[i] = parent < 0 ? null : nearestRules[Math.toIntExact(parent)];
            nearestRules[i] = ruleIds[i] == null ? parents[i] : ruleIds[i];
        }
        var rows = new ArrayList<Object>(next);
        for (var trace : traces) {
            int i = Math.toIntExact(trace.occurrenceId());
            if (TOKEN_EXPRESSIONS.contains(trace.exprId())) rows.add(occurrence(rows.size(), nearestRules[i], "token", trace));
            if (ruleIds[i] != null) rows.add(occurrence(rows.size(), parents[i], "rule", trace));
        }
        return rows;
    }
    private static Object occurrence(int id, Integer parent, String kind, ParseResult.Lexical trace) {
        return object("occurrenceId", id, "parentOccurrenceId", parent, "kind", kind,
            "ruleId", trace.ruleId(), "exprId", trace.exprId(), "span", List.of(trace.span().start(), trace.span().end()));
    }
    private static List<Object> catalogOccurrences(ParseResult<?> result) {
        // Map.copyOf の反復順に依存せず、公開 capture の完了順で並べる。
        var contextBySite = new java.util.HashMap<String, String>();
        result.catalogs().forEach((context, captures) -> captures.forEach(capture -> contextBySite.put(capture.siteId(), context)));
        var rows = new ArrayList<Object>();
        for (var capture : result.captures()) {
            String context = contextBySite.get(capture.siteId());
            if (context != null) rows.add(object("context", context, "siteId", capture.siteId(),
                "captureOccurrenceId", capture.occurrenceId(), "name", capture.name(),
                "span", List.of(capture.span().start(), capture.span().end())));
        }
        return rows;
    }
    private static Object symbol(ScopeStore.Decl declaration) {
        return declaration == null ? null : object("name", declaration.name(), "sourceOffset", declaration.offsetCp());
    }
    private static List<Object> resolutions(List<ParseResult.ScopeEvent> events) {
        var store = new ScopeStore();
        var resolved = new ArrayList<Object>();
        for (var event : events) {
            switch (event.action()) {
                case "enter" -> store.enter();
                case "leave" -> store.leave();
                case "declare" -> store.declare(event.name(), event.offsetCp());
                case "use" -> resolved.add(object("name", event.name(), "offset", event.offsetCp(),
                    "length", event.lengthCp(), "symbol", symbol(store.resolve(event.name()))));
                default -> { }
            }
        }
        return resolved;
    }
    private static Map<String, Object> scope(ParseResult<?> result, Map<String, Object> observations) {
        var scope = result.scope();
        var state = object("depth", scope.depth(), "mode", SCOPE_MODES,
            "events", scope.events().stream().filter(e -> Set.of("enter", "leave", "declare", "use", "clear").contains(e.action()))
                .map(e -> object("order", e.order(), "action", e.action().equals("use") ? "reference" : e.action(), "mode", e.mode(),
                    "name", e.name(), "offset", e.offsetCp(), "length", e.lengthCp())).toList(),
            "declarations", scope.declarations().stream().map(d -> object("name", d.name(), "sourceOffset", d.offsetCp())).toList(),
            "references", scope.references().stream().map(r -> object("name", r.name(), "offset", r.offset(), "length", r.len())).toList(),
            "resolutions", resolutions(scope.events()),
            "diagnostics", scope.diagnostics().stream().map(d -> object("message", d.msg(), "offset", d.offset(), "length", d.len(), "severity", d.severity().name())).toList());
        if (observations.get("queries") instanceof List<?> queries) state.put("resolved", queries.stream().map(q -> {
            return object("query", q, "symbol", symbol(q instanceof String name ? scope.resolved().get(name) : null));
        }).toList());
        return state;
    }
    private static final Object UNOBSERVED = new Object();
    private static List<?> values(Object value) { return value == null ? List.of() : value instanceof List<?> list ? list : List.of(value); }
    private static String tagged(Object value) {
        if (value instanceof String text) return "T:" + text;
        if (value instanceof Map<?, ?> node && node.get("fields") instanceof Map<?, ?> fields) {
            Object text = fields.containsKey("text") ? fields.get("text") : fields.get("value");
            return switch (String.valueOf(node.get("type"))) {
                case "Leaf" -> "L:" + text;
                case "Other", "OtherLeaf" -> "O:" + text;
                case "Value", "Shared" -> tagged(text);
                default -> throw new IllegalArgumentException("Unsupported semantic value: " + node.get("type"));
            };
        }
        throw new IllegalArgumentException("Unsupported semantic value");
    }
    private static String tags(Object value) { return values(value).stream().map(Driver::tagged).collect(java.util.stream.Collectors.joining(",")); }
    private static Object evaluate(Object ast, Object family, boolean operator) {
        if (ast == null) return null;
        if (!(ast instanceof Map<?, ?> node) || !(node.get("fields") instanceof Map<?, ?> fields)) return UNOBSERVED;
        if ("semantic-cardinality".equals(family) && fields.containsKey("values")) return tags(fields.get("values"));
        if ("mixed-values".equals(family)) {
            if (fields.containsKey("head") && fields.containsKey("maybe") && fields.containsKey("items"))
                return tagged(fields.get("head")) + "|" + (fields.get("maybe") == null ? "-" : tagged(fields.get("maybe"))) + "|" + tags(fields.get("items"));
            if (fields.containsKey("value")) return tagged(fields.get("value"));
        }
        if ("cardinality".equals(family) && fields.containsKey("flags")) {
            double total = fields.get("head") == null ? 0 : numeric(fields.get("head"));
            for (Object item : values(fields.get("values"))) total += numeric(item);
            return total + (fields.get("tail") == null ? 0 : 1) + values(fields.get("flags")).size();
        }
        if (operator || Set.of("Number", "Literal", "Binary", "Power", "Negation", "Conditional").contains(node.get("type")) || "right-associative".equals(family) || "associative".equals(family) || "evolution".equals(family)) {
            Double value = numeric(ast); return value == null ? UNOBSERVED : value;
        }
        return UNOBSERVED;
    }
    private static Object field(Object node, String name) {
        if (node == null || !node.getClass().isRecord()) return null;
        for (var component : node.getClass().getRecordComponents()) if (component.getName().equals(name)) {
            try { Object value = component.getAccessor().invoke(node); return value instanceof java.util.Optional<?> optional ? optional.orElse(null) : value; }
            catch (ReflectiveOperationException error) { throw new IllegalStateException(error); }
        }
        return null;
    }
    private static void collectTexts(Object value, Map<Object, Span> spans, List<Object> texts) {
        if (value instanceof String text) {
            Span span = spans.get(value);
            if (span != null) texts.add(List.of(span.start(), span.end(), text));
        }
        else if (value instanceof java.util.Optional<?> optional) optional.ifPresent(v -> collectTexts(v, spans, texts));
        else if (value instanceof List<?> list) { for (Object child : list) collectTexts(child, spans, texts); }
        else if (value != null && value.getClass().isRecord()) {
            try { for (var component : value.getClass().getRecordComponents()) collectTexts(component.getAccessor().invoke(value), spans, texts); }
            catch (ReflectiveOperationException error) { throw new IllegalStateException(error); }
        }
    }
    private static void collectNodes(Object value, List<Object> nodes) {
        if (value instanceof List<?> list) { for (Object child : list) collectNodes(child, nodes); }
        else if (value instanceof Map<?, ?> node && node.get("fields") instanceof Map<?, ?> fields) {
            if (Set.of("Leaf", "Other", "OtherLeaf").contains(node.get("type"))) {
                var span = (List<?>) node.get("span");
                Object text = fields.containsKey("text") ? fields.get("text") : fields.get("value");
                if (text instanceof String) nodes.add(List.of(span.get(0), span.get(1), text));
            }
            for (Object child : fields.values()) collectNodes(child, nodes);
        }
    }
    /** Fold only numeric leaves and the canonical left/op/right lists, never source input. */
    private static Double numeric(Object value) {
        if (value instanceof Number number) return finite(number.doubleValue());
        if (value instanceof String text) {
            var matcher = NUMBER.matcher(text.strip());
            if (!matcher.lookingAt()) return null;
            String remainder = text.strip().substring(matcher.end()).stripLeading();
            // Captured text can include trailing trivia. Do not accept arbitrary suffixes.
            while (!remainder.isEmpty()) {
                if (remainder.startsWith("//")) {
                    int end = remainder.indexOf('\n');
                    remainder = end < 0 ? "" : remainder.substring(end + 1).stripLeading();
                } else if (remainder.startsWith("/*")) {
                    int end = remainder.indexOf("*/", 2);
                    if (end < 0) return null;
                    remainder = remainder.substring(end + 2).stripLeading();
                } else return null;
            }
            return finite(Double.parseDouble(matcher.group()));
        }
        if (!(value instanceof Map<?, ?> node) || !(node.get("fields") instanceof Map<?, ?> fields)) return null;
        if (node.get("type").equals("Negation")) { Double child = numeric(fields.get("value")); return child == null ? null : -child; }
        if (node.get("type").equals("Conditional")) {
            Double condition = numeric(fields.get("condition"));
            return condition == null ? null : numeric(fields.get(condition != 0 ? "thenExpr" : "elseExpr"));
        }
        if (fields.size() == 1 && fields.containsKey("value")) return numeric(fields.get("value"));
        if (fields.size() != 3 || !fields.containsKey("left") || !fields.containsKey("op") || !fields.containsKey("right")) return null;
        List<?> ops = values(fields.get("op")), rights = values(fields.get("right"));
        // assocLists leafFallback stores its numeric leaf in the single op slot.
        if (fields.get("left") == null && rights.isEmpty() && ops.size() == 1) return numeric(ops.get(0));
        if (ops.size() != rights.size()) return null;
        Double left = numeric(fields.get("left"));
        if (left == null) return null;
        for (int i = 0; i < ops.size(); i++) {
            Double right = numeric(rights.get(i));
            if (right == null || !(ops.get(i) instanceof String op)) return null;
            left = switch (op.strip()) {
                case "+" -> left + right; case "-" -> left - right;
                case "*" -> left * right; case "/" -> left / right;
                case "^" -> Math.pow(left, right);
                default -> null;
            };
            if (left == null) return null;
            finite(left);
        }
        return left;
    }
    private static double finite(double value) {
        if (!Double.isFinite(value)) throw new IllegalArgumentException("Non-finite evaluation value");
        return value;
    }
}
