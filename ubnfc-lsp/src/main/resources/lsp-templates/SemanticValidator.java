package __PACKAGE__;

import java.util.List;

/** 言語側の意味の診断。構文・scope・catalog の診断のあとに足す（#268）。 */
@FunctionalInterface
public interface SemanticValidator {
    /**
     * 文書の意味の誤りを返す。構文が通らない文書でも呼ぶので、{@code document.primary()} を見て判断する。
     * 無ければ空の列を返す。
     */
    List<SemanticDiagnostic> validate(Analysis document);

    /**
     * 範囲は code point の半開区間（文書の中へ丸める）。severity は LSP の 1..4（範囲外は寄せる）。
     * Rust の {@code editor::SemanticDiagnostic} と同じ形。
     */
    record SemanticDiagnostic(int startCp, int endCp, String message, int severity) {}
}
