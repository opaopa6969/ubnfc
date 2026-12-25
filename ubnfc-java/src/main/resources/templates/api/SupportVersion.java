package generated.api;

/**
 * 共通部分（api・internal・rt）の版の印（#270）。{@code --support-package} で複数の文法が共有する共通部分にだけ出る。
 *
 * <p>指紋は、この印を除く共通部分のソースの SHA-256 の先頭 16 桁。同じ ubnfc が出す共通部分は文法によらず同じ
 * bytes なので、同じ指紋になる。各文法のパーサーは、自分を生成したときの指紋をクラスの読み込み時に
 * {@link #require} へ渡す。別の版の ubnfc の共通部分と混ざっていれば、そこで分かる誤りにする。
 */
public final class SupportVersion {
    private SupportVersion() {}
    /** 共通部分の指紋。 */
    public static final String FINGERPRINT = "__FINGERPRINT__";
    /** パーサーが求める指紋と、この共通部分の指紋を照合する。違えば {@link IllegalStateException}。 */
    public static void require(String expected, String parser) {
        if (!FINGERPRINT.equals(expected))
            throw new IllegalStateException("ubnfc の共通部分の版が合いません: " + parser + " は指紋 " + expected
                + " の共通部分で生成されましたが、読み込んだ共通部分 " + SupportVersion.class.getPackageName()
                + " の指紋は " + FINGERPRINT + " です。同じ版の ubnfc で、共通部分と全部の文法を生成し直してください。");
    }
}
