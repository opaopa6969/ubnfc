package example.multi;

import example.multi.sheet.lsp.RegionProvider;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.function.Function;

/**
 * 外の表で区画の文法を選ぶ（#275 の例）。外枠の文法 Sheet は区画の中身を読まず、どの子の文法で読むかも知らない。
 *
 * <pre>
 * java -cp … example.multi.sheet.lsp.ServerMain --regions example.multi.SheetRegions
 * </pre>
 *
 * 文書全体を外枠（{@code sheet}）で読み、{@code section <名前> {} の中身を表の文法で読む。表に無い名前の区画は
 * 外枠だけが読む。表の {@code memo} はサーバーに登録していないので、その区画には警告が出る。
 */
public final class SheetRegions implements RegionProvider {
    /** 区画の名前 → 中身を読む文法。 */
    static final Map<String, String> TABLE = Map.of("fruits", "items", "sum", "calc", "notes", "memo");

    @Override public List<Region> regions(String uri, String text) {
        int[] points = text.codePoints().toArray();
        var out = new ArrayList<Region>();
        out.add(new Region(0, points.length, "sheet"));
        for (int line = 0; line < points.length; line = next(points, line)) {
            if (!startsWith(points, line, "section ")) continue;
            int at = line + "section ".length();
            while (at < points.length && points[at] == ' ') at++;
            int name = at;
            while (at < points.length && (Character.isLetterOrDigit(points[at]) || points[at] == '_')) at++;
            String language = TABLE.get(new String(points, name, at - name));
            int open = at;
            while (open < points.length && points[open] != '{' && points[open] != '\n') open++;
            if (language == null || open == points.length || points[open] != '{') continue;
            int close = open + 1;
            while (close < points.length && points[close] != '}') close++;
            out.add(new Region(open + 1, close, language));
        }
        return out;
    }

    /** 子の文法のサーバー。外枠の sheet は ServerMain 自身のサーバー。 */
    @Override public Map<String, Function<String, List<String>>> languages() {
        return Map.of(
            "items", new example.multi.items.lsp.LanguageServerImpl()::exchange,
            "calc", new example.multi.calc.lsp.LanguageServerImpl()::exchange);
    }

    private static boolean startsWith(int[] points, int at, String prefix) {
        int[] expected = prefix.codePoints().toArray();
        if (at + expected.length > points.length) return false;
        for (int i = 0; i < expected.length; i++) if (points[at + i] != expected[i]) return false;
        return true;
    }

    /** 次の行の頭。 */
    private static int next(int[] points, int at) {
        while (at < points.length && points[at] != '\n') at++;
        return at + 1;
    }
}
