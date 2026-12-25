package __PACKAGE__;

/** 言語側の説明を hover に足す（#268）。 */
@FunctionalInterface
public interface HoverProvider {
    /** カーソル位置の説明（markdown）。無ければ null。生成した説明の後ろに段落として足す。 */
    String documentation(Analysis document, int cursorCp);
}
