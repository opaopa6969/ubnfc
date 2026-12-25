package __PACKAGE__;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import __PACKAGE__.Protocol.CompletionItem;
import __PACKAGE__.Protocol.Position;
import __API_PACKAGE__.ParseOptions;
import __API_PACKAGE__.TokenScanner;

/**
 * カーソル位置の補完候補。
 *
 * <p><b>カーソル直前の識別子を取り除いた前半だけを 1 つの文書として解析し</b>、最遠位置で実際に書ける終端
 * （{@code Diagnostic.expectedTerminals()}、D-171）を候補にする。表示用の {@code expected} は
 * パーサーの部品の名前を含むので使わない。
 *
 * <p>それに、scope event の順序で可視な宣言を取り出し、catalog context が適合する候補を足して、
 * カーソル下の識別子の綴りで絞る。
 */
public final class Completion {
    private Completion() {}

    /** 規則が名前を受けるかを確かめるための仮の識別子。 */
    private static final String PROBE = "ubnfc_completion_probe";

    /** 識別子の一部として扱う code point。 */
    static boolean identifier(int codePoint) {
        return Character.isLetterOrDigit(codePoint) || codePoint == '_';
    }

    /** カーソルから左へ識別子を遡った開始位置（code point）。 */
    static int wordStart(String text, int cursorCp) {
        int[] points = text.codePoints().toArray();
        int start = Math.max(0, Math.min(cursorCp, points.length));
        while (start > 0 && identifier(points[start - 1])) start--;
        return start;
    }

    /** カーソル下の綴り。 */
    static String word(String text, int startCp, int cursorCp) {
        int[] points = text.codePoints().toArray();
        int end = Math.max(0, Math.min(cursorCp, points.length));
        var out = new StringBuilder();
        for (int i = Math.max(0, startCp); i < end; i++) out.appendCodePoint(points[i]);
        return out.toString();
    }

    public static List<CompletionItem> at(Analysis analysis, Position position, Map<String, TokenScanner> scanners) {
        int cursor = analysis.positions().offsetOf(position);
        int start = wordStart(analysis.text(), cursor);
        String prefix = word(analysis.text(), start, cursor);
        String head = Analysis.head(analysis.text(), start);
        var items = new LinkedHashMap<String, CompletionItem>();
        var expectation = expectation(analysis.text(), start, scanners);
        var contexts = expectation.contexts();
        var symbols = analysis.symbols();
        for (String label : expectation.labels()) {
            String literal = literal(label);
            if (literal == null || literal.isBlank() || Meta.TRIVIA_LITERALS.contains(literal)) continue;
            if (!matches(literal, prefix)) continue;
            // 前半がカーソル下の語より手前で止まると、手前の位置の終端が載る（#284）。語の始まりに書けるものだけを残す。
            if (!fits(head, literal, scanners)) continue;
            items.putIfAbsent(literal, new CompletionItem(literal,
                keyword(literal) ? CompletionItem.KEYWORD : CompletionItem.OPERATOR,
                Messages.COMPLETION_TERMINAL.in(analysis.locale())));
        }
        for (var declaration : symbols.visibleAt(start)) {
            boolean matches = Meta.DECLARATION_CONTEXTS.isEmpty();
            for (String context : contexts) matches |= symbols.inContext(declaration, context);
            if (!matches) continue;
            items.put(declaration.name(), new CompletionItem(declaration.name(), CompletionItem.VARIABLE,
                (analysis.scopedIsPrefix() ? Messages.COMPLETION_DECLARED_PREFIX : Messages.COMPLETION_DECLARED).in(analysis.locale())));
        }
        var out = new ArrayList<CompletionItem>();
        for (var item : items.values())
            if (matches(item.label(), prefix)) out.add(item);
        out.sort(java.util.Comparator.comparing(CompletionItem::label));
        return out;
    }

    /** カーソル下の綴りの続きか（大文字と小文字を区別しない）。 */
    private static boolean matches(String label, String prefix) {
        return label.regionMatches(true, 0, prefix, 0, prefix.length());
    }

    /**
     * 前半だけを解析して得た「書ける終端」と、その位置で試した catalog 規則の context。
     *
     * <p>診断観測を明示的に要求する（{@code diagnostics=true}）。認識専用で解析すると、
     * D-023 のとおり<b>成功した解析の hints は空</b>になるが、補完が欲しいのはまさにその位置の終端だからである。
     * 終端も規則も最遠到達位置のものなので、入口が {@code { X }} のような 0 回以上の繰返しで前半が
     * 「0 件で成功 → 末尾入力」になっても、続きに書ける終端が得られる。
     */
    record Expectation(List<String> labels, java.util.Set<String> contexts) {}

    static List<String> expected(String text, int cutCp, Map<String, TokenScanner> scanners) {
        return expectation(text, cutCp, scanners).labels();
    }

    static Expectation expectation(String text, int cutCp, Map<String, TokenScanner> scanners) {
        String head = Analysis.head(text, cutCp);
        try {
            var result = __PARSER_CLASS__.parseEntry(LanguageServerImpl.GRAMMAR, LanguageServerImpl.ENTRY, head,
                new ParseOptions(false, true, false, true, scanners, ParseOptions.DEFAULT_MAX_DEPTH, false, true).withExpectedTerminals());
            var diagnostic = result.diagnostics();
            if (diagnostic == null) return new Expectation(List.of(), java.util.Set.of());
            var contexts = new java.util.LinkedHashSet<String>();
            // 診断の規則名はローカル名、IR の catalog は修飾名。その位置で始めて失敗した規則も照合するが、
            // 先に別の字が要る規則（field の '.' など）では、ここに名前を書けないので除く。
            for (var entry : Meta.RULE_CONTEXTS.entrySet()) {
                String rule = Meta.localName(entry.getKey());
                if (rule.equals(diagnostic.deepestRule()) || diagnostic.ruleStack().contains(rule)
                    || diagnostic.expectedRules().contains(rule) && startsWithName(rule, scanners)) contexts.add(entry.getValue());
            }
            // 同じ最遠位置に NumLit と FieldGet などが失敗すると、deepestRule は一方だけ。
            // 直前の記号 + 仮の識別子を catalog 規則自身で解析して参照規則を確かめる。
            int[] points = head.codePoints().toArray();
            int begin = points.length;
            while (begin > 0 && !Character.isWhitespace(points[begin - 1]) && !identifier(points[begin - 1])) begin--;
            if (begin < points.length) {
                String candidate = new String(points, begin, points.length - begin) + PROBE;
                var probed = new java.util.LinkedHashSet<String>();
                for (var entry : Meta.RULE_CONTEXTS.entrySet()) {
                    var probe = __PARSER_CLASS__.parseEntry(LanguageServerImpl.GRAMMAR, Meta.localName(entry.getKey()), candidate,
                        new ParseOptions(false, true, false, true, scanners, ParseOptions.DEFAULT_MAX_DEPTH, false, false));
                    if (probe.ok() && probe.recoveries().isEmpty()
                        && probe.scope().references().stream().anyMatch(reference -> PROBE.equals(reference.name())))
                        probed.add(entry.getValue());
                }
                if (!probed.isEmpty()) { contexts.clear(); contexts.addAll(probed); }
            }
            // 前半がカーソル下の語の始まりまで届かなければ、載るのは手前の位置の終端なので出さない（#284）。
            return new Expectation(reached(result, cutCp) ? diagnostic.expectedTerminals() : List.of(), contexts);
        } catch (RuntimeException error) {
            return new Expectation(List.of(), java.util.Set.of());
        }
    }

    /** 規則が名前（識別子）から始められるか。仮の識別子を規則自身で解析し、その途中か終わりまで進めば真。 */
    private static boolean startsWithName(String rule, Map<String, TokenScanner> scanners) {
        var probe = __PARSER_CLASS__.parseEntry(LanguageServerImpl.GRAMMAR, rule, PROBE,
            new ParseOptions(false, true, false, true, scanners, ParseOptions.DEFAULT_MAX_DEPTH, false, false));
        return probe.ok() || probe.diagnostics() != null && probe.diagnostics().farthestCp() > 0;
    }

    /**
     * 前半 {@code head} の直後に {@code label} を書いたとき、解析がその終わりまで進むか（#268・#284）。
     * 成功するか、失敗しても最遠位置が {@code label} の終わり以降なら真。
     * 直前の語とくっついて別の語になる候補や、その位置に書けない候補はここで落ちる。
     * 回復が {@code label} を読み飛ばすか同期の印に使ったときは、回復する前の解析が {@code label} を読み終えていなければ偽。
     * {@code head} の中で済んだ回復（手前の文の誤り）は問わない。
     */
    static boolean fits(String head, String label, Map<String, TokenScanner> scanners) {
        int start = head.codePointCount(0, head.length());
        int end = start + label.codePointCount(0, label.length());
        try {
            var result = __PARSER_CLASS__.parseEntry(LanguageServerImpl.GRAMMAR, LanguageServerImpl.ENTRY, head + label,
                new ParseOptions(false, true, false, true, scanners, ParseOptions.DEFAULT_MAX_DEPTH, false, false));
            boolean touched = false;
            boolean read = false;
            for (var recovery : result.recoveries()) {
                touched |= Math.max(recovery.span().end(), recovery.syncSpan() == null ? 0 : recovery.syncSpan().end()) > start;
                read |= recovery.diagnostic().farthestCp() >= end;
            }
            return (read || !touched) && reached(result, end);
        } catch (RuntimeException error) {
            return false;
        }
    }

    /**
     * 解析が {@code end}（code point）まで進んだか。{@code COMMIT} などの失敗では診断の位置が演算子の始まりになるので、
     * 最遠の失敗位置（{@code nativeFailure}）も見る。
     */
    private static boolean reached(__API_PACKAGE__.ParseResult<?> result, int end) {
        if (result.ok() || result.nativeFailure() != null && result.nativeFailure().offset() >= end) return true;
        var diagnostic = result.diagnostics();
        return diagnostic != null && Math.max(diagnostic.offset(), diagnostic.farthestCp()) >= end;
    }

    /** {@code 'import'} のような綴りの終端から中身を取り出す。token の名前（NUMBER 等）は候補にしない。 */
    static String literal(String label) {
        if (label == null || label.length() < 2) return null;
        if (label.charAt(0) != '\'' || label.charAt(label.length() - 1) != '\'') return null;
        return label.substring(1, label.length() - 1);
    }

    static boolean keyword(String literal) {
        return Meta.KEYWORDS.contains(literal);
    }
}
