package generated.api;

/** Versioned parser for a declared token. All positions are Unicode code points. */
public final class TokenAdapter {
    private TokenAdapter() {}

    @FunctionalInterface
    public interface Parser { Result parse(Context context); }

    /** 読み取り専用の入力と、解析前に固定した parse bindings（#164）。 */
    public record Context(String source, String remaining, int position, int matchedPosition,
                          java.util.Map<String, java.util.List<String>> bindings) {
        public Context(String source, String remaining, int position, int matchedPosition) {
            this(source, remaining, position, matchedPosition, java.util.Map.of());
        }
        /** {@code name} の値。未登録の key は空列。 */
        public java.util.List<String> bindingValues(String name) {
            return bindings.getOrDefault(name, java.util.List.of());
        }
    }

    public sealed interface Result permits Match, Trimmed, Projected, Generated, Mismatch {}
    /** 入力由来の値。{@code length} だけ消費する。 */
    public record Match(int length) implements Result {}
    /**
     * 入力由来の値。{@code length} だけ消費し、値の text は先頭の {@code value} code point（{@code value <= length}）。
     * 消費に含めた末尾の trivia を値から除く（shared-input 呼出し、#184）。
     */
    public record Trimmed(int length, int value) implements Result {}
    /**
     * 入力を {@code length} だけ消費し、値は投影した {@code text}。{@code start}・{@code end} は値の
     * 論理範囲（入力の code point 座標）で、消費した入力と一致しなくてよい。
     */
    public record Projected(int length, String text, int start, int end) implements Result {}
    /** 入力を消費しない生成 text。入口の位置を anchor にする。 */
    public record Generated(String text) implements Result {}
    public record Mismatch(int offset, String expected) implements Result {}
}
