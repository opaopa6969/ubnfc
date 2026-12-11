package org.unlaxer.ubnfc.java.ir;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;

/**
 * #183: IR の {@code grammarUnits[].annotations} の {@code embedded} / {@code embedding} を読む。front の
 * {@code embedding::from_ir} と同じ条件を確かめ、改ざんした IR は {@link IllegalArgumentException} で拒否する。
 */
public final class Embeddings {
    private Embeddings() {}

    /** 境界規則の symbol id、body capture の site id、language / package / version / grammar / entry。 */
    public record Binding(String ruleId, String siteId, List<String> language) {
        public Binding { language = List.copyOf(language); }
    }

    /** 入口の文法の provider（文法名・公開の入口・束縛）。 */
    public record Embedding(String grammar, List<String> entries, List<Binding> bindings) {
        public Embedding { entries = List.copyOf(entries); bindings = List.copyOf(bindings); }
    }

    private static final List<String> KEYS = List.of("rule", "body", "language", "package", "version", "grammar", "entry");

    private static boolean declared(GrammarIr.GrammarUnit unit) {
        return unit.annotations().stream().anyMatch(a -> a.name().equals("embedded") || a.name().equals("embedding"));
    }

    private static void require(boolean condition, String reason) {
        if (!condition) throw new IllegalArgumentException("embedding: " + reason);
    }

    public static Optional<Embedding> read(GrammarIr ir) {
        boolean feature = ir.requiredFeatures().contains("embeddedGrammars");
        require(feature == ir.grammarUnits().stream().anyMatch(Embeddings::declared), "embeddedGrammars feature mismatch");
        var unit = ir.grammarUnits().stream().filter(u -> u.id().equals(ir.entry().grammarId())).findFirst();
        require(unit.isPresent(), "missing entry grammar");
        if (!declared(unit.get())) return Optional.empty();
        var symbols = new ArrayList<GrammarIr.Symbol>();
        for (var rule : ir.semantics().rules())
            ir.semantics().symbols().stream()
                .filter(s -> s.id().equals(rule.symbolId()) && s.grammarId().equals(unit.get().id()))
                .findFirst().ifPresent(symbols::add);
        var bindings = new ArrayList<Binding>();
        int profiles = 0;
        for (var annotation : unit.get().annotations()) {
            Object value = annotation.arguments().get("value");
            if (annotation.name().equals("embedding")) {
                profiles++;
                require(profiles == 1 && "enabled".equals(value), "embedding must be enabled once");
            } else if (annotation.name().equals("embedded")) {
                require(value instanceof Map, "embedded needs a block");
                var fields = (Map<?, ?>) value;
                require(fields.size() == KEYS.size() && KEYS.stream().allMatch(k -> fields.get(k) instanceof String s && !s.isEmpty()),
                    "embedding fields must be rule/body/language/package/version/grammar/entry");
                var symbol = symbols.stream().filter(s -> s.name().equals(fields.get("rule"))).findFirst();
                require(symbol.isPresent(), "unknown embedded rule");
                String ruleId = symbol.get().id();
                require(bindings.stream().noneMatch(b -> b.ruleId().equals(ruleId)), "duplicate embedded rule");
                var sites = ir.semantics().captures().stream()
                    .filter(c -> c.ruleId().equals(ruleId) && c.name().equals(fields.get("body"))).toList();
                require(sites.size() == 1, "embedding needs one direct body capture in an unrecovered sequence");
                var site = sites.get(0);
                require(!Boolean.TRUE.equals(site.skip()) && site.cardinality().equals("scalar")
                    && ir.semantics().recovery().stream().noneMatch(r -> r.ruleId().equals(ruleId)), "embedding body must be a scalar capture");
                bindings.add(new Binding(ruleId, site.siteId(), List.of((String) fields.get("language"), (String) fields.get("package"),
                    (String) fields.get("version"), (String) fields.get("grammar"), (String) fields.get("entry"))));
            }
        }
        return Optional.of(new Embedding(unit.get().name(), symbols.stream().map(GrammarIr.Symbol::name).toList(), bindings));
    }
}
