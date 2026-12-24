package __PACKAGE__;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import org.eclipse.lsp4j.Diagnostic;
import org.eclipse.lsp4j.DiagnosticRelatedInformation;
import org.eclipse.lsp4j.DiagnosticSeverity;
import org.eclipse.lsp4j.Location;
import __RT_PACKAGE__.Severity;

/**
 * 生成パーサの解析結果を LSP の診断へ写す。位置変換は {@link Positions} だけが持つ。
 *
 * <p>構文・回復・scope・前半だけの scope 診断を区別する。
 * <ul>
 *   <li>構文エラー — 主位置・書ける終端・最深規則</li>
 *   <li>採用済み回復領域 — primary 成功時にも Error として通知する</li>
 *   <li>scope 診断 — 未定義参照など（WARNING）</li>
 *   <li>前半だけの scope 診断 — 全文が通らない文書で、単独で成功する正常前半を解析し直して得たもの。
 *       {@code code} を {@code scope-prefix} にして区別できるようにする（D-062）</li>
 * </ul>
 */
public final class Diagnostics {
    /** LSP の {@code Diagnostic.source}。VS Code の問題パネルに出る発生源名。 */
    public static final String SOURCE = "__SOURCE__";
    /** 期待ラベルをメッセージへ並べる上限。超えた分は件数だけ書く。 */
    private static final int MAX_EXPECTED = 8;
    static final String QUICK_FIX_ID = "quickFixDiagnosticId";

    private Diagnostics() {}

    public static List<Diagnostic> of(Analysis analysis) { return of(analysis, null); }

    static List<Diagnostic> of(Analysis analysis, String diagnosticId) {
        var out = new ArrayList<Diagnostic>();
        var positions = analysis.positions();
        if (analysis.failure() != null) {
            out.add(simple(positions.rangeOf(0, 0), "解析器の内部エラー: " + analysis.failure(),
                DiagnosticSeverity.Error, "internal"));
            return out;
        }
        var primary = analysis.primary();
        if (primary != null) {
            var syntax = primarySyntax(analysis, diagnosticId);
            if (syntax != null) out.add(syntax);
            for (var recovery : primary.recoveries()) out.add(recovery(analysis, recovery));
        }
        var scope = analysis.scope();
        if (scope != null)
            for (var diagnostic : scope.diagnostics()) out.add(scope(positions, diagnostic, analysis.scopedIsPrefix()));
        return out;
    }

    static Diagnostic primarySyntax(Analysis analysis, String diagnosticId) {
        var primary = analysis.primary();
        if (primary == null || primary.ok()) return null;
        var diagnostic = syntax(analysis.uri(), analysis.positions(), primary.diagnostics());
        var data = new LinkedHashMap<String, Object>();
        if (analysis.scopedIsPrefix()) {
            diagnostic.setMessage(diagnostic.getMessage() + "（正常な前半だけを索引化）");
            data.put("analysis", "prefix");
            data.put("indexedThroughCp", analysis.cutCp());
        }
        if (diagnosticId != null) data.put(QUICK_FIX_ID, diagnosticId);
        if (!data.isEmpty()) diagnostic.setData(data);
        return diagnostic;
    }

    private static Diagnostic simple(org.eclipse.lsp4j.Range range, String message, DiagnosticSeverity severity, String code) {
        var diagnostic = new Diagnostic(range, message);
        diagnostic.setSeverity(severity);
        diagnostic.setSource(SOURCE);
        diagnostic.setCode(code);
        return diagnostic;
    }

    private static Diagnostic syntax(String uri, Positions positions, __API_PACKAGE__.Diagnostic info) {
        // trailing_input の主位置は「採用した prefix の消費末尾」（D-024）。編集者に見せたいのは
        // そこではなく最遠到達位置なので、診断の位置だけ farthest へ寄せる（ParseResult は変えない）。
        boolean trailing = info != null && "trailing_input".equals(info.kind());
        int offset = trailing && info.farthestCp() >= 0 ? info.farthestCp()
            : info == null || info.offset() < 0 ? 0 : info.offset();
        int length = info == null ? 0 : Math.max(0, info.length());
        var range = positions.rangeOf(offset, offset + length);
        var diagnostic = new Diagnostic(range, message(info));
        diagnostic.setSeverity(DiagnosticSeverity.Error);
        diagnostic.setSource(SOURCE);
        if (info != null) {
            String rule = info.deepestRule();
            diagnostic.setCode(rule == null ? info.kind() : rule);
            if (rule != null)
                diagnostic.setRelatedInformation(List.of(new DiagnosticRelatedInformation(
                    new Location(uri, range), "最深規則: " + rule)));
        }
        return diagnostic;
    }

    /** 座標・expected は採用済み Recovery から写す。失敗枝や推測したエラーは加えない。 */
    private static Diagnostic recovery(Analysis analysis, __API_PACKAGE__.ParseResult.Recovery info) {
        var positions = analysis.positions();
        var range = positions.rangeOf(info.span().start(), info.span().end());
        var diagnostic = simple(range, "回復した領域: " + message(info.diagnostic()),
            DiagnosticSeverity.Error, "recovery");
        var data = new java.util.LinkedHashMap<String, Object>();
        data.put("origin", "recovery");
        data.put("ruleId", info.ruleId());
        data.put("mode", info.mode());
        data.put("expected", info.diagnostic() == null ? List.of() : written(info.diagnostic()));
        data.put("skippedRange", positions.rangeOf(info.skippedSpan().start(), info.skippedSpan().end()));
        diagnostic.setData(data);
        diagnostic.setRelatedInformation(List.of(new DiagnosticRelatedInformation(
            new Location(analysis.uri(), range), "回復規則: " + info.ruleId())));
        return diagnostic;
    }

    private static Diagnostic scope(Positions positions, __RT_PACKAGE__.ScopeStore.Diagnostic info, boolean prefix) {
        var diagnostic = new Diagnostic(
            positions.rangeOf(info.offset(), info.offset() + Math.max(0, info.len())),
            prefix ? info.msg() + "（構文エラーより前の範囲だけを見た結果）" : info.msg());
        diagnostic.setSeverity(severity(info.severity()));
        diagnostic.setSource(SOURCE);
        diagnostic.setCode(prefix ? "scope-prefix" : "scope");
        return diagnostic;
    }

    static DiagnosticSeverity severity(Severity severity) {
        if (severity == null) return DiagnosticSeverity.Error;
        return switch (severity) {
            case ERROR -> DiagnosticSeverity.Error;
            case WARNING -> DiagnosticSeverity.Warning;
            case INFO -> DiagnosticSeverity.Information;
            case HINT -> DiagnosticSeverity.Hint;
        };
    }

    /**
     * 編集者に見せる期待値（D-171）。構文の失敗では、実際に書ける終端と、終端ではないが人向けに書かれた文を並べる。
     * パーサーの部品の名前は出さない。COMMIT や名前の失敗などは {@code expected} 自体が人向けの文なので、そのまま使う。
     */
    static List<String> written(__API_PACKAGE__.Diagnostic info) {
        if (!List.of("syntax", "trailing_input", "recovery").contains(info.kind())) return info.expected();
        var result = new LinkedHashSet<String>(info.expectedTerminals());
        for (String label : "trailing_input".equals(info.kind()) ? info.farthestExpected() : info.expected())
            if (note(label)) result.add(label);
        return List.copyOf(result);
    }

    /** 終端ではないが人向けの文か（{@code ERROR('…')}、述語、名前の snapshot、深さの上限）。 */
    private static boolean note(String label) {
        return Meta.MESSAGES.contains(label) || label.startsWith("predicate ") || label.contains(" name in snapshot ")
            || label.startsWith("maximum parse depth exceeded");
    }

    /** 期待値（{@link #written}）からメッセージを組む。 */
    static String message(__API_PACKAGE__.Diagnostic info) {
        if (info == null) return "構文エラー";
        boolean trailing = "trailing_input".equals(info.kind());
        List<String> expected = written(info);
        if (trailing && expected.isEmpty())
            return "構文エラー: 入力の終わりを期待しました（余分な入力）";
        if (expected.isEmpty()) return "構文エラー: ここでは解析できません";
        var text = new StringBuilder(trailing ? "構文エラー（余分な入力）: " : "構文エラー: ");
        int shown = Math.min(MAX_EXPECTED, expected.size());
        for (int i = 0; i < shown; i++) {
            if (i > 0) text.append(" | ");
            text.append(expected.get(i));
        }
        if (expected.size() > shown) text.append(" ほか ").append(expected.size() - shown).append(" 件");
        return text.append(" を期待しました").toString();
    }
}
