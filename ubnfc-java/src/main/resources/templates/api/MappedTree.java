package generated.api;
import java.util.Collections;
import java.util.IdentityHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
/**
 * 1 回の解析に現れた、写像された候補の snapshot（#189、D-150）。原文・位置・AST を持つので、
 * ほかの解析の影響を受けない。候補は木の preorder で、深さは Classic の token tree の深さ。
 */
public final class MappedTree<T> {
    /** snapshot を作れなかった段。 */
    public enum Stage {
        /** 構文の失敗（入力の残り・資源上限を含む）。 */
        PARSE,
        /** 構文は成功したが、回復した領域がある。 */
        RECOVERY,
        /** 候補が 1 つも無い、または候補のどれかを AST にできない。 */
        MAP,
        /** 候補数・写像の作業量・深さの上限。 */
        LIMIT
    }
    public static final class Failure extends IllegalArgumentException {
        private static final long serialVersionUID = 1L;
        private final Stage stage;
        private final transient ParseResult<?> syntax;
        public Failure(Stage stage, String message, ParseResult<?> syntax, Throwable cause) {
            super(message, cause); this.stage = stage; this.syntax = syntax;
        }
        public Stage stage() { return stage; }
        /** 構文の失敗・回復のときの、通常の解析の結果。 */
        public Optional<ParseResult<?>> syntax() { return Optional.ofNullable(syntax); }
    }
    /** 候補の写像の上限。{@code projectionWork} は、候補ごとの部分木の規則の出現数の和。 */
    public record Limits(int candidates, int projectionWork) {
        public static final Limits DEFAULT = new Limits(4096, 1_000_000);
    }
    /** 候補 1 つ。{@code name} は選択に使う AST の単純名、{@code span} は原文の CP の半開区間。 */
    public record Candidate<T>(String name, String ruleId, int depth, Span span, T ast) {}
    private final String source;
    private final List<Candidate<T>> candidates;
    private final Map<Object, Span> spans;
    /** {@code spans} は AST の節点の範囲（同一性で引く表。複製して持つ）。 */
    public MappedTree(String source, List<Candidate<T>> candidates, Map<Object, Span> spans) {
        if (candidates.isEmpty()) throw new IllegalArgumentException("snapshot has no candidate");
        this.source = source; this.candidates = List.copyOf(candidates);
        this.spans = Collections.unmodifiableMap(new IdentityHashMap<>(spans));
    }
    public String source() { return source; }
    public List<Candidate<T>> candidates() { return candidates; }
    /** 名前を指定しない選択。 */
    public Candidate<T> selectDefault() { return select(null); }
    /**
     * 単純名の一致、浅さ、開始位置の大きさ、preorder の後ろの順に優先して選ぶ。名前が null・空白だけ・
     * 一致する候補が無いときは、名前を見ない。
     */
    public Candidate<T> select(String name) {
        Candidate<T> best = null;
        for (var candidate : candidates)
            if (best == null || order(candidate, best, name) >= 0) best = candidate;
        return best;
    }
    private static int order(Candidate<?> a, Candidate<?> b, String name) {
        int order = name == null || name.isBlank() ? 0 : Boolean.compare(a.name().equals(name), b.name().equals(name));
        if (order == 0) order = Integer.compare(b.depth(), a.depth());
        return order != 0 ? order : Integer.compare(a.span().start(), b.span().start());
    }
    /** 候補の AST の中の節点の範囲。 */
    public Optional<Span> spanOf(Object node) { return Optional.ofNullable(spans.get(node)); }
    /** AST の節点の範囲の表（同一性で引く）。 */
    public Map<Object, Span> nodeSpans() { return spans; }
    /** 原文の CP の半開区間。 */
    public String sourceText(Span span) {
        int start = source.offsetByCodePoints(0, span.start());
        return source.substring(start, source.offsetByCodePoints(start, span.end() - span.start()));
    }
}
