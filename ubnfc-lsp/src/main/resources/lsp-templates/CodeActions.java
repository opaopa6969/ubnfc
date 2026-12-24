package __PACKAGE__;

import java.util.List;
import java.util.Map;
import java.util.Objects;
import __PACKAGE__.Protocol.Diagnostic;
import __PACKAGE__.Protocol.Position;
import __PACKAGE__.Protocol.Range;
import __PACKAGE__.Protocol.TextEdit;

final class CodeActions {
    static final String QUICK_FIX = "quickfix";

    private CodeActions() {}

    /** {@code textDocument/codeAction} の応答 1 件。直せなければ null。 */
    static Map<String, Object> at(DocumentStore.Snapshot document, Map<String, Object> params, SyntaxQuickFix quickFix) {
        var context = Json.object(params.get("context"));
        if (context.get("only") != null && !Json.array(context.get("only")).contains(QUICK_FIX)) return null;

        var analysis = document.analysis();
        var current = Diagnostics.primarySyntax(analysis, document.diagnosticId());
        if (current == null || analysis.primary().diagnostics() == null
                || !contains(Range.from(params.get("range")), current.range().start())
                || Json.array(context.get("diagnostics")).stream()
                    .noneMatch(sent -> matches(Json.object(sent), current, document.diagnosticId())))
            return null;

        var insertion = quickFix.forDiagnostic(analysis, analysis.primary().diagnostics());
        if (insertion == null || insertion.title() == null || insertion.title().isBlank()
                || insertion.text() == null || insertion.text().isEmpty()) return null;

        Position start = current.range().start();
        if (start.character() > analysis.positions().columnsOf(start.line())) return null;
        String source = analysis.text();
        int offset = source.offsetByCodePoints(0, analysis.positions().offsetOf(start));
        if (!analysis.parsesCleanly(source.substring(0, offset) + insertion.text() + source.substring(offset))) return null;

        var edit = Json.of("textDocument", Json.of("version", document.version(), "uri", analysis.uri()),
            "edits", List.of(new TextEdit(new Range(start, start), insertion.text())));
        return Json.of("title", insertion.title(), "kind", QUICK_FIX, "diagnostics", List.of(current),
            "edit", Json.of("documentChanges", List.of(edit)));
    }

    private static boolean contains(Range range, Position position) {
        return range.start().compareTo(position) <= 0 && position.compareTo(range.end()) <= 0;
    }

    private static boolean matches(Map<String, Object> sent, Diagnostic current, String expectedId) {
        return Objects.equals(sent.get("source"), current.source())
            && Objects.equals(sent.get("code"), current.code())
            && current.range().equals(Range.from(sent.get("range")))
            && sent.get("data") instanceof Map<?, ?> data && expectedId.equals(data.get(Diagnostics.QUICK_FIX_ID));
    }
}
