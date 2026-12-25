package parity.lsp;
import java.util.ArrayList;
import java.util.List;
/** 意味の口（#268）の試験用の実装。Rust の tests/support/lsp_semantic_server.rs と同じ規則。 */
public class TestSemantic implements SemanticValidator, CompletionProvider, HoverProvider, SemanticQuickFix {
    static final List<String> CATALOG = List.of("apple", "pear", "melon");
    record Token(String text, int start, int end) {}
    /** ASCII の識別子・数字の並び・その他の 1 字。// から行末までは読み飛ばす。 */
    static List<Token> tokens(String source) {
        int[] cp = source.codePoints().toArray();
        var out = new ArrayList<Token>();
        int i = 0;
        while (i < cp.length) {
            int c = cp[i];
            if (c == '/' && i + 1 < cp.length && cp[i + 1] == '/') { while (i < cp.length && cp[i] != '\n') i++; continue; }
            if (c == ' ' || c == '\t' || c == '\r' || c == '\n') { i++; continue; }
            int start = i;
            if (c == '_' || c < 128 && Character.isLetter(c)) { while (i < cp.length && (cp[i] == '_' || cp[i] < 128 && Character.isLetterOrDigit(cp[i]))) i++; }
            else if (c >= '0' && c <= '9') { while (i < cp.length && cp[i] >= '0' && cp[i] <= '9') i++; }
            else i++;
            out.add(new Token(new String(cp, start, i - start), start, i));
        }
        return out;
    }
    @Override public List<SemanticDiagnostic> validate(Analysis document) {
        var t = tokens(document.text());
        var out = new ArrayList<SemanticDiagnostic>();
        for (int i = 0; i + 1 < t.size(); i++) {
            if (!t.get(i).text().equals("price")) continue;
            var name = t.get(i + 1);
            if (!CATALOG.contains(name.text())) out.add(new SemanticDiagnostic(name.start(), name.end(), "`" + name.text() + "` は品目の一覧にありません", 2));
            if (i + 3 < t.size() && t.get(i + 2).text().equals("=") && t.get(i + 3).text().equals("0"))
                out.add(new SemanticDiagnostic(t.get(i + 3).start(), t.get(i + 3).end(), "値段が 0 です", 3));
        }
        return out;
    }
    @Override public List<String> identifiers(Analysis document, int cursorCp) { return List.of("apple", "pear", "melon", "9lives"); }
    @Override public String documentation(Analysis document, int cursorCp) {
        for (var token : tokens(document.text()))
            if (token.start() <= cursorCp && cursorCp <= token.end() && CATALOG.contains(token.text()))
                return "品目 `" + token.text() + "` は一覧にあります";
        return null;
    }
    @Override public Replacement forDiagnostic(Analysis document, SemanticDiagnostic diagnostic) {
        if (diagnostic.severity() != 2) return null;
        int[] cp = document.text().codePoints().toArray();
        String name = new String(cp, diagnostic.startCp(), diagnostic.endCp() - diagnostic.startCp());
        for (String known : CATALOG)
            if (known.charAt(0) == name.charAt(0)) return new Replacement("`" + known + "` に直す", diagnostic.startCp(), diagnostic.endCp(), known);
        // 名前を消すと構文が壊れる。サーバーはこの直し方を出さない。
        return new Replacement("`" + name + "` を消す", diagnostic.startCp(), diagnostic.endCp(), "");
    }
}
