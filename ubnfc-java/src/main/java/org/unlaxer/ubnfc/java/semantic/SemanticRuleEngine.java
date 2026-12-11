package org.unlaxer.ubnfc.java.semantic;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.Set;
import java.util.TreeMap;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Argument;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Call;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Field;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Scope;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Signature;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Span;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Symbol;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Type;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.TypeKind;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Emit;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Inventory;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Program;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Rule;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Selector;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Shape;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.Source;

import static org.unlaxer.ubnfc.java.semantic.SemanticModel.UNKNOWN;

/** 検証済みの意味規則を CST に実行し、意味モデルを作る（固定 Classic d3ea73e8 の SemanticRuleEngine から移植、MIT）。 */
public final class SemanticRuleEngine {
    private SemanticRuleEngine() {}

    public record Diagnostic(String code, String uri, long version, Span span, String rule) {}
    /** 呼出しの実引数の位置（期待型の照会に使う）。 */
    public record Site(String call, int argument, Span span) {}
    /** FAILED のとき model と sites は空。 */
    public record Analysis(EditorCst.Status status, Optional<SemanticModel> model, List<Diagnostic> diagnostics, List<Site> sites) {
        public Analysis { diagnostics = List.copyOf(diagnostics); sites = List.copyOf(sites); }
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
            var sites = new ArrayList<Site>();
            SemanticModel model = execute(program, current, uri, version, cst, diagnostics, sites);
            boolean incomplete = diagnostics.stream().anyMatch(diagnostic -> diagnostic.code().startsWith("INFERENCE_"));
            return new Analysis(incomplete ? EditorCst.Status.PARTIAL : cst.status(), Optional.of(model), diagnostics, sites);
        } catch (Failure failure) {
            diagnostics.add(new Diagnostic(failure.code, uri, version, failure.span, failure.rule));
        } catch (SemanticModel.ModelException failure) {
            diagnostics.add(new Diagnostic(failure.code(), uri, version, new Span(failure.start(), failure.end()), ""));
        }
        return new Analysis(EditorCst.Status.FAILED, Optional.empty(), diagnostics, List.of());
    }
    private static SemanticModel execute(Program program, Inventory current, String uri, long version, EditorCst cst,
                                         List<Diagnostic> diagnostics, List<Site> sites) {
        Span document = new Span(0, length(cst.source()));
        if (!program.inventory().equals(current)) throw new Failure("INVENTORY_MISMATCH", document, "");
        if (cst.status() == EditorCst.Status.FAILED) throw new Failure("PARSE_" + cst.reason().name(), document, "");
        List<Binding> bindings = bindings(program, current, cst, document);
        List<Scope> scopes = scopes(bindings, document);
        List<Type> types = types(bindings, scopes, uri, version, cst, document, diagnostics);
        var symbols = new ArrayList<Symbol>();
        var signatures = new ArrayList<Signature>();
        Map<String, String> signatureScopes = new HashMap<>();
        Map<Span, String> expressions = new TreeMap<>(Comparator.comparingInt(Span::start).thenComparingInt(Span::end));
        Map<Span, String> references = new HashMap<>();
        for (Binding binding : bindings) if (healthy(cst, binding.node())) {
            Span span = binding.span();
            Scope scope = containing(scopes, span);
            switch (binding.rule().emit()) {
                case SYMBOL -> symbols.add(new Symbol(binding.id(), one(binding, "name").text(), one(binding, "type").text(), scope.id(), span,
                    binding.rule().visibility().equals("after") ? span.end() : scope.span().start()));
                case SIGNATURE -> {
                    signatures.add(new Signature(binding.id(), one(binding, "name").text(), names(binding, "parameters"), one(binding, "result").text(), span));
                    signatureScopes.put(binding.id(), scope.id());
                }
                case EXPRESSION -> {
                    if (references.containsKey(span) || expressions.putIfAbsent(span, one(binding, "type").text()) != null)
                        throw new Failure("AMBIGUOUS_EXPRESSION", span, binding.rule().id());
                }
                case REFERENCE -> {
                    if (expressions.containsKey(span) || references.putIfAbsent(span, one(binding, "name").text()) != null)
                        throw new Failure("AMBIGUOUS_EXPRESSION", span, binding.rule().id());
                }
                default -> {}
            }
        }
        var declared = new SemanticModel(uri, version, cst.source(), types, scopes, symbols, signatures, List.of());
        expressions.forEach((span, type) -> {
            if (!type.equals(UNKNOWN) && !declared.types().containsKey(type)) throw new Failure("UNDEFINED_TYPE", span, "");
        });
        var calls = new ArrayList<Call>();
        for (Binding binding : bindings) if (binding.rule().emit() == Emit.CALL) {
            String rule = binding.rule().id();
            Value name;
            try {
                name = one(binding, "name");
            } catch (Failure failure) {
                if (!failure.code.equals("INCOMPLETE_BINDING")) throw failure;
                diagnostics.add(new Diagnostic(failure.code, uri, version, failure.span, failure.rule));
                continue;
            }
            if (binding.rule().selectors().get("name").source() != Source.LITERAL && damaged(cst, name.span())) {
                diagnostics.add(new Diagnostic("INCOMPLETE_BINDING", uri, version, name.span(), rule + ".name"));
                continue;
            }
            var arguments = new ArrayList<Argument>();
            for (Value value : values(binding, "arguments")) {
                String type = UNKNOWN, text = value.text().trim();
                if (!value.synthetic() && !damaged(cst, value.span()) && !program.unknownLiterals().contains(text)) {
                    type = expressions.get(value.span());
                    if (type == null) {
                        String reference = references.getOrDefault(value.span(), text);
                        type = declared.visibleSymbolsAt(value.span().start()).stream().filter(symbol -> symbol.name().equals(reference))
                            .map(Symbol::type).findFirst().orElse(UNKNOWN);
                        if (type.equals(UNKNOWN)) diagnostics.add(new Diagnostic("UNRESOLVED_REFERENCE", uri, version, value.span(), rule));
                    }
                }
                sites.add(new Site(binding.id(), arguments.size(), value.span()));
                arguments.add(new Argument(type, value.span()));
            }
            // 最も内側の scope から順に、同じ名前の signature がある最初の scope の候補だけを使う。
            List<String> candidates = List.of();
            for (Scope scope = containing(scopes, binding.span()); scope != null && candidates.isEmpty();
                    scope = scope.parent() == null ? null : declared.scopes().get(scope.parent())) {
                String id = scope.id();
                candidates = signatures.stream().filter(s -> s.name().equals(name.text()) && signatureScopes.get(s.id()).equals(id)).map(Signature::id).toList();
            }
            if (candidates.isEmpty()) diagnostics.add(new Diagnostic("UNRESOLVED_CALL", uri, version, name.span(), rule));
            calls.add(new Call(binding.id(), candidates, arguments, binding.span()));
        }
        var model = new SemanticModel(uri, version, cst.source(), types, scopes, symbols, signatures, calls);
        CallInference inference = inference(model);
        for (Call call : calls) {
            String code = switch (inference.infer(signatures(model, call), call(model, call)).state()) {
                case INCOMPATIBLE -> "INCOMPATIBLE_CALL";
                case AMBIGUOUS -> "AMBIGUOUS_CALL";
                case LIMIT -> "INFERENCE_LIMIT";
                case UNSUPPORTED -> "INFERENCE_UNSUPPORTED";
                case CYCLE -> "INFERENCE_CYCLE";
                case INVALID -> "INFERENCE_INVALID";
                case RESOLVED, UNKNOWN -> null;
            };
            if (code != null) diagnostics.add(new Diagnostic(code, uri, version, call.span(), call.id()));
        }
        return model;
    }
    private static TypeSystem.TypeRef ref(String name) { return name.equals(UNKNOWN) ? TypeSystem.TypeRef.unknown() : TypeSystem.TypeRef.named(name); }
    private static CallInference inference(SemanticModel model) {
        List<TypeSystem.Definition> definitions = model.types().values().stream().map(type -> new TypeSystem.Definition(type.id(), List.of(), List.of(),
            type.supertypes().stream().map(SemanticRuleEngine::ref).toList(), Map.of(), false)).toList();
        var provider = new TypeSystem.DeclaredProvider(TypeSystem.Policy.NOMINAL, definitions, Set.of(TypeSystem.Capability.NAMED));
        return new CallInference(new TypeSystem(provider, List.of(), 4096), 4096);
    }
    private static List<CallInference.Signature> signatures(SemanticModel model, Call call) {
        return call.signatures().stream().map(model.signatures()::get).map(signature -> new CallInference.Signature(signature.id(), List.of(),
            signature.parameters().stream().map(SemanticRuleEngine::ref).toList(), ref(signature.result()), false, model.uri(), model.version(), signature.span())).toList();
    }
    private static CallInference.Call call(SemanticModel model, Call call) {
        return new CallInference.Call(model.uri(), model.version(), call.span(),
            call.arguments().stream().map(argument -> new CallInference.Argument(ref(argument.type()), argument.span())).toList(), TypeSystem.TypeRef.unknown());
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

    /** 照会の結果。{@code edit} は prefix を置き換える原文の範囲（CP）。 */
    public record Query(CallInference.Resolution resolution, List<TypeSystem.TypeRef> expected, List<CallInference.Completion> completions, Span edit) {
        public Query { expected = List.copyOf(expected); completions = List.copyOf(completions); }
    }
    /**
     * 今の snapshot の位置 {@code cursor}（CP）を含む実引数の、期待型・補完の候補・{@code prefix} を置き換える範囲を返す。
     * model が無い（FAILED）か、実引数の中でなければ空。{@code prefix} は cursor の直前の原文と一致し、同じ実引数の中に
     * 収まらなければならない。snapshot・位置・prefix の不正と、複数の実引数に当たる位置は、コードを本文に持つ
     * {@link IllegalArgumentException} で拒否する。
     */
    public static Optional<Query> query(Analysis analysis, String uri, long version, int cursor, String prefix) {
        if (analysis.model().isEmpty()) return Optional.empty();
        SemanticModel model = analysis.model().get();
        if (!model.uri().equals(uri) || model.version() != version) throw new IllegalArgumentException("STALE_SNAPSHOT");
        if (cursor < 0 || cursor > length(model.source())) throw new IllegalArgumentException("INVALID_CURSOR");
        List<Site> sites = analysis.sites().stream().filter(site -> site.span().start() <= cursor && cursor <= site.span().end()).toList();
        if (sites.isEmpty()) return Optional.empty();
        if (sites.size() != 1) throw new IllegalArgumentException("AMBIGUOUS_CALL_SITE");
        Site site = sites.get(0);
        int start = cursor - length(prefix);
        if (start < site.span().start()) throw new IllegalArgumentException("INVALID_PREFIX");
        Span edit = new Span(start, cursor);
        if (!slice(model.source(), edit).equals(prefix)) throw new IllegalArgumentException("INVALID_PREFIX");
        Call call = model.calls().get(site.call());
        CallInference inference = inference(model);
        var resolution = inference.expectedArgument(signatures(model, call), call(model, call), site.argument());
        var values = model.visibleSymbolsAt(cursor).stream().filter(symbol -> symbol.name().startsWith(prefix))
            .map(symbol -> new CallInference.Value(symbol.id(), symbol.name(), ref(symbol.type()), uri, version, symbol.declaration())).toList();
        return Optional.of(new Query(resolution, inference.expectedTypes(resolution, site.argument()), inference.complete(values, resolution, site.argument()), edit));
    }
}
