package org.unlaxer.ubnfc.java.semantic;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.Function;
import org.junit.jupiter.api.Test;
import org.unlaxer.ubnfc.java.ir.Json;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Span;
import org.unlaxer.ubnfc.java.semantic.SemanticQueries.Cancellation;
import org.unlaxer.ubnfc.java.semantic.SemanticQueries.Executor;
import org.unlaxer.ubnfc.java.semantic.SemanticQueries.Failure;
import org.unlaxer.ubnfc.java.semantic.SemanticQueries.Input;
import org.unlaxer.ubnfc.java.semantic.SemanticQueries.Key;
import org.unlaxer.ubnfc.java.semantic.SemanticQueries.Limits;
import org.unlaxer.ubnfc.java.semantic.SemanticQueries.QueryException;

/** #188: 照会の cache と、複数文書の宣言の索引を、固定 Classic の表（実行結果とは独立の期待値）と比べる。生成 parser の CST からの照会は SemanticModelTest が比べる。 */
class SemanticQueriesTest {
    private static final Path FIXTURES = Path.of("../fixtures/classic/semantic-rules");
    private static final Limits STANDARD = new Limits(32, 65536, 32, 256, 32);

    private static List<?> corpus(String file, String key) throws Exception {
        return Json.array(read(file).get(key));
    }
    private static Map<String, Object> read(String file) throws Exception {
        return Json.object(Json.read(Files.readString(FIXTURES.resolve(file))));
    }
    private static String text(Map<String, Object> value, String key) { return (String) value.get(key); }
    private static long number(Map<String, Object> value, String key) { return ((Number) value.get(key)).longValue(); }
    private static <T> List<T> list(Object value, Function<Map<String, Object>, T> build) {
        return Json.array(value).stream().map(item -> build.apply(Json.object(item))).toList();
    }
    private static List<String> strings(Object value) { return Json.array(value).stream().map(String.class::cast).toList(); }
    private static Failure failure(org.junit.jupiter.api.function.Executable action) {
        return assertThrows(QueryException.class, action).failure();
    }

    private static SemanticQueries database(AtomicReference<Cancellation> token, Limits limits) {
        Executor executor = (key, context) -> switch (key.kind()) {
            case "read" -> context.input(key.identity()).map(Input::value).orElse("<missing>");
            case "join" -> String.join("|", Arrays.stream(key.identity().split(",")).map(id -> context.query(new Key("read", id, ""))).toList());
            case "cancel" -> { context.query(new Key("read", key.identity(), "")); token.get().cancel(); yield "discard"; }
            case "cycle" -> context.query(key);
            case "caught" -> {
                try { context.query(new Key("cycle", key.identity(), "")); } catch (QueryException ignored) { }
                yield "must not mask error";
            }
            case "chain" -> {
                int n = Integer.parseInt(key.identity());
                yield n == 0 ? "end" : context.query(new Key("chain", Integer.toString(n - 1), ""));
            }
            default -> throw new AssertionError(key);
        };
        var executors = new HashMap<String, Executor>();
        for (String kind : List.of("read", "join", "cancel", "cycle", "caught", "chain")) executors.put(kind, executor);
        return new SemanticQueries("project", limits, executors);
    }

    @Test void queryStepsMatchClassic() throws Exception {
        var token = new AtomicReference<>(new Cancellation());
        var db = database(token, STANDARD);
        var saved = new HashMap<String, SemanticQueries.Result>();
        var tokens = new HashMap<String, Cancellation>();
        Map<String, Input> previous = Map.of();
        var steps = corpus("query-steps.json", "steps");
        assertEquals(29, steps.size());
        for (Object item : steps) {
            var step = Json.object(item);
            var before = db.stats();
            String op = text(step, "op"), save = text(step, "save"), value;
            try {
                switch (op) {
                    case "update" -> {
                        var next = new HashMap<String, Input>();
                        long version = number(step, "version");
                        for (var entry : Json.object(step.get("inputs")).entrySet()) {
                            Input old = previous.get(entry.getKey());
                            String content = (String) entry.getValue();
                            next.put(entry.getKey(), old != null && old.value().equals(content) ? old : new Input("file:///" + entry.getKey(), version, content));
                        }
                        db.update(version, next);
                        previous = next;
                        value = "updated";
                    }
                    case "query", "cancelBefore" -> {
                        var cancellation = new Cancellation();
                        token.set(cancellation);
                        if (op.equals("cancelBefore")) cancellation.cancel();
                        var key = new Key(text(step, "kind"), text(step, "id"), text(step, "args"));
                        var result = step.containsKey("version") ? db.evaluate(number(step, "version"), key, cancellation) : db.evaluate(key, cancellation);
                        value = result.value();
                        if (save != null) {
                            saved.put(save, result);
                            tokens.put(save, cancellation);
                        }
                    }
                    case "accept" -> value = db.accept(saved.get(save));
                    case "cancelResult" -> {
                        tokens.get(save).cancel();
                        value = db.accept(saved.get(save));
                    }
                    case "foreign" -> {
                        try (var foreign = database(token, STANDARD)) {
                            foreign.update(2, previous);
                            value = foreign.accept(saved.get(save));
                        }
                    }
                    case "close" -> {
                        db.close();
                        value = db.stats().entries() + "/" + db.stats().bytes() + "/" + db.retainedInputs();
                    }
                    default -> throw new AssertionError(op);
                }
            } catch (QueryException error) {
                value = error.failure().name();
            }
            var after = db.stats();
            long hits = step.containsKey("hits") ? number(step, "hits") : 0, evaluated = step.containsKey("evaluated") ? number(step, "evaluated") : 0;
            assertEquals(List.of(text(step, "expected"), hits, evaluated),
                List.of(value, after.hits() - before.hits(), after.evaluated() - before.evaluated()), step.toString());
        }
    }

    @Test void queryCacheStaysBoundedAndKeepsTheSnapshot() {
        var token = new AtomicReference<>(new Cancellation());
        var one = Map.of("a", new Input("file:a", 1, "😀"));
        var read = new Key("read", "a", "");
        try (var db = database(token, new Limits(4, 1024, 2, 256, 8))) {
            db.update(1, one);
            var result = db.evaluate(read, new Cancellation());
            // 同じ文書の版のまま本文だけ変わる入力と、上限を超える入力は、前の snapshot を残して拒否する。
            assertEquals(Failure.STALE, failure(() -> db.update(2, Map.of("a", new Input("file:a", 1, "changed")))));
            assertEquals("😀", db.accept(result));
            assertEquals(Failure.LIMIT, failure(() -> db.update(2, Map.of("a", new Input("a", 1, ""), "b", new Input("b", 1, ""), "c", new Input("c", 1, "")))));
            assertEquals("😀", db.accept(result));
        }
        for (var limits : List.of(new Limits(0, 1024, 2, 256, 8), new Limits(4, 1, 2, 256, 8))) try (var db = database(token, limits)) {
            db.update(1, one);
            for (int i = 0; i < 2; i++) assertEquals("😀", db.evaluate(read, new Cancellation()).value());
            assertEquals(2, db.stats().evaluated());
            assertEquals(0, db.stats().entries());
        }
        for (var limits : List.of(new Limits(4, 1024, 2, 256, 1), new Limits(4, 1024, 2, 1, 8))) try (var db = database(token, limits)) {
            db.update(1, Map.of());
            assertEquals(Failure.LIMIT, failure(() -> db.evaluate(new Key("join", "a,b", ""), new Cancellation())));
            assertEquals(0, db.stats().entries());
        }
        var db = database(token, new Limits(4, 512, 4, 256, 32));
        for (int version = 0; version < 1000; version++) {
            db.update(version, Map.of("a", new Input("file:a", version, Integer.toString(version)), "b", new Input("file:b", 0, "B")));
            for (int i = 0; i < 2; i++) assertEquals(version + "|B", db.accept(db.evaluate(new Key("join", "a,b", ""), new Cancellation())));
        }
        for (int id = 0; id < 1000; id++) assertEquals("999", db.evaluate(new Key("read", "a", Integer.toString(id)), new Cancellation()).value());
        var s = db.stats();
        assertEquals(List.of(3001L, 1999L, 4, 4, 464L), List.of(s.evaluated(), s.hits(), s.entries(), s.maximumEntries(), s.maximumBytes()));
        db.close();
        assertEquals(List.of(0, 0L, 0), List.of(db.stats().entries(), db.stats().bytes(), db.retainedInputs()));
    }
    /** Java だけの検査: Rust では借用で書けない、評価の外での context の使用と、評価中の update。 */
    @Test void expiredContextAndReentrantUpdateAreRejected() {
        var escaped = new AtomicReference<SemanticQueries.Context>();
        var self = new AtomicReference<SemanticQueries>();
        Executor executor = (key, context) -> {
            escaped.set(context);
            assertThrows(IllegalStateException.class, () -> self.get().update(2, Map.of()));
            return "value";
        };
        try (var db = new SemanticQueries("p", STANDARD, Map.of("x", executor))) {
            self.set(db);
            db.update(1, Map.of());
            db.evaluate(new Key("x", "x", ""), new Cancellation());
            assertThrows(IllegalStateException.class, () -> escaped.get().input("a"));
            assertThrows(IllegalStateException.class, () -> escaped.get().query(new Key("x", "x", "")));
        }
    }

    private static Span span(Object value) {
        var bounds = Json.array(value);
        return new Span(((Number) bounds.get(0)).intValue(), ((Number) bounds.get(1)).intValue());
    }
    private static SemanticModel model(Map<String, Object> value) {
        var types = list(value.get("types"), t -> new SemanticModel.Type(text(t, "id"), SemanticModel.TypeKind.valueOf(text(t, "kind")), strings(t.get("supertypes")),
            list(t.get("fields"), f -> new SemanticModel.Field(text(f, "name"), text(f, "type"), span(f.get("span")))), span(t.get("span"))));
        var scopes = list(value.get("scopes"), s -> new SemanticModel.Scope(text(s, "id"), text(s, "parent"), span(s.get("span"))));
        var symbols = list(value.get("symbols"), s -> new SemanticModel.Symbol(text(s, "id"), text(s, "name"), text(s, "type"), text(s, "scope"),
            span(s.get("declaration")), (int) number(s, "visibleFrom")));
        for (String key : List.of("signatures", "calls")) assertEquals(List.of(), value.get(key));
        return new SemanticModel(text(value, "uri"), number(value, "version"), text(value, "source"), types, scopes, symbols, List.of(), List.of());
    }
    private static List<ProjectSymbolIndex.Module> modules(Object value) {
        return list(value, m -> new ProjectSymbolIndex.Module(text(m, "id"), model(Json.object(m.get("model"))), new HashSet<>(strings(m.get("exports"))),
            list(m.get("imports"), i -> {
                var target = Json.object(i.get("target"));
                return new ProjectSymbolIndex.Import(text(i, "name"), new ProjectSymbolIndex.ModuleRef(text(target, "dependency"), text(target, "module")),
                    text(i, "symbol"), text(i, "scope"), span(i.get("span")), (int) number(i, "visibleFrom"));
            })));
    }
    private static ProjectSymbolIndex index(Map<String, Object> value) {
        return new ProjectSymbolIndex(text(value, "id"), number(value, "version"), modules(value.get("modules")),
            list(value.get("dependencies"), d -> new ProjectSymbolIndex.Dependency(text(d, "id"), text(d, "version"), text(d, "sha256"), modules(d.get("modules")))));
    }
    private static Object bounds(Span span) { return List.of(span.start(), span.end()); }
    private static Object diagnostic(ProjectSymbolIndex.Diagnostic d) { return Map.of("code", d.code(), "uri", d.uri(), "span", bounds(d.span())); }
    private static Object candidate(ProjectSymbolIndex.Candidate c) {
        var d = c.definition();
        var i = d.identity();
        return Map.of("name", c.name(), "type", c.type(), "definition", Map.of("uri", d.uri(), "version", d.version(), "span", bounds(d.span()),
            "identity", Map.of("project", i.project(), "dependency", i.dependency(), "dependencyVersion", i.dependencyVersion(), "module", i.module(), "symbol", i.symbol())));
    }
    private static Object projectQuery(ProjectSymbolIndex p, Map<String, Object> q) {
        return switch (text(q, "op")) {
            case "resolve" -> {
                var b = p.resolve(text(q, "module"), number(q, "projectVersion"), number(q, "documentVersion"), (int) number(q, "cursor"), text(q, "name"));
                yield Map.of("name", b.name(), "status", b.status(), "candidates", b.candidates().stream().map(SemanticQueriesTest::candidate).toList(),
                    "diagnostics", b.diagnostics().stream().map(SemanticQueriesTest::diagnostic).toList());
            }
            case "complete" -> p.complete(text(q, "module"), number(q, "projectVersion"), number(q, "documentVersion"), (int) number(q, "cursor"),
                text(q, "prefix"), text(q, "expectedType")).stream().map(c -> Map.of("candidate", candidate(c.candidate()), "compatibility", c.compatibility().name(),
                    "reason", c.reason(), "edit", Map.of("uri", c.edit().uri(), "version", c.edit().version(), "span", bounds(c.edit().span()), "text", c.edit().text()))).toList();
            case "diagnostics" -> p.diagnostics().stream().map(SemanticQueriesTest::diagnostic).toList();
            case "assign" -> p.isAssignable(text(q, "actual"), text(q, "expectedType")).name();
            default -> throw new AssertionError(q);
        };
    }
    private static Object error(ProjectSymbolIndex.ProjectException error) { return Map.of("error", diagnostic(error.diagnostic())); }

    @Test void projectSymbolsMatchClassic() throws Exception {
        var corpus = read("project-symbols.json");
        var cases = Json.array(corpus.get("cases"));
        assertEquals(23, cases.size());
        for (Object item : cases) {
            var testCase = Json.object(item);
            var value = new HashMap<>(Json.object(corpus.get("project")));
            if (testCase.containsKey("overrides")) value.putAll(Json.object(testCase.get("overrides")));
            ProjectSymbolIndex original;
            try {
                original = index(value);
            } catch (ProjectSymbolIndex.ProjectException e) {
                assertEquals(testCase.get("error"), Json.read(Json.write(error(e))), text(testCase, "name"));
                continue;
            }
            assertFalse(testCase.containsKey("error"), text(testCase, "name"));
            var current = original;
            for (Object element : Json.array(testCase.get("queries"))) {
                var query = Json.object(element);
                Object actual;
                try {
                    if (text(query, "op").equals("replace")) {
                        current = current.withModules(number(query, "version"), modules(query.get("modules")));
                        actual = current.version();
                    } else actual = projectQuery(query.containsKey("original") ? original : current, query);
                } catch (ProjectSymbolIndex.ProjectException e) {
                    actual = error(e);
                }
                assertEquals(query.get("expected"), Json.read(Json.write(actual)), text(testCase, "name") + " " + query.get("op"));
            }
        }
    }

    private static String complete(Map<String, Object> value, int origin) {
        try {
            var p = index(value);
            return String.join(";", p.complete("main", p.version(), p.modules().get(0).model().version(), 4, "ac", "IAccessor").stream().map(c -> {
                var span = c.edit().span();
                return c.candidate().name() + ":" + c.compatibility() + ":" + c.edit().uri() + ":" + span.start() + "-" + span.end()
                    + ":host:" + (origin + span.start()) + "-" + (origin + span.end());
            }).toList());
        } catch (SemanticModel.ModelException error) {
            return error.code() + "@" + error.start() + "-" + error.end();
        }
    }
    private static SemanticQueries edits(List<?> states) {
        return new SemanticQueries("query-project", new Limits(4, 4096, 4, 32, 8), Map.of(
            "snapshot", (key, context) -> context.input(key.identity()).orElseThrow().value(),
            "complete", (key, context) -> {
                int id = Integer.parseInt(context.query(new Key("snapshot", "semantic", "")));
                int origin = Integer.parseInt(context.query(new Key("snapshot", "region", "")));
                return complete(Json.object(Json.object(states.get(id)).get("project")), origin);
            }));
    }
    @Test void editsMatchClassicAndFreshSnapshots() throws Exception {
        var states = corpus("query-edits.json", "states");
        assertEquals(12, states.size());
        var root = new Key("complete", "main", "4:ac:IAccessor");
        SemanticQueries.Result old = null;
        try (var db = edits(states)) {
            for (int id = 0; id < states.size(); id++) {
                var state = Json.object(states.get(id));
                long version = id + 1;
                var inputs = Map.of("semantic", new Input("ast:project", version, Integer.toString(id)),
                    "region", new Input("map:region", version, Long.toString(number(state, "origin"))));
                db.update(version, inputs);
                if (old != null) {
                    var previous = old;
                    assertFalse(db.isCurrent(previous));
                    assertEquals(Failure.STALE, failure(() -> db.accept(previous)));
                }
                var result = db.evaluate(root, new Cancellation());
                String value = db.accept(result);
                assertEquals(text(state, "expected"), value, text(state, "name"));
                try (var fresh = edits(states)) {
                    fresh.update(version, inputs);
                    assertEquals(value, fresh.accept(fresh.evaluate(root, new Cancellation())));
                }
                long evaluated = db.stats().evaluated();
                assertEquals(value, db.accept(db.evaluate(root, new Cancellation())));
                assertEquals(evaluated, db.stats().evaluated());
                old = result;
            }
        }
    }
}
