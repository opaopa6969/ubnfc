package parity.lsp;
public class TestQuickFix implements SyntaxQuickFix {
    @Override public Insertion forDiagnostic(Analysis document, parity.generated.api.Diagnostic diagnostic) {
        return diagnostic.expected().contains("';'") ? new Insertion("セミコロンを挿入", ";") : null;
    }
    public static class Invalid extends TestQuickFix {
        @Override public Insertion forDiagnostic(Analysis document, parity.generated.api.Diagnostic diagnostic) { return new Insertion("無効な候補", "!"); }
    }
    public static class Empty extends TestQuickFix {
        @Override public Insertion forDiagnostic(Analysis document, parity.generated.api.Diagnostic diagnostic) { return new Insertion("空の挿入", ""); }
    }
    public static class Blank extends TestQuickFix {
        @Override public Insertion forDiagnostic(Analysis document, parity.generated.api.Diagnostic diagnostic) { return new Insertion(" ", ";"); }
    }
}
