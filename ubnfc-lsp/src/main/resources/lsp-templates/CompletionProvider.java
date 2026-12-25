package __PACKAGE__;

import java.util.List;

/** 言語側が知っている名前（データの名前など）を補完の候補に足す（#268）。 */
@FunctionalInterface
public interface CompletionProvider {
    /**
     * カーソル位置の候補になる名前。サーバーは、カーソル下の綴りで絞り、既にある候補と重なるものを除き、
     * <b>その場に書いて構文の誤りにならないものだけ</b>を出す（直前の語とくっつく候補も、ここで落ちる）。
     */
    List<String> identifiers(Analysis document, int cursorCp);
}
