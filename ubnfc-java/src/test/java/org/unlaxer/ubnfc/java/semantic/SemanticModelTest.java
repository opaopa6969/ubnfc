package org.unlaxer.ubnfc.java.semantic;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import org.junit.jupiter.api.Test;
import org.unlaxer.ubnfc.java.ir.Json;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Span;

/** #186 / #187 / #188: 意味規則の engine を固定 Classic の実行結果と比べる（生成 parser の CST の比較は ClassicParityTest が動かす）。 */
class SemanticModelTest {
    private static final Path FIXTURES = Path.of("../fixtures/classic/semantic-rules");
    private static final String URI = "memory:rules";

    private static List<Integer> span(Span span) { return List.of(span.start(), span.end()); }
    private static Map<String, Object> report(SemanticRuleEngine.Analysis result) {
        var report = new TreeMap<String, Object>();
        report.put("status", result.status().name());
        report.put("diagnostics", result.diagnostics().stream()
            .map(d -> List.of(d.code(), d.span().start(), d.span().end(), d.rule(), d.uri(), d.version())).toList());
        result.model().ifPresent(model -> {
            report.put("types", model.types().values().stream().map(t -> List.of(t.id(), t.kind().name(), t.supertypes(),
                t.fields().stream().map(f -> List.of(f.name(), f.type(), span(f.span()))).toList(), span(t.span()))).toList());
            report.put("scopes", model.scopes().values().stream().map(s -> Arrays.<Object>asList(s.id(), s.parent(), span(s.span()))).toList());
            report.put("symbols", model.symbols().values().stream()
                .map(s -> List.of(s.id(), s.name(), s.type(), s.scope(), span(s.declaration()), s.visibleFrom())).toList());
            report.put("signatures", model.signatures().values().stream().map(s -> List.of(s.id(), s.name(), s.parameters(), s.result(), span(s.span()))).toList());
            report.put("calls", model.calls().values().stream().map(c -> List.of(c.id(), c.signatures(),
                c.arguments().stream().map(a -> List.of(a.type(), span(a.span()))).toList(), span(c.span()))).toList());
            report.put("sites", result.sites().stream().map(s -> List.of(s.call(), s.argument(), span(s.span()))).toList());
            if (model.types().size() <= 6) {
                var names = new ArrayList<>(model.types().keySet());
                names.add("?");
                report.put("assignable", names.stream().flatMap(a -> names.stream().map(b -> List.of(a, b, model.isAssignable(a, b).name()))).toList());
            }
        });
        return report;
    }
    /** 照会の結果。実引数の中でなければ null、拒否はコードの文字列。 */
    private static Object query(SemanticRuleEngine.Analysis analysis, String uri, long version, int cursor, String prefix) {
        java.util.Optional<SemanticRuleEngine.Query> result;
        try {
            result = SemanticRuleEngine.query(analysis, uri, version, cursor, prefix);
        } catch (IllegalArgumentException error) {
            return error.getMessage();
        }
        if (result.isEmpty()) return null;
        var value = result.get();
        var resolution = value.resolution();
        return Map.of(
            "resolution", List.of(resolution.state().name(), resolution.uri(), resolution.version(), resolution.candidates().stream()
                .map(c -> List.of(c.signature(), c.status().name(), c.constraints().stream().map(r -> List.of(r.role(), r.actual().name(), r.expected().name(),
                    span(r.span()), r.decision().status().name(), r.decision().rule())).toList())).toList()),
            "expected", value.expected().stream().map(TypeSystem.TypeRef::name).toList(),
            "completions", value.completions().stream().map(c -> List.of(c.value().id(), c.value().name(), c.value().type().name(),
                span(c.value().span()), c.decision().status().name(), c.decision().rule())).toList(),
            "edit", span(value.edit()));
    }
    private static SemanticRules.Inventory current(SemanticRules.Inventory inventory, Map<String, Object> testCase) {
        if (!testCase.containsKey("dropField")) return inventory;
        var drift = Json.array(testCase.get("dropField"));
        var nodes = new TreeMap<>(inventory.nodes());
        var shape = nodes.get((String) drift.get(0));
        var fields = new java.util.TreeSet<>(shape.fields());
        assertTrue(fields.remove((String) drift.get(1)));
        nodes.put((String) drift.get(0), new SemanticRules.Shape(shape.captures(), fields));
        return new SemanticRules.Inventory(inventory.grammar(), nodes);
    }

    @Test void modelsMatchClassic() throws Exception {
        int compared = 0, queries = 0;
        for (Object item : Json.array(Json.read(Files.readString(FIXTURES.resolve("model-cases.json"))))) {
            var group = Json.object(item);
            String grammar = group.containsKey("grammarFile")
                ? Files.readString(FIXTURES.resolve((String) group.get("grammarFile"))) : (String) group.get("grammar");
            var inventory = SemanticRulesTest.inventory(grammar);
            var programs = new TreeMap<String, SemanticRules.Program>();
            Json.object(group.get("programs")).forEach((name, rules) -> programs.put(name, SemanticRulesLoader.load(Json.write(rules), inventory)));
            for (Object value : Json.array(group.get("cases"))) {
                var testCase = Json.object(value);
                var expected = Json.object(testCase.get("expected"));
                var cst = EditorCst.fromJson((String) testCase.get("source"), Json.write(expected.get("cst")));
                for (Object name : Json.array(testCase.get("programs"))) {
                    var analysis = SemanticRuleEngine.analyze(programs.get((String) name), current(inventory, testCase), URI, 7, cst);
                    var classic = new TreeMap<>(Json.object(Json.object(expected.get("analysis")).get((String) name)));
                    var expectedQueries = Json.array(classic.remove("queries"));
                    String label = group.get("name") + "/" + testCase.get("id") + " " + name;
                    assertEquals(classic, Json.read(Json.write(report(analysis))), label);
                    for (Object query : expectedQueries) {
                        var input = Json.array(query);
                        Object actual = query(analysis, (String) input.get(0), ((Number) input.get(1)).longValue(),
                            ((Number) input.get(2)).intValue(), (String) input.get(3));
                        assertEquals(input.get(4), actual == null ? null : Json.read(Json.write(actual)), label + " " + input.subList(0, 4));
                        queries++;
                    }
                    compared++;
                }
            }
        }
        assertTrue(compared > 0 && queries > 0);
    }

    private static TypeSystem.TypeRef type(Object value) {
        if (value instanceof String name) return switch (name) {
            case "?" -> TypeSystem.TypeRef.unknown();
            case "null" -> new TypeSystem.TypeRef(TypeSystem.Kind.NULL, "", List.of());
            default -> TypeSystem.TypeRef.named(name);
        };
        var shape = Json.object(value);
        if (shape.containsKey("var")) return TypeSystem.TypeRef.variable((String) shape.get("var"));
        if (shape.containsKey("named")) return new TypeSystem.TypeRef(TypeSystem.Kind.NAMED, (String) shape.get("named"), types(shape.get("args")));
        if (shape.containsKey("alias")) return new TypeSystem.TypeRef(TypeSystem.Kind.ALIAS, (String) shape.get("alias"), types(shape.get("args")));
        if (shape.containsKey("nullable")) return new TypeSystem.TypeRef(TypeSystem.Kind.NULLABLE, "", List.of(type(shape.get("nullable"))));
        for (var kind : List.of(TypeSystem.Kind.UNION, TypeSystem.Kind.INTERSECTION, TypeSystem.Kind.FUNCTION)) {
            String key = kind.name().toLowerCase(java.util.Locale.ROOT);
            if (shape.containsKey(key)) return new TypeSystem.TypeRef(kind, "", types(shape.get(key)));
        }
        throw new AssertionError(value);
    }
    private static List<TypeSystem.TypeRef> types(Object value) { return Json.array(value).stream().map(SemanticModelTest::type).toList(); }
    private static List<String> strings(Object value) { return Json.array(value).stream().map(String.class::cast).toList(); }
    private static Map<String, TypeSystem.TypeRef> bindings(Object value) {
        var result = new TreeMap<String, TypeSystem.TypeRef>();
        Json.object(value).forEach((name, type) -> result.put(name, type(type)));
        return result;
    }
    private static String render(TypeSystem.TypeRef type) {
        String arguments = String.join(",", type.arguments().stream().map(SemanticModelTest::render).toList());
        return type.kind() + "(" + type.name() + (arguments.isEmpty() ? "" : "," + arguments) + ")";
    }
    private static void leaves(TypeSystem.Decision decision, List<String> result) {
        if (decision.evidence().isEmpty()) result.add(decision.rule());
        else decision.evidence().forEach(child -> leaves(child, result));
    }
    private static Object decision(TypeSystem.Decision decision) {
        var leaves = new ArrayList<String>();
        leaves(decision, leaves);
        return Map.of("status", decision.status().name(), "rule", decision.rule(), "leaves", leaves);
    }
    private static TypeSystem system(Map<String, Object> corpus, Map<String, Object> query, int limit) {
        var capabilities = java.util.EnumSet.allOf(TypeSystem.Capability.class);
        if (query.containsKey("omit")) strings(query.get("omit")).forEach(name -> capabilities.remove(TypeSystem.Capability.valueOf(name)));
        var definitions = Json.array(corpus.get("definitions")).stream().map(Json::object).map(d -> new TypeSystem.Definition((String) d.get("name"),
            strings(d.get("parameters")), strings(d.get("variance")).stream().map(TypeSystem.Variance::valueOf).toList(), types(d.get("parents")),
            bindings(d.get("fields")), (Boolean) d.get("structural"))).toList();
        var aliases = Json.array(corpus.get("aliases")).stream().map(Json::object)
            .map(a -> new TypeSystem.Alias((String) a.get("name"), strings(a.get("parameters")), type(a.get("body")))).toList();
        var policy = TypeSystem.Policy.valueOf((String) query.getOrDefault("policy", "NOMINAL"));
        return new TypeSystem(new TypeSystem.DeclaredProvider(policy, definitions, capabilities), aliases, limit);
    }
    @Test void typeRelationsMatchClassic() throws Exception {
        var corpus = Json.object(Json.read(Files.readString(FIXTURES.resolve("type-relations.json"))));
        var cases = Json.array(corpus.get("cases"));
        assertEquals(51, cases.size());
        for (Object item : cases) {
            var query = Json.object(item);
            int limit = query.containsKey("limit") ? ((Number) query.get("limit")).intValue() : 256;
            Object actual;
            try {
                actual = query.get("op").equals("substitute")
                    ? render(TypeSystem.substitute(type(query.get("type")), bindings(query.get("bindings")), limit))
                    : decision(system(corpus, query, limit).compare(type(query.get("actual")), type(query.get("expectedType"))));
            } catch (TypeSystem.TypeException error) {
                actual = decision(TypeSystem.Decision.of(error.status(), error.getMessage()));
            }
            assertEquals(query.get("expected"), actual, (String) query.get("name"));
        }
    }
    @Test void invalidSnapshotsAndCstsAreRejected() throws Exception {
        var inventory = SemanticRulesTest.inventory("grammar G { @root R ::= 'a' @a; }");
        var program = SemanticRulesLoader.load("{\"schemaVersion\":1,\"grammar\":\"G\",\"profile\":\"portableNominal/1\",\"rules\":[],\"unknownLiterals\":[]}", inventory);
        var empty = new EditorCst("a", EditorCst.Status.COMPLETE, EditorCst.Reason.NONE, List.of(), List.of());
        assertThrows(IllegalArgumentException.class, () -> SemanticRuleEngine.analyze(program, inventory, "", 0, empty));
        assertThrows(IllegalArgumentException.class, () -> SemanticRuleEngine.analyze(program, inventory, URI, -1, empty));
        record Broken(String rule, Span span, String capture, Span captured, String text, String code) {}
        for (var broken : List.of(
                new Broken("Missing", new Span(0, 1), "a", new Span(0, 1), "a", "CST_INVENTORY"),
                new Broken("R", new Span(0, 2), "a", new Span(0, 1), "a", "CST_INVENTORY"),
                new Broken("R", new Span(0, 1), "b", new Span(0, 1), "a", "CST_CAPTURE"),
                new Broken("R", new Span(0, 1), "a", new Span(0, 2), "a", "CST_CAPTURE"),
                new Broken("R", new Span(0, 1), "a", new Span(0, 1), "x", "CST_CAPTURE"))) {
            var capture = new EditorCst.Capture(broken.capture(), broken.captured(), false, broken.text());
            var cst = new EditorCst("a", EditorCst.Status.COMPLETE, EditorCst.Reason.NONE,
                List.of(new EditorCst.Node(broken.rule(), broken.span(), false, List.of(capture))), List.of());
            var analysis = SemanticRuleEngine.analyze(program, inventory, URI, 0, cst);
            assertEquals(List.of(new SemanticRuleEngine.Diagnostic(broken.code(), URI, 0, broken.span(), broken.rule())), analysis.diagnostics());
        }
        String json = "{\"status\":\"COMPLETE\",\"reason\":\"NONE\",\"sourceLength\":1,\"nodes\":[],\"defects\":[]}";
        assertEquals(new EditorCst("😀", EditorCst.Status.COMPLETE, EditorCst.Reason.NONE, List.of(), List.of()), EditorCst.fromJson("😀", json));
        for (String bad : List.of("{}", json.replace("COMPLETE", "OTHER"), json.replace(":1,", ":2,"), json.replace("[],\"defects", "[{}],\"defects"), "[]", "x"))
            assertThrows(IllegalArgumentException.class, () -> EditorCst.fromJson("😀", bad));
    }
}
