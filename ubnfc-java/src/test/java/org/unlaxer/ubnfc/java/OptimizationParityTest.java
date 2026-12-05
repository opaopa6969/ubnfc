package org.unlaxer.ubnfc.java;

import static org.junit.jupiter.api.Assertions.*;
import static org.unlaxer.ubnfc.java.CompilerHarness.*;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;
import org.unlaxer.ubnfc.java.ir.IrReader;
import org.unlaxer.ubnfc.java.ir.Json;

class OptimizationParityTest {
    private static final List<String> SWITCHES = List.of("predict", "exclusive", "plainMatch", "factoring", "astBypass");

    private static Map<String, Object> observe(CompilerHarness h, Object result) throws Exception {
        var out = new LinkedHashMap<String, Object>();
        out.put("accepted", ok(result));
        out.put("consumed", get(result, "consumedCp"));
        out.put("matched", get(result, "matchedCp"));
        out.put("ast", h.canonical(result));
        Object scope = get(result, "scope");
        var declarations = new ArrayList<Object>();
        for (Object d : (List<?>) get(scope, "declarations")) declarations.add(List.of(get(d, "name"), get(d, "offsetCp")));
        var references = new ArrayList<Object>();
        for (Object r : (List<?>) get(scope, "references")) references.add(List.of(get(r, "name"), get(r, "offset"), get(r, "len")));
        out.put("declarations", declarations);
        out.put("references", references);
        var scopeDiagnostics = new ArrayList<Object>();
        for (Object d : (List<?>) get(scope, "diagnostics")) scopeDiagnostics.add(List.of(
            get(d, "msg"), get(d, "offset"), get(d, "len"), get(d, "severity").toString()));
        out.put("scopeDiagnostics", scopeDiagnostics);
        Object diagnostic = get(result, "diagnostics");
        var projectedDiagnostic = new LinkedHashMap<String, Object>();
        projectedDiagnostic.put("kind", get(diagnostic, "kind"));
        projectedDiagnostic.put("farthest", get(diagnostic, "farthestCp"));
        projectedDiagnostic.put("expected", get(diagnostic, "farthestExpected"));
        out.put("diagnostics", ok(result) ? List.of() : List.of(projectedDiagnostic));
        return out;
    }

    private record Ranked(long order, Object value) {}
    private static List<Object> captures(Object parsed, boolean ruleOrder) throws Exception {
        var rows = new ArrayList<Ranked>();
        for (Object capture : (List<?>) get(parsed, "captures")) rows.add(new Ranked(
            ((Number) get(capture, "ruleCompletionOrder")).longValue(), List.of(
                get(capture, "occurrenceId"), get(capture, "siteId"), get(capture, "name"),
                get(capture, "span"), get(capture, "completionOrder"))));
        if (ruleOrder) rows.sort(Comparator.comparingLong(Ranked::order));
        return rows.stream().map(Ranked::value).toList();
    }

    @Test void sharedFixturePreservesMeaningForEveryInternalSwitchCombination() throws Exception {
        var rows = Json.array(Json.read(Files.readString(Path.of("../fixtures/driver-parity/optimization.json"))));
        try (var h = new CompilerHarness(IrReader.read(Path.of("../fixtures/driver-parity/optimization.ir.json")), "test.optimization")) {
            Class<?> session = h.loader.loadClass(h.pkg + ".internal.Session");
            session.getField("scanning").setBoolean(null, false);
            // Statistics は Rust 固有の公開 API。Java に同じ名前の公開計数を要求しない。
            assertTrue(Arrays.stream(h.loader.loadClass(h.pkg + ".api.ParseResult").getRecordComponents())
                .noneMatch(component -> component.getName().equals("statistics")));
            for (boolean ast : List.of(false, true)) for (boolean occurrences : List.of(false, true)) for (boolean diagnostics : List.of(false, true)) {
                for (Object raw : rows) {
                    var row = Json.object(raw);
                    String input = (String) row.get("input");
                    Object baseline = null;
                    for (int mask = 0; mask < 32; mask++) for (boolean memo : List.of(false, true)) {
                        for (int bit = 0; bit < SWITCHES.size(); bit++) session.getField(SWITCHES.get(bit)).setBoolean(null, (mask & (1 << bit)) != 0);
                        Object options = h.options(ast, true, false, memo, Map.of());
                        options = h.options.getMethod("withObservations", boolean.class, boolean.class).invoke(options, occurrences, diagnostics);
                        Object parsed = h.parse(input, options);
                        var actual = observe(h, parsed);
                        var expected = new LinkedHashMap<>(row); expected.remove("input");
                        if (!ast) expected.put("ast", null);
                        // JSON に正規化し数値型の差（Long / Integer）だけを除く。
                        assertEquals(Json.read(Json.write(expected)), Json.read(Json.write(actual)), input + " mask=" + mask);
                        // 言語内では主候補・最遠候補・scope の全イベント・AST・capture も完全に比較する。
                        Object complete = List.of(actual, get(parsed, "diagnostics"), get(parsed, "scope"),
                            captures(parsed, false), captures(parsed, true));
                        if (baseline == null) baseline = complete;
                        else assertEquals(baseline, complete, input + " mask=" + mask + " memo=" + memo);
                    }
                }
            }
            for (String field : SWITCHES) session.getField(field).setBoolean(null, false);
            var rawOrders = new ArrayList<Object>();
            var projected = new ArrayList<Object>();
            for (boolean memo : List.of(false, true)) {
                Object options = h.options(false, true, false, memo, Map.of());
                options = h.options.getMethod("withObservations", boolean.class, boolean.class).invoke(options, true, false);
                Object parsed = h.parse("ab:ab", options);
                var orders = new ArrayList<Object>();
                for (Object capture : (List<?>) get(parsed, "captures")) orders.add(get(capture, "ruleCompletionOrder"));
                rawOrders.add(orders); projected.add(captures(parsed, true));
            }
            // Java の内部 ID は memo で変わる。driver の規則完了順への投影は変わらない。
            assertNotEquals(rawOrders.get(0), rawOrders.get(1));
            assertEquals(projected.get(0), projected.get(1));
        }
    }
}
