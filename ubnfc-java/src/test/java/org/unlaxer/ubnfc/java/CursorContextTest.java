package org.unlaxer.ubnfc.java;

import static org.junit.jupiter.api.Assertions.*;
import static org.unlaxer.ubnfc.java.CompilerHarness.*;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.unlaxer.ubnfc.java.ir.IrReader;
import org.unlaxer.ubnfc.java.ir.Json;

/** #269: カーソルの位置で書いている規則と capture。Rust の tests/cursor_context.rs と同じ IR・期待値を使う。 */
class CursorContextTest {
    private static final Path FIXTURES = Path.of("../fixtures/cursor-context");

    @Test void cursorContextsMatchSharedRustFixture() throws Exception {
        for (Object group : Json.array(Json.read(Files.readString(FIXTURES.resolve("cases.json"))))) {
            String name = (String) Json.object(group).get("grammar");
            try (var h = new CompilerHarness(IrReader.read(FIXTURES.resolve(name + ".ir.json")), "test.cursor." + name)) {
                Object plain = h.options.getField("DEFAULT").get(null);
                for (Object item : Json.array(Json.object(group).get("rows"))) {
                    var row = Json.object(item);
                    String input = (String) row.get("input");
                    int cursor = ((Number) row.get("cursor")).intValue();
                    var actual = new ArrayList<String>();
                    for (Object context : (List<?>) h.parser.getMethod("cursorContexts", CharSequence.class, int.class).invoke(null, input, cursor)) {
                        Object capture = get(context, "capture");
                        actual.add(get(context, "rule") + (capture == null ? "" : "." + capture));
                    }
                    assertEquals(row.get("contexts"), actual, input + " @" + cursor);
                    // 文脈を頼まない解析の値は変わらず、文脈も持たない。
                    Object result = h.parse(input, plain);
                    if (!ok(result)) assertEquals(List.of(), get(get(result, "diagnostics"), "expectedContexts"), input);
                }
            }
        }
    }
}
