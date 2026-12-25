package __PACKAGE__;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import __PACKAGE__.Protocol.Diagnostic;
import __PACKAGE__.Protocol.DiagnosticSeverity;
import __PACKAGE__.Protocol.Location;
import __PACKAGE__.Protocol.Range;
import __PACKAGE__.Protocol.RelatedInformation;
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
    /** 確かめられなかった（誤りが無いのではない）ことを示す診断の {@code code}（#280）。 */
    static final String UNCHECKED = "unchecked";

    private Diagnostics() {}

    public static List<Diagnostic> of(Analysis analysis) { return of(analysis, null); }

    /** 文書の先頭に出す「確かめられませんでした」。Rust の {@code unchecked} と同じ文。 */
    static Diagnostic unchecked(Messages.Locale locale, Messages reason, Object... args) {
        var start = new Protocol.Position(0, 0);
        return new Diagnostic(new Range(start, start), DiagnosticSeverity.Error, UNCHECKED, SOURCE,
            Messages.UNCHECKED.in(locale, reason.in(locale, args)));
    }

    static List<Diagnostic> of(Analysis analysis, String diagnosticId) {
        var out = new ArrayList<Diagnostic>();
        var positions = analysis.positions();
        if (analysis.failure() != null) {
            out.add(unchecked(analysis.locale(), Messages.INTERNAL));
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
            for (var diagnostic : scope.diagnostics()) out.add(scope(analysis, diagnostic));
        return out;
    }

    static Diagnostic primarySyntax(Analysis analysis, String diagnosticId) {
        var primary = analysis.primary();
        if (primary == null || primary.ok()) return null;
        var info = primary.diagnostics();
        String message = message(info, analysis.locale());
        var data = new LinkedHashMap<String, Object>();
        if (analysis.scopedIsPrefix()) {
            message = Messages.PREFIX_INDEXED.in(analysis.locale(), message);
            data.put("analysis", "prefix");
            data.put("indexedThroughCp", analysis.cutCp());
        }
        if (diagnosticId != null) data.put(QUICK_FIX_ID, diagnosticId);
        var range = syntaxRange(analysis.positions(), info);
        String rule = info == null ? null : info.deepestRule();
        return new Diagnostic(range, DiagnosticSeverity.Error, rule != null ? rule : info == null ? null : info.kind(),
            SOURCE, message, rule == null ? null : related(analysis, range, Messages.DEEPEST_RULE.in(analysis.locale(), rule)),
            data.isEmpty() ? null : data);
    }

    private static List<RelatedInformation> related(Analysis analysis, Range range, String message) {
        return List.of(new RelatedInformation(new Location(analysis.uri(), range), message));
    }

    private static Range syntaxRange(Positions positions, __API_PACKAGE__.Diagnostic info) {
        // trailing_input の主位置は「採用した prefix の消費末尾」（D-024）。編集者に見せたいのは
        // そこではなく最遠到達位置なので、診断の位置だけ farthest へ寄せる（ParseResult は変えない）。
        boolean trailing = info != null && "trailing_input".equals(info.kind());
        int offset = trailing && info.farthestCp() >= 0 ? info.farthestCp()
            : info == null || info.offset() < 0 ? 0 : info.offset();
        int length = info == null ? 0 : Math.max(0, info.length());
        return positions.rangeOf(offset, offset + length);
    }

    /** 座標・expected は採用済み Recovery から写す。失敗枝や推測したエラーは加えない。 */
    private static Diagnostic recovery(Analysis analysis, __API_PACKAGE__.ParseResult.Recovery info) {
        var positions = analysis.positions();
        var range = positions.rangeOf(info.span().start(), info.span().end());
        var data = Json.of("origin", "recovery", "ruleId", info.ruleId(), "mode", info.mode(),
            "expected", info.diagnostic() == null ? List.of() : written(info.diagnostic()),
            "skippedRange", positions.rangeOf(info.skippedSpan().start(), info.skippedSpan().end()));
        return new Diagnostic(range, DiagnosticSeverity.Error, "recovery", SOURCE,
            Messages.RECOVERED.in(analysis.locale(), message(info.diagnostic(), analysis.locale())),
            related(analysis, range, Messages.RECOVERY_RULE.in(analysis.locale(), info.ruleId())), data);
    }

    private static Diagnostic scope(Analysis analysis, __RT_PACKAGE__.ScopeStore.Diagnostic info) {
        boolean prefix = analysis.scopedIsPrefix();
        String message = Messages.scope(analysis.locale(), info.msg());
        return new Diagnostic(analysis.positions().rangeOf(info.offset(), info.offset() + Math.max(0, info.len())),
            severity(info.severity()), prefix ? "scope-prefix" : "scope", SOURCE,
            prefix ? Messages.BEFORE_ERROR.in(analysis.locale(), message) : message);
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
    static String message(__API_PACKAGE__.Diagnostic info, Messages.Locale locale) {
        if (info == null) return Messages.SYNTAX.in(locale);
        boolean trailing = "trailing_input".equals(info.kind());
        List<String> expected = written(info);
        if (trailing && expected.isEmpty())
            return Messages.SYNTAX_END.in(locale);
        if (expected.isEmpty()) return Messages.SYNTAX_HERE.in(locale);
        int shown = Math.min(MAX_EXPECTED, expected.size());
        String labels = String.join(" | ", expected.subList(0, shown));
        if (expected.size() > shown)
            return (trailing ? Messages.TRAILING_EXPECTED_MORE : Messages.SYNTAX_EXPECTED_MORE).in(locale, labels, expected.size() - shown);
        return (trailing ? Messages.TRAILING_EXPECTED : Messages.SYNTAX_EXPECTED).in(locale, labels);
    }
}
