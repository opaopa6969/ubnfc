package __PACKAGE__;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.function.Function;
import java.util.function.Predicate;

/**
 * 文書を「範囲と、その範囲を読む文法」の一覧に分ける口（#275）。{@link RegionServer} が使う。
 *
 * <p>2 つの使い方がある。
 * <ul>
 *   <li><b>複数の文法</b>: 外枠の文法で文書全体を読み、区画の中身を子の文法で読む。どの子で読むかを
 *       外枠の文法に書かず、この口が外の表で決める（{@code @embedded} を使わない形）。</li>
 *   <li><b>区画の切り出し</b>: 1 つの文法でも、文や宣言の始まりを字句で見つけて区画ごとに別々に読む。
 *       1 つの区画の書きかけが、ほかの区画の解析を巻き込まない（{@link #sections}）。</li>
 * </ul>
 *
 * <p>範囲は code point の半開区間。範囲は重なってよく、<b>後に並べた範囲が優先</b>する
 * （外枠の範囲を先に、区画の範囲を後に並べる）。
 *
 * <p>{@code ServerMain --regions <このクラスの FQCN>} で渡すと、ServerMain のサーバーが言語
 * {@link LanguageServerImpl#LANGUAGE_ID} として登録され、{@link #languages} が返す子のサーバーが足される。
 */
public interface RegionProvider {
    /** 範囲 1 つ。{@code language} は {@link RegionServer#language} で登録した名前。 */
    record Region(int startCp, int endCp, String language) {}

    /** 文書の範囲の一覧。文書を開いたときと、変わるたびに呼ぶ。 */
    List<Region> regions(String uri, String text);

    /**
     * {@code ServerMain --regions} で使うとき、足す子のサーバー（言語の名前 → JSON-RPC の 1 通を受けて出す通を返す関数）。
     * 生成サーバーなら {@code new <package>.LanguageServerImpl()::exchange}。
     */
    default Map<String, Function<String, List<String>>> languages() { return Map.of(); }

    /**
     * 区画の切り出し: {@code startsSection} が真を返す行（改行を含まない）の頭で文書を切る。最初の区画は文書の頭から
     * 始まる。各区画は、次の区画の頭（最後の区画は文書の終わり）の前にある改行の手前で終わる。区画の終わりの誤り
     * （書きかけの行の「入力の終わり」）は、その行の上に出る。どの区画も {@code language} で読む。
     */
    static List<Region> sections(String text, Predicate<String> startsSection, String language) {
        var starts = new ArrayList<Integer>();
        var ends = new ArrayList<Integer>();
        starts.add(0);
        int cp = 0;
        int lineStart = 0;
        int lineStartIndex = 0;
        int previousLineEnd = 0;
        for (int index = 0; index <= text.length();) {
            boolean end = index == text.length();
            int point = end ? -1 : text.codePointAt(index);
            if (end || point == '\n' || point == '\r') {
                if (lineStart > 0 && startsSection.test(text.substring(lineStartIndex, index))) {
                    ends.add(previousLineEnd);
                    starts.add(lineStart);
                }
                if (end) break;
                int lineEnd = cp;
                index += 1;
                cp += 1;
                if (point == '\r' && index < text.length() && text.charAt(index) == '\n') {
                    index += 1;
                    cp += 1;
                }
                previousLineEnd = lineEnd;
                lineStart = cp;
                lineStartIndex = index;
                continue;
            }
            index += Character.charCount(point);
            cp += 1;
        }
        // 文書が改行で終わるなら、最後の区画はその改行の手前まで。
        ends.add(lineStart == cp && lineStart > 0 ? previousLineEnd : cp);
        var out = new ArrayList<Region>();
        for (int i = 0; i < starts.size(); i++) out.add(new Region(starts.get(i), Math.max(starts.get(i), ends.get(i)), language));
        return out;
    }
}
