package generated.api;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import generated.rt.ScopeStore;
public record ParseResult<N>(boolean ok, int consumedCp, int matchedCp, Optional<N> ast,
    Map<Object, Span> nodeSpans, List<Capture> captures, List<Lexical> lexical,
    Scope scope, Diagnostic diagnostics, Map<String, List<Capture>> catalogs, List<Recovery> recoveries,
    Failure nativeFailure, List<ValueSpan> valueSpans, List<CaptureBoundary> captureBoundaries, LexingSession lexing) {
    /**
     * {@code @nestedCaptures} の capture boundary の木（#172）。種類は {@code value} / {@code optional} /
     * {@code list}、位置は code point。AST を作った解析だけが mapping の順に持つ。
     */
    public record CaptureBoundary(String siteId, String name, String kind, Span span, List<CaptureBoundary> children) {
        public CaptureBoundary { children = List.copyOf(children); }
    }
    public record Failure(int offset, int consumed, int matched, List<String> expected) {
        public Failure { expected = List.copyOf(expected); }
    }
    /** Adopted recovery regions; all positions are Unicode code points. */
    public record Recovery(String ruleId, String mode, Span span, String syncPattern, Span skippedSpan,
                           Span syncSpan, List<Long> captureOccurrences, Diagnostic diagnostic) {
        public Recovery { captureOccurrences = List.copyOf(captureOccurrences); }
    }
    public record Lexical(long occurrenceId, long parentOccurrenceId, String ruleId, String exprId,
                          Span span, long completionOrder, String token) {
        public Lexical(long occurrenceId, long parentOccurrenceId, String ruleId, String exprId, Span span, long completionOrder) {
            this(occurrenceId, parentOccurrenceId, ruleId, exprId, span, completionOrder, null);
        }
    }
    public record Scope(List<ScopeStore.Decl> declarations, List<ScopeStore.Reference> references,
                        List<ScopeStore.Diagnostic> diagnostics, List<ScopeEvent> events, int depth, Map<String, ScopeStore.Decl> resolved) {
        public Scope { declarations = List.copyOf(declarations); references = List.copyOf(references); diagnostics = List.copyOf(diagnostics); events = List.copyOf(events); resolved = Map.copyOf(resolved); }
        public Scope(List<ScopeStore.Decl> declarations, List<ScopeStore.Reference> references, List<ScopeStore.Diagnostic> diagnostics, List<ScopeEvent> events) {
            this(declarations, references, diagnostics, events, 0, Map.of());
        }
        public Scope(List<ScopeStore.Decl> declarations, List<ScopeStore.Reference> references, List<ScopeStore.Diagnostic> diagnostics) {
            this(declarations, references, diagnostics, List.of(), 0, Map.of());
        }
    }
    /**
     * #269: カーソルの位置で今書いている規則と capture。{@code capture} は、その位置で書ける終端を囲む最も内側の
     * capture の名前（規則の参照に付いた capture も含む）で、{@code rule} はその capture を書いた規則。囲む capture が
     * 無ければ {@code capture} は null で、{@code rule} は終端を書いた規則。名前はどちらも診断と同じ規則の名前。
     */
    public record CursorContext(String rule, String capture) {
        /**
         * 文書 {@code source} のカーソル {@code cursorCp}（code point）より前だけを {@code parse} で解析し、
         * 最遠の失敗位置で書ける終端の文脈を返す。書きかけの入力でも AST は要らない。最遠位置とカーソルの間が
         * 書きかけの語（文字・数字・{@code _}）だけでないとき（手前に誤りがあるとき）と、前半が誤りなく
         * 解析できたときは空。{@code parse} には {@link #options} で作った方針を渡す。
         */
        public static List<CursorContext> at(CharSequence source, int cursorCp, java.util.function.Function<String, ParseResult<?>> parse) {
            String text = source.toString();
            int cursor = Math.max(0, Math.min(cursorCp, text.codePointCount(0, text.length())));
            String head = text.substring(0, text.offsetByCodePoints(0, cursor));
            Diagnostic diagnostic = parse.apply(head).diagnostics();
            if (diagnostic == null || diagnostic.farthestCp() < 0 || diagnostic.farthestCp() > cursor) return List.of();
            int[] points = head.codePoints().toArray();
            for (int i = diagnostic.farthestCp(); i < cursor; i++)
                if (!Character.isLetterOrDigit(points[i]) && points[i] != '_') return List.of();
            return diagnostic.expectedContexts();
        }
        /** 文脈を求める解析の方針。AST・字句・出現は作らず、入力の終わりまでを求め、書ける終端とその文脈を頼む。 */
        public static ParseOptions options(ParseOptions base) {
            return new ParseOptions(false, true, false, base.memo(), base.scanners(), base.maxDepth(), false, true,
                base.ll1(), false, base.bindings(), base.lexingMode(), false, true, true);
        }
    }
    public record ScopeEvent(long order, String action, String mode, String name, int offsetCp, int lengthCp) {}
    public ParseResult {
        nodeSpans = Collections.unmodifiableMap(copySpans(nodeSpans));
        captures = List.copyOf(captures); lexical = List.copyOf(lexical); catalogs = Map.copyOf(catalogs);
        recoveries = List.copyOf(recoveries);
        valueSpans = List.copyOf(valueSpans);
        captureBoundaries = List.copyOf(captureBoundaries);
    }
    public ParseResult(boolean ok, int consumedCp, int matchedCp, Optional<N> ast, Map<Object, Span> nodeSpans,
                       List<Capture> captures, List<Lexical> lexical, Scope scope, Diagnostic diagnostics,
                       Map<String, List<Capture>> catalogs, List<Recovery> recoveries, Failure nativeFailure,
                       List<ValueSpan> valueSpans, List<CaptureBoundary> captureBoundaries) {
        this(ok, consumedCp, matchedCp, ast, nodeSpans, captures, lexical, scope, diagnostics, catalogs, recoveries, nativeFailure, valueSpans, captureBoundaries, null);
    }
    public ParseResult<N> withLexing(LexingSession session) {
        return new ParseResult<>(ok, consumedCp, matchedCp, ast, nodeSpans, captures, lexical, scope, diagnostics, catalogs, recoveries, nativeFailure, valueSpans, captureBoundaries, session);
    }
    public ParseResult(boolean ok, int consumedCp, int matchedCp, Optional<N> ast, Map<Object, Span> nodeSpans,
                       List<Capture> captures, List<Lexical> lexical, Scope scope, Diagnostic diagnostics,
                       Map<String, List<Capture>> catalogs, List<Recovery> recoveries, Failure nativeFailure, List<ValueSpan> valueSpans) {
        this(ok, consumedCp, matchedCp, ast, nodeSpans, captures, lexical, scope, diagnostics, catalogs,
            recoveries, nativeFailure, valueSpans, List.of());
    }
    public ParseResult(boolean ok, int consumedCp, int matchedCp, Optional<N> ast, Map<Object, Span> nodeSpans,
                       List<Capture> captures, List<Lexical> lexical, Scope scope, Diagnostic diagnostics,
                       Map<String, List<Capture>> catalogs, List<Recovery> recoveries, Failure nativeFailure) {
        this(ok, consumedCp, matchedCp, ast, nodeSpans, captures, lexical, scope, diagnostics, catalogs,
            recoveries, nativeFailure, List.of());
    }
    public ParseResult(boolean ok, int consumedCp, int matchedCp, Optional<N> ast, Map<Object, Span> nodeSpans,
                       List<Capture> captures, List<Lexical> lexical, Scope scope, Diagnostic diagnostics,
                       Map<String, List<Capture>> catalogs) {
        this(ok, consumedCp, matchedCp, ast, nodeSpans, captures, lexical, scope, diagnostics, catalogs, List.of(), null);
    }
    public ParseResult(boolean ok, int consumedCp, int matchedCp, Optional<N> ast, Map<Object, Span> nodeSpans,
                       List<Capture> captures, List<Lexical> lexical, Scope scope, Diagnostic diagnostics,
                       Map<String, List<Capture>> catalogs, List<Recovery> recoveries) {
        this(ok, consumedCp, matchedCp, ast, nodeSpans, captures, lexical, scope, diagnostics, catalogs, recoveries, null);
    }
    /**
     * D-079: 呼出し側の表を複製する。{@code IdentityHashMap} は配列の clone で複製でき、
     * 複製構築子（entry を 1 件ずつ取り出して入れ直す）より確保も走査も少ない。中身は同じ。
     */
    @SuppressWarnings("unchecked")
    private static Map<Object, Span> copySpans(Map<Object, Span> spans) {
        if (spans.getClass() == IdentityHashMap.class) return (Map<Object, Span>) ((IdentityHashMap<Object, Span>) spans).clone();
        return new IdentityHashMap<>(spans);
    }
    public int consumed() { return consumedCp; }
    public int matched() { return matchedCp; }
    public <T> ParseResult<T> withAst(T node, Map<Object, Span> spans) {
        return withAst(node, spans, List.of());
    }
    public <T> ParseResult<T> withAst(T node, Map<Object, Span> spans, List<ValueSpan> values) {
        return withAst(node, spans, values, List.of());
    }
    public <T> ParseResult<T> withAst(T node, Map<Object, Span> spans, List<ValueSpan> values, List<CaptureBoundary> boundaries) {
        return new ParseResult<>(ok, consumedCp, matchedCp, Optional.ofNullable(node), spans,
            captures, lexical, scope, diagnostics, catalogs, recoveries, nativeFailure, values, boundaries, lexing);
    }
}
