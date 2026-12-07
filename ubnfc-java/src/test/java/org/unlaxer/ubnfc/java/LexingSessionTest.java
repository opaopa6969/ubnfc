package org.unlaxer.ubnfc.java;

import static org.junit.jupiter.api.Assertions.*;
import static org.unlaxer.ubnfc.java.CompilerHarness.*;
import static org.unlaxer.ubnfc.java.IrFixture.*;
import java.lang.reflect.InvocationTargetException;
import java.util.List;
import org.junit.jupiter.api.Test;

class LexingSessionTest {
    @Test void publicLexemesKeepSourceAndRejectUnpairedSurrogates() throws Exception {
        var f = new IrFixture();
        f.rule("Root", f.literal("Root", "😀"));
        f.root.put("requiredFeatures", List.of("tokenStream"));
        f.semantics.put("lexing", List.of(obj("grammarId", "grammar:Probe", "inventory", List.of(obj("kind", "literal", "value", "😀")))));
        try (var h = f.compile()) {
            assertNull(get(h.parse("😀"), "lexing"));
            var modeType = h.loader.loadClass(h.pkg + ".api.ParseOptions$LexingMode");
            for (Object mode : modeType.getEnumConstants()) {
                Object options = h.options.getMethod("withLexingMode", modeType).invoke(h.options.getField("DEFAULT").get(null), mode);
                for (boolean preserve : List.of(true, false)) {
                    Object selected = h.options.getMethod("withLexemes", boolean.class).invoke(options, preserve);
                    Object result = h.parse("😀\r\n!", selected);
                    assertFalse(ok(result));
                    Object session = get(result, "lexing");
                    assertEquals("😀\r\n!", get(session, "source"));
                    var parts = (List<?>) get(session, "lexemes");
                    assertEquals(preserve ? 3 : 2, parts.size());
                    assertSame(parts, get(session, "lexemes"));
                    var restored = new StringBuilder();
                    for (Object part : parts) restored.append(session.getClass().getMethod("text", part.getClass()).invoke(session, part));
                    assertEquals(preserve ? "😀\r\n!" : "😀!", restored.toString());
                    Object last = parts.get(parts.size() - 1);
                    assertEquals("error", get(last, "kind"));
                    assertEquals(3, get(get(last, "span"), "start"));
                    assertEquals(4, get(get(last, "span"), "end"));
                    for (String source : List.of(String.valueOf((char) 0xd800), "😀" + (char) 0xdc00)) {
                        var failure = assertThrows(InvocationTargetException.class, () -> h.parse(source, selected)).getCause();
                        assertInstanceOf(IllegalArgumentException.class, failure);
                        // Classic d3ea73e8 の runtime/Lexing.java と同じ本文。
                        assertEquals("E-LEXING-SOURCE: unpaired surrogate", failure.getMessage());
                    }
                }
            }
        }
    }
}
