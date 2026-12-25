package org.unlaxer.ubnfc.java;

import static org.junit.jupiter.api.Assertions.*;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;
import org.unlaxer.ubnfc.java.ir.IrReader;

/**
 * #287: token adapter（{@code ADAPTER}）を使う文法の生成物を、{@code --release 17 -Xlint:all -Werror} でコンパイルする
 * （生成物の最低 Java は 17、D-081）。{@link CompilerHarness} がその設定でコンパイルする。
 * IR は {@code fixtures/classic/token-adapters/} の文法から作った（再採取は {@code src/test/resources/ir/token-adapters/README.md}）。
 */
class TokenAdapterRelease17Test {
    private static final Path FIXTURES = Path.of("src/test/resources/ir/token-adapters");

    /** custom ADAPTER の provider。{@code Match}・{@code Mismatch}・{@code null} を返し、customAdapter の分岐を全部通す。 */
    private static String provider(String pkg) {
        return """
            package org.unlaxer.dsl.codegen;

            import %s.api.TokenAdapter;

            public final class CustomAdapterParser {
                private CustomAdapterParser() {}
                public static TokenAdapter.Result parse(TokenAdapter.Context context) {
                    String rest = context.remaining();
                    if (rest.startsWith("null")) return null;
                    if (!rest.startsWith("😀")) return new TokenAdapter.Mismatch(0, "😀");
                    if (!rest.startsWith("😀x")) return new TokenAdapter.Mismatch(1, "x");
                    return new TokenAdapter.Match(2);
                }
            }
            """.formatted(pkg);
    }

    private static void assertDiagnostic(Object result, int offset, List<String> expected) throws Exception {
        assertFalse(CompilerHarness.ok(result));
        Object diagnostic = CompilerHarness.get(result, "diagnostics");
        assertEquals(offset, CompilerHarness.get(diagnostic, "offset"), diagnostic.toString());
        assertEquals(expected, CompilerHarness.get(diagnostic, "expected"), diagnostic.toString());
    }

    @Test void builtinAdaptersCompileWithRelease17() throws Exception {
        try (var h = new CompilerHarness(IrReader.read(FIXTURES.resolve("builtins.ir.json")), "test.adapters.builtins")) {
            assertTrue(CompilerHarness.ok(h.parse("\"abc\"")));
            assertFalse(CompilerHarness.ok(h.parse("abc")));
        }
    }

    @Test void customAdapterCompilesWithRelease17AndKeepsItsResults() throws Exception {
        String pkg = "test.adapters.custom";
        try (var h = new CompilerHarness(IrReader.read(FIXTURES.resolve("custom.ir.json")), pkg,
                Map.of("org/unlaxer/dsl/codegen/CustomAdapterParser.java", provider(pkg)))) {
            // Match: 2 code point を消費して成功する。
            assertTrue(CompilerHarness.ok(h.parse("😀x")));
            // Mismatch: provider の offset と expected の位置・語で失敗する。
            assertDiagnostic(h.parse("😀"), 1, List.of("x"));
            assertDiagnostic(h.parse("a"), 0, List.of("RootParser", "😀"));
            // null（switch の case null に当たっていたもの）: 長さ -1 として、不正な ADAPTER の結果で失敗する。
            assertDiagnostic(h.parse("null"), 0, List.of("RootParser", "valid ADAPTER result"));
        }
    }
}
