package __PACKAGE__;

/** 意味の診断 1 件に対する直し方（code action の quickfix、#268）。 */
@FunctionalInterface
public interface SemanticQuickFix {
    /** 直し方を返す。一意に決まらなければ null。 */
    Replacement forDiagnostic(Analysis document, SemanticValidator.SemanticDiagnostic diagnostic);

    /**
     * code point の半開区間 {@code [startCp, endCp)} を {@code text} に置き換える。
     * サーバーは、置き換えた全文が回復なしで解析できるときだけ直し方として出す。
     */
    record Replacement(String title, int startCp, int endCp, String text) {}
}
