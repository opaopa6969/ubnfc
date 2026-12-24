package org.unlaxer.ubnfc.java;

import static org.junit.jupiter.api.Assertions.*;
import static org.unlaxer.ubnfc.java.CompilerHarness.*;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.unlaxer.ubnfc.java.ir.IrReader;
import org.unlaxer.ubnfc.java.ir.Json;

/** #266: 書ける終端。Rust の tests/expected_terminals.rs と同じ IR・期待値を使う。 */
class ExpectedTerminalsTest {
    private static final Path FIXTURES = Path.of("../fixtures/expected-terminals");

    @Test void writableTerminalsMatchSharedRustFixture() throws Exception {
        for (Object group : Json.array(Json.read(Files.readString(FIXTURES.resolve("cases.json"))))) {
            String name = (String) Json.object(group).get("grammar");
            try (var h = new CompilerHarness(IrReader.read(FIXTURES.resolve(name + ".ir.json")), "test.terminals." + name)) {
                Object plain = h.options.getField("DEFAULT").get(null);
                Object asked = get(plain, "withExpectedTerminals");
                Object failureOnly = get(h.options.getMethod("withObservations", boolean.class, boolean.class).invoke(plain, false, false), "withExpectedTerminals");
                for (Object item : Json.array(Json.object(group).get("rows"))) {
                    var row = Json.object(item);
                    String input = (String) row.get("input");
                    Object expected = h.parse(input, plain), actual = h.parse(input, asked);
                    Object before = get(expected, "diagnostics"), after = get(actual, "diagnostics");
                    assertEquals(((Number) row.get("farthest")).intValue(), get(get(actual, "nativeFailure"), "offset"), input);
                    assertEquals(row.get("terminals"), get(after, "expectedTerminals"), input);
                    // 頼まなければ空で、頼んでもほかの値は変わらない。
                    assertEquals(List.of(), get(before, "expectedTerminals"), input);
                    for (String accessor : List.of("kind", "offset", "farthestCp", "expected", "deepestRule", "ruleStack", "farthestExpected"))
                        assertEquals(get(before, accessor), get(after, accessor), input + " " + accessor);
                    assertEquals(ok(expected), ok(actual), input);
                    assertEquals(h.canonical(expected), h.canonical(actual), input);
                    // 失敗した解析は、診断を頼まなくても値を持つ。
                    if (!ok(actual)) assertEquals(after, get(h.parse(input, failureOnly), "diagnostics"), input);
                }
            }
        }
    }
}
