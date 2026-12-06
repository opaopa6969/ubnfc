package org.unlaxer.ubnfc.java;

import static org.junit.jupiter.api.Assertions.*;
import static org.unlaxer.ubnfc.java.CompilerHarness.get;
import static org.unlaxer.ubnfc.java.CompilerHarness.ok;
import static org.unlaxer.ubnfc.java.IrFixture.*;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.Timeout;
import org.unlaxer.ubnfc.java.emit.JavaEmitter;
import org.unlaxer.ubnfc.java.ir.GrammarIr;
import org.unlaxer.ubnfc.java.ir.IrReader;
import org.unlaxer.ubnfc.java.ir.Json;

@Timeout(60)
class DriverTest {
    private static final Path OPERATORS = Path.of("src/test/resources/ir/operators.ir.json");
    private static CompilerHarness operators;
    @BeforeAll static void compile() throws Exception {
        operators = new CompilerHarness(IrReader.read(OPERATORS), "custom.driverprobe");
    }
    @AfterAll static void close() throws Exception { operators.close(); }
    private static Map<String, Object> request(Object id, String grammar, String entry, String input, boolean lexical, boolean scope) {
        return obj("id", id, "grammar", grammar, "entry", entry, "input", input, "options", obj("lexical", lexical, "scope", scope));
    }
    private static Map<String, Object> request(String input) { return request("test", "Operators", null, input, true, true); }
    private static List<Map<String, Object>> exchange(CompilerHarness h, List<String> requests) throws Exception {
        return exchange(h, requests, List.of());
    }
    private static List<Map<String, Object>> exchange(CompilerHarness h, List<String> requests, List<String> jvmOptions) throws Exception {
        return exchange(h, requests, jvmOptions, List.of());
    }
    private static List<Map<String, Object>> exchange(CompilerHarness h, List<String> requests, List<String> jvmOptions,
                                                     List<String> driverArguments) throws Exception {
        var command = new ArrayList<>(List.of("java"));
        command.addAll(jvmOptions);
        command.addAll(List.of("-cp", h.directory.resolve("classes").toString(), h.pkg + ".driver.Driver"));
        command.addAll(driverArguments);
        var process = new ProcessBuilder(command)
            .redirectError(h.directory.resolve("driver.stderr").toFile()).start();
        var result = new ArrayList<Map<String, Object>>();
        try {
            try (var input = new OutputStreamWriter(process.getOutputStream(), StandardCharsets.UTF_8);
                 var output = new BufferedReader(new InputStreamReader(process.getInputStream(), StandardCharsets.UTF_8))) {
                for (String request : requests) {
                    input.write(request + "\n"); input.flush();
                    // Read before EOF: every response must be flushed by the driver.
                    String line = output.readLine(); assertNotNull(line); result.add(Json.object(Json.read(line)));
                }
            }
            assertEquals(0, process.waitFor());
            // JVM が runner の起動設定を stderr に通知する。driver 自身の出力は引き続き検査する。
            String jvmNotice = "Picked up JAVA_TOOL_OPTIONS: " + System.getenv("JAVA_TOOL_OPTIONS");
            assertEquals(List.of(), Files.readAllLines(h.directory.resolve("driver.stderr")).stream()
                .filter(line -> !line.equals(jvmNotice)).toList());
            return result;
        } finally { process.destroyForcibly(); }
    }
    private static Map<String, Object> exchange(CompilerHarness h, Map<String, Object> request) throws Exception {
        return exchange(h, List.of(Json.write(request))).getFirst();
    }
    private static int integer(Object value) { return ((Number) value).intValue(); }

    @Test void oldV1ZeroRepeatMetadataLoadsAsTheCanonicalContract() throws Exception {
        String current = Files.readString(OPERATORS);
        String contract = "emptySuccessWithoutChildOrTerminator";
        String legacy = current.replace(contract, "attemptChildBeforeCheckingMax");
        assertNotEquals(current, legacy);
        var canonical = IrReader.read(current);
        assertEquals(canonical, IrReader.read(legacy));
        assertEquals(contract, canonical.semantics().contracts().repeatZeroMax());
        assertThrows(IllegalArgumentException.class, () -> IrReader.read(current.replace(contract, "unknown")));
    }

    @Test @Timeout(180) void nativeJsonAndP4DistributionContract() throws Exception {
        Path root = Path.of("..");
        var fixtures = Json.array(Json.read(Files.readString(root.resolve("fixtures/driver-parity/distribution.json"))));
        for (Object fixture : fixtures) {
            var target = Json.object(fixture);
            String grammar = (String) target.get("grammar");
            boolean hasScanners = Boolean.TRUE.equals(target.get("scanners"));
            var sources = hasScanners ? Map.of("ubnfc/scanners/Registry.java",
                Files.readString(root.resolve("scanners/java/Registry.java")).replace("generated.", "shared.distribution.")) : Map.<String, String>of();
            var cases = Json.array(target.get("cases"));
            var requests = new ArrayList<String>();
            for (int id = 0; id < cases.size(); id++) {
                var row = Json.object(cases.get(id));
                String input = row.get("inputFile") instanceof String path
                    ? Files.readString(root.resolve(path)) : (String) row.get("input");
                requests.add(Json.write(request(id, grammar, null, input, false, false)));
            }
            var ir = IrReader.read(root.resolve((String) target.get("ir")));
            try (var driver = new CompilerHarness(ir, "shared.distribution", sources)) {
                var args = hasScanners ? List.of("--scanners", driver.directory.resolve("classes").toString()) : List.<String>of();
                var responses = exchange(driver, requests, List.of(), args);
                for (int id = 0; id < cases.size(); id++) {
                    var row = Json.object(cases.get(id));
                    var response = responses.get(id);
                    String context = grammar + " case " + id + ": " + response;
                    assertEquals(id, integer(response.get("id")), context);
                    assertFalse(response.containsKey("error"), context);
                    for (String key : List.of("accepted", "allConsumed"))
                        assertEquals(row.get("accepted"), response.get(key), context);
                    for (String key : List.of("consumed", "matched", "fullConsumed", "fullMatched"))
                        assertEquals(row.get("consumed"), response.get(key), context);
                    Object ast = row.get("astFile") instanceof String path
                        ? Json.read(Files.readString(root.resolve(path))) : row.get("ast");
                    assertEquals(ast, response.get("ast"), context);
                    List<?> diagnostics = List.of();
                    if (row.containsKey("diagnostic")) {
                        var diagnostic = Json.object(row.get("diagnostic"));
                        diagnostics = List.of(obj("kind", "syntax", "origin", "Mapper.diagnose",
                            "offset", diagnostic.get("offset"), "farthestOffset", diagnostic.get("offset"),
                            "expected", diagnostic.get("farthestExpected"), "farthestExpected", diagnostic.get("farthestExpected")));
                    }
                    assertEquals(diagnostics, response.get("diagnostics"), context);
                }
            }
        }
    }

    @Test void sharedLogicalDepthAndRollback() throws Exception {
        Path fixtures = Path.of("../fixtures/driver-parity");
        var cases = Json.array(Json.read(Files.readString(fixtures.resolve("depth.json"))));
        var requests = new ArrayList<String>();
        for (int id = 0; id < cases.size(); id++) {
            var row = Json.object(cases.get(id));
            int nesting = integer(row.get("nesting"));
            String input = "😀" + "(".repeat(nesting) + "a" + ")".repeat(nesting);
            var req = request(id, "DepthProbe", null, input, false, true);
            if (row.containsKey("maxDepth"))
                req.put("options", obj("lexical", false, "scope", true, "maxDepth", row.get("maxDepth")));
            req.put("observations", obj("queries", List.of("😀"), "parentRollback", true));
            requests.add(Json.write(req));
        }
        try (var driver = new CompilerHarness(IrReader.read(fixtures.resolve("depth.ir.json")), "shared.depth")) {
            var responses = exchange(driver, requests, List.of("-Xss256k"));
            for (int id = 0; id < cases.size(); id++) {
                var row = Json.object(cases.get(id));
                var response = responses.get(id);
                String context = "case " + id + ": " + row + " → " + response;
                boolean accepted = Boolean.TRUE.equals(row.get("accepted"));
                assertEquals(id, integer(response.get("id")), context);
                assertEquals(accepted, response.get("accepted"), context);
                assertEquals(accepted, response.get("allConsumed"), context);
                int end = accepted ? 2 * integer(row.get("nesting")) + 2 : 0;
                for (String key : List.of("consumed", "matched", "fullConsumed", "fullMatched"))
                    assertEquals(end, integer(response.get(key)), context);
                var state = Json.object(response.get("scope"));
                assertEquals(accepted ? 3 : 0, Json.array(state.get("events")).size(), context);
                assertEquals(accepted ? 1 : 0, Json.array(state.get("declarations")).size(), context);
                var resolved = Json.object(Json.array(state.get("resolved")).getFirst());
                assertEquals(accepted, resolved.get("symbol") != null, context);
                var rollback = Json.object(response.get("rollback"));
                assertEquals(Json.read("[0,0]"), rollback.get("cursor"), context);
                assertEquals(Json.read("""
                    {"depth":0,"declarations":[],"references":[],"diagnostics":[],"resolved":[{"query":"😀","symbol":null}]}
                    """), rollback.get("scope"), context);
                var diagnostics = Json.array(response.get("diagnostics"));
                assertEquals(accepted ? 0 : 1, diagnostics.size(), context);
                if (!accepted) {
                    var diagnostic = Json.object(diagnostics.getFirst());
                    var labels = List.of("maximum parse depth exceeded (maxDepth=" + row.get("maxDepth") + ")");
                    assertEquals("syntax", diagnostic.get("kind"), context);
                    assertEquals(row.get("offset"), diagnostic.get("offset"), context);
                    assertEquals(row.get("offset"), diagnostic.get("farthestOffset"), context);
                    assertEquals(labels, diagnostic.get("expected"), context);
                    assertEquals(labels, diagnostic.get("farthestExpected"), context);
                }
            }
        }
    }

    @Test void registeredScannerKeepsParsingOnTheCallerStack() throws Exception {
        Path ir = Path.of("../fixtures/driver-parity/depth.ir.json");
        var sources = Map.of("shared/depth/ScannerDepth.java", """
            package shared.depth;
            import java.util.Map;
            import shared.depth.api.ParseOptions;
            public class ScannerDepth {
                public static void main(String[] args) {
                    var options = new ParseOptions(false, false, false, true,
                        Map.of("external", (text, state) -> { throw new AssertionError("unused scanner"); }));
                    var parsed = DepthProbeParser.parse(args[0], options);
                    if (parsed.ok() || parsed.consumedCp() != 0 || parsed.matchedCp() != 0
                            || !parsed.scope().events().isEmpty()
                            || !parsed.diagnostics().expected().equals(
                                java.util.List.of("maximum parse depth exceeded (JVM stack limit; maxDepth=10000)"))) {
                        throw new AssertionError(parsed.diagnostics());
                    }
                }
            }
            """);
        try (var driver = new CompilerHarness(IrReader.read(ir), "shared.depth", sources)) {
            var process = new ProcessBuilder("java", "-Xss256k", "-cp", driver.directory.resolve("classes").toString(),
                "shared.depth.ScannerDepth", "😀" + "(".repeat(2000) + "a" + ")".repeat(2000))
                .redirectErrorStream(true).start();
            try {
                String output = new String(process.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
                assertEquals(0, process.waitFor(), output);
            } finally { process.destroyForcibly(); }
        }
    }

    @Test void sharedRegexDfaContract() throws Exception {
        checkRuntimeCases("regex", "RegexProbe");
    }

    @Test void explicitRegexFallbackContract() throws Exception {
        checkRuntimeCases("regex-fallback", "RegexFallbackProbe");
    }

    @Test void sharedCaseInsensitiveContract() throws Exception {
        checkRuntimeCases("case-insensitive", "CaseInsensitiveProbe");
    }

    @Test void sharedLeftRecursionRewriteContract() throws Exception {
        String stem = "left-recursion", grammar = "LeftRecursionProbe";
        var document = Json.object(Json.read(Files.readString(Path.of("../fixtures/driver-parity/left-recursion.ir.json"))));
        checkRuntimeCases(stem, grammar, IrReader.read(Json.write(document)));
        var features = new ArrayList<String>();
        for (Object feature : Json.array(document.get("requiredFeatures"))) features.add((String) feature);
        assertFalse(features.contains("leftRecursionRewrite"));
        features.add("leftRecursionRewrite");
        features.sort(String::compareTo);
        document.put("requiredFeatures", features);
        checkRuntimeCases(stem, grammar, IrReader.read(Json.write(document)));

        var semantics = Json.object(document.get("semantics"));
        var rewrite = Json.object(Json.array(semantics.get("normalizations")).getFirst());
        var proof = Json.object(rewrite.get("proof"));
        semantics.put("normalizations", List.of(rewrite));
        document.put("semantics", semantics);

        var wrongProof = Json.object(proof);
        wrongProof.put("kind", "none");
        rewrite.put("proof", wrongProof);
        assertRejectedIr(document, "proof required");
        var danglingProof = Json.object(proof);
        var ids = new ArrayList<Object>(Json.array(proof.get("exprIds")));
        ids.set(0, "missing-proof-expression");
        danglingProof.put("exprIds", ids);
        rewrite.put("proof", danglingProof);
        assertRejectedIr(document, "missing-proof-expression");
        var incompleteProof = Json.object(proof);
        incompleteProof.put("exprIds", ids.subList(1, ids.size()));
        rewrite.put("proof", incompleteProof);
        assertRejectedIr(document, "proof must reference both bodies");

        rewrite.put("proof", proof);
        rewrite.put("rewrittenBody", rewrite.get("originalBody"));
        var rules = Json.array(semantics.get("rules")).stream().map(Json::object).toList();
        var rule = rules.stream().filter(row -> row.get("symbolId").equals(rewrite.get("ruleId"))).findFirst().orElseThrow();
        rule.put("body", rewrite.get("originalBody"));
        semantics.put("rules", rules);
        assertRejectedIr(document, "unloweredLeftRecursion");
    }

    private static void assertRejectedIr(Map<String, Object> document, String message) {
        var error = assertThrows(IllegalArgumentException.class, () -> IrReader.read(Json.write(document)));
        assertTrue(error.getMessage().contains(message), error::getMessage);
    }

    private static void checkRuntimeCases(String stem, String grammar) throws Exception {
        Path fixtures = Path.of("../fixtures/driver-parity");
        checkRuntimeCases(stem, grammar, IrReader.read(fixtures.resolve(stem + ".ir.json")));
    }

    private static void checkRuntimeCases(String stem, String grammar, GrammarIr ir) throws Exception {
        var cases = Json.array(Json.read(Files.readString(Path.of("../fixtures/driver-parity", stem + ".json"))));
        var requests = new ArrayList<String>();
        for (int id = 0; id < cases.size(); id++) {
            var row = Json.object(cases.get(id));
            requests.add(Json.write(request(id, grammar, (String) row.get("entry"), (String) row.get("input"), true, false)));
        }
        try (var driver = new CompilerHarness(ir, "shared.runtimeprobe")) {
            var responses = exchange(driver, requests);
            for (int id = 0; id < responses.size(); id++) {
                var row = Json.object(cases.get(id));
                var expected = Runtime.version().feature() < 24 && row.containsKey("beforeUnicode16")
                    ? Json.object(row.get("beforeUnicode16")) : row;
                var response = responses.get(id);
                String context = requests.get(id);
                assertEquals(id, integer(response.get("id")), context);
                assertFalse(response.containsKey("error"), context);
                for (String key : List.of("accepted", "allConsumed", "consumed")) {
                    assertEquals(expected.get(key), response.get(key), context + ": " + key);
                }
                if (expected.containsKey("ast")) {
                    assertTrue(response.containsKey("ast"), context);
                    assertEquals(expected.get("ast"), response.get("ast"), context + ": ast");
                }
                var captures = Json.array(response.get("prefixCaptures")).stream().map(item -> {
                    var capture = Json.object(item);
                    return obj("name", capture.get("name"), "text", capture.get("text"), "span", capture.get("span"));
                }).toList();
                assertEquals(expected.get("captures"), captures, context);
            }
        }
    }

    @Test void sharedJsonLinesContract() throws Exception {
        Path fixtures = Path.of("../fixtures/driver-parity");
        Path ir = Path.of("../crates/ubnfc-rust/tests/ir/operators.ir.json");
        var requests = Files.readAllLines(fixtures.resolve("wire.jsonl"));
        var expected = Json.array(Json.read(Files.readString(fixtures.resolve("wire-expected.json"))));
        try (var driver = new CompilerHarness(IrReader.read(ir), "shared.driverprobe")) {
            var responses = exchange(driver, requests);
            assertEquals(expected.size(), responses.size());
            for (int i = 0; i < responses.size(); i++) {
                assertWireRow(responses.get(i), Json.object(expected.get(i)), requests.get(i));
            }
        }
    }

    private static void assertWireRow(Map<String, Object> response, Map<String, Object> expected, String requestLine) {
        for (String section : List.of("common", "java")) {
            if (!expected.containsKey(section)) continue;
            Json.object(expected.get(section)).forEach((key, value) -> {
                assertTrue(response.containsKey(key), requestLine + ": " + key);
                assertEquals(value, response.get(key), requestLine + ": " + key);
            });
        }
        for (Object key : Json.array(expected.getOrDefault("absent", List.of()))) {
            assertFalse(response.containsKey(key), requestLine + ": " + key);
        }
        if (expected.get("java") instanceof Map<?, ?> nativeFields && nativeFields.containsKey("error")) {
            assertEquals(java.util.Set.of("id", "error"), response.keySet(), requestLine);
        } else {
            assertFalse(response.containsKey("error"), requestLine);
        }
    }

    @Test void sharedDiagnosticsAndRecoveryContract() throws Exception {
        Path fixtures = Path.of("../fixtures/driver-parity/diagnostics.json");
        for (Object value : Json.array(Json.read(Files.readString(fixtures)))) {
            var fixture = Json.object(value);
            String variant = (String) fixture.get("ir");
            var ir = variant.equals("lookahead-failure") ? lookaheadFailureIr()
                : IrReader.read(Path.of("src/test/resources/ir", variant + ".ir.json"));
            var cases = Json.array(fixture.get("cases"));
            var requests = new ArrayList<String>();
            for (int id = 0; id < cases.size(); id++) {
                String input = (String) Json.object(cases.get(id)).get("input");
                var req = request(id, (String) fixture.get("grammar"), null, input, false, false);
                requests.add(Json.write(req));
                req.put("options", obj("lexical", false, "scope", false, "scan", false));
                requests.add(Json.write(req));
            }
            try (var driver = new CompilerHarness(ir, "shared.diagnostics")) {
                var responses = exchange(driver, requests);
                for (int i = 0; i < responses.size(); i++) {
                    var response = responses.get(i);
                    var expected = Json.object(cases.get(i / 2));
                    String context = variant + ": " + requests.get(i);
                    assertEquals(i / 2, integer(response.get("id")), context);
                    assertFalse(response.containsKey("error"), context);
                    assertFalse(response.containsKey("hints"), context);
                    for (String key : List.of("accepted", "allConsumed", "diagnostics", "recoveries")) {
                        assertEquals(expected.get(key), response.get(key), context + ": " + key);
                    }
                }
            }
        }
    }

    private static GrammarIr lookaheadFailureIr() throws Exception {
        // 同じ oracle の L 'x' を、front を必要としない Maven テスト用に組み立てる。
        var fixture = new IrFixture();
        String lookahead = fixture.token("Root", "L", obj("kind", "lookahead", "pattern", "a"));
        fixture.rule("Root", fixture.seq("Root", lookahead, fixture.literal("Root", "x")));
        return fixture.build();
    }

    @Test void sharedScopeCaptureAndContextContract() throws Exception {
        Path fixture = Path.of("../fixtures/driver-parity");
        var cases = Json.array(Json.read(Files.readString(fixture.resolve("scope.json"))));
        var requests = new ArrayList<String>();
        for (int id = 0; id < cases.size(); id++) {
            var row = Json.object(cases.get(id));
            for (int mode = 0; mode < 3; mode++) {
                var req = request(id, "ScopeProbe", null, (String) row.get("input"), mode != 1, mode != 2);
                req.put("observations", obj("queries", row.get("queries"), "parentRollback", true));
                requests.add(Json.write(req));
            }
        }
        try (var driver = new CompilerHarness(IrReader.read(fixture.resolve("scope.ir.json")), "shared.scope")) {
            var responses = exchange(driver, requests);
            for (int i = 0; i < responses.size(); i++) {
                var response = responses.get(i);
                var expected = Json.object(Json.object(cases.get(i / 3)).get("expected"));
                String context = requests.get(i);
                boolean lexical = i % 3 != 1, scope = i % 3 != 2;
                assertEquals(i / 3, integer(response.get("id")), context);
                assertFalse(response.containsKey("error"), context);
                expected.forEach((key, value) -> {
                    boolean enabled = switch (key) {
                        case "scope", "rollback" -> scope;
                        case "captures", "occurrences", "catalogOccurrences" -> lexical;
                        default -> true;
                    };
                    assertEquals(enabled, response.containsKey(key), context + ": " + key);
                    if (enabled) assertEquals(value, response.get(key), context + ": " + key);
                });
                assertEquals(lexical, response.containsKey("lexical"), context);
                if (lexical) assertTrue(Json.object(Json.array(response.get("lexical")).getFirst()).containsKey("token"), context);
                for (String key : List.of("declarations", "references")) {
                    assertEquals(scope, response.containsKey(key), context + ": " + key);
                    if (scope) assertEquals(Json.object(expected.get("scope")).get(key), response.get(key), context + ": " + key);
                }
            }
        }
    }

    @Test void framingIdsErrorsAndContinuation() throws Exception {
        var id = Json.object(Json.read("{\"nested\":[1.2300,null,\"😀\\n\"],\"large\":9007199254740993}"));
        id.put("surrogate", String.valueOf((char) 0xd800));
        var valid = request(id, "Operators", "Term", "2*3", true, true);
        var rows = exchange(operators, List.of("{bad", "{\"id\":1,\"id\":2}", "{\"id\":1} true", "[]",
            Json.write(request(null, "Unknown", null, "1", true, true)),
            Json.write(request(null, "Operators", "Unknown", "1", true, true)),
            Json.write(request(null, "Operators", "", "1", true, true)),
            Json.write(valid).replace(String.valueOf((char) 0xd800), "\\" + "uD800")));
        for (var row : rows.subList(0, rows.size() - 1)) { assertTrue(row.get("error") instanceof String); assertNull(row.get("id")); }
        var result = rows.getLast(); assertEquals(id, result.get("id"));
        assertEquals(true, result.get("allConsumed")); assertEquals(6.0, ((Number) result.get("value")).doubleValue());
    }
    @Test void unicodeCapturesPrefixAndFullInputObservations() throws Exception {
        String input = "2/*😀*/+3";
        var result = exchange(operators, request(input));
        assertEquals(true, result.get("accepted")); assertEquals(true, result.get("allConsumed"));
        assertEquals(8, integer(result.get("consumed"))); assertEquals(8, integer(result.get("matched")));
        for (Object item : Json.array(result.get("captures"))) {
            var capture = Json.object(item); var span = Json.array(capture.get("span"));
            assertEquals(input.substring(input.offsetByCodePoints(0, integer(span.get(0))), input.offsetByCodePoints(0, integer(span.get(1)))), capture.get("text"));
        }
        assertEquals(Json.read(Files.readString(Path.of("src/test/resources/golden/operators-decimal.json"))),
            exchange(operators, request("1e2/4-0.5")).get("ast"));
        var partial = exchange(operators, request("1+"));
        assertEquals(true, partial.get("accepted")); assertEquals(false, partial.get("allConsumed"));
        assertEquals(1, integer(partial.get("consumed"))); assertNull(partial.get("ast")); assertNull(partial.get("value"));
        assertFalse(Json.array(partial.get("prefixCaptures")).isEmpty());
        assertNotNull(Json.object(Json.array(partial.get("prefixCaptures")).getFirst()).get("binding"));
        assertEquals("succeeded", partial.get("parsedStatus"));
        var limited = request("1"); limited.put("options", obj("lexical", true, "scope", true, "maxDepth", 1));
        assertEquals(false, exchange(operators, limited).get("accepted"));
        var diagnostic = Json.object(Json.array(partial.get("diagnostics")).getFirst());
        assertEquals("trailing_input", diagnostic.get("kind")); assertEquals(1, integer(diagnostic.get("offset")));
        // 旧 Java 実測値: LegacyDiagnosticsDump で Operators の root parser に input="1+" を渡して採取。
        var measured = LegacyDiagnostics.forInput("operators", "1+");
        assertEquals(((Number) measured.get("farthestCp")).intValue(), integer(diagnostic.get("farthestOffset")));
        assertEquals(measured.get("farthestExpected"), diagnostic.get("farthestExpected"));
        assertEquals(List.of("end of input"), diagnostic.get("expected"));
    }
    @Test void numericFoldAndNonFiniteValues() throws Exception {
        var rows = exchange(operators, List.of(Json.write(request("1/0")), Json.write(request("10-3-2")),
            Json.write(request("1e2/4-0.5")), Json.write(request(null, "Operators", "NumericLiteral", "12", true, true))));
        assertTrue(rows.get(0).get("error").toString().contains("Non-finite"));
        assertEquals(5.0, ((Number) rows.get(1).get("value")).doubleValue());
        assertEquals(24.5, ((Number) rows.get(2).get("value")).doubleValue());
        assertEquals(true, rows.get(3).get("allConsumed")); assertEquals(12.0, ((Number) rows.get(3).get("value")).doubleValue());
    }
    @Test void scopeEventsAndOptionsDoNotChangeParsing() throws Exception {
        var f = new IrFixture();
        String declared = f.literal("Declare", "😀"), used = f.literal("Use", "z");
        String declaration = f.capture(declared, "name", "text", "scalar", obj("kind", "text"));
        String reference = f.capture(used, "name", "text", "scalar", obj("kind", "text"));
        f.rule("Declare", declared); f.rule("Use", used);
        f.rule("Root", f.seq("Root", f.ref("Root", "Declare"), f.ref("Root", "Use")));
        f.effects.add(obj("ruleId", "Declare", "mode", "lexical", "events", List.of(obj("when", "successAfterLeave", "action", "declare", "captureSiteId", declaration, "name", "var"))));
        f.effects.add(obj("ruleId", "Use", "mode", "lexical", "events", List.of(obj("when", "afterDeclarations", "action", "use", "captureSiteId", reference, "name", "var"))));
        try (var h = f.compile()) {
            var on = exchange(h, request(null, "Probe", null, "😀z", true, true));
            var off = exchange(h, request(null, "Probe", null, "😀z", false, false));
            assertEquals(Json.read("[{\"name\":\"😀\",\"sourceOffset\":0}]"), on.get("declarations"));
            assertEquals(Json.read("[{\"name\":\"z\",\"offset\":1,\"length\":1}]"), on.get("references"));
            var diagnostic = Json.object(Json.array(on.get("diagnostics")).getFirst());
            assertEquals("WARNING", diagnostic.get("kind")); assertEquals(1, integer(diagnostic.get("offset")));
            assertEquals(List.of(), diagnostic.get("expected"));
            for (String key : List.of("captures", "prefixCaptures", "lexical", "occurrences", "catalogOccurrences",
                "declarations", "references", "scope", "scopeDepth")) {
                assertFalse(off.containsKey(key)); on.remove(key);
            }
            assertEquals(on, off); assertEquals(true, on.get("allConsumed"));
        }
    }
    @Test void sharedEvaluatorTraversalContract() throws Exception {
        Path fixture = Path.of("../fixtures/evaluator");
        var cases = Json.array(Json.read(Files.readString(fixture.resolve("hooks.json"))));
        var ir = IrReader.read(fixture.resolve("hooks.ir.json"));
        var sources = Map.of("parity/evaluator/Probe.java", Files.readString(fixture.resolve("Probe.java")));
        try (var harness = new CompilerHarness(ir, "parity.evaluator", sources)) {
            var run = harness.loader.loadClass("parity.evaluator.Probe").getMethod("run", String.class, boolean.class);
            for (Object value : cases) {
                var row = Json.object(value);
                String input = (String) row.get("input");
                for (boolean trace : List.of(true, false)) {
                    var expected = new ArrayList<>();
                    if (trace) expected.addAll(Json.array(row.get("trace")));
                    expected.add(row.get("result"));
                    assertEquals(expected, run.invoke(null, input, trace), input + ", trace=" + trace);
                }
            }
        }
    }

    @Test void sharedMappedValuePositions() throws Exception {
        Path fixture = Path.of("../fixtures/value-spans");
        var cases = Json.array(Json.read(Files.readString(fixture.resolve("positions.json"))));
        try (var h = new CompilerHarness(IrReader.read(fixture.resolve("positions.ir.json")), "parity.positions")) {
            var parse = h.parser.getMethod("parseEntry", String.class, String.class, CharSequence.class, h.options);
            var observe = h.options.getMethod("withValueSpans", boolean.class);
            var session = h.loader.loadClass(h.pkg + ".internal.Session");
            for (boolean direct : List.of(true, false)) {
                session.getField("directAst").setBoolean(null, direct);
                for (boolean memo : List.of(true, false)) {
                    Object defaults = h.options(true, true, false, memo, Map.of());
                    Object enabled = observe.invoke(defaults, true);
                    for (Object value : cases) {
                        var row = Json.object(value);
                        String input = (String) row.get("input");
                        Object off = parse.invoke(null, "ValueProbe", row.get("entry"), input, defaults);
                        Object on = parse.invoke(null, "ValueProbe", row.get("entry"), input, enabled);
                        assertEquals(row.get("ok"), ok(on), input);
                        assertEquals(ok(off), ok(on), input);
                        assertEquals(row.get("ast"), h.canonical(on), input);
                        assertEquals(h.canonical(off), h.canonical(on), input);
                        assertEquals(List.of(), get(off, "valueSpans"), input);

                        var rows = new ArrayList<>();
                        for (Object span : (List<?>) get(on, "valueSpans")) {
                            rows.add(obj("path", get(span, "path"), "span", coordinates(get(span, "span")),
                                "text", get(span, "text")));
                        }
                        assertEquals(row.get("valueSpans"), Json.read(Json.write(rows)), input);

                        Map<?, ?> nodes = (Map<?, ?>) get(on, "nodeSpans");
                        Map<?, ?> priorNodes = (Map<?, ?>) get(off, "nodeSpans");
                        assertEquals(nodeSpanEntries(priorNodes), nodeSpanEntries(nodes), input);
                        var enums = new ArrayList<List<Integer>>();
                        for (var item : nodes.entrySet()) {
                            if (item.getKey() instanceof Enum<?>) enums.add(coordinates(item.getValue()));
                        }
                        enums.sort(java.util.Comparator.comparingInt((List<Integer> span) -> span.get(0))
                            .thenComparingInt(span -> span.get(1)));
                        assertEquals(row.get("javaEnumSpans"), Json.read(Json.write(enums)), input);
                    }
                }
            }
        }
    }

    private static List<Integer> coordinates(Object span) throws Exception {
        return List.of((Integer) get(span, "start"), (Integer) get(span, "end"));
    }

    private static List<String> nodeSpanEntries(Map<?, ?> spans) {
        return spans.entrySet().stream().map(e -> e.getKey().getClass().getName() + " " + e.getValue()).sorted().toList();
    }

    @Test @Timeout(180) void sharedAstContract() throws Exception {
        Path root = Path.of("..");
        Path fixture = root.resolve("fixtures/ast-contract");
        var groups = Json.array(Json.read(Files.readString(fixture.resolve("cases.json"))));
        var sources = Map.of("target/contract/AstProbe.java", Files.readString(fixture.resolve("AstProbe.java")),
            "ubnfc/scanners/Registry.java", Files.readString(root.resolve("scanners/java/Registry.java")).replace("generated.", "target."));
        for (Object value : groups) {
            var group = Json.object(value);
            var cases = Json.array(group.get("cases")).stream().map(Json::object).toList();
            var requests = new ArrayList<Map<String, Object>>();
            for (var item : cases) {
                Object input = item.get("inputFile") instanceof String path ? Files.readString(root.resolve(path)) : item.get("input");
                requests.add(obj("entry", item.get("entry"), "input", input));
            }
            try (var h = new CompilerHarness(IrReader.read(root.resolve((String) group.get("ir"))), "target", sources)) {
                var run = h.loader.loadClass("target.contract.AstProbe").getMethod("run", String.class, List.class);
                var rows = (List<?>) run.invoke(null, group.get("grammar"), requests);
                assertEquals(cases.size(), rows.size());
                for (int i = 0; i < cases.size(); i++) {
                    var expected = cases.get(i);
                    var actual = Json.object(Json.read(Json.write(rows.get(i))));
                    Object ast = expected.get("astFile") instanceof String path
                        ? Json.read(Files.readString(root.resolve(path))) : expected.get("ast");
                    String context = group.get("grammar") + " case " + i;
                    assertEquals(ast, actual.get("ast"), context);
                    assertEquals(expected.get("ok"), actual.get("ok"), context);
                    assertEquals(expected.get("recoveries"), actual.get("recoveries"), context);
                    if (expected.containsKey("steps")) assertEquals(expected.get("steps"), actual.get("steps"), context);
                    if (expected.containsKey("javaStringNodeSpans")) {
                        assertEquals(expected.get("javaStringNodeSpans"), actual.get("javaStringNodeSpans"), context);
                    }
                    if (expected.containsKey("scannerValueSpan")) {
                        assertTrue(Json.array(actual.get("valueSpans")).contains(expected.get("scannerValueSpan")), context);
                    }
                }
            }
        }
    }

    @Test void sharedMappingFailureContract() throws Exception {
        Path fixture = Path.of("../fixtures/driver-parity");
        var cases = Json.array(Json.read(Files.readString(fixture.resolve("mapping.json"))));
        var requests = cases.stream().map(value -> Json.write(Json.object(value).get("request"))).toList();
        try (var driver = new CompilerHarness(IrReader.read(fixture.resolve("mapping.ir.json")), "target")) {
            var responses = exchange(driver, requests);
            assertEquals(cases.size(), responses.size());
            for (int i = 0; i < responses.size(); i++) {
                assertWireRow(responses.get(i), Json.object(cases.get(i)), requests.get(i));
            }
        }
    }

    @Test void mappingFailurePreservesSyntax() throws Exception {
        var f = new IrFixture(); String text = f.literal("Root", "2147483648");
        String site = f.capture(text, "value", "number", "scalar", obj("kind", "number", "java", "int32Exact", "rust", "lexeme")); f.rule("Root", text);
        f.mapping("Root", "Number", List.of(field("value", obj("kind", "number", "java", "int32Exact", "rust", "lexeme"), "scalar")), List.of(recipeField("value", site, "number", "scalar")));
        try (var h = f.compile()) {
            var result = exchange(h, request(null, "Probe", null, "2147483648", true, true));
            assertEquals(true, result.get("accepted")); assertEquals(true, result.get("allConsumed"));
            assertEquals(10, integer(result.get("consumed"))); assertEquals(10, integer(result.get("matched")));
            assertNull(result.get("ast")); assertFalse(result.containsKey("value"));
            assertEquals(Json.read("{\"span\":[0,10],\"message\":\"NUMBER cannot be mapped to int\"}"), result.get("mappingFailure"));
            assertTrue(result.get("mappingMessage").toString().contains("NUMBER cannot be mapped to int"));
            assertTrue(result.get("mappingError").toString().startsWith("java.lang.NumberFormatException:"));
            assertEquals("java.lang.NumberFormatException", result.get("mappingErrorKind"));
            assertEquals(1, Json.array(result.get("captures")).size());
        }
    }
    @Test void everyGrammarAndItsOwnRootAreDispatched() throws Exception {
        var f = new IrFixture();
        f.rule("Root", f.literal("Root", "a")); f.rule("OtherRoot", f.literal("OtherRoot", "b")); f.rule("NoRoot", f.literal("NoRoot", "c"));
        f.mapping("Root", "Primary", List.of(), List.of()); f.mapping("OtherRoot", "Secondary", List.of(), List.of());
        var primary = Json.object(Json.array(f.root.get("grammarUnits")).getFirst());
        var other = Json.object(primary); other.put("id", "grammar:Other"); other.put("name", "Other");
        var noRoot = Json.object(primary); noRoot.put("id", "grammar:NoRoot"); noRoot.put("name", "NoRoot");
        var empty = Json.object(primary); empty.put("id", "grammar:Empty"); empty.put("name", "Empty");
        f.root.put("grammarUnits", List.of(primary, other, noRoot, empty));
        f.symbols.get(1).put("grammarId", "grammar:Other"); f.symbols.get(1).put("name", "Root");
        f.symbols.get(2).put("grammarId", "grammar:NoRoot");
        f.rules.get(1).put("annotations", List.of(obj("name", "root", "arguments", Map.of(), "source", f.symbols.get(1).get("source"))));
        try (var h = f.compile()) {
            var rows = exchange(h, List.of(Json.write(request(0, "Probe", null, "a", true, true)),
                Json.write(request(1, "Other", null, "b", true, true)), Json.write(request(2, "Other", "Root", "b", true, true)),
                Json.write(request(3, "NoRoot", "NoRoot", "c", true, true)), Json.write(request(4, "NoRoot", null, "c", true, true)),
                Json.write(request(5, "Empty", null, "", true, true))));
            for (var row : rows.subList(0, 4)) assertEquals(true, row.get("allConsumed"), row.toString());
            assertEquals("Primary", Json.object(rows.get(0).get("ast")).get("type"));
            assertEquals("Secondary", Json.object(rows.get(1).get("ast")).get("type"));
            assertTrue(rows.get(4).get("error") instanceof String);
            assertTrue(rows.get(5).get("error") instanceof String);
        }
    }
    @Test void unsupportedEvaluationIsAbsentAndLeafWithoutTextDoesNotCrash() throws Exception {
        var f = new IrFixture(); f.rule("Root", f.literal("Root", "c")); f.mapping("Root", "Leaf", List.of(), List.of());
        try (var h = f.compile()) {
            var response = exchange(h, request(null, "Probe", null, "c", true, true));
            assertEquals(true, response.get("allConsumed")); assertFalse(response.containsKey("error"));
            assertFalse(response.containsKey("value")); assertEquals(List.of(), response.get("nodes"));
        }
    }
    @Test void emissionIsDefaultAndCanBeDisabledByApiOrCli() throws Exception {
        var ir = IrReader.read(OPERATORS);
        assertTrue(new JavaEmitter(ir, "test.flags").sources().containsKey("test/flags/driver/Driver.java"));
        assertFalse(new JavaEmitter(ir, "test.flags", false).sources().containsKey("test/flags/driver/Driver.java"));
        int counter = 0;
        for (List<String> flags : List.of(List.of("--emit-driver"), List.of("--emit-driver", "true"), List.of("--emit-driver", "false"), List.of("--no-emit-driver"))) {
            Path out = operators.directory.resolve("flags" + counter++);
            var args = new ArrayList<>(flags); args.addAll(List.of("--ir", OPERATORS.toString(), "--out", out.toString(), "--package", "test.flags"));
            Main.main(args.toArray(String[]::new));
            assertEquals(counter <= 2, Files.isRegularFile(out.resolve("test/flags/driver/Driver.java")));
        }
        assertThrows(IllegalArgumentException.class, () -> Main.main(new String[]{"--emit-driver", "maybe"}));
        assertThrows(IllegalArgumentException.class, () -> Main.main(new String[]{"--emit-driver", "--no-emit-driver"}));
    }
}
