package org.unlaxer.ubnfc.java.semantic;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.Set;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Field;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Scope;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Span;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Type;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.TypeKind;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Emit;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Inventory;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Program;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Rule;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Selector;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Shape;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Source;

/** 検証済みの意味規則を CST に実行し、意味モデルを作る（固定 Classic d3ea73e8 の SemanticRuleEngine から移植、MIT）。 */
public final class SemanticRuleEngine {
    private SemanticRuleEngine() {}

    public record Diagnostic(String code, String uri, long version, Span span, String rule) {}
    /** model は FAILED のとき空。 */
    public record Analysis(EditorCst.Status status, Optional<SemanticModel> model, List<Diagnostic> diagnostics) {
        public Analysis { diagnostics = List.copyOf(diagnostics); }
    }

    private record Binding(Rule rule, EditorCst.Node node, String id) {
        Span span() { return node.span(); }
    }
    private record Value(String text, Span span, boolean synthetic) {}
    private static final class Failure extends RuntimeException {
        private static final long serialVersionUID = 1L;
        private final String code, rule;
        private final transient Span span;
        Failure(String code, Span span, String rule) { super(code); this.code = code; this.span = span; this.rule = rule; }
    }
    private static int width(Span span) { return span.end() - span.start(); }
    private static int length(String text) { return text.codePointCount(0, text.length()); }
    private static boolean overlaps(Span a, Span b) { return Math.max(a.start(), b.start()) < Math.min(a.end(), b.end()); }
    /** {@code span} が原文の中にあると確かめてから呼ぶ。 */
    private static String slice(String text, Span span) {
        int start = text.offsetByCodePoints(0, span.start());
        return text.substring(start, text.offsetByCodePoints(start, width(span)));
    }
    private static int compareText(String a, String b) {
        var left = a.codePoints().iterator(); var right = b.codePoints().iterator();
        while (left.hasNext() && right.hasNext()) {
            int comparison = Integer.compare(left.nextInt(), right.nextInt());
            if (comparison != 0) return comparison;
        }
        return Boolean.compare(left.hasNext(), right.hasNext());
    }
    private static boolean damaged(EditorCst cst, Span span) {
        return cst.defects().stream().anyMatch(defect -> defect.kind() == EditorCst.DefectKind.ERROR && overlaps(span, defect.span()));
    }
    private static boolean healthy(EditorCst cst, EditorCst.Node node) {
        return !node.synthetic() && node.captures().stream().noneMatch(EditorCst.Capture::synthetic) && !damaged(cst, node.span());
    }
    private static List<Value> values(Binding binding, String key) {
        Selector selector = binding.rule().selectors().get(key);
        if (selector == null) return List.of();
        if (selector.source() == Source.LITERAL) return List.of(new Value(selector.name(), binding.span(), false));
        return binding.node().captures().stream().filter(capture -> capture.name().equals(selector.name()))
            .map(capture -> new Value(capture.text(), capture.span(), capture.synthetic())).toList();
    }
    private static Value checked(Binding binding, String key, Value value) {
        String text = value.text().trim(), path = binding.rule().id() + "." + key;
        if (length(text) > 1024) throw new Failure("LIMIT", value.span(), path);
        if (value.synthetic() || text.isEmpty()) throw new Failure("INCOMPLETE_BINDING", value.span(), path);
        return new Value(text, value.span(), false);
    }
    private static Value one(Binding binding, String key) {
        List<Value> selected = values(binding, key);
        if (selected.size() != 1) throw new Failure("SELECTOR_CARDINALITY", binding.span(), binding.rule().id() + "." + key);
        return checked(binding, key, selected.get(0));
    }
    private static List<String> names(Binding binding, String key) {
        return values(binding, key).stream().map(value -> checked(binding, key, value).text()).toList();
    }
    private static Scope containing(List<Scope> scopes, Span target) {
        List<Scope> candidates = scopes.stream().filter(scope -> scope.span().contains(target))
            .sorted(Comparator.comparingInt(scope -> width(scope.span()))).toList();
        if (candidates.size() > 1 && width(candidates.get(0).span()) == width(candidates.get(1).span())
                && !candidates.get(0).id().equals("$root") && !candidates.get(1).id().equals("$root"))
            throw new Failure("AMBIGUOUS_SCOPE", target, "");
        return candidates.stream().filter(scope -> !scope.id().equals("$root")).findFirst().orElse(candidates.get(candidates.size() - 1));
    }

    /**
     * 検証済みの規則を、今の文法の inventory と CST に対して実行する。inventory は Program のものと完全に一致しなければ
     * ならない。失敗は FAILED の結果と位置付き診断で返し、model は返さない。例外は snapshot（URI・version）が不正なときだけ。
     */
    public static Analysis analyze(Program program, Inventory current, String uri, long version, EditorCst cst) {
        Objects.requireNonNull(program); Objects.requireNonNull(current); Objects.requireNonNull(cst);
        if (uri == null || uri.isEmpty() || version < 0 || length(uri) > 4096 || uri.codePoints().anyMatch(cp -> cp >= 0xD800 && cp <= 0xDFFF))
            throw new IllegalArgumentException("invalid semantic snapshot");
        var diagnostics = new ArrayList<Diagnostic>();
        try {
            SemanticModel model = execute(program, current, uri, version, cst, diagnostics);
            return new Analysis(cst.status(), Optional.of(model), diagnostics);
        } catch (Failure failure) {
            diagnostics.add(new Diagnostic(failure.code, uri, version, failure.span, failure.rule));
        } catch (SemanticModel.ModelException failure) {
            diagnostics.add(new Diagnostic(failure.code(), uri, version, new Span(failure.start(), failure.end()), ""));
        }
        return new Analysis(EditorCst.Status.FAILED, Optional.empty(), diagnostics);
    }
    private static SemanticModel execute(Program program, Inventory current, String uri, long version, EditorCst cst, List<Diagnostic> diagnostics) {
        Span document = new Span(0, length(cst.source()));
        if (!program.inventory().equals(current)) throw new Failure("INVENTORY_MISMATCH", document, "");
        // 未実装の emit を黙って無視しない（#187 で解除する）。
        for (Rule rule : program.rules())
            if (!Set.of(Emit.SCOPE, Emit.TYPE, Emit.FIELD).contains(rule.emit())) throw new Failure("UNSUPPORTED_EMIT", document, rule.id());
        if (cst.status() == EditorCst.Status.FAILED) throw new Failure("PARSE_" + cst.reason().name(), document, "");
        List<Binding> bindings = bindings(program, current, cst, document);
        List<Scope> scopes = scopes(bindings, document);
        List<Type> types = types(bindings, scopes, uri, version, cst, document, diagnostics);
        return new SemanticModel(uri, version, cst.source(), types, scopes, List.of(), List.of(), List.of());
    }
    private static List<Binding> bindings(Program program, Inventory current, EditorCst cst, Span document) {
        if (cst.nodes().size() > 16384 || cst.nodes().stream().mapToLong(node -> node.captures().size()).sum() > 65536)
            throw new Failure("LIMIT", document, "");
        long captureBytes = 0;
        for (var node : cst.nodes()) for (var capture : node.captures()) {
            captureBytes += capture.text().getBytes(StandardCharsets.UTF_8).length;
            if (captureBytes > 4194304) throw new Failure("LIMIT", document, "");
        }
        var nodes = new ArrayList<>(cst.nodes());
        nodes.sort(Comparator.comparingInt((EditorCst.Node node) -> node.span().start()).thenComparingInt(node -> node.span().end())
            .thenComparing(EditorCst.Node::rule, SemanticRuleEngine::compareText));
        var bindings = new ArrayList<Binding>();
        for (EditorCst.Node node : nodes) {
            Shape shape = current.nodes().get(node.rule());
            if (shape == null || !document.contains(node.span())) throw new Failure("CST_INVENTORY", node.span(), node.rule());
            for (EditorCst.Capture capture : node.captures())
                if (!shape.captures().contains(capture.name()) || !node.span().contains(capture.span())
                        || !slice(cst.source(), capture.span()).equals(capture.text()))
                    throw new Failure("CST_CAPTURE", node.span(), node.rule());
            for (Rule rule : program.rules()) if (rule.node().equals(node.rule())) {
                if (bindings.size() >= 4096) throw new Failure("LIMIT", node.span(), rule.id());
                bindings.add(new Binding(rule, node, rule.id() + "@" + node.span().start() + ":" + node.span().end()));
            }
        }
        var identities = new HashSet<String>();
        for (Binding binding : bindings)
            if (!identities.add(binding.id())) throw new Failure("AMBIGUOUS_BINDING", binding.span(), binding.rule().id());
        return bindings;
    }
    private static List<Scope> scopes(List<Binding> bindings, Span document) {
        var scopes = new ArrayList<Scope>();
        scopes.add(new Scope("$root", null, document));
        for (Binding binding : bindings.stream().filter(b -> b.rule().emit() == Emit.SCOPE)
                .sorted(Comparator.comparingInt((Binding b) -> width(b.span())).reversed()).toList()) {
            Span span = binding.span();
            if (width(span) == 0) continue;
            if (scopes.size() >= 512) throw new Failure("LIMIT", span, binding.rule().id());
            if (scopes.stream().anyMatch(scope -> !scope.id().equals("$root") && scope.span().equals(span)))
                throw new Failure("AMBIGUOUS_SCOPE", span, binding.rule().id());
            scopes.add(new Scope(binding.id(), containing(scopes, span).id(), span));
        }
        return scopes;
    }
    private static List<Type> types(List<Binding> bindings, List<Scope> scopes, String uri, long version, EditorCst cst, Span document,
                                    List<Diagnostic> diagnostics) {
        List<Binding> typeBindings = bindings.stream().filter(b -> b.rule().emit() == Emit.TYPE && healthy(cst, b.node())).toList();
        if (typeBindings.size() > 512) throw new Failure("LIMIT", document, "");
        Map<String, List<Field>> fields = new LinkedHashMap<>();
        for (Binding binding : bindings) if (binding.rule().emit() == Emit.FIELD && healthy(cst, binding.node())) {
            List<Binding> owners = typeBindings.stream().filter(type -> type.rule().id().equals(binding.rule().owner()) && type.span().contains(binding.span()))
                .sorted(Comparator.comparingInt(type -> width(type.span()))).toList();
            if (owners.isEmpty()) {
                diagnostics.add(new Diagnostic("INCOMPLETE_OWNER", uri, version, binding.span(), binding.rule().id()));
                continue;
            }
            if (owners.size() > 1 && owners.get(0).span().equals(owners.get(1).span()))
                throw new Failure("AMBIGUOUS_OWNER", binding.span(), binding.rule().id());
            fields.computeIfAbsent(owners.get(0).id(), key -> new ArrayList<>())
                .add(new Field(one(binding, "name").text(), one(binding, "type").text(), binding.span()));
        }
        var types = new ArrayList<Type>();
        for (Binding binding : typeBindings) {
            if (!containing(scopes, binding.span()).id().equals("$root")) throw new Failure("TYPE_SCOPE_UNSUPPORTED", binding.span(), binding.rule().id());
            Value kind = one(binding, "kind");
            TypeKind parsed = switch (asciiUpper(kind.text())) {
                case "BUILTIN" -> TypeKind.BUILTIN;
                case "RECORD" -> TypeKind.RECORD;
                case "INTERFACE" -> TypeKind.INTERFACE;
                default -> throw new Failure("INVALID_TYPE_KIND", kind.span(), binding.rule().id());
            };
            types.add(new Type(one(binding, "name").text(), parsed, names(binding, "parents"), fields.getOrDefault(binding.id(), List.of()), binding.span()));
        }
        return types;
    }
    /** ASCII だけを大文字にする（{@code ſ} のような、大文字が ASCII になる文字を種類の名前に入れない）。 */
    private static String asciiUpper(String text) { return text.matches("[a-zA-Z]+") ? text.toUpperCase(Locale.ROOT) : ""; }
}
