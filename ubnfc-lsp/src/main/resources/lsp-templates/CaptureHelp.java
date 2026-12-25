package __PACKAGE__;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import __PACKAGE__.Protocol.Hover;
import __API_PACKAGE__.ParseOptions;
import __API_PACKAGE__.ParseResult;
import __API_PACKAGE__.TokenScanner;

/**
 * #269: capture の説明（{@code @doc('@名前 説明')}）を signature help と hover に出す。
 *
 * <p>カーソルの位置で書いている規則と capture は、生成パーサーの {@code cursorContexts}（カーソルより前だけを解析し、
 * 最遠の失敗位置で書ける終端を囲む capture を返す）で引く。書きかけの文でも AST は要らない。
 * 説明を書いていない文法では何も足さない（signature help の capability も出さない）。
 */
public final class CaptureHelp {
    private CaptureHelp() {}

    /** 説明を書いた capture があるか。 */
    public static boolean enabled() { return !Meta.CAPTURE_DOC.isEmpty(); }

    /** カーソルの文脈のうち、説明を持つ規則の capture（説明のある capture を先に選ぶ）。無ければ null。 */
    static ParseResult.CursorContext context(String text, int cursorCp, Map<String, TokenScanner> scanners) {
        if (!enabled()) return null;
        List<ParseResult.CursorContext> contexts;
        try {
            contexts = __PARSER_CLASS__.cursorContexts(LanguageServerImpl.GRAMMAR, LanguageServerImpl.ENTRY, text, cursorCp,
                new ParseOptions(false, true, false, true, scanners, ParseOptions.DEFAULT_MAX_DEPTH, false, true));
        } catch (RuntimeException error) {
            return null;
        }
        for (var context : contexts)
            if (context.capture() != null && Meta.CAPTURE_DOC.containsKey(context.rule() + "." + context.capture())) return context;
        for (var context : contexts)
            if (context.capture() != null && Meta.CAPTURE_PARAMS.containsKey(context.rule())) return context;
        return null;
    }

    /**
     * signature help の応答（LSP の {@code SignatureHelp}）。対象外なら null。signature は規則の名前と capture の並び
     * （{@code Item(name, value)}）、引数の説明が capture の説明、signature の説明が規則の {@code @doc}。
     * 引数のラベルは signature のラベルの中の位置（UTF-16 の [始め, 終わり]）で渡す。
     */
    public static Map<String, Object> signatureHelp(Analysis analysis, int cursorCp, Map<String, TokenScanner> scanners) {
        var context = context(analysis.text(), cursorCp, scanners);
        if (context == null) return null;
        String[] names = Meta.CAPTURE_PARAMS.get(context.rule()).split(",", -1);
        var label = new StringBuilder(context.rule()).append('(');
        var parameters = new ArrayList<Map<String, Object>>();
        int active = -1;
        for (int i = 0; i < names.length; i++) {
            if (i > 0) label.append(", ");
            int start = label.length();
            label.append(names[i]);
            parameters.add(Json.of("label", List.of(start, label.length()),
                "documentation", markdown(Meta.CAPTURE_DOC.get(context.rule() + "." + names[i]))));
            if (names[i].equals(context.capture())) active = i;
        }
        label.append(')');
        return Json.of("signatures", List.of(Json.of("label", label.toString(),
                "documentation", markdown(Meta.CAPTURE_RULE_DOC.get(context.rule())), "parameters", parameters)),
            "activeSignature", 0, "activeParameter", active >= 0 ? active : null);
    }

    /** hover に、記号・終端の始まりで書いている capture の説明を足す。説明が無ければ {@code hover} のまま。 */
    public static Hover hover(Analysis analysis, Hover hover, Map<String, TokenScanner> scanners) {
        if (hover == null || hover.range() == null || !enabled()) return hover;
        int start = analysis.positions().offsetOf(hover.range().start());
        var context = context(analysis.text(), start, scanners);
        String doc = context == null ? null : Meta.CAPTURE_DOC.get(context.rule() + "." + context.capture());
        if (doc == null) return hover;
        return new Hover(hover.markdown() + "\n\n`" + context.rule() + "." + context.capture() + "`: " + doc, hover.range());
    }

    private static Map<String, Object> markdown(String text) {
        return text == null ? null : Json.of("kind", "markdown", "value", text);
    }
}
