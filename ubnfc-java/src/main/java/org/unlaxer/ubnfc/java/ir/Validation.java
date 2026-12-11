package org.unlaxer.ubnfc.java.ir;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Function;
import javax.lang.model.SourceVersion;
import org.unlaxer.ubnfc.java.ir.GrammarIr.*;

/** Cross references and backend capability checks, before any output is written. */
public final class Validation {
    private Validation() {}
    public static <T> Map<String, T> index(List<T> values, Function<T, String> id) {
        var result = new java.util.LinkedHashMap<String, T>();
        for (T value : values) if (result.put(id.apply(value), value) != null) throw new IllegalArgumentException("Duplicate ID: " + id.apply(value));
        return result;
    }
    public static void identifier(String name) {
        if (!SourceVersion.isIdentifier(name) || SourceVersion.isKeyword(name) || Set.of("record", "sealed", "permits", "yield", "var").contains(name))
            throw new IllegalArgumentException("Invalid Java identifier: " + name);
    }
    public static void unsupported(String name) { throw new IllegalArgumentException("Unsupported IR feature: " + name); }
    private static void validateDfa(RegexDfa dfa) {
        require(dfa.states() != null && dfa.states() > 0 && dfa.start() != null && dfa.start() >= 0 && dfa.start() < dfa.states(), "Invalid DFA start");
        require(Boolean.TRUE.equals(dfa.anchoredAtStart()) && "fail".equals(dfa.zeroWidth()), "Invalid DFA anchoring/zeroWidth");
        require("leftmostFirst".equals(dfa.semantics()) || dfa.semantics() == null && Boolean.TRUE.equals(dfa.longestMatch()), "Unsupported DFA semantics");
        for (int state : dfa.accepting()) require(state >= 0 && state < dfa.states(), "Invalid DFA accepting state");
        var ranges = new java.util.HashMap<Integer, java.util.List<int[]>>();
        for (var transition : dfa.transitions()) {
            require(transition.from() >= 0 && transition.from() < dfa.states() && transition.to() >= 0 && transition.to() < dfa.states(), "Invalid DFA transition state");
            for (var range : transition.ranges()) {
                require(range.size() == 2 && range.get(0) >= 0 && range.get(1) <= 0x10ffff && range.get(0) <= range.get(1), "Invalid DFA range");
                var previous = ranges.computeIfAbsent(transition.from(), key -> new java.util.ArrayList<>());
                require(previous.stream().noneMatch(r -> range.get(0) <= r[1] && r[0] <= range.get(1)), "Overlapping DFA transitions");
                previous.add(new int[]{range.get(0), range.get(1)});
            }
        }
    }
    private static void require(boolean condition, String reason) { if (!condition) throw new IllegalArgumentException(reason); }
    /** #180: 規則注釈 namePredicate の引数と、TEXT の capture がちょうど 1 つあること（front の names::validate と同じ条件）。 */
    private static void validateNamePredicate(GrammarIr ir, Rule rule) {
        var predicates = rule.annotations().stream().filter(a -> a.name().equals("namePredicate")).toList();
        if (predicates.isEmpty()) return;
        require(ir.requiredFeatures().contains("namePredicates"), "Missing namePredicates feature");
        require(predicates.size() == 1, "Duplicate namePredicate: " + rule.symbolId());
        var arguments = predicates.get(0).arguments();
        for (String key : List.of("snapshot", "version", "name", "kind"))
            require(arguments.get(key) instanceof String, "Invalid namePredicate argument " + key + ": " + rule.symbolId());
        String snapshot = (String) arguments.get("snapshot"), version = (String) arguments.get("version");
        require(!snapshot.isEmpty() && snapshot.length() <= 128 && Character.isLetter(snapshot.charAt(0)) && snapshot.charAt(0) < 0x80
            && snapshot.chars().allMatch(c -> c < 0x80 && (Character.isLetterOrDigit(c) || "_./-".indexOf(c) >= 0)), "Invalid namePredicate snapshot: " + rule.symbolId());
        require(!version.isEmpty() && version.length() <= 128 && version.chars().allMatch(c -> c >= 33 && c <= 126), "Invalid namePredicate version: " + rule.symbolId());
        require(List.of("type", "value", "resolved").contains(arguments.get("kind")), "Invalid namePredicate kind: " + rule.symbolId());
        var sites = ir.semantics().captures().stream().filter(c -> c.ruleId().equals(rule.symbolId())
            && c.name().equals(arguments.get("name")) && !Boolean.TRUE.equals(c.skip())).toList();
        require(sites.size() == 1 && sites.get(0).cardinality().equals("scalar") && sites.get(0).valueType().kind().equals("text"),
            "namePredicate requires one text capture: " + rule.symbolId());
    }
    /** #179: 規則注釈 predicate は 1 つだけ、名前は Classic の綴り（front の predicates::valid_name と同じ条件）。 */
    private static void validateSemanticPredicate(GrammarIr ir, Rule rule) {
        var predicates = rule.annotations().stream().filter(a -> a.name().equals("predicate")).toList();
        if (predicates.isEmpty()) return;
        require(ir.requiredFeatures().contains("semanticPredicates"), "Missing semanticPredicates feature");
        require(predicates.size() == 1, "Duplicate predicate: " + rule.symbolId());
        require(predicates.get(0).arguments().get("name") instanceof String name && !name.isEmpty() && name.length() <= 128
            && (Character.isLetter(name.charAt(0)) && name.charAt(0) < 0x80 || name.charAt(0) == '_')
            && name.chars().allMatch(c -> c < 0x80 && (Character.isLetterOrDigit(c) || "_.-".indexOf(c) >= 0)), "Invalid predicate name: " + rule.symbolId());
    }
    private static void reference(Map<String, ?> map, String id) { require(id != null && map.containsKey(id), "Unresolved reference: " + id); }

    private static List<String> concreteVariants(Map<String, AstType> types, String family) {
        record Visit(String id, boolean exiting) {}
        require(types.get(family).kind().equals("transparentUnion"), "commonField requires interface");
        var pending = new ArrayDeque<Visit>();
        var active = new HashSet<String>();
        var visited = new HashSet<String>();
        var records = new ArrayList<String>();
        pending.push(new Visit(family, false));
        while (!pending.isEmpty()) {
            var visit = pending.pop();
            String id = visit.id();
            if (visit.exiting()) {
                active.remove(id);
                visited.add(id);
            } else if (!visited.contains(id)) {
                var type = types.get(id);
                if (type.kind().equals("record")) {
                    visited.add(id);
                    records.add(id);
                } else {
                    require(type.kind().equals("transparentUnion") && active.add(id),
                        "commonField requires an acyclic family of records");
                    pending.push(new Visit(id, true));
                    for (var variant : type.variants().reversed()) {
                        pending.push(new Visit(variant.variant(), false));
                    }
                }
            }
        }
        require(!records.isEmpty(), "commonField requires a record variant");
        return records;
    }

    private static boolean satisfiesCommonField(AstField actual, AstField contract) {
        if (!actual.name().equals(contract.name()) || !actual.cardinality().equals(contract.cardinality())) return false;
        ValueType from = actual.valueType(), to = contract.valueType();
        if (from.equals(to)) return true;
        if (!from.kind().equals("mixed") || !to.kind().equals("mixed")) return false;
        return from.members().stream().filter(v -> !v.kind().equals("null")).count() > 1
            && from.members().stream().anyMatch(v -> v.kind().equals("null"))
                == to.members().stream().anyMatch(v -> v.kind().equals("null"))
            && to.members().containsAll(from.members());
    }
    /** UBNF 表層言語のバージョン（D-038）。追加フィールドなので欠落は 1 とみなす。 */
    public static final int MAX_LANGUAGE_VERSION = 2;
    public static void validate(GrammarIr ir) {
        int language = ir.languageVersion() == null ? 1 : ir.languageVersion();
        if (language < 1 || language > MAX_LANGUAGE_VERSION) unsupported("languageVersion:" + language);
        var s = ir.semantics();
        var expressions = index(s.expressions(), Expr::id); var rules = index(s.rules(), Rule::symbolId);
        var tokens = index(s.tokens(), Token::symbolId); var captures = index(s.captures(), Capture::siteId);
        var types = index(s.astTypes(), AstType::id); var policies = index(s.trivia().policies(), TriviaPolicy::id);
        var recipes = index(s.recipes(), Recipe::id); var analyses = index(ir.analysis().expressions(), ExprAnalysis::exprId);
        var profiles = new HashSet<String>(); var goals = new HashSet<String>(); var goalDependent = new HashSet<String>();
        for (var profile : s.lexing()) {
            require(!profile.tokens() || ir.requiredFeatures().contains("tokenStream"), "Missing tokenStream feature");
            require(profiles.add(profile.grammarId()), "Duplicate lexical profile");
            require(ir.grammarUnits().stream().anyMatch(g -> g.id().equals(profile.grammarId())), "Unknown lexical grammar");
            terminals(profile.inventory(), tokens);
            if (!profile.goals().isEmpty()) require(ir.requiredFeatures().contains("lexicalContext"), "Missing lexicalContext feature");
            require(profile.tokens() || !profile.goals().isEmpty() && profile.inventory().isEmpty(), "Scannerless lexical profile must have goals only");
            for (var goal : profile.goals()) {
                reference(rules, goal.ruleId());
                require(goals.add(goal.ruleId()), "Duplicate lexical goal");
                require(goal.terminals().size() <= 256, "Lexical goal exceeds 256 terminals");
                terminals(goal.terminals(), tokens);
            }
        }
        if (s.sourceProjection() != null) sourceProjection(ir);
        for (Rule rule : goalReach(rules, expressions, goals)) {
            if (goals.contains(rule.symbolId())) continue;
            for (Expr expr : expressions.values()) if (expr.ruleId().equals(rule.symbolId())) {
                var analysis = analyses.get(expr.id());
                if (analysis != null) require(!analysis.memoSafety().success() && !analysis.memoSafety().failure(), "Unsafe lexical goal memo: " + expr.id());
                goalDependent.add(expr.id());
            }
        }
        index(s.symbols(), Symbol::id); index(s.recipes(), Recipe::ruleId);
        reference(rules, ir.entry().ruleId());
        require(ir.grammarUnits().stream().anyMatch(g -> g.id().equals(ir.entry().grammarId())), "Missing entry grammar");
        Embeddings.read(ir); // #183: @embedded / @embedding の束縛
        require(rules.values().stream().map(r -> r.annotations().stream().filter(a -> a.name().equals("predicate")).map(a -> a.arguments().get("name")).findFirst().orElse(null))
            .filter(java.util.Objects::nonNull).distinct().count() <= 64, "At most 64 predicates");
        for (Rule rule : rules.values()) {
            validateNamePredicate(ir, rule);
            validateSemanticPredicate(ir, rule);
            reference(expressions, rule.body()); reference(policies, rule.triviaPolicyId());
            if (rule.mappingTypeId() != null) reference(types, rule.mappingTypeId());
            if (rule.eval() != null && rule.eval().strategy().equals("auto") && rule.mappingTypeId() != null) {
                reference(types, rule.mappingTypeId());
                require(!types.get(rule.mappingTypeId()).kind().equals("transparentUnion"),
                    "Automatic @eval requires a concrete mapping, not sum " + rule.mappingTypeId());
                validateEval(rule.eval(), types.get(rule.mappingTypeId()));
            }
        }
        var owned = Set.of("ownedCapture", "captureScope", "replay");
        var unsafeOwned = new HashSet<String>();
        var unsafeRaising = new HashSet<String>();
        for (Expr e : expressions.values()) {
            reference(rules, e.ruleId()); reference(analyses, e.id());
            for (String site : e.captureSiteIds()) reference(captures, site);
            ExprNode n = e.node();
            if (owned.contains(n.kind())) {
                require(ir.requiredFeatures().contains("ownedCaptures"), "Missing ownedCaptures feature");
                unsafeOwned.add(e.id());
            }
            if (n.kind().equals("commit") || n.kind().equals("label")) {
                require(ir.requiredFeatures().contains("raisedFailures"), "Missing raisedFailures feature");
                require(n.kind().equals("commit") ? n.message() != null && !n.message().isEmpty() : n.label() != null && !n.label().isEmpty(), "Empty raised failure text: " + e.id());
                unsafeRaising.add(e.id());
            }
            if (n.kind().equals("catch")) {
                require(ir.requiredFeatures().contains("raisedFailures"), "Missing raisedFailures feature");
                require(n.labels() != null && !n.labels().isEmpty() && n.labels().stream().distinct().count() == n.labels().size()
                    && n.labels().stream().noneMatch(String::isEmpty), "Invalid catch labels: " + e.id());
                unsafeRaising.add(e.id());
            }
            for (String child : children(n)) reference(expressions, child);
            if (n.kind().equals("ruleRef")) reference(rules, n.symbolId());
            if (n.kind().equals("tokenRef")) reference(tokens, n.symbolId());
            if (n.kind().equals("repeat") && n.max() != null) require(n.min() <= n.max(), "repeat min > max: " + e.id());
            Execution x = e.execution();
            String transaction = switch (n.kind()) {
                case "seq", "lookahead", "negativeLookahead", "separated" -> "once";
                case "error" -> x.transaction().equals("none") ? "none" : "once";
                case "empty" -> x.transaction().equals("none") ? "none" : "delegate";
                case "group" -> x.transaction().equals("delegate") ? "delegate" : "once";
                case "choice", "catch" -> "perAlternative"; case "repeat", "eof", "optional" -> "occurs";
                case "ruleRef", "tokenRef", "ownedCapture", "captureScope", "replay", "commit", "label" -> "delegate"; default -> "none";
            };
            if (!x.transaction().equals(transaction)) unsupported("execution.transaction:" + n.kind() + ":" + x.transaction());
            boolean look = n.kind().equals("lookahead") || n.kind().equals("negativeLookahead");
            if (!x.childMode().equals(look ? "matchOnly" : "inherit")) unsupported("execution.childMode:" + n.kind() + ":" + x.childMode());
        }
        for (Capture capture : captures.values()) {
            reference(expressions, capture.exprId()); reference(rules, capture.ruleId());
            require(expressions.get(capture.exprId()).captureSiteIds().contains(capture.siteId()), "Unattached capture " + capture.siteId());
            valueType(capture.valueType(), types);
            // #172: nested の値は葉が text か int32 の組、外側の container は cardinality と一致し、
            // capture の式から境界を辿れる（Rust の IR 検証と同じ条件）。
            if (NestedBoundaries.nested(capture.valueType())) {
                require(ir.requiredFeatures().contains("nestedCaptures"), "Missing nestedCaptures feature");
                require(NestedBoundaries.wellFormed(capture.valueType(), capture.cardinality()), "Invalid nested capture value: " + capture.siteId());
                NestedBoundaries.boundaries(expressions, capture);
            } else require(!capture.valueType().kind().equals("optional") && !capture.valueType().kind().equals("list"), "Unsupported nested value: " + capture.siteId());
        }
        NestedBoundaries.all(expressions, List.copyOf(captures.values()));
        var typeNames = new HashSet<String>();
        String astName = ir.grammarUnits().stream().filter(g -> g.id().equals(ir.entry().grammarId())).findFirst().orElseThrow().name() + "AST";
        for (AstType type : types.values()) {
            require(typeNames.add(type.enclosingTypeId() + "/" + type.name()), "Duplicate Java type name: " + type.name());
            require(!type.name().equals(astName) || type.kind().equals("transparentUnion"), "Type collides with AST container: " + type.name());
            var nesting = new HashSet<String>(); AstType enclosing = type;
            while (enclosing != null) {
                require(nesting.add(enclosing.name()), "Cyclic or duplicate enclosing type: " + type.name());
                enclosing = enclosing.enclosingTypeId() == null ? null : types.get(enclosing.enclosingTypeId());
            }
            if (type.kind().equals("transparentUnion")) require(!type.variants().isEmpty(), "Empty sealed union: " + type.id());
            if (type.kind().equals("enum")) require(type.variants().stream().map(AstTypeVariantsItem::literal).distinct().count() == type.variants().size(), "Duplicate enum literal: " + type.id());
            identifier(type.name()); if (type.enclosingTypeId() != null) reference(types, type.enclosingTypeId());
            for (String parent : type.implements_()) reference(types, parent);
            if (type.kind().equals("transparentUnion")) for (var variant : type.variants()) reference(types, variant.variant());
            if (type.kind().equals("enum")) for (var variant : type.variants()) identifier(variant.javaName());
            var names = new HashSet<String>();
            for (var field : type.fields()) { identifier(field.name()); require(!Set.of("clone", "finalize", "getClass", "hashCode", "notify", "notifyAll", "toString", "wait").contains(field.name()), "Invalid record component: " + field.name()); require(names.add(field.name()), "Duplicate field " + field.name()); valueType(field.valueType(), types); }
        }
        for (Recipe recipe : recipes.values()) {
            reference(rules, recipe.ruleId());
            if (recipe.resultTypeId() != null) reference(types, recipe.resultTypeId());
            if (recipe.kind().equals("frontendTransform")) unsupported("frontendTransform:" + recipe.transformId());
            for (var field : recipe.fields()) for (String site : field.siteIds()) {
                reference(captures, site);
                require(captures.get(site).ruleId().equals(recipe.ruleId()), "Recipe capture is not rule-local: " + site);
            }
            if (Set.of("construct", "assocLists", "enum").contains(recipe.kind())) {
                reference(types, recipe.resultTypeId());
                AstType type = types.get(recipe.resultTypeId());
                require(type.kind().equals(recipe.kind().equals("enum") ? "enum" : "record"), "Recipe result kind mismatch: " + recipe.id());
                var fields = index(recipe.fields(), RecipeFieldsItem::field);
                if (!recipe.kind().equals("enum")) {
                    require(type.fields().size() == fields.size(), "Recipe field count mismatch: " + recipe.id());
                    for (var field : type.fields()) {
                        reference(fields, field.name()); var mapping = fields.get(field.name());
                        require(field.cardinality().equals(mapping.cardinality()), "Recipe cardinality mismatch: " + field.name());
                        String value = NestedBoundaries.leaf(field.valueType()).kind(), conversion = mapping.conversion();
                        if (NestedBoundaries.nested(field.valueType()))
                            require(NestedBoundaries.wellFormed(field.valueType(), field.cardinality()), "Invalid nested field value: " + recipe.id() + "." + field.name());
                        var leafType = NestedBoundaries.leaf(field.valueType());
                        // #173: nested の mixed の葉は、葉の候補の種類を境界の印で決める（conversion は問わない）。
                        boolean compatible = conversion.equals(value) || conversion.equals("node") && value.equals("mixed")
                            && leafType.members().stream().allMatch(m -> m.kind().equals("null") || m.kind().equals("node"))
                            || NestedBoundaries.nested(field.valueType()) && value.equals("mixed");
                        require(compatible, "Recipe conversion mismatch: " + recipe.id() + "." + field.name());
                    }
                }
            }
            if (recipe.leafFallback() != null) {
                reference(types, recipe.leafFallback().typeId());
                var leaf = types.get(recipe.leafFallback().typeId());
                require(leaf.kind().equals("record") && leaf.fields().stream().map(AstField::name).toList().equals(List.of("left", "op", "right")), "Unsupported assocLists leafFallback shape");
            }
        }
        for (var field : s.commonFields()) {
            reference(types, field.interfaceTypeId());
            valueType(field.field().valueType(), types);
            // #173: nested の共通 field は、各 record の nested field と同じ値の型（Rust と同じく受ける）。
            if (NestedBoundaries.nested(field.field().valueType()))
                require(NestedBoundaries.wellFormed(field.field().valueType(), field.field().cardinality()), "Invalid nested common field: " + field.field().name());
            var variants = concreteVariants(types, field.interfaceTypeId());
            require(variants.equals(field.variantTypeIds()), "Expected the commonField family's concrete variants in declaration order");
            for (String variant : variants) {
                require(types.get(variant).fields().stream().anyMatch(f -> satisfiesCommonField(f, field.field())),
                    "commonField mismatch: " + variant);
            }
        }
        for (var insertion : s.trivia().insertionPlan()) {
            reference(expressions, insertion.boundary().ownerExprId()); reference(policies, insertion.policyId());
            Expr owner = expressions.get(insertion.boundary().ownerExprId());
            if (!Set.of("seq", "group", "repeat", "separated").contains(owner.node().kind()) || owner.execution().transaction().equals("delegate")) unsupported("triviaInsertion:" + owner.node().kind());
            if (insertion.boundary().at().equals("afterChild") && !Set.of("seq", "group").contains(owner.node().kind())) unsupported("triviaInsertion:afterChild:" + owner.node().kind());
            if (insertion.boundary().at().equals("afterChild")) require(insertion.boundary().childIndex() != null && insertion.boundary().childIndex() < children(expressions.get(insertion.boundary().ownerExprId()).node()).size(), "Invalid trivia childIndex");
        }
        for (var policy : policies.values()) for (var delimiter : policy.effectiveDelimiterSet())
            if (delimiter.kind().equals("lexical")) {
                require(ir.requiredFeatures().contains("lexicalTrivia"), "Missing lexicalTrivia feature");
                LexicalPrograms.validate(delimiter.expression());
                require(delimiter.label() != null, "Missing lexical trivia label");
            }
            else if (!delimiter.kind().equals("characters")) require(!delimiter.open().isEmpty() && (delimiter.close() == null || !delimiter.close().isEmpty()), "Empty trivia delimiter");
        for (var effect : s.scope().effects()) { reference(rules, effect.ruleId()); for (var event : effect.events()) if (event.captureSiteId() != null) reference(captures, event.captureSiteId()); }
        for (var catalog : s.catalogs()) { reference(rules, catalog.ruleId()); reference(captures, catalog.captureSiteId()); }
        for (var constraint : s.typeofConstraints()) {
            reference(captures, constraint.ownCapture()); reference(captures, constraint.referencedCapture());
            Capture own = captures.get(constraint.ownCapture()), referenced = captures.get(constraint.referencedCapture());
            require(own.ruleId().equals(referenced.ruleId()), "typeof captures must be rule-local");
            Recipe recipe = s.recipes().stream().filter(r -> r.ruleId().equals(own.ruleId())).findFirst()
                .orElseThrow(() -> new IllegalArgumentException("typeof requires a mapping recipe"));
            // #174: nestedOuterType は mapping params に無い private capture も比べる。写像した sum の規則
            // （構築しない recipe）では Rust と同じく検査を生成しない。
            boolean nestedOuter = constraint.comparisonKind().equals("nestedOuterType");
            require(!nestedOuter || ir.requiredFeatures().contains("nestedCaptures"), "Missing nestedCaptures feature");
            require(nestedOuter || recipe.kind().equals("construct") || recipe.kind().equals("assocLists"), "typeof requires a concrete mapping");
            require(nestedOuter || constraint.comparisonKind().equals("runtimeClassEquality"), "Unknown typeof comparison: " + constraint.comparisonKind());
            for (String name : List.of(own.name(), referenced.name())) {
                require(captures.values().stream().anyMatch(c -> c.ruleId().equals(own.ruleId()) && c.name().equals(name)), "Unresolved typeof capture: " + name);
                require(nestedOuter || recipe.fields().stream().anyMatch(f -> f.field().equals(name)), "Unmapped typeof capture: " + name);
            }
        }
        for (var recovery : s.recovery()) {
            reference(rules, recovery.ruleId());
            require(recovery.resolvedSyncPatterns().stream().noneMatch(String::isEmpty), "Empty recovery sync pattern");
            for (String site : recovery.applicationSites()) {
                reference(expressions, site);
                require(expressions.get(site).node().kind().equals("ruleRef") && recovery.ruleId().equals(expressions.get(site).node().symbolId()), "recovery site must reference its rule");
                require(s.recovery().stream().filter(r -> r.applicationSites().contains(site)).count() == 1, "Ambiguous recovery site: " + site);
            }
            if (recovery.recipeId() != null) { reference(recipes, recovery.recipeId()); require(recipes.get(recovery.recipeId()).fields().isEmpty(), "Recovery recipe requires unavailable captures"); }
        }
        for (var normalization : s.normalizations()) {
            reference(rules, normalization.ruleId()); reference(expressions, normalization.originalBody()); reference(expressions, normalization.rewrittenBody());
            require(expressions.get(normalization.originalBody()).ruleId().equals(normalization.ruleId())
                && expressions.get(normalization.rewrittenBody()).ruleId().equals(normalization.ruleId()),
                "leftRecursionRewrite bodies must belong to the normalized rule");
            require(rules.get(normalization.ruleId()).body().equals(normalization.rewrittenBody()), "leftRecursionRewrite body mismatch");
            require(normalization.proof().kind().equals("leftRecursionNormalization"), "leftRecursionRewrite proof required");
            for (String id : normalization.proof().exprIds()) reference(expressions, id);
            require(normalization.proof().exprIds().contains(normalization.originalBody())
                && normalization.proof().exprIds().contains(normalization.rewrittenBody()), "proof must reference both bodies");
        }
        for (var analysis : ir.analysis().rules()) if (analysis.leftRecursion().equals("indirectRejected")) unsupported("indirectLeftRecursion:" + analysis.ruleId());
        for (var plan : ir.plan().operators()) if (!plan.strategy().equals("tierFunctions")) unsupported("precedenceClimbing");
        for (var choice : ir.plan().choices()) {
            reference(expressions, choice.exprId());
            var alternatives = expressions.get(choice.exprId()).node().alternatives();
            require(choice.candidateOrder().equals(alternatives), "Choice candidate order must preserve declaration order");
            if (choice.strategy().equals("predict")) require(choice.proof() != null || choice.fallback().equals("fullChoice"), "Predict requires proof or fullChoice fallback");
            require(expressions.get(choice.exprId()).node().selection().equals("longest") == choice.strategy().equals("longest"), "Longest semantics cannot be replaced");
            require(expressions.get(choice.exprId()).node().selection().equals("uniqueLongest") == choice.strategy().equals("uniqueLongest"), "Unique longest semantics cannot be replaced");
        }
        var unsafe = new HashSet<String>();
        for (Token token : tokens.values()) {
            TokenSpec spec = token.spec();
            if (spec.kind().equals("declarative")) {
                require(ir.requiredFeatures().contains("declarativeTokens"), "Missing declarativeTokens feature");
                LexicalPrograms.validate(spec.expression());
            }
            if (spec.kind().equals("adapter")) {
                require(ir.requiredFeatures().contains("tokenAdapters"), "Missing tokenAdapters feature");
                validateAdapter(token);
            }
            // D-063: 境界は code point（U+0000..U+10FFFF）。surrogate を**含む**範囲も拒否して
            // front / Rust backend（analysis/checks.rs、ir/references.rs）と同じ条件にする。
            if (spec.kind().equals("charRange")) require(spec.min() <= spec.max() && spec.max() <= 0x10ffff
                && !(spec.min() <= 0xdfff && spec.max() >= 0xd800), "Invalid charRange endpoints");
            if (spec.kind().equals("regex") && spec.dfa() == null) {
                try { java.util.regex.Pattern.compile(spec.pattern()); }
                catch (java.util.regex.PatternSyntaxException error) { throw new IllegalArgumentException("Invalid regex: " + token.symbolId(), error); }
            }
            int previous = -1;
            for (int point : spec.codePoints()) { require(point > previous && point <= 0x10ffff, "Invalid codePoints: " + token.symbolId()); previous = point; }
            if (!token.memoSafety().success() || !token.memoSafety().failure()) unsafe.add(token.symbolId());
            if (spec.kind().equals("regex") && spec.dfa() != null) validateDfa(spec.dfa());
            if (spec.kind().equals("regex") && spec.dfa() == null && spec.javaFallback().equals("none")
                && ir.plan().lexical().stream().noneMatch(p -> p.tokenId().equals(token.symbolId()) && p.dfa() != null)) unsupported("regex.dfaRequired");
        }
        propagateExpressions(unsafeOwned, expressions, rules);
        for (String id : unsafeOwned) {
            var analysis = analyses.get(id);
            if (analysis != null) require(!analysis.memoSafety().success() && !analysis.memoSafety().failure(), "Unsafe owned capture memo: " + id);
        }
        unsafe.addAll(unsafeOwned);
        // #180: 名前述語の規則本体も名前の失敗を raised failure として運ぶ（Rust raising_dependencies と同じ）。
        // #179: 述語の規則本体も未登録・例外・原文でない source を raised failure として運ぶ。
        for (Rule rule : rules.values())
            if (rule.annotations().stream().anyMatch(a -> a.name().equals("namePredicate") || a.name().equals("predicate"))) unsafeRaising.add(rule.body());
        propagateExpressions(unsafeRaising, expressions, rules);
        for (String id : unsafeRaising) {
            var analysis = analyses.get(id);
            if (analysis != null) require(!analysis.memoSafety().success() && !analysis.memoSafety().failure(), "Unsafe raised failure memo: " + id);
        }
        unsafe.addAll(unsafeRaising);
        // #178: caller の字句 goal に依存する式は、位置だけを key にする memo に載せられない。
        for (var memo : ir.plan().memo().entries())
            if (goalDependent.contains(memo.exprId())) require(!memo.cacheFailure() && !memo.cacheSuccess(), "Unsafe memo: " + memo.exprId());
        propagateExpressions(unsafe, expressions, rules);
        for (var memo : ir.plan().memo().entries()) {
            reference(expressions, memo.exprId());
            if (unsafe.contains(memo.exprId())) require(!memo.cacheFailure() && !memo.cacheSuccess(), "Unsafe memo: " + memo.exprId());
            if (memo.reason().equals("defaultSafe")) require(memo.cacheSuccess() && memo.cacheFailure(), "Memo omission requires proof: " + memo.exprId());
            if (memo.reason().equals("provedOmission")) require(memo.omissionProof() != null && !memo.omissionProof().kind().equals("none"), "Memo omission requires proof");
        }
        // The front supplies lowering; never attempt seed-growing on an unlowered cycle.
        // directRewritten is history; inspect current bodies, not retained originals.
        var nullable = nullableExpressions(expressions, rules, tokens);
        for (Rule rule : rules.values()) leftCycle(rule.symbolId(), rule.body(), expressions, rules, nullable, new HashSet<>());
    }
    /** #189: 候補 snapshot の呼出し位置と候補の規則（Rust の {@code references.rs} と同じ検査）。 */
    private static void sourceProjection(GrammarIr ir) {
        var s = ir.semantics(); var projection = s.sourceProjection();
        require(ir.requiredFeatures().contains("preferredSnapshots"), "Missing preferredSnapshots feature");
        int at = 0;
        for (Expr expr : s.expressions()) {
            var sites = projection.callSites();
            var site = at < sites.size() && sites.get(at).exprId().equals(expr.id()) ? sites.get(at++) : null;
            String kind = expr.node().kind();
            if (site == null) { require(!kind.equals("ruleRef"), "A rule reference has no source call site: " + expr.id()); continue; }
            require(kind.equals("ruleRef") || kind.equals("seq"), "A source call site must be a rule reference or a separated pair: " + expr.id());
            for (Integer depth : new Integer[] {site.depth(), site.soleDepth()})
                require(depth == null || depth >= 1 && depth <= 4096, "Source call-site depth must be 1..=4096");
        }
        require(at == projection.callSites().size(), "Source call sites are unknown, duplicate or out of order");
        at = 0;
        for (Rule rule : s.rules()) {
            var rows = projection.candidateRules();
            if (at < rows.size() && rows.get(at).ruleId().equals(rule.symbolId())) {
                at++;
                require(!rule.skip(), "A skipped rule cannot be a source candidate: " + rule.symbolId());
            }
        }
        require(at == projection.candidateRules().size(), "Source candidates are unknown, duplicate or out of order");
        var text = new StringBuilder();
        for (var site : projection.callSites())
            text.append("call\t").append(site.exprId()).append('\t').append(site.depth()).append('\t').append(site.soleDepth() == null ? "" : site.soleDepth()).append('\n');
        for (var candidate : projection.candidateRules())
            text.append("candidate\t").append(candidate.ruleId()).append('\t').append(candidate.name() == null ? "" : candidate.name()).append('\n');
        long hash = 0xcbf29ce484222325L;
        for (byte b : text.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8)) hash = (hash ^ (b & 0xff)) * 0x100000001b3L;
        require(String.format("%016x", hash).equals(projection.fingerprint()), "Source projection fingerprint mismatch");
    }
    /** 字句 profile の inventory か goal の terminal（重複・空 literal・空一致する token を拒む）。 */
    private static void terminals(List<LexingTerminal> terminals, Map<String, Token> tokens) {
        var seen = new HashSet<String>();
        for (var terminal : terminals) {
            if (terminal.kind().equals("literal")) {
                require(terminal.value() != null && !terminal.value().isEmpty(), "Empty lexical literal");
                require(seen.add("literal:" + terminal.value()), "Duplicate lexical terminal");
            } else {
                require(terminal.kind().equals("token"), "Unknown lexical terminal");
                reference(tokens, terminal.symbolId());
                var token = tokens.get(terminal.symbolId());
                require(token.spec().kind().equals("declarative") && !LexicalPrograms.nullable(token.spec().expression()), "Invalid lexical terminal");
                require(seen.add("token:" + terminal.symbolId()), "Duplicate lexical terminal");
            }
        }
    }
    /** 字句 goal の下で評価され得る規則（goal を持つ規則と、そこから規則参照で届く規則。#178）。 */
    public static List<Rule> goalReach(Map<String, Rule> rules, Map<String, Expr> expressions, Set<String> goals) {
        var reached = new java.util.LinkedHashSet<String>();
        var pending = new java.util.ArrayDeque<String>(goals);
        while (!pending.isEmpty()) {
            String rule = pending.pop();
            if (!reached.add(rule)) continue;
            for (Expr expr : expressions.values())
                if (expr.ruleId().equals(rule) && expr.node().kind().equals("ruleRef")) pending.push(expr.node().symbolId());
        }
        return rules.values().stream().filter(rule -> reached.contains(rule.symbolId())).toList();
    }
    private static void propagateExpressions(Set<String> unsafe, Map<String, Expr> expressions, Map<String, Rule> rules) {
        if (unsafe.isEmpty()) return;
        boolean changed;
        do {
            changed = false;
            for (Expr expr : expressions.values()) if (unsafe.contains(expr.node().symbolId()) || children(expr.node()).stream().anyMatch(unsafe::contains)) changed |= unsafe.add(expr.id());
            for (Rule rule : rules.values()) if (unsafe.contains(rule.body())) changed |= unsafe.add(rule.symbolId());
        } while (changed);

    }
    private static void validateEval(Eval eval, AstType type) {
        var fields = index(type.fields(), AstField::name);
        List<String> required = switch (eval.kind()) {
            case "binary_arithmetic" -> List.of("left", "op", "right");
            case "variable_ref" -> List.of("name");
            case "conditional" -> List.of("condition", "thenExpr", "elseExpr");
            case "passthrough", "literal" -> List.of("value");
            default -> List.of();
        };
        for (String field : required) {
            reference(fields, field); AstField value = fields.get(field);
            String cardinality = eval.kind().equals("binary_arithmetic") && !field.equals("left") ? "list" : "scalar";
            require(value.cardinality().equals(cardinality), "Invalid @eval cardinality: " + type.name() + "." + field);
            if (eval.kind().equals("conditional") || eval.kind().equals("binary_arithmetic") && !field.equals("op"))
                require(value.valueType().kind().equals("node") || eval.kind().equals("binary_arithmetic") && field.equals("left") && nullableNode(value.valueType()),
                    "@eval requires node field: " + field);
            if (eval.kind().equals("variable_ref") || eval.kind().equals("binary_arithmetic") && field.equals("op"))
                require(value.valueType().kind().equals("text"), "@eval requires text field: " + field);
        }
        if (eval.params().containsKey("strip_prefix")) require(eval.params().get("strip_prefix") instanceof String, "@eval strip_prefix must be text");
    }
    /** 合成 leaf（{@code left == null}）を持ち得る結合演算子の左。 */
    private static boolean nullableNode(ValueType value) {
        return value.kind().equals("mixed") && value.members().stream().allMatch(v -> Set.of("null", "node").contains(v.kind()))
            && value.members().stream().filter(v -> v.kind().equals("node")).count() == 1;
    }
    private static void valueType(ValueType value, Map<String, AstType> types) {
        if (value.kind().equals("node")) reference(types, value.typeId());
        if (value.element() != null) valueType(value.element(), types);
        for (var member : value.members()) valueType(member, types);
    }
    private static Set<String> nullableExpressions(Map<String, Expr> expressions, Map<String, Rule> rules, Map<String, Token> tokens) {
        // Analysis may be conservative or stale on hand-built IR. Derive zero
        // consumption from semantics, including nullable rule-reference chains.
        var nullable = new HashSet<String>();
        boolean changed;
        do {
            changed = false;
            for (Expr expr : expressions.values()) {
                ExprNode n = expr.node();
                boolean empty = switch (n.kind()) {
                    case "seq" -> n.items().stream().allMatch(nullable::contains);
                    case "choice" -> n.alternatives().stream().anyMatch(nullable::contains);
                    case "ruleRef" -> nullable.contains(rules.get(n.symbolId()).body());
                    case "group", "ownedCapture", "captureScope", "commit", "label" -> nullable.contains(n.child());
                    case "catch" -> nullable.contains(n.child()) || nullable.contains(n.alternative());
                    case "replay" -> true;
                    case "repeat" -> n.min() == 0 || nullable.contains(n.child());
                    case "separated" -> n.min() == 0 || nullable.contains(n.element());
                    case "literal" -> n.value().isEmpty();
                    case "tokenRef" -> {
                        TokenSpec spec = tokens.get(n.symbolId()).spec();
                        yield switch (spec.kind()) {
                            case "declarative" -> LexicalPrograms.nullable(spec.expression());
                            case "builtin" -> spec.which().equals("EndOfSource");
                            case "caseInsensitive" -> spec.word().isEmpty();
                            case "eof", "empty", "until", "lookahead", "negativeLookahead", "extern", "adapter" -> true;
                            default -> false;
                        };
                    }
                    case "optional", "lookahead", "negativeLookahead", "eof", "empty" -> true;
                    default -> false;
                };
                if (empty) changed |= nullable.add(expr.id());
            }
        } while (changed);
        return nullable;
    }
    private static void leftCycle(String target, String id, Map<String, Expr> expressions, Map<String, Rule> rules, Set<String> nullable, Set<String> seen) {
        if (!seen.add(id)) return;
        ExprNode n = expressions.get(id).node();
        if (n.kind().equals("ruleRef")) {
            if (n.symbolId().equals(target)) unsupported("unloweredLeftRecursion:" + target);
            leftCycle(target, rules.get(n.symbolId()).body(), expressions, rules, nullable, seen);
        } else {
            for (String child : children(n)) {
                leftCycle(target, child, expressions, rules, nullable, seen);
                if ((n.kind().equals("seq") || n.kind().equals("separated")) && !nullable.contains(child)) break;
            }
        }
    }
    public static List<String> children(ExprNode node) {
        return switch (node.kind()) {
            case "seq" -> node.items(); case "choice" -> node.alternatives();
            case "repeat" -> node.terminator() == null ? List.of(node.child()) : List.of(node.child(), node.terminator());
            case "group", "optional", "lookahead", "negativeLookahead", "ownedCapture", "captureScope", "commit", "label" -> List.of(node.child());
            case "catch" -> List.of(node.child(), node.alternative());
            case "separated" -> List.of(node.element(), node.separator()); default -> List.of();
        };
    }

    /** 組込み adapter の登録（版 1）。front の adapters.rs と同じ表（#163）。 */
    private static final Map<String, String> BUILTIN_ADAPTERS = Map.of(
        "tinyexpression.string", "stringLiteral", "tinyexpression.code-start", "codeStart",
        "tinyexpression.code-end", "codeEnd", "tinyexpression.long-code-block", "longCodeBlock");
    private static final java.util.regex.Pattern ADAPTER_ID = java.util.regex.Pattern.compile("[a-z][a-z0-9]*(?:[.-][a-z0-9]+)*");
    private static final java.util.regex.Pattern JAVA_CLASS = java.util.regex.Pattern.compile("[A-Za-z_][A-Za-z0-9_]*(?:[.][A-Za-z_][A-Za-z0-9_]*)+");
    private static final java.util.regex.Pattern RUST_PATH = java.util.regex.Pattern.compile("[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)+");
    // front の adapters.rs（valid_java_fqn / valid_rust_path）と同じ予約語の集合。
    private static final Set<String> JAVA_RESERVED = Set.of("abstract", "assert", "boolean", "break", "byte", "case",
        "catch", "char", "class", "const", "continue", "default", "do", "double", "else", "enum", "extends", "final",
        "finally", "float", "for", "goto", "if", "implements", "import", "instanceof", "int", "interface", "long",
        "native", "new", "package", "private", "protected", "public", "return", "short", "static", "strictfp", "super",
        "switch", "synchronized", "this", "throw", "throws", "transient", "try", "void", "volatile", "while", "true",
        "false", "null", "record", "var", "yield", "sealed", "permits", "_");
    private static final Set<String> RUST_RESERVED = Set.of("as", "async", "await", "break", "const", "continue",
        "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
        "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
        "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "gen", "macro", "override", "priv",
        "try", "typeof", "unsized", "virtual", "yield", "union", "_");
    private static boolean javaClass(String name) {
        return name != null && JAVA_CLASS.matcher(name).matches()
            && java.util.Arrays.stream(name.split("\\.")).noneMatch(JAVA_RESERVED::contains);
    }
    private static boolean rustPath(String path) {
        if (path == null || !RUST_PATH.matcher(path).matches()) return false;
        String[] parts = path.split("::");
        for (int i = 0; i < parts.length; i++)
            if (RUST_RESERVED.contains(parts[i]) && !(i == 0 && Set.of("crate", "self", "super").contains(parts[i]))) return false;
        return true;
    }
    /** Rust の ir/references.rs と同じ条件で版付き ADAPTER の束縛を検査する（#93 の対称）。 */
    private static void validateAdapter(Token token) {
        TokenSpec spec = token.spec();
        AdapterBinding binding = spec.binding();
        require(spec.id() != null && ADAPTER_ID.matcher(spec.id()).matches() && spec.version() != null
            && spec.version() >= 1 && binding != null, "Invalid token adapter: " + token.symbolId());
        String builtin = spec.version() == 1 ? BUILTIN_ADAPTERS.get(spec.id()) : null;
        if (binding.kind().equals("builtin")) {
            require(binding.builtin() != null && binding.builtin().equals(builtin), "Invalid token adapter binding: " + token.symbolId());
            return;
        }
        require(binding.kind().equals("custom") && builtin == null
            && javaClass(binding.javaClass()) && rustPath(binding.rustFunction())
            && (binding.accepts() == null || !binding.accepts().isBlank())
            && (binding.failure() == null || Set.of("no-consume", "may-consume").contains(binding.failure()))
            && (binding.consumes() == null || Set.of("always", "maybe", "never").contains(binding.consumes()))
            && binding.contextAccessors() != null
            && binding.contextAccessors().stream().allMatch(Set.of("source", "remaining", "position", "matchedPosition", "bindings")::contains)
            && binding.contextAccessors().stream().sorted().distinct().toList().equals(binding.contextAccessors())
            && !token.memoSafety().success() && !token.memoSafety().failure(), "Invalid token adapter binding: " + token.symbolId());
    }
}
