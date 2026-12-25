package __PACKAGE__;

import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import __API_PACKAGE__.TokenScanner;
import __PACKAGE__.Protocol.CompletionItem;
import __PACKAGE__.Protocol.Diagnostic;
import __PACKAGE__.Protocol.DiagnosticSeverity;
import __PACKAGE__.Protocol.Hover;
import __PACKAGE__.Protocol.Position;
import __PACKAGE__.Protocol.Range;
import __PACKAGE__.Protocol.TextEdit;

/**
 * 言語側の意味の口（#268）を LSP の応答へつなぐ。口が 1 つも無ければ、ここは呼ばれない。
 *
 * <p>Rust の {@code lsp.rs} の同名の処理と同じ規則で動く（共通の fixture {@code fixtures/lsp/semantic.json}）。
 * <ul>
 *   <li>意味の診断 — {@code code} は {@code semantic}。直し方の口があり、版付きの文書なら
 *       {@code data} に版の識別子と診断の番号を入れ、code action でそれを照合する</li>
 *   <li>補完の候補 — 綴りで絞り、既にある候補と重なるものを除き、その場に書いて構文の誤りにならないものだけを足す</li>
 *   <li>hover — 生成した説明の後ろに段落として足す。生成した説明が無ければ範囲なしで出す</li>
 *   <li>直し方 — 置き換えた全文が回復なしで解析できるときだけ出す</li>
 * </ul>
 */
final class Semantics {
    static final String CODE = "semantic";
    static final String INDEX = "semanticIndex";
    private static final String FAILED = "意味の検査で内部エラーが起きました。意味の誤りは表示されていません（詳しくはサーバーの標準エラー）";
    /** 言語側の名前の候補に付ける説明。Rust の Editor と同じ。 */
    static final String IDENTIFIER_DETAIL = "識別子";

    private Semantics() {}

    /** 意味の診断の元の列。口が無い・例外を投げたときは空。 */
    static List<SemanticValidator.SemanticDiagnostic> rows(Analysis analysis, SemanticValidator validator) {
        if (validator == null) return List.of();
        try {
            return validate(analysis, validator);
        } catch (RuntimeException | StackOverflowError error) {
            return List.of();
        }
    }

    private static List<SemanticValidator.SemanticDiagnostic> validate(Analysis analysis, SemanticValidator validator) {
        var rows = validator.validate(analysis);
        return rows == null ? List.of() : rows.stream().filter(Objects::nonNull).toList();
    }

    /** 意味の診断。口が例外を投げたら「確かめられませんでした」を 1 つ出す（誤りが無いように見せない、#280）。 */
    static List<Diagnostic> diagnostics(Analysis analysis, SemanticValidator validator, String diagnosticId) {
        List<SemanticValidator.SemanticDiagnostic> rows;
        try {
            rows = validate(analysis, validator);
        } catch (RuntimeException | StackOverflowError error) {
            error.printStackTrace();
            return List.of(Diagnostics.unchecked(FAILED));
        }
        var out = new ArrayList<Diagnostic>();
        for (int i = 0; i < rows.size(); i++) out.add(diagnostic(analysis, rows.get(i), i, diagnosticId));
        return out;
    }

    private static Diagnostic diagnostic(Analysis analysis, SemanticValidator.SemanticDiagnostic row, int index,
                                         String diagnosticId) {
        int length = analysis.positions().lengthCp();
        int start = Math.max(0, Math.min(row.startCp(), length));
        int end = Math.max(start, Math.min(row.endCp(), length));
        int severity = Math.max(1, Math.min(4, row.severity()));
        var data = diagnosticId == null ? null : Json.of(Diagnostics.QUICK_FIX_ID, diagnosticId, INDEX, index);
        return new Diagnostic(analysis.positions().rangeOf(start, end), DiagnosticSeverity.values()[severity - 1], CODE,
            Diagnostics.SOURCE, row.message(), null, data);
    }

    /** {@code textDocument/codeAction} の意味の直し方。診断の順に並べる。 */
    static List<Map<String, Object>> actions(DocumentStore.Snapshot document, Map<String, Object> params,
                                             SemanticValidator validator, SemanticQuickFix fix) {
        var context = Json.object(params.get("context"));
        if (context.get("only") != null && !Json.array(context.get("only")).contains(CodeActions.QUICK_FIX)) return List.of();
        var analysis = document.analysis();
        var requested = Range.from(params.get("range"));
        var sent = Json.array(context.get("diagnostics"));
        var rows = rows(analysis, validator);
        var out = new ArrayList<Map<String, Object>>();
        for (int i = 0; i < rows.size(); i++) {
            var current = diagnostic(analysis, rows.get(i), i, document.diagnosticId());
            if (!overlaps(requested, current.range())) continue;
            int index = i;
            if (sent.stream().noneMatch(value -> matches(Json.object(value), current, index))) continue;
            SemanticQuickFix.Replacement replacement;
            try {
                replacement = fix.forDiagnostic(analysis, rows.get(i));
            } catch (RuntimeException error) {
                continue;
            }
            var edit = edit(analysis, replacement);
            if (edit == null) continue;
            var change = Json.of("textDocument", Json.of("version", document.version(), "uri", analysis.uri()),
                "edits", List.of(edit));
            out.add(Json.of("title", replacement.title(), "kind", CodeActions.QUICK_FIX, "diagnostics", List.of(current),
                "edit", Json.of("documentChanges", List.of(change))));
        }
        return out;
    }

    /** 直し方を確かめて編集にする。題が空・範囲が外・何も変わらない・構文が壊れるなら null。 */
    private static TextEdit edit(Analysis analysis, SemanticQuickFix.Replacement replacement) {
        if (replacement == null || replacement.title() == null || replacement.title().isBlank() || replacement.text() == null)
            return null;
        var positions = analysis.positions();
        int start = replacement.startCp();
        int end = replacement.endCp();
        if (start < 0 || end < start || end > positions.lengthCp()) return null;
        String source = analysis.text();
        int from = source.offsetByCodePoints(0, start);
        int to = source.offsetByCodePoints(from, end - start);
        if (source.substring(from, to).equals(replacement.text())) return null;
        if (!analysis.parsesCleanly(source.substring(0, from) + replacement.text() + source.substring(to))) return null;
        return new TextEdit(positions.rangeOf(start, end), replacement.text());
    }

    private static boolean overlaps(Range requested, Range current) {
        return requested.start().compareTo(current.end()) <= 0 && current.start().compareTo(requested.end()) <= 0;
    }

    private static boolean matches(Map<String, Object> sent, Diagnostic current, int index) {
        if (!Objects.equals(sent.get("source"), current.source()) || !Objects.equals(sent.get("code"), current.code())
                || !current.range().equals(Range.from(sent.get("range"))) || !(sent.get("data") instanceof Map<?, ?>))
            return false;
        var data = Json.object(sent.get("data"));
        try {
            return Objects.equals(data.get(Diagnostics.QUICK_FIX_ID), current.data().get(Diagnostics.QUICK_FIX_ID))
                && Integer.valueOf(index).equals(Json.integer(data, INDEX));
        } catch (RuntimeException error) {
            return false;
        }
    }

    /** 生成した補完の候補に、言語側の名前を足す。並びは label の順。 */
    static List<CompletionItem> completion(Analysis analysis, Position position, List<CompletionItem> items,
                                           CompletionProvider provider, Map<String, TokenScanner> scanners) {
        int cursor = analysis.positions().offsetOf(position);
        int start = Completion.wordStart(analysis.text(), cursor);
        String prefix = Completion.word(analysis.text(), start, cursor);
        List<String> names;
        try {
            names = provider.identifiers(analysis, cursor);
        } catch (RuntimeException error) {
            names = null;
        }
        if (names == null || names.isEmpty()) return items;
        var labels = new LinkedHashSet<String>();
        for (var item : items) labels.add(item.label());
        String head = Analysis.head(analysis.text(), start);
        var out = new ArrayList<>(items);
        for (String name : names) {
            if (name == null || name.isEmpty() || labels.contains(name)) continue;
            if (!prefix.isEmpty() && !name.regionMatches(true, 0, prefix, 0, prefix.length())) continue;
            if (!Completion.fits(head, name, scanners)) continue;
            labels.add(name);
            out.add(new CompletionItem(name, CompletionItem.VARIABLE, IDENTIFIER_DETAIL));
        }
        out.sort(java.util.Comparator.comparing(CompletionItem::label));
        return out;
    }

    /** 生成した hover に言語側の説明を足す。 */
    static Hover hover(Analysis analysis, Position position, Hover generated, HoverProvider provider) {
        String documentation;
        try {
            documentation = provider.documentation(analysis, analysis.positions().offsetOf(position));
        } catch (RuntimeException error) {
            documentation = null;
        }
        if (documentation == null || documentation.isBlank()) return generated;
        return generated == null ? new Hover(documentation, null)
            : new Hover(generated.markdown() + "\n\n" + documentation, generated.range());
    }
}
