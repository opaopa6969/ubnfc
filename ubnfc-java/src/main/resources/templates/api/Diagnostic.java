package generated.api;
import java.util.List;
/**
 * 構文診断。{@code expected} と {@code farthestExpected} は人に見せる表示（D-014・D-027）で、規則の内部名を含むことがある。
 *
 * <p>{@code expectedTerminals} は機械が読む値（D-171）。{@link ParseOptions#withExpectedTerminals()} で頼んだ解析だけが持ち、
 * 最遠の失敗位置（{@link ParseResult.Failure#offset()}）で実際に書ける終端を返す。literal は引用符付きの綴り
 * （{@code 'is'}）、それ以外は token の名前（{@code NAME}）で、空白・コメントと入力の終わりは含まない。
 * {@code expectedRules} は、その位置から始めて失敗した規則の名前。回復の診断では、どちらも回復した規則の中の最遠位置の値。
 *
 * <p>{@code expectedContexts}（#269）は、同じ終端を書いている規則と capture（{@link ParseResult.CursorContext}）。
 * {@code expectedTerminals} と同じく頼んだ解析だけが持つ。規則・capture の順に並べ、重複は除く。
 */
public record Diagnostic(String kind, int offset, int farthestCp, List<String> expected,
                         String deepestRule, List<String> ruleStack, List<String> farthestExpected,
                         String severity, int length, String origin,
                         List<String> expectedTerminals, List<String> expectedRules, List<ParseResult.CursorContext> expectedContexts) {
    public Diagnostic { expected = List.copyOf(expected); ruleStack = List.copyOf(ruleStack); farthestExpected = List.copyOf(farthestExpected);
        expectedTerminals = List.copyOf(expectedTerminals); expectedRules = List.copyOf(expectedRules); expectedContexts = List.copyOf(expectedContexts); }
    public Diagnostic(String kind, int offset, int farthestCp, List<String> expected,
                      String deepestRule, List<String> ruleStack, List<String> farthestExpected,
                      String severity, int length, String origin, List<String> expectedTerminals, List<String> expectedRules) {
        this(kind, offset, farthestCp, expected, deepestRule, ruleStack, farthestExpected, severity, length, origin, expectedTerminals, expectedRules, List.of());
    }
    public Diagnostic(String kind, int offset, int farthestCp, List<String> expected,
                      String deepestRule, List<String> ruleStack, List<String> farthestExpected,
                      String severity, int length, String origin) {
        this(kind, offset, farthestCp, expected, deepestRule, ruleStack, farthestExpected, severity, length, origin, List.of(), List.of());
    }
    public Diagnostic(String kind, int offset, int farthestCp, List<String> expected,
                      String deepestRule, List<String> ruleStack, List<String> farthestExpected) {
        this(kind, offset, farthestCp, expected, deepestRule, ruleStack, farthestExpected, "ERROR", 0, "parser");
    }
    public Diagnostic(String kind, int offset, int farthestCp, List<String> expected, String deepestRule, List<String> ruleStack) {
        this(kind, offset, farthestCp, expected, deepestRule, ruleStack, expected);
    }
}
