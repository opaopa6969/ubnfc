package generated.api;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.OptionalInt;
import java.util.function.BiFunction;
import java.util.function.Function;

/**
 * {@code @embedded} / {@code @embedding} の bounded 子文法 provider と言語領域の木（#183）。
 *
 * <p>Classic {@code EmbeddedLanguages}（pin d3ea73e8）の strict API を写す。位置はすべて原文の Unicode
 * code point の半開区間。子は親の確定した解析の境界規則と、その直接の scalar body capture から作り、本文は
 * 同じ原文の正確な切片として子文法の入口に全入力で渡す。生成 package は文法ごとに独立しているので、別の
 * 文法の provider は標準の型だけの {@link #foreign} で受け渡す。Rust の {@code embedded} module と同じ契約。
 */
public final class Embedded {
    private Embedded() {}

    /** 解析を続けられない誤り（Rust の {@code Err(&'static str)} と同じ文言）。 */
    public static final class EmbeddingException extends RuntimeException {
        private static final long serialVersionUID = 1L;
        public EmbeddingException(String message) { super(message); }
    }

    /** 文法 identity（language / package / version / grammar / entry の全体で照合する）。 */
    public record Language(String id, String packageId, String version, String grammar, String entry) {
        boolean hasEmpty() {
            return id.isEmpty() || packageId.isEmpty() || version.isEmpty() || grammar.isEmpty() || entry.isEmpty();
        }
    }

    /** 解析する文書の不変の snapshot。{@code version} は host と子で同じ。 */
    public record Snapshot(String uri, long version, String text) {
        /** code point の数。 */
        public int length() { return text.codePointCount(0, text.length()); }
        public void check(Span span) {
            if (span.start() < 0 || span.start() > span.end() || span.end() > length()) throw new EmbeddingException("span outside snapshot");
        }
        /** code point の範囲の正確な切片。 */
        public String slice(Span span) {
            check(span);
            int start = text.offsetByCodePoints(0, span.start());
            return text.substring(start, text.offsetByCodePoints(start, span.end() - span.start()));
        }
    }

    /** 領域の解析状態。 */
    public enum State { COMPLETE, PARTIAL, FAILED, UNAVAILABLE, UNSUPPORTED }

    /** provider が見つけた子の領域（親の入力の code point 範囲）。 */
    public record Child(Language language, Span full, Span body) {}

    /** provider の 1 回の解析の結果。{@code snapshot} は渡された snapshot と同じでなければならない。 */
    public record Parsed(Snapshot snapshot, State state, List<Child> children) {
        public Parsed { children = List.copyOf(children); }
        /** 標準の型だけの形（状態の名前と、子ごとの language・package・version・grammar・entry・full・body）。 */
        public List<Object> plain() {
            var children = new ArrayList<List<Object>>();
            for (var c : this.children) {
                var l = c.language();
                children.add(List.of(l.id(), l.packageId(), l.version(), l.grammar(), l.entry(),
                    c.full().start(), c.full().end(), c.body().start(), c.body().end()));
            }
            return List.of(state.name(), List.copyOf(children));
        }
    }

    /** 子文法の provider。登録は呼出し側が明示的に行う。 */
    public interface Grammar {
        String name();
        Parsed parse(String entry, Snapshot snapshot);
    }

    /** 別の生成 package の provider を標準の型だけで包む（{@code parse(entry, text)} は {@link Parsed#plain} の形）。 */
    public static Grammar foreign(String name, BiFunction<String, String, List<?>> parse) {
        return new Grammar() {
            @Override public String name() { return name; }
            @Override public Parsed parse(String entry, Snapshot snapshot) {
                var plain = parse.apply(entry, snapshot.text());
                State state;
                try {
                    state = State.valueOf((String) plain.get(0));
                } catch (IllegalArgumentException error) {
                    throw new EmbeddingException("unknown parse state");
                }
                var children = new ArrayList<Child>();
                for (Object item : (List<?>) plain.get(1)) {
                    var c = (List<?>) item;
                    children.add(new Child(new Language((String) c.get(0), (String) c.get(1), (String) c.get(2), (String) c.get(3), (String) c.get(4)),
                        new Span((Integer) c.get(5), (Integer) c.get(6)), new Span((Integer) c.get(7), (Integer) c.get(8))));
                }
                return new Parsed(snapshot, state, children);
            }
        };
    }

    /**
     * 言語領域。{@code full} / {@code body} は host の code point 範囲、{@code source} は本文の仮想 snapshot
     * （{@code <host uri>#embedded/<id>}、version は host と同じ）。{@code parent} は root で null。
     */
    public record Region(String id, String parent, Language language, Span full, Span body, State state, Snapshot source) {
        /** 本文の source map（原文の COPY）。仮想 snapshot の範囲を host の範囲へ写す。 */
        public Span toHost(Span span) {
            source.check(span);
            return new Span(body.start() + span.start(), body.start() + span.end());
        }
        /** host の位置を仮想 snapshot の位置へ写す（本文の外は空）。 */
        public OptionalInt fromHost(int point) {
            return body.start() <= point && point <= body.end() ? OptionalInt.of(point - body.start()) : OptionalInt.empty();
        }
        int depth() { return (int) id.chars().filter(c -> c == '/').count(); }
    }

    /** 解析の結果。{@code regions} は root を含む全領域を深さ優先で持つ。 */
    public record Output(Snapshot snapshot, List<Region> regions) {
        public Output { regions = List.copyOf(regions); }
        /** 位置 {@code point} の本文を持つ最も深い領域。同じ深さで重なれば誤り。 */
        public Optional<Region> at(int point) {
            snapshot.check(new Span(point, point));
            Region selected = null;
            boolean ambiguous = false;
            for (var region : regions) {
                if (!(region.body().start() <= point && point < region.body().end())) continue;
                if (selected == null || region.depth() > selected.depth()) {
                    selected = region;
                    ambiguous = false;
                } else if (region.depth() == selected.depth()) {
                    ambiguous = true;
                }
            }
            if (ambiguous) throw new EmbeddingException("ambiguous region");
            return Optional.ofNullable(selected);
        }
        /** Rust と同じ正規の JSON（version は 64 bit を丸めないよう十進の文字列）。 */
        public String canonicalJson() {
            var out = new StringBuilder("{\"uri\":").append(quote(snapshot.uri())).append(",\"version\":")
                .append(quote(Long.toUnsignedString(snapshot.version()))).append(",\"regions\":[");
            for (int i = 0; i < regions.size(); i++) {
                var r = regions.get(i);
                if (i > 0) out.append(',');
                out.append("{\"id\":").append(quote(r.id())).append(",\"parent\":").append(r.parent() == null ? "null" : quote(r.parent()))
                    .append(",\"language\":").append(quote(r.language().id())).append(",\"grammar\":").append(quote(r.language().grammar()))
                    .append(",\"entry\":").append(quote(r.language().entry())).append(",\"state\":").append(quote(r.state().name()))
                    .append(",\"openEnd\":false,\"full\":[").append(r.full().start()).append(',').append(r.full().end())
                    .append("],\"body\":[").append(r.body().start()).append(',').append(r.body().end()).append("]}");
            }
            return out.append("]}").toString();
        }
    }

    private static String quote(String text) {
        var out = new StringBuilder("\"");
        text.codePoints().forEach(c -> {
            if (c == '"') out.append("\\\"");
            else if (c == '\\') out.append("\\\\");
            else if (c < 0x20) out.append(String.format("\\u%04x", c));
            else out.appendCodePoint(c);
        });
        return out.append('"').toString();
    }

    /**
     * root の言語から子文法を再帰的に解析し、領域の木を作る。深さ（1〜64）と総領域数（1〜10000）の上限を
     * 超えると全結果を拒否する。未登録の provider は {@code UNAVAILABLE} の領域になる。
     */
    public static Output parse(Snapshot snapshot, Language language, Map<Language, Grammar> providers, int maximumDepth, int maximumRegions) {
        if (maximumDepth < 1 || maximumDepth > 64 || maximumRegions < 1 || maximumRegions > 10000)
            throw new EmbeddingException("invalid embedding budget");
        var regions = new ArrayList<Region>();
        var span = new Span(0, snapshot.length());
        visit(snapshot, snapshot, language, providers, maximumDepth, maximumRegions, regions, "root", null, span, span, 1);
        return new Output(snapshot, regions);
    }

    private static void visit(Snapshot host, Snapshot input, Language language, Map<Language, Grammar> providers, int maximumDepth,
                              int maximumRegions, List<Region> regions, String id, String parent, Span full, Span body, int depth) {
        if (depth > maximumDepth || regions.size() >= maximumRegions) throw new EmbeddingException("embedding budget exceeded");
        if (language.hasEmpty()) throw new EmbeddingException("empty language identity");
        var grammar = providers.get(language);
        Parsed parsed;
        if (grammar != null) {
            if (!grammar.name().equals(language.grammar())) throw new EmbeddingException("grammar identity mismatch");
            parsed = grammar.parse(language.entry(), input);
        } else {
            parsed = new Parsed(input, State.UNAVAILABLE, List.of());
        }
        if (!parsed.snapshot().equals(input)) throw new EmbeddingException("stale grammar response");
        if (parsed.state() != State.COMPLETE && parsed.state() != State.PARTIAL && !parsed.children().isEmpty())
            throw new EmbeddingException("failed parse cannot provide child regions");
        var children = parsed.children();
        for (int index = 0; index < children.size(); index++) {
            var child = children.get(index);
            input.check(child.full());
            input.check(child.body());
            if (child.full().start() > child.body().start() || child.body().end() > child.full().end())
                throw new EmbeddingException("body outside embedding");
            for (var other : children.subList(0, index))
                if (child.full().start() < other.full().end() && other.full().start() < child.full().end())
                    throw new EmbeddingException("overlapping embedded siblings");
        }
        regions.add(new Region(id, parent, language, full, body, parsed.state(), input));
        for (int index = 0; index < children.size(); index++) {
            var child = children.get(index);
            String childId = id + "/" + index;
            var snapshot = new Snapshot(host.uri() + "#embedded/" + childId, host.version(), input.slice(child.body()));
            visit(host, snapshot, child.language(), providers, maximumDepth, maximumRegions, regions, childId, id,
                new Span(body.start() + child.full().start(), body.start() + child.full().end()),
                new Span(body.start() + child.body().start(), body.start() + child.body().end()), depth + 1);
        }
    }

    /**
     * 生成した文法の provider。入口の表と境界規則の束縛は生成時に固定し、解析は生成 parser の strict な
     * 全入力解析を使う。原文は解析し直さない。{@code bindings} の各要素は境界規則の symbol id、body の
     * site id、language・package・version・grammar・entry。
     */
    public static final class Provider implements Grammar {
        private final String name;
        private final List<String> entries;
        private final List<List<String>> bindings;
        private final BiFunction<String, String, ParseResult<?>> parser;
        private final BiFunction<String, String, ParseResult<?>> prefix;

        public Provider(String name, List<String> entries, List<List<String>> bindings, BiFunction<String, String, ParseResult<?>> parser,
                        BiFunction<String, String, ParseResult<?>> prefix) {
            this.name = name;
            this.entries = List.copyOf(entries);
            this.bindings = List.copyOf(bindings);
            this.parser = parser;
            this.prefix = prefix;
        }
        /**
         * shared-input 呼出しの callee（#184、{@link Registry} に登録する）。標準の型だけの
         * {@code [文法名, 公開の入口, (入口, 原文, 開始) → 結果]}。結果は {@code [true, 消費した長さ, 値の長さ（末尾の trivia を除く）, 子の ParseResult]}
         * か {@code [false, 失敗の種類の名前, 診断の距離]}（長さと距離は開始からの code point 数）。
         */
        public List<Object> callee() {
            Function<List<Object>, List<Object>> call = arguments -> callPrefix((String) arguments.get(0), (String) arguments.get(1), (Integer) arguments.get(2));
            return List.of(name, entries, call);
        }
        private List<Object> callPrefix(String entry, String source, int start) {
            if (start < 0 || start > source.codePointCount(0, source.length())) return List.of(false, "LIMIT", 0);
            ParseResult<?> result;
            try {
                result = prefix.apply(entry, source.substring(source.offsetByCodePoints(0, start)));
            } catch (IllegalArgumentException unsupported) {
                return List.of(false, "UNSUPPORTED", 0);
            }
            if (!result.recoveries().isEmpty()) return List.of(false, "RECOVERY", 0);
            if (!result.ok()) return List.of(false, "SYNTAX", result.diagnostics() == null ? 0 : result.diagnostics().offset());
            if (result.consumedCp() == 0) return List.of(false, "LIMIT", 0);
            // 値は最後の token の終わりまで（子が読んだ末尾の trivia は消費に含めるが値には含めない）。
            int value = -1;
            for (var o : result.lexical()) if (o.token() != null) value = Math.max(value, o.span().end());
            return List.of(true, result.consumedCp(), value < 0 ? result.consumedCp() : value, result);
        }
        @Override public String name() { return name; }
        @Override public Parsed parse(String entry, Snapshot snapshot) {
            if (!entries.contains(entry)) return new Parsed(snapshot, State.UNSUPPORTED, List.of());
            ParseResult<?> result;
            try {
                result = parser.apply(entry, snapshot.text());
            } catch (IllegalArgumentException unsupported) {
                return new Parsed(snapshot, State.UNSUPPORTED, List.of());
            }
            if (!result.ok()) return new Parsed(snapshot, State.FAILED, List.of());
            return new Parsed(snapshot, result.recoveries().isEmpty() ? State.COMPLETE : State.PARTIAL, discover(result));
        }
        /** 標準の型だけの解析（別の生成 package の {@link #foreign} から呼ぶ）。 */
        public List<Object> parsePlain(String entry, String text) {
            return parse(entry, new Snapshot("", 0, text)).plain();
        }
        private List<String> binding(String ruleId) {
            for (var b : bindings) if (b.get(0).equals(ruleId)) return b;
            return null;
        }
        /**
         * 確定した解析の規則の出現（前順）から、境界規則の出現ごとに子を作る。境界規則の中には降りない。
         * body は境界規則の出現の範囲にある body の capture のうち最も外側（直接の capture）。
         */
        private List<Child> discover(ParseResult<?> result) {
            var byId = new HashMap<Long, ParseResult.Lexical>();
            for (var o : result.lexical()) if (o.token() == null) byId.put(o.occurrenceId(), o);
            var children = new ArrayList<Child>();
            for (var occurrence : result.lexical()) {
                if (occurrence.token() != null) continue;
                var binding = binding(occurrence.ruleId());
                if (binding == null) continue;
                boolean nested = false;
                for (var above = byId.get(occurrence.parentOccurrenceId()); above != null; above = byId.get(above.parentOccurrenceId())) {
                    if (binding(above.ruleId()) != null) { nested = true; break; }
                }
                if (nested) continue;
                var full = occurrence.span();
                Span body = null;
                for (var capture : result.captures()) {
                    var span = capture.span();
                    if (!capture.siteId().equals(binding.get(1)) || span.start() < full.start() || span.end() > full.end()) continue;
                    if (body == null || span.start() < body.start() || span.start() == body.start() && span.end() > body.end()) body = span;
                }
                if (body == null) throw new EmbeddingException("embedding needs exactly one body capture");
                children.add(new Child(new Language(binding.get(2), binding.get(3), binding.get(4), binding.get(5), binding.get(6)), full, body));
            }
            children.sort(Comparator.<Child>comparingInt(c -> c.full().start()).thenComparingInt(c -> -c.full().end()));
            return children;
        }
    }

    // -----------------------------------------------------------------------------------------
    // #184: shared-input の子文法呼出し（Classic SharedGrammarCalls.Registry、pin d3ea73e8）。
    //
    // 呼出し側と同じ原文の現在の code point から、登録した公開の入口を prefix 解析し、消費した範囲を返す。
    // {@code @embedded} の bounded 本文とは別の API。子の解析は独立した session で行うので、呼出し側の
    // capture・scope・状態・字句の方針・診断は子へ渡らず、子からも漏れない。子の結果（生成 parser の
    // ParseResult）の位置は呼出しの開始からの相対で、原文の位置は span の start を足す。Rust の embedded module と同じ契約。

    public static final int SHARED_MAX_REGISTRATIONS = 64;
    public static final int SHARED_MAX_IDENTITY = 256;
    public static final int SHARED_MAX_SOURCE = 1_048_576;
    public static final int SHARED_MAX_DEPTH = 32;

    /** 型付きの失敗の種類。 */
    public enum FailureKind { UNAVAILABLE, SYNTAX, LIMIT, RECOVERY, UNSUPPORTED }

    /** 呼出しの結果。 */
    public sealed interface CallResult permits Call, Failure {}

    /** 失敗。{@code offset} は原文の code point（SYNTAX は子の診断の位置、それ以外は呼出しの開始）。 */
    public record Failure(FailureKind kind, int offset) implements CallResult {}

    /**
     * 成功した呼出し。{@code span} は消費した原文の範囲（子が読んだ trivia を含む）、{@code valueEnd} は値の終わり
     * （末尾の trivia を除く）。{@code result} は callee の生成 parser の ParseResult（位置は span の start からの相対）。
     */
    public record Call(Language language, Span span, int valueEnd, Object result) implements CallResult {}

    private static final ThreadLocal<int[]> SHARED_DEPTH = ThreadLocal.withInitial(() -> new int[1]);

    /** 不変の登録表。identity の全体で照合し、近い版を選ばない。 */
    public static final class Registry {
        private final List<Map.Entry<Language, List<?>>> registrations;

        /**
         * 登録を検査して作る。64 を超える登録、空か 256 code point を超える identity の field、文法名の不一致、
         * 公開されていない入口は {@link EmbeddingException} で拒否する。値は {@link Provider#callee()}。
         */
        public Registry(Map<Language, ? extends List<?>> registrations) {
            if (registrations.size() > SHARED_MAX_REGISTRATIONS) throw new EmbeddingException("too many shared language registrations");
            var list = new ArrayList<Map.Entry<Language, List<?>>>();
            for (var registration : registrations.entrySet()) {
                var language = registration.getKey();
                var callee = registration.getValue();
                for (var field : List.of(language.id(), language.packageId(), language.version(), language.grammar(), language.entry()))
                    if (field.isEmpty() || field.codePointCount(0, field.length()) > SHARED_MAX_IDENTITY)
                        throw new EmbeddingException("invalid language identity");
                if (!callee.get(0).equals(language.grammar())) throw new EmbeddingException("grammar identity mismatch");
                if (!((List<?>) callee.get(1)).contains(language.entry())) throw new EmbeddingException("unknown public entry");
                list.add(Map.entry(language, List.copyOf(callee)));
            }
            this.registrations = List.copyOf(list);
        }

        /** {@code source} の code point {@code start} から {@code language} の入口を prefix 解析する。 */
        @SuppressWarnings("unchecked")
        public CallResult call(String source, int start, Language language) {
            int length = source.codePointCount(0, source.length());
            if (length > SHARED_MAX_SOURCE || start < 0 || start > length) return new Failure(FailureKind.LIMIT, start);
            List<?> callee = null;
            for (var registration : registrations) if (registration.getKey().equals(language)) callee = registration.getValue();
            if (callee == null) return new Failure(FailureKind.UNAVAILABLE, start);
            int[] depth = SHARED_DEPTH.get();
            if (depth[0] >= SHARED_MAX_DEPTH) return new Failure(FailureKind.LIMIT, start);
            List<Object> outcome;
            depth[0]++;
            try {
                outcome = ((Function<List<Object>, List<Object>>) callee.get(2)).apply(List.of(language.entry(), source, start));
            } finally {
                depth[0]--;
            }
            if (Boolean.TRUE.equals(outcome.get(0)))
                return new Call(language, new Span(start, start + (Integer) outcome.get(1)), start + (Integer) outcome.get(2), outcome.get(3));
            return new Failure(FailureKind.valueOf((String) outcome.get(1)), start + (Integer) outcome.get(2));
        }
        //@@SHARED_ADAPTER@@
    }
}
