package generated.api;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.OptionalInt;
import java.util.function.BiFunction;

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

        public Provider(String name, List<String> entries, List<List<String>> bindings, BiFunction<String, String, ParseResult<?>> parser) {
            this.name = name;
            this.entries = List.copyOf(entries);
            this.bindings = List.copyOf(bindings);
            this.parser = parser;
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
}
