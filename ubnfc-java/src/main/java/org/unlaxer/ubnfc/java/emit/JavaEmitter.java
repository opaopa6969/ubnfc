package org.unlaxer.ubnfc.java.emit;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.stream.Collectors;
import org.unlaxer.ubnfc.java.ir.GrammarIr;
import org.unlaxer.ubnfc.java.ir.GrammarIr.*;
import org.unlaxer.ubnfc.java.ir.Validation;

/** Deterministic direct source emission. Generated code has no dependency on this generator. */
public final class JavaEmitter {
    private final GrammarIr ir;
    private final boolean emitDriver, emitEditorCst;
    private final String pkg, grammar, ast, parser;
    /**
     * 共通部分（api・internal・rt）の package。既定は {@link #pkg}。{@code --support-package} を付けたとき（#270）は
     * 複数の文法が共有する別の package で、{@link #sharedSupport} が true になる。
     */
    private final String support;
    private final boolean sharedSupport;
    private final Map<String, Expr> expressions;
    private final Map<String, Rule> rules;
    private final Map<String, AstType> types;
    private final Map<String, Capture> captures;
    private final Map<String, Token> tokens;
    private final Map<String, Recipe> recipes;
    private final SemanticShape semanticShapes;
    /**
     * D-078: 意味値を持つ選択の、text だけの候補（{@code @skip} 規則への参照を除く）。採用されたら
     * 一致範囲の字句 1 つを意味値にする（旧実装の {@code #semantic:text}）。内側の空反復が残す
     * 「値なし」（空の values）で字句を消さないよう、包みで values を plain text に戻す（{@code Session.textAlternative}）。
     * Rust は {@code Generator.text_alternatives}。
     */
    private final Set<String> textAlternatives = new java.util.HashSet<>();
    /**
     * D-168（#252）: 意味値が 1 つの字句なら一致範囲全体を値にする連接・群。Classic の
     * {@code CaptureBindingPlan.markSemanticValues} と同じく、capture site・規則の本体・省略や反復や
     * 区切り列の項目の本体（1 要素の連接と群をたどる）だけ。list の field の内側で選択の候補になった
     * 連接（{@code ('x' 'y' | R1) '界'}）は境界でないので、候補の値（{@code xy}）だけが残る。
     * Rust は {@code expressions::value_boundaries}。
     */
    private final Set<String> valueBoundaries = new HashSet<>();
    private final DiagnosticPlan diagnosticPlan;
    private final Prediction prediction;
    private final Factoring factoring;
    private final boolean customAdapters;
    /** #180: {@code @namePredicate} を持つ文法か。 */
    private final boolean namePredicates;
    /** #179: {@code @predicate} を持つ文法か。 */
    private final boolean semanticPredicates;
    /** #189: 候補 snapshot の生成（IR に sourceProjection があるときだけ）。 */
    private final Mapped mapped;
    /** #183: @embedded / @embedding の provider（入口の文法が宣言したときだけ）。 */
    private final java.util.Optional<org.unlaxer.ubnfc.java.ir.Embeddings.Embedding> embedding;
    /** D-080: {@code plan.scans} の根ごとの走査関数（D-072 の Java 版）。 */
    private final Scanning scanning;
    private final Ll1 ll1;
    private final Map<String, Integer> exprIds = new LinkedHashMap<>(), ruleIds = new LinkedHashMap<>();
    /** #172: nested capture の境界の式（式 ID → 種類）。 */
    private final Map<String, Integer> nestedKinds;
    /** Generated constants (arrays of boundaries, fields, hints, ...) hoisted to static finals: expression text -> field name. */
    private final Map<String, String> constants = new LinkedHashMap<>();
    /**
     * Package of generated code when neither {@code --package} nor the grammar's own package is given
     * (issue #82 / D-*): under {@code org.unlaxer}, the Maven namespace the owner holds on Central, never a
     * namespace nobody can publish. Consumers that vendor the parser pass {@code --package} for their own.
     */
    public static final String DEFAULT_PACKAGE_PREFIX = "org.unlaxer.ubnfc.generated.";
    /** {@link #DEFAULT_PACKAGE_PREFIX} + the grammar name in lower case. */
    public static String defaultPackage(String grammar) {
        return DEFAULT_PACKAGE_PREFIX + grammar.toLowerCase(java.util.Locale.ROOT);
    }
    public JavaEmitter(GrammarIr ir, String packageName) { this(ir, packageName, true); }
    public JavaEmitter(GrammarIr ir, String packageName, boolean emitDriver) {
        this(ir, packageName, emitDriver, false);
    }
    public JavaEmitter(GrammarIr ir, String packageName, boolean emitDriver, boolean swar) {
        this(ir, packageName, emitDriver, swar, false);
    }
    /** {@code emitEditorCst} はエディタ用の CST（#186、{@code api.EditorCst}）を足す。driver を出すときは必ず付く。 */
    public JavaEmitter(GrammarIr ir, String packageName, boolean emitDriver, boolean swar, boolean emitEditorCst) {
        this(ir, packageName, emitDriver, swar, emitEditorCst, null);
    }
    /**
     * {@code supportPackage} を渡すと（#270）、共通部分（api・internal・rt）をその package に、文法によらない同じ
     * bytes で出す。同じ出力先に複数の文法を生成すると、共通部分は 1 組になる。null なら従来どおり文法の package の下。
     */
    public JavaEmitter(GrammarIr ir, String packageName, boolean emitDriver, boolean swar, boolean emitEditorCst, String supportPackage) {
        Validation.validate(ir); this.ir = ir; this.emitDriver = emitDriver; this.emitEditorCst = emitEditorCst || emitDriver;
        var unit = ir.grammarUnits().stream().filter(g -> g.id().equals(ir.entry().grammarId())).findFirst().orElseThrow();
        grammar = unit.name(); Validation.identifier(grammar); ast = grammar + "AST"; parser = grammar + "Parser";
        pkg = packageName != null ? packageName : unit.package_() != null ? unit.package_() : defaultPackage(grammar);
        for (String part : pkg.split("\\.", -1)) Validation.identifier(part);
        sharedSupport = supportPackage != null;
        support = sharedSupport ? supportPackage : pkg;
        for (String part : support.split("\\.", -1)) Validation.identifier(part);
        expressions = Validation.index(ir.semantics().expressions(), Expr::id);
        rules = Validation.index(ir.semantics().rules(), Rule::symbolId);
        types = Validation.index(ir.semantics().astTypes(), AstType::id);
        captures = Validation.index(ir.semantics().captures(), Capture::siteId);
        tokens = Validation.index(ir.semantics().tokens(), Token::symbolId);
        recipes = Validation.index(ir.semantics().recipes(), Recipe::ruleId);
        prepareGoals();
        semanticShapes = new SemanticShape(expressions, rules);
        nestedKinds = org.unlaxer.ubnfc.java.ir.NestedBoundaries.all(expressions, ir.semantics().captures());
        // #173: mixed の葉は、成功した選択の候補を種類つきの印（MARK + 葉の種類）で記録する。
        for (Capture capture : ir.semantics().captures()) {
            if (!nested(capture.valueType()) || !org.unlaxer.ubnfc.java.ir.NestedBoundaries.leaf(capture.valueType()).kind().equals("mixed")) continue;
            for (var boundary : org.unlaxer.ubnfc.java.ir.NestedBoundaries.boundaries(expressions, capture).entrySet())
                if (boundary.getValue() == org.unlaxer.ubnfc.java.ir.NestedBoundaries.VALUE)
                    for (var mark : org.unlaxer.ubnfc.java.ir.NestedBoundaries.mixedAlternatives(expressions, ir.semantics(), boundary.getKey()).entrySet())
                        nestedKinds.putIfAbsent(mark.getKey(), org.unlaxer.ubnfc.java.ir.NestedBoundaries.MARK + mark.getValue());
        }
        // #174: nested の @typeof が比べる scalar の mixed の capture も、成功した選択の候補を印で記録する
        // （葉の型を決めるため。値は flat のまま、D-135）。
        for (var constraint : ir.semantics().typeofConstraints()) {
            if (!"nestedOuterType".equals(constraint.comparisonKind())) continue;
            for (String site : List.of(constraint.ownCapture(), constraint.referencedCapture())) {
                Capture capture = captures.get(site);
                if (capture == null || !capture.valueType().kind().equals("mixed")) continue;
                for (var mark : org.unlaxer.ubnfc.java.ir.NestedBoundaries.mixedAlternatives(expressions, ir.semantics(), capture.exprId()).entrySet())
                    nestedKinds.putIfAbsent(mark.getKey(), org.unlaxer.ubnfc.java.ir.NestedBoundaries.MARK + mark.getValue());
            }
        }
        for (Expr expr : expressions.values()) {
            if (!expr.node().kind().equals("choice") || semanticShapes.of(expr.id()).kind().equals("text")) continue;
            for (String alternative : expr.node().alternatives()) {
                if (semanticShapes.of(alternative).kind().equals("text")) textAlternatives.add(alternative);
            }
        }
        var boundaryRoots = new java.util.ArrayList<String>();
        for (Rule rule : rules.values()) boundaryRoots.add(rule.body());
        for (Expr expr : expressions.values()) {
            var node = expr.node();
            if (!expr.captureSiteIds().isEmpty()) boundaryRoots.add(expr.id());
            switch (node.kind()) {
                case "optional", "repeat" -> boundaryRoots.add(node.child());
                case "separated" -> boundaryRoots.add(node.element());
                case "seq" -> { if (expr.id().endsWith("/lower/separated/2") && node.items().size() > 1) boundaryRoots.add(node.items().get(1)); }
                default -> { }
            }
        }
        for (String root : boundaryRoots) {
            for (String id = root; id != null && valueBoundaries.add(id); ) {
                var node = expressions.get(id).node();
                id = node.kind().equals("seq") && node.items().size() == 1 ? node.items().get(0) : node.kind().equals("group") ? node.child() : null;
            }
        }
        diagnosticPlan = new DiagnosticPlan(ir);
        for (String id : expressions.keySet()) exprIds.put(id, exprIds.size());
        for (String id : rules.keySet()) ruleIds.put(id, ruleIds.size());
        prediction = new Prediction(ir, expressions, rules, tokens, ruleIds, diagnosticPlan, this::labelText);
        customAdapters = ir.semantics().tokens().stream().anyMatch(token -> token.spec().binding() != null
            && "custom".equals(token.spec().binding().kind()));
        namePredicates = ir.requiredFeatures().contains("namePredicates");
        semanticPredicates = ir.requiredFeatures().contains("semanticPredicates");
        mapped = ir.semantics().sourceProjection() == null ? null : new Mapped(ir);
        embedding = org.unlaxer.ubnfc.java.ir.Embeddings.read(ir);
        factoring = new Factoring(ir, expressions, rules, captures, semanticShapes, diagnosticPlan, this::labelText, id -> scopeSites().contains(id));
        scanning = new Scanning(ir, expressions, rules, tokens, recipes, exprIds, this::constant, swar);
        var memo = new LinkedHashMap<String, MemoEntry>();
        ir.plan().memo().entries().forEach(entry -> memo.putIfAbsent(entry.exprId(), entry));
        var ruleBodies = rules.values().stream().map(Rule::body).collect(Collectors.toSet());
        ll1 = new Ll1(ir, expressions, rules, tokens, id -> {
            var entry = memo.get(id);
            return entry == null ? ruleBodies.contains(id) : entry.cacheSuccess() || entry.cacheFailure();
        }, scanning, parser);
    }
    public Map<String, String> sources() throws IOException {
        var result = new TreeMap<String, String>(); String prefix = pkg.replace('.', '/') + "/";
        result.put(prefix + ast + ".java", astSource());
        result.put(prefix + parser + ".java", parserSource());
        result.put(prefix + grammar + "Evaluator.java", evaluatorSource());
        result.put(prefix + grammar + "Result.java", "package " + pkg + ";\nimport " + support + ".api.ParseResult;\npublic record " + grammar + "Result(ParseResult<" + ast + "> result) {}\n");
        if (sharedSupport) result.putAll(supportSources(support));
        else result.putAll(supportFiles(pkg, semanticPredicates, embedding.isPresent(), mapped != null,
            ir.requiredFeatures().contains("tokenAdapters"), emitEditorCst));
        if (emitDriver) result.put(prefix + "driver/Driver.java", driverSource());
        return java.util.Collections.unmodifiableMap(result);
    }
    /**
     * 共通部分（api・internal・rt）。文法の機能で足す部品を選ぶ。{@code --support-package} のとき（#270）は、
     * 文法によらず同じ bytes にするため、全部の部品を足した上位集合を出す（{@link #supportSources}）。
     */
    private static Map<String, String> supportFiles(String spkg, boolean predicates, boolean embedded, boolean mappedTree,
                                                    boolean adapters, boolean editorCst) throws IOException {
        var result = new TreeMap<String, String>(); String prefix = spkg.replace('.', '/') + "/";
        for (String name : List.of("Span", "Capture", "Diagnostic", "MappingException", "ParseOptions", "ParseResult", "LexingSession", "TokenScanner", "Json", "SourceName", "ValueSpan"))
            result.put(prefix + "api/" + name + ".java", resource("/templates/api/" + name + ".java").replace("generated.", spkg + "."));
        for (String name : List.of("AstEvent", "Recipe", "Session", "Ll1Machine", "ValuePositions")) result.put(prefix + "internal/" + name + ".java", resource("/templates/internal/" + name + ".java").replace("generated.", spkg + "."));
        result.put(prefix + "internal/LexicalExpression.java", resource("/templates/internal/LexicalExpression.java").replace("generated.", spkg + "."));
        for (String name : List.of("Input", "Cursor", "MemoTable", "ScopeStore", "Diagnostics", "Severity"))
            result.put(prefix + "rt/" + name + ".java", resource("/runtime/ubnfc/rt/" + name + ".java").replace("package ubnfc.rt;", "package " + spkg + ".rt;"));
        if (predicates)
            result.put(prefix + "api/SemanticPredicates.java", resource("/templates/api/SemanticPredicates.java").replace("generated.", spkg + "."));
        if (embedded)
            result.put(prefix + "api/Embedded.java", resource("/templates/api/Embedded.java").replace("generated.", spkg + ".")
                // #184: shared-input 呼出しを既存の custom ADAPTER の provider から使う口。
                .replace("        //@@SHARED_ADAPTER@@\n", adapters ? SHARED_ADAPTER : ""));
        if (mappedTree) {
            result.put(prefix + "api/MappedTree.java", resource("/templates/api/MappedTree.java").replace("generated.", spkg + "."));
            String path = prefix + "internal/Session.java";
            result.put(path, Mapped.session(result.get(path), spkg));
            // driver が候補の AST を出すため、値の JSON を公開する。
            result.computeIfPresent(prefix + "api/Json.java", (name, json) -> json.replace("private static Object value(", "public static Object value("));
        }
        if (adapters) {
            result.put(prefix + "api/TokenAdapter.java", resource("/templates/api/TokenAdapter.java").replace("generated.", spkg + "."));
            String path = prefix + "internal/Session.java";
            String session = result.get(path);
            String methods = resource("/templates/internal/TokenAdapterMethods.java").replace("generated.", spkg + ".");
            int close = session.lastIndexOf('}');
            result.put(path, session.substring(0, close) + methods + session.substring(close));
        }
        if (editorCst) result.put(prefix + "api/EditorCst.java", resource("/templates/api/EditorCst.java").replace("generated.", spkg + "."));
        return result;
    }
    /** 版の印のファイル（共通部分の package からの相対パス）。 */
    public static final String SUPPORT_VERSION_FILE = "api/SupportVersion.java";
    private static final Map<String, Map<String, String>> SUPPORT_CACHE = new java.util.concurrent.ConcurrentHashMap<>();
    /**
     * #270: 複数の文法が共有する共通部分（api・internal・rt と版の印）。文法によらず、同じ ubnfc なら同じ bytes。
     * 版の印 {@code api/SupportVersion} の指紋は、印以外の共通部分のソースの SHA-256 の先頭 16 桁。
     */
    public static Map<String, String> supportSources(String supportPackage) throws IOException {
        for (String part : supportPackage.split("\\.", -1)) Validation.identifier(part);
        var cached = SUPPORT_CACHE.get(supportPackage);
        if (cached != null) return cached;
        var files = supportFiles(supportPackage, true, true, true, true, true);
        String prefix = supportPackage.replace('.', '/') + "/";
        // 上位集合は token adapter の部品も含むので、Java 21 の switch パターンを使う箇所を、同じ意味の Java 17 の書き方
        // にする（生成物の最低 Java は 17、D-081）。文法ごとの共通部分（既定）の bytes は変えない。
        String adapter = supportPackage + ".api.TokenAdapter.";
        files.computeIfPresent(prefix + "internal/Session.java", (name, session) -> replacedOnce(session,
            "        int length = switch (result) {\n            case " + adapter + "Match match -> match.length();\n"
                + "            case " + adapter + "Mismatch mismatch -> mismatch.offset();\n            case null, default -> -1;\n        };\n",
            "        int length = result instanceof " + adapter + "Match match ? match.length()\n"
                + "            : result instanceof " + adapter + "Mismatch mismatch ? mismatch.offset() : -1;\n"));
        java.security.MessageDigest digest;
        try { digest = java.security.MessageDigest.getInstance("SHA-256"); }
        catch (java.security.NoSuchAlgorithmException e) { throw new IllegalStateException(e); }
        for (var file : files.entrySet()) {
            digest.update(file.getKey().substring(prefix.length()).getBytes(StandardCharsets.UTF_8)); digest.update((byte) 0);
            digest.update(file.getValue().getBytes(StandardCharsets.UTF_8)); digest.update((byte) 0);
        }
        String fingerprint = java.util.HexFormat.of().formatHex(digest.digest()).substring(0, 16);
        files.put(prefix + SUPPORT_VERSION_FILE, resource("/templates/api/SupportVersion.java")
            .replace("generated.", supportPackage + ".").replace("__FINGERPRINT__", fingerprint));
        var result = java.util.Collections.unmodifiableMap(files);
        SUPPORT_CACHE.put(supportPackage, result);
        return result;
    }
    /** 共通部分の指紋（{@link #supportSources} の版の印と同じ値）。 */
    public static String supportFingerprint(String supportPackage) throws IOException {
        String mark = supportSources(supportPackage).get(supportPackage.replace('.', '/') + "/" + SUPPORT_VERSION_FILE);
        var matcher = java.util.regex.Pattern.compile("FINGERPRINT = \"([0-9a-f]{16})\"").matcher(mark);
        if (!matcher.find()) throw new IllegalStateException("SupportVersion template");
        return matcher.group(1);
    }
    public void write(Path output) throws IOException {
        Map<String, String> sources = sources();
        if (sharedSupport) {
            // #270: 共通部分は複数の文法の生成で何度も書かれる。既にあるものが違う bytes なら、別の版の ubnfc の
            // 共通部分なので、何も書かずに止める（黙って混ぜない）。同じ bytes なら書き直さない。
            String prefix = support.replace('.', '/') + "/";
            var differing = new ArrayList<String>();
            for (var file : sources.entrySet()) {
                if (!file.getKey().startsWith(prefix) || !isSupportFile(file.getKey().substring(prefix.length()))) continue;
                Path path = output.resolve(file.getKey());
                if (Files.isRegularFile(path) && !Files.readString(path, StandardCharsets.UTF_8).equals(file.getValue())) differing.add(file.getKey());
            }
            if (!differing.isEmpty()) {
                Path mark = output.resolve(prefix + SUPPORT_VERSION_FILE);
                String existing = "印なし（#270 より前の ubnfc か、手で書き換えたもの）";
                if (Files.isRegularFile(mark)) {
                    var matcher = java.util.regex.Pattern.compile("FINGERPRINT = \"([0-9a-f]+)\"").matcher(Files.readString(mark, StandardCharsets.UTF_8));
                    if (matcher.find()) existing = matcher.group(1);
                }
                throw new IOException("共通部分 " + support + " が、別の版の ubnfc で生成されたものと混ざります（既にある版の印: " + existing
                    + "、この ubnfc の版の印: " + supportFingerprint(support) + "、違うファイル: " + differing.get(0)
                    + (differing.size() > 1 ? " ほか " + (differing.size() - 1) + " 個" : "")
                    + "）。共通部分の出力先を消してから、同じ版の ubnfc で全部の文法を生成し直してください。何も書いていません。");
            }
            for (var file : sources.entrySet()) {
                Path path = output.resolve(file.getKey());
                if (Files.isRegularFile(path) && Files.readString(path, StandardCharsets.UTF_8).equals(file.getValue())) continue;
                Files.createDirectories(path.getParent()); Files.writeString(path, file.getValue(), StandardCharsets.UTF_8);
            }
            return;
        }
        for (var file : sources.entrySet()) { Path path = output.resolve(file.getKey()); Files.createDirectories(path.getParent()); Files.writeString(path, file.getValue(), StandardCharsets.UTF_8); }
    }
    private static String replacedOnce(String source, String from, String to) {
        if (!source.contains(from)) throw new IllegalStateException("template: " + from);
        return source.replace(from, to);
    }
    private String supportMark() {
        try { return supportFingerprint(support); } catch (IOException e) { throw new java.io.UncheckedIOException(e); }
    }
    private static boolean isSupportFile(String relative) {
        return relative.startsWith("api/") || relative.startsWith("internal/") || relative.startsWith("rt/");
    }
    static String resource(String path) throws IOException {
        try (var stream = JavaEmitter.class.getResourceAsStream(path)) {
            if (stream == null) throw new IOException("Missing bundled template " + path);
            return new String(stream.readAllBytes(), StandardCharsets.UTF_8);
        }
    }
    static String q(String value) {
        if (value == null) return "null";
        // Java source strings: avoid raw control characters and source-level Unicode escapes.
        var out = new StringBuilder("\"");
        for (int i = 0; i < value.length(); i++) {
            char ch = value.charAt(i);
            switch (ch) {
                case '"' -> out.append("\\\""); case '\\' -> out.append("\\\\");
                case '\n' -> out.append("\\n"); case '\r' -> out.append("\\r"); case '\t' -> out.append("\\t");
                case '\b' -> out.append("\\b"); case '\f' -> out.append("\\f");
                default -> { if (ch < 32 || ch == 127) out.append(String.format("\\%03o", (int) ch)); else out.append(ch); }
            }
        }
        return out.append('"').toString();
    }
    private static String strings(List<String> list) { return "new String[]{" + list.stream().map(JavaEmitter::q).collect(Collectors.joining(",")) + "}"; }
    private static String ints(List<Integer> list) { return "new int[]{" + list.stream().map(Object::toString).collect(Collectors.joining(",")) + "}"; }
    /** Hoist a side-effect-free constructor expression into a shared static final field (allocated once per class, not per call). */
    private String constant(String type, String expression) {
        return constants.computeIfAbsent(type + " " + expression, key -> "K" + constants.size());
    }
    private String kStrings(List<String> list) { return constant("String[]", strings(list)); }
    private String label(String text) { return constant("Label", "Label.of(" + q(text) + ")"); }
    private String kLabels(List<String> list) { return constant("Label[]", "new Label[]{" + list.stream().map(t -> "Label.of(" + q(t) + ")").collect(Collectors.joining(",")) + "}"); }
    private String method(String id) { return "e" + exprIds.get(id); }
    private String call(String id) { return parser + "::" + method(id); }
    /** 規則の名前（診断の {@code deepestRule} と同じ、記号の名前）。 */
    private String ruleName(String id) {
        if (symbolNames == null) {
            symbolNames = new HashMap<>();
            for (Symbol symbol : ir.semantics().symbols()) symbolNames.putIfAbsent(symbol.id(), symbol.name());
        }
        return symbolNames.getOrDefault(id, id);
    }
    private Map<String, String> symbolNames;
    private String calls(List<String> ids) { return constant("Call[]", "new Call[]{" + ids.stream().map(this::call).collect(Collectors.joining(",")) + "}"); }
    private String ruleMethod(String id) {
        String name = ir.semantics().symbols().stream().filter(s -> s.id().equals(id)).map(Symbol::name).findFirst().orElse("Rule" + ruleIds.get(id));
        return "parse" + name.replaceAll("[^A-Za-z0-9_]", "_") + "_" + ruleIds.get(id);
    }
    private boolean root(AstType type) { return type.kind().equals("transparentUnion") && type.name().equals(ast); }
    /** Injective escaping: java -> java_, java_ -> java__, etc. */
    private static String name(String value) { return value.matches("(?:java|javax|org|util)_*") ? value + "_" : value; }
    private String named(String value) { return name(value).equals(value) ? "" : "@" + support + ".api.SourceName(" + q(value) + ") "; }
    private String typeName(String id) {
        AstType type = types.get(id);
        if (root(type)) return ast;
        return (type.enclosingTypeId() == null ? ast : typeName(type.enclosingTypeId())) + "." + name(type.name());
    }
    private Set<String> parents(AstType type) {
        var parents = new LinkedHashSet<>(type.implements_());
        for (AstType union : types.values()) if (union.kind().equals("transparentUnion") && union.variants().stream().anyMatch(v -> v.variant().equals(type.id()))) parents.add(union.id());
        return parents;
    }
    private static boolean integerCapture(ValueType value) {
        return value.kind().equals("number") && "int32Exact".equals(value.java_());
    }
    private String javaType(ValueType value, boolean boxed) {
        return switch (value.kind()) {
            case "text" -> "java.lang.String";
            case "number" -> integerCapture(value) ? (boxed ? "java.lang.Integer" : "int") : "java.lang.String";
            case "node" -> typeName(value.typeId()); case "null" -> "java.lang.Object";
            case "optional" -> "java.util.Optional<" + javaType(value.element(), true) + ">";
            case "list" -> "java.util.List<" + javaType(value.element(), true) + ">";
            case "mixed" -> { var members = value.members().stream().filter(v -> !v.kind().equals("null")).toList(); yield members.size() == 1 ? javaType(members.getFirst(), true) : "java.lang.Object"; }
            default -> throw new IllegalArgumentException(value.kind());
        };
    }
    /** #174: nested の @typeof の比較キーを読む式（{@code Session.typeofKey}）。 */
    private String typeofKey(Capture capture) {
        String shape = switch (capture.valueType().kind()) {
            case "optional" -> "Session.TYPEOF_OPTIONAL";
            case "list" -> "Session.TYPEOF_LIST";
            case "number" -> "Session.TYPEOF_INTEGER";
            case "node" -> "Session.TYPEOF_NODE";
            case "mixed" -> "Session.TYPEOF_MIXED";
            default -> "Session.TYPEOF_TEXT";
        };
        return "s.typeofKey(r, " + q(capture.siteId()) + ", " + shape + ", n -> build(n, s))";
    }
    private static boolean nested(ValueType value) { return org.unlaxer.ubnfc.java.ir.NestedBoundaries.nested(value); }
    /** #172 / #173: nested の値の Java 型。mixed の葉は AST の {@code NestedValue}。 */
    private String nestedType(ValueType value) {
        return switch (value.kind()) {
            case "optional" -> "java.util.Optional<" + nestedType(value.element()) + ">";
            case "list" -> "java.util.List<" + nestedType(value.element()) + ">";
            case "mixed" -> pkg + "." + ast + ".NestedValue";
            default -> javaType(value, true);
        };
    }
    /** #173: nested の葉に mixed を持つ field があるか（AST に {@code NestedValue} を生成する）。 */
    private boolean nestedMixed() {
        return types.values().stream().flatMap(t -> t.fields() == null ? java.util.stream.Stream.<AstField>empty() : t.fields().stream())
            .anyMatch(f -> nested(f.valueType()) && org.unlaxer.ubnfc.java.ir.NestedBoundaries.leaf(f.valueType()).kind().equals("mixed"));
    }
    private String fieldType(AstField field) {
        // #172: nested の値の形は container 全体を持ち、外側の container が cardinality と一致する。
        if (nested(field.valueType()) && !field.cardinality().equals("scalar")) return nestedType(field.valueType());
        String type = javaType(field.valueType(), !field.cardinality().equals("scalar"));
        return switch (field.cardinality()) { case "optional" -> "java.util.Optional<" + type + ">"; case "list" -> "java.util.List<" + type + ">"; default -> type; };
    }
    /** Keep original names, reserving them before assigning suffixes to collisions. */
    private Map<String, String> enumNames(AstType type) {
        var reserved = type.variants().stream().map(AstTypeVariantsItem::javaName).collect(Collectors.toSet());
        var used = new LinkedHashSet<String>(); var result = new LinkedHashMap<String, String>();
        for (var variant : type.variants()) {
            String base = variant.javaName(), candidate = base; int suffix = 2;
            while (used.contains(candidate)) {
                do { candidate = base + "_" + suffix++; } while (reserved.contains(candidate));
            }
            used.add(candidate); result.put(variant.literal(), candidate);
        }
        return result;
    }
    private String astSource() {
        var out = new StringBuilder("package " + pkg + ";\n\npublic sealed interface " + ast);
        var direct = types.values().stream().filter(t -> !root(t) && (parents(t).isEmpty() || parents(t).stream().anyMatch(p -> root(types.get(p))))).map(t -> typeName(t.id())).toList();
        if (direct.isEmpty()) direct = List.of(ast + ".Text");
        out.append(" permits ").append(String.join(", ", direct)).append(" {\n");
        if (types.isEmpty()) out.append("    record Text(java.lang.String value) implements ").append(ast).append(" {}\n");
        for (AstType type : types.values()) if (!root(type) && (type.enclosingTypeId() == null || root(types.get(type.enclosingTypeId())))) astType(out, type, "    ");
        for (var common : ir.semantics().commonFields()) if (root(types.get(common.interfaceTypeId()))) out.append("    ").append(fieldType(common.field())).append(' ').append(name(common.field().name())).append("();\n");
        // #173: nested の mixed の葉（text・i32・mapped node / enum の和）。canonical JSON は中身の値。
        if (nestedMixed()) out.append("    /** {@code @nestedCaptures} の mixed の葉（#173）。 */\n")
            .append("    sealed interface NestedValue extends ").append(support).append(".api.Json.Wrapped {\n")
            .append("        record TextValue(java.lang.String value) implements NestedValue {}\n")
            .append("        record IntegerValue(java.lang.Integer value) implements NestedValue {}\n")
            .append("        record NodeValue(java.lang.Object value) implements NestedValue {}\n")
            .append("    }\n");
        return out.append("}\n").toString();
    }
    private void astType(StringBuilder out, AstType type, String indent) {
        Set<String> parents = parents(type);
        String supers = parents.isEmpty() ? ast : parents.stream().map(this::typeName).collect(Collectors.joining(", "));
        out.append(indent).append(named(type.name()));
        switch (type.kind()) {
            case "record" -> {
                out.append("record ").append(name(type.name())).append('(').append(type.fields().stream().map(f -> named(f.name()) + fieldType(f) + " " + name(f.name())).collect(Collectors.joining(", ")))
                    .append(") implements ").append(supers).append(" {\n");
                if (type.fields().stream().anyMatch(f -> f.cardinality().equals("list") || f.cardinality().equals("optional"))) {
                    out.append(indent).append("    public ").append(name(type.name())).append(" {\n");
                    for (var f : type.fields()) {
                        if (f.cardinality().equals("list")) out.append(indent).append("        ").append(name(f.name())).append(" = java.util.List.copyOf(").append(name(f.name())).append(");\n");
                        if (f.cardinality().equals("optional")) out.append(indent).append("        java.util.Objects.requireNonNull(").append(name(f.name())).append(");\n");
                    }
                    out.append(indent).append("    }\n");
                }
            }
            case "transparentUnion" -> {
                out.append("sealed interface ").append(name(type.name())).append(" extends ").append(supers).append(" permits ")
                    .append(type.variants().stream().map(v -> typeName(v.variant())).collect(Collectors.joining(", "))).append(" {\n");
                for (var common : ir.semantics().commonFields()) if (common.interfaceTypeId().equals(type.id())) out.append(indent).append("    ").append(fieldType(common.field())).append(' ').append(name(common.field().name())).append("();\n");
            }
            case "enum" -> {
                var names = enumNames(type);
                var declarations = type.variants().stream().map(v -> {
                    String javaName = names.get(v.literal());
                    return v.variant().equals(v.javaName()) ? javaName
                        : "@" + support + ".api.SourceName(" + q(v.variant()) + ") " + javaName;
                }).toList();
                out.append("enum ").append(name(type.name())).append(" implements ").append(supers).append(" { ")
                    .append(String.join(", ", declarations)).append(";\n")
                    .append(indent).append("    public static ").append(name(type.name())).append(" fromText(java.lang.String text) {\n")
                    .append(indent).append("        return switch (text) {\n");
                for (var variant : names.entrySet()) out.append(indent).append("            case ").append(q(variant.getKey())).append(" -> ").append(variant.getValue()).append(";\n");
                out.append(indent).append("            default -> throw new java.lang.IllegalArgumentException(").append(q("Unknown " + type.name() + ": ")).append(" + text);\n")
                    .append(indent).append("        };\n").append(indent).append("    }\n");
            }
            default -> throw new IllegalArgumentException(type.kind());
        }
        for (AstType child : types.values()) if (type.id().equals(child.enclosingTypeId())) astType(out, child, indent + "    ");
        out.append(indent).append("}\n");
    }
    private String evalMethod(AstType type) {
        return "eval" + typeName(type.id()).substring(ast.length() + 1).replace(".", "");
    }
    /** #230: literal（文字列）と節点のどちらにもなる operand。 */
    private static boolean literalOperand(AstType type, String field) {
        return type.fields().stream().anyMatch(f -> f.name().equals(field) && f.valueType().kind().equals("mixed")
            && f.valueType().members().stream().anyMatch(v -> v.kind().equals("text")));
    }
    private String evaluatorSource() {
        var out = new StringBuilder("package " + pkg + ";\n\npublic abstract class " + grammar + "Evaluator<T> {\n");
        out.append("    private DebugStrategy debugStrategy = DebugStrategy.NOOP;\n")
            .append("    public void setDebugStrategy(DebugStrategy strategy) { debugStrategy = java.util.Objects.requireNonNull(strategy); }\n")
            .append("    public T eval(").append(ast).append(" node) {\n")
            .append("        debugStrategy.onEnter(node); T result = evalInternal(node); debugStrategy.onExit(node, result); return result;\n    }\n")
            .append("    private T evalInternal(").append(ast).append(" node) {\n");
        // D-081: generated Java compiles with --release 17, so the dispatch is an ordered instanceof
        // chain instead of an exhaustive sealed pattern switch (Java 21).
        if (types.isEmpty()) out.append("        if (node instanceof ").append(ast).append(".Text n) return evalText(n);\n");
        for (AstType type : types.values()) if (!type.kind().equals("transparentUnion"))
            out.append("        if (node instanceof ").append(typeName(type.id())).append(" n) return ").append(evalMethod(type)).append("(n);\n");
        out.append("        throw new IllegalStateException(\"unhandled node: \" + node);\n    }\n");
        if (types.isEmpty()) out.append("    protected abstract T evalText(").append(ast).append(".Text node);\n");
        boolean binary = false, variable = false, literalOperand = false;
        for (AstType type : types.values()) {
            if (root(type)) continue;
            Eval eval = rules.values().stream().filter(r -> type.id().equals(r.mappingTypeId()) && r.eval() != null)
                .map(Rule::eval).findFirst().orElse(null);
            String kind = eval != null && eval.strategy().equals("auto") ? eval.kind() : "manual";
            String signature = "T " + evalMethod(type) + "(" + typeName(type.id()) + " node)";
            String body;
            if (type.kind().equals("transparentUnion")) body = "return evalInternal(node);";
            else switch (kind) {
                case "binary_arithmetic" -> {
                    binary = true;
                    String left = literalOperand(type, "left") ? "evalOperand" : "eval", right = literalOperand(type, "right") ? "evalOperand" : "eval";
                    literalOperand |= !left.equals("eval") || !right.equals("eval");
                    body = "if (node.left() == null && node.right().isEmpty() && node.op().size() == 1) return evalLeaf(node.op().get(0));\n"
                        + "        if (node.left() != null && node.op().isEmpty() && node.right().isEmpty()) return " + left + "(node.left());\n"
                        + "        T current = " + left + "(node.left());\n"
                        + "        for (int i = 0; i < Math.min(node.op().size(), node.right().size()); i++) current = applyBinary(node.op().get(i), current, " + right + "(node.right().get(i)));\n"
                        + "        return current;";
                }
                case "variable_ref" -> {
                    variable = true; String prefix = (String) eval.params().getOrDefault("strip_prefix", "");
                    body = "String name = node.name();\n"
                        + (prefix.isEmpty() ? "" : "        if (name != null && name.startsWith(" + q(prefix) + ")) name = name.substring(" + prefix.length() + ");\n")
                        + "        return resolveVariable(name);";
                }
                case "conditional" -> body = "Object condition = eval(node.condition());\n"
                    + "        boolean truth = Boolean.TRUE.equals(condition) || \"true\".equalsIgnoreCase(String.valueOf(condition));\n"
                    + "        return truth ? eval(node.thenExpr()) : eval(node.elseExpr());";
                case "passthrough" -> body = "Object value = node.value();\n        if (value instanceof " + ast + " child) return eval(child);\n        return (T) value;";
                case "literal" -> body = "return (T) (Object) node.value();";
                default -> { out.append("    protected abstract ").append(signature).append(";\n"); continue; }
            }
            if (kind.equals("literal") || kind.equals("passthrough")) out.append("    @SuppressWarnings(\"unchecked\")\n");
            out.append("    protected ").append(signature).append(" {\n        ").append(body).append("\n    }\n");
        }
        if (binary) out.append("    protected abstract T evalLeaf(String literal);\n    protected abstract T applyBinary(String op, T left, T right);\n");
        if (literalOperand) out.append("    private T evalOperand(Object value) { return value instanceof ").append(ast).append(" node ? eval(node) : evalLeaf((String) value); }\n");
        if (variable) out.append("    protected abstract T resolveVariable(String name);\n");
        return out.append("    public interface DebugStrategy {\n        void onEnter(").append(ast).append(" node);\n        void onExit(").append(ast).append(" node, Object result);\n")
            .append("        DebugStrategy NOOP = new DebugStrategy() {\n            public void onEnter(").append(ast).append(" node) {}\n            public void onExit(").append(ast).append(" node, Object result) {}\n        };\n    }\n")
            .append("    public static class StepCounterStrategy implements DebugStrategy {\n        private int step;\n        private final java.util.function.BiConsumer<Integer, ").append(ast).append("> onStep;\n")
            .append("        public StepCounterStrategy(java.util.function.BiConsumer<Integer, ").append(ast).append("> onStep) { this.onStep = onStep; }\n")
            .append("        public void onEnter(").append(ast).append(" node) { onStep.accept(step++, node); }\n        public void onExit(").append(ast).append(" node, Object result) {}\n    }\n}\n").toString();
    }
    /** #183: 生成した文法の provider（入口の表と境界規則の束縛は生成時に固定する）。 */
    /** #184: {@code Embedded.Registry} の ADAPTER の口（Rust の {@code shared_calls_adapter.rs} と同じ契約）。 */
    private static final String SHARED_ADAPTER = """
            /**
             * custom ADAPTER の provider（{@code TokenAdapter.Parser}）から呼ぶ。成功は消費した長さの token（値は末尾の
             * trivia を除く）、失敗は子の診断の位置の Mismatch になる。親の token は子の木を持たない不透明な token。
             */
            public TokenAdapter.Result parse(TokenAdapter.Context context, Language language) {
                int start = context.position();
                var outcome = call(context.source(), start, language);
                if (outcome instanceof Failure failure)
                    return new TokenAdapter.Mismatch(Math.max(0, failure.offset() - start), "shared language call");
                var call = (Call) outcome;
                if (call.valueEnd() == call.span().end()) return new TokenAdapter.Match(call.span().end() - start);
                return new TokenAdapter.Trimmed(call.span().end() - start, call.valueEnd() - start);
            }
    """;
    private String embeddedEntry(org.unlaxer.ubnfc.java.ir.Embeddings.Embedding e) {
        var entries = e.entries().stream().map(JavaEmitter::q).collect(Collectors.joining(", "));
        var bindings = e.bindings().stream().map(b -> {
            var values = new java.util.ArrayList<String>(List.of(b.ruleId(), b.siteId()));
            values.addAll(b.language());
            return "List.of(" + values.stream().map(JavaEmitter::q).collect(Collectors.joining(", ")) + ")";
        }).collect(Collectors.joining(", "));
        return "    /** #183: この文法の bounded 子文法 provider。 */\n"
            + "    public static Embedded.Provider embeddedGrammar() {\n"
            + "        return new Embedded.Provider(" + q(e.grammar()) + ", List.of(" + entries + "), List.of(" + bindings + "),\n"
            + "            (entry, text) -> parseEntry(" + q(e.grammar()) + ", entry, text, new ParseOptions(false, true, true, true, Map.of(), ParseOptions.DEFAULT_MAX_DEPTH, true, false)),\n"
            // #184: shared-input 呼出しの prefix 解析（AST を作り、入力の残りを許す）。
            + "            (entry, text) -> parseEntry(" + q(e.grammar()) + ", entry, text, new ParseOptions(true, false, true, true, Map.of(), ParseOptions.DEFAULT_MAX_DEPTH, true, true, false, true)));\n"
            + "    }\n";
    }
    private String parserSource() {
        String defaultEntry = ir.semantics().symbols().stream().filter(s -> s.id().equals(ir.entry().ruleId())).findFirst().orElseThrow().name();
        // #179: 述語の文法は registry（名前 → callback、null は無し）を解析の各段へ渡す。
        String pd = semanticPredicates ? ", Map<String, Session.PredicateCallback> predicates" : "", pa = semanticPredicates ? ", predicates" : "";
        // #189: 候補 snapshot の要求（null は通常の解析）。
        if (mapped != null) { pd += ", Mapped mapped"; pa += ", mapped"; }
        String none = (semanticPredicates ? ", null" : "") + (mapped != null ? ", null" : "");
        var out = new StringBuilder("package " + pkg + ";\nimport java.util.List;\nimport java.util.Map;\nimport java.util.Optional;\nimport java.util.regex.Pattern;\nimport " + support + ".api.*;\nimport " + support + ".internal.AstEvent;" + (ll1.enabled() ? "\nimport " + support + ".internal.Ll1Machine;" : "") + "\nimport " + support + ".internal.Session;\nimport " + support + ".internal.Session.*;\n\npublic final class " + parser + " {\n    private " + parser + "() {}\n");
        // #270: 共有する共通部分の版の印を、パーサーの読み込み時に照合する（別の版の共通部分と混ざったら、ここで止まる）。
        if (sharedSupport) out.append("    static { SupportVersion.require(").append(q(supportMark())).append(", ").append(q(pkg + "." + parser)).append("); }\n");
        if (ir.semantics().lexing().stream().anyMatch(GrammarIr.LexingProfile::tokens)) out.append("    public static ParseResult<").append(ast).append("> parseWithLexing(CharSequence source, ParseOptions.LexingMode mode) { return parse(source, ParseOptions.DEFAULT.withLexingMode(mode).withLexemes(true)); }\n");
        out.append("    public static ParseResult<").append(ast).append("> parse(CharSequence source) { return parse(source, ParseOptions.DEFAULT); }\n")
            .append("    public static ParseResult<").append(ast).append("> parse(CharSequence source, ParseOptions options) {\n")
            .append("        return parseEntry(").append(q(grammar)).append(", ").append(q(defaultEntry)).append(", source, options);\n    }\n")
            .append("    public static ParseResult<").append(ast).append("> parseEntry(String grammar, String entry, CharSequence source, ParseOptions options) {\n")
            .append("        return parseEntryInternal(grammar, entry, source, options, false").append(none).append(");\n    }\n")
            .append("    public static ParseResult<").append(ast).append("> parseEntryRollback(String grammar, String entry, CharSequence source, ParseOptions options) {\n")
            .append("        return parseEntryInternal(grammar, entry, source, options, true").append(none).append(");\n    }\n")
            // #269: カーソルの位置で書いている規則と capture。
            .append("    public static List<ParseResult.CursorContext> cursorContexts(CharSequence source, int cursorCp) {\n")
            .append("        return cursorContexts(").append(q(grammar)).append(", ").append(q(defaultEntry)).append(", source, cursorCp, ParseOptions.DEFAULT);\n    }\n")
            .append("    public static List<ParseResult.CursorContext> cursorContexts(String grammar, String entry, CharSequence source, int cursorCp, ParseOptions options) {\n")
            .append("        return ParseResult.CursorContext.at(source, cursorCp, head -> parseEntry(grammar, entry, head, ParseResult.CursorContext.options(options)));\n    }\n")
            .append(semanticPredicates ? predicateEntries() : "")
            .append(mapped == null ? "" : mapped.entries(grammar, defaultEntry, ast, semanticPredicates))
            .append(embedding.map(this::embeddedEntry).orElse(""))
            .append(emitEditorCst ? editorCstEntry() : "")
            // issue #35 / D-070: 既定呼出しは呼出し元 Thread の既定 -Xss のまま解析する。
            // Session.parse が DepthLimit ではなく StackOverflowError を捕まえた（＝maxDepth
            // にはまだ達していない）ときだけ、maxDepth から見積もった十分な stack を持つ
            // 専用 Thread で 1 度だけ解析し直す（Rust 版 crates/ubnfc-rust の native stack
            // 番兵エスカレーションと同じ契約。docs/reports/2026-09-24-runtime-limits.md）。
            .append("    private static ParseResult<").append(ast).append("> parseEntryInternal(String grammar, String entry, CharSequence source, ParseOptions options, boolean rollback").append(pd).append(") {\n")
            .append("        boolean[] stackFlag = new boolean[1];\n")
            .append("        ParseResult<").append(ast).append("> result = parseEntryAttempt(grammar, entry, source, options, rollback, stackFlag").append(pa).append(");\n")
            // issue #35 / D-070: extern scanner はエスカレーション先 Thread へ安全に渡せない
            // 保証が無い（任意の実装が状態を持ち得る）ので、scanner を伴う呼出しは対象外にする
            // （Rust 版 crates/ubnfc-rust の parse_with_scanner と同じ既知の制約）。
            .append("        if (result.ok() || !stackFlag[0] || !options.scanners().isEmpty()) return result;\n")
            .append("        return parseEntryEscalated(grammar, entry, source, options, rollback").append(pa).append(");\n    }\n")
            .append("    private static ParseResult<").append(ast).append("> parseEntryEscalated(String grammar, String entry, CharSequence source, ParseOptions options, boolean rollback").append(pd).append(") {\n")
            .append("        long stackBytes = Session.escalatedStackBytes(options.maxDepth());\n")
            .append("        var box = new java.util.concurrent.atomic.AtomicReference<ParseResult<").append(ast).append(">>();\n")
            .append("        var error = new java.util.concurrent.atomic.AtomicReference<Throwable>();\n")
            .append("        Thread thread = new Thread(null, () -> {\n")
            .append("            try { box.set(parseEntryAttempt(grammar, entry, source, options, rollback, new boolean[1]").append(pa).append(")); }\n")
            .append("            catch (Throwable t) { error.set(t); }\n")
            .append("        }, \"ubnfc-parse-escalated\", stackBytes);\n")
            .append("        thread.start();\n")
            .append("        try { thread.join(); } catch (InterruptedException e) { Thread.currentThread().interrupt(); throw new RuntimeException(e); }\n")
            .append("        Throwable failure = error.get();\n")
            .append("        if (failure instanceof RuntimeException re) throw re;\n")
            .append("        if (failure instanceof Error er) throw er;\n")
            .append("        if (failure != null) throw new RuntimeException(failure);\n")
            .append("        return box.get();\n    }\n")
            .append("    private static ParseResult<").append(ast).append("> parseEntryAttempt(String grammar, String entry, CharSequence source, ParseOptions options, boolean rollback, boolean[] stackFlag").append(pd).append(") {\n")
            .append("        Call entryPoint = switch (grammar) {\n");
        Set<String> hidden = hiddenEntries();
        for (var unit : ir.grammarUnits()) {
            var symbols = ir.semantics().symbols().stream().filter(s -> s.grammarId().equals(unit.id()) && rules.containsKey(s.id())).toList();
            if (symbols.isEmpty()) {
                out.append("            case ").append(q(unit.name())).append(" -> throw new IllegalArgumentException(\"Grammar has no parser entry\");\n");
                continue;
            }
            String rootId = rootId(unit);
            // D-081: `case null` in a switch is Java 21; test the null entry before the switch.
            out.append("            case ").append(q(unit.name())).append(" -> {\n");
            if (rootId != null) out.append("                if (entry == null) yield ").append(entryCall(rootId)).append(";\n");
            else out.append("                if (entry == null) throw new IllegalArgumentException(\"Grammar has no unique root\");\n");
            out.append("                yield switch (entry) {\n");
            for (var symbol : symbols) out.append("                    case ").append(q(symbol.name())).append(" -> ").append(entryCall(symbol.id())).append(";\n");
            out.append("                    default -> throw new IllegalArgumentException(\"Unsupported entry: \" + entry);\n                };\n            }\n");
        }
        out.append("            default -> throw new IllegalArgumentException(\"Unsupported grammar: \" + grammar);\n        };\n")
            .append("        var s = new Session(source, options, ").append(kStrings(rules.keySet().stream().map(id -> ir.semantics().symbols().stream().filter(t -> t.id().equals(id)).map(Symbol::name).findFirst().orElse(id)).toList())).append(", ").append(twoMode()).append(", ").append(plainRecognition()).append(");\n")
            .append(semanticPredicates ? "        s.predicates = predicates;\n" : "")
            .append(mapped == null ? "" : "        s.snapshot = mapped != null;\n")
            // D-080: rollback の結果は再解析されずに fast session の到達位置（reached）を診断位置として返すので、
            // 走査（reached を更新しない）を切って参照経路と同じ位置を返す。
            .append(scanning.roots.isEmpty() ? "" : "        if (rollback) s.scan = false;\n")
            .append(ll1.enabled() ? "        if (rollback) s.ll1 = false;\n" : "")
            .append(prepareStream())
            .append("        var f = new Frame(); Match match = s.parse(entryPoint, f);\n")
            .append("        stackFlag[0] = stackFlag[0] || s.stackOverflowTripped;\n")
            .append("        if (rollback) { s.rollback(f); return s.result(f, null, Map.of()); }\n")
            .append("        ParseResult<").append(ast).append("> syntax = s.result(f, match, ").append(catalogs()).append(emitEditorCst ? ", " + kStrings(List.copyOf(rules.keySet())) : "").append(");\n")
            .append("        // D-023: 認識専用の fast path は観測を記録しない。診断を要する結果だけ決定的に再解析する。\n")
            .append("        if (!syntax.ok() && !s.diag) return parseEntryAttempt(grammar, entry, source, options.withDiagnostics(), rollback, stackFlag").append(pa).append(");\n")
            .append(mapped == null ? "" : mapped.collect())
            .append("        if (!syntax.ok() || !options.buildAst()) return syntax;\n")
            .append("        if (match.mappingFailure()) throw s.mapping(match.start(), match.end(), \"Recovered input cannot be mapped\", null);\n")
            .append(hidden.isEmpty() ? "        if (match.nodes().isEmpty()) return syntax;\n"
                : "        if (match.nodes().isEmpty()) {\n            if (hiddenEntry(grammar, entry)) throw s.mapping(match.start(), match.end(), " + q(HIDDEN_ENTRY) + ", null);\n            return syntax;\n        }\n")
            // D-160: 写像の無い入口が 2 つ以上の node を通したら mapping 失敗（D-028 (a)。Classic も
            // 投影が 1 node でなければ失敗する）。先頭だけを採らない。位置は Rust と同じ消費の終わり。
            .append("        if (match.nodes().size() > 1) throw s.mapping(match.end(), match.end(), " + q(MANY_ENTRY_VALUES) + ", null);\n")
            .append("        AstEvent root = match.nodes().get(0);\n")
            .append("        return syntax.withAst((").append(ast).append(") build(root, s), s.spans(), s.valueSpans(root), s.captureBoundaries());\n    }\n");
        if (!hidden.isEmpty()) out.append(hiddenEntry(hidden));
        emitBuild(out);
        for (Rule rule : rules.values()) emitRule(out, rule);
        for (Expr expr : expressions.values()) emitExpr(out, expr);
        if (ll1.enabled()) out.append(ll1.source());
        out.append(scanning.functions());
        for (var constant : constants.entrySet()) {
            int split = constant.getKey().indexOf(' ');
            out.append("    private static final ").append(constant.getKey(), 0, split).append(' ').append(constant.getValue()).append(" = ").append(constant.getKey().substring(split + 1)).append(";\n");
        }
        return out.append("}\n").toString();
    }
    /** D-156 の mapping 失敗の本文（Rust は {@code mapping.rs} の {@code HIDDEN_ENTRY}）。 */
    private static final String HIDDEN_ENTRY = "entry AST value is hidden by @skip";
    /** D-160 の mapping 失敗の本文（Rust は {@code templates/finish.rs}）。 */
    private static final String MANY_ENTRY_VALUES = "entry produced more than one AST value";
    /** 入口の規則が {@link #hiddenEntries} に入るか（D-156）。 */
    private String hiddenEntry(Set<String> hidden) {
        var out = new StringBuilder("    private static boolean hiddenEntry(String grammar, String entry) {\n        return switch (grammar) {\n");
        for (var unit : ir.grammarUnits()) {
            var symbols = ir.semantics().symbols().stream().filter(s -> s.grammarId().equals(unit.id()) && hidden.contains(s.id())).toList();
            if (symbols.isEmpty()) continue;
            String root = rootId(unit);
            String names = symbols.stream().map(s -> q(s.name()) + ".equals(entry)").collect(Collectors.joining(" || "));
            out.append("            case ").append(q(unit.name())).append(" -> ").append(root != null && hidden.contains(root) ? "entry == null || " : "").append(names).append(";\n");
        }
        return out.append("            default -> false;\n        };\n    }\n").toString();
    }
    /**
     * 入口から写像された規則を挟まずに届く {@code @skip} 規則が、自分か中の規則の写像を隠している規則（D-156。
     * Rust の {@code Semantics::hidden_entries} と同じ）。入口にすると、構文は成功しても AST の値を得られないことがある。
     */
    private Set<String> hiddenEntries() {
        // @skip 規則は mappingTypeId を持たないので、自分の写像は注釈で見る。
        java.util.function.Predicate<Rule> mapped = r -> r.mappingTypeId() != null
            || r.annotations().stream().anyMatch(a -> a.name().equals("mapping") || a.name().equals("enum"));
        java.util.function.Predicate<Rule> hides = r -> Boolean.TRUE.equals(r.skip()) && reaches(r, mapped, x -> false);
        return rules.values().stream().filter(r -> reaches(r, hides, x -> x.mappingTypeId() != null))
            .map(Rule::symbolId).collect(Collectors.toCollection(java.util.TreeSet::new));
    }
    private boolean reaches(Rule start, java.util.function.Predicate<Rule> found, java.util.function.Predicate<Rule> stop) {
        var seen = new java.util.HashSet<String>();
        var pending = new java.util.ArrayDeque<Rule>(List.of(start));
        while (!pending.isEmpty()) {
            Rule rule = pending.pop();
            if (!seen.add(rule.symbolId()) || stop.test(rule)) continue;
            if (found.test(rule)) return true;
            var ids = new java.util.ArrayDeque<String>(List.of(rule.body()));
            while (!ids.isEmpty()) {
                var node = expressions.get(ids.pop()).node();
                // 先読みの中は値を作らないので辿らない。
                if (node.kind().equals("lookahead") || node.kind().equals("negativeLookahead")) continue;
                if (node.kind().equals("ruleRef")) pending.push(rules.get(node.symbolId()));
                else ids.addAll(org.unlaxer.ubnfc.java.ir.Validation.children(node));
            }
        }
        return false;
    }
    /** 入口の名前を省いたときの規則。一意に決まらなければ null。 */
    private String rootId(GrammarIr.GrammarUnit unit) {
        var roots = ir.semantics().symbols().stream().filter(s -> s.grammarId().equals(unit.id()) && rules.containsKey(s.id())
            && rules.get(s.id()).annotations().stream().anyMatch(a -> a.name().equals("root"))).toList();
        return roots.size() == 1 ? roots.getFirst().id() : roots.isEmpty() && unit.id().equals(ir.entry().grammarId()) ? ir.entry().ruleId() : null;
    }
    /** #179: registry 付きの公開入口と、api の述語を Session の callback に直す変換。 */
    private String predicateEntries() {
        return "    /** 解析前に固定した {@code @predicate} の registry で解析する（#179）。null は未登録（入口で predicate_missing）。 */\n"
            + "    public static ParseResult<" + ast + "> parseEntry(String grammar, String entry, CharSequence source, ParseOptions options, SemanticPredicates predicates) {\n"
            + "        return parseEntryInternal(grammar, entry, source, options, false, callbacks(predicates)" + (mapped != null ? ", null" : "") + ");\n    }\n"
            + "    public static ParseResult<" + ast + "> parseEntryRollback(String grammar, String entry, CharSequence source, ParseOptions options, SemanticPredicates predicates) {\n"
            + "        return parseEntryInternal(grammar, entry, source, options, true, callbacks(predicates)" + (mapped != null ? ", null" : "") + ");\n    }\n"
            + "    private static Map<String, Session.PredicateCallback> callbacks(SemanticPredicates predicates) {\n"
            + "        if (predicates == null) return null;\n"
            + "        var out = new java.util.HashMap<String, Session.PredicateCallback>();\n"
            + "        for (String name : predicates.names()) {\n"
            + "            SemanticPredicates.Predicate predicate = predicates.callback(name);\n"
            + "            out.put(name, (text, start, end) -> predicate.test(new SemanticPredicates.Candidate(text, start, end)));\n"
            + "        }\n"
            + "        return out;\n    }\n";
    }
    /** #186: エディタ用の CST の入口。規則の id・名前・本体の式の表と、再実行してよい文法か（Extern の scanner を持たないか）を渡す。 */
    private String editorCstEntry() {
        var names = ir.semantics().symbols().stream().collect(Collectors.toMap(Symbol::id, Symbol::name, (a, b) -> a));
        String table = rules.values().stream().map(rule -> "new EditorCst.Rule(" + q(rule.symbolId()) + ", " + q(names.getOrDefault(rule.symbolId(), rule.symbolId())) + ", " + q(rule.body()) + ")")
            .collect(Collectors.joining(",\n            "));
        boolean external = tokens.values().stream().anyMatch(token -> token.spec().kind().equals("extern"));
        return "    private static final class EditorRules {\n        static final List<EditorCst.Rule> TABLE = List.of(\n            " + table + ");\n    }\n"
            + "    /** エディタ用の CST（意味規則の入力、#186）。解析に失敗したら、文末に {@code completions} を足して解析し直す。 */\n"
            + "    public static EditorCst parseEditorCst(CharSequence source, List<String> completions) {\n"
            + "        return parseEditorCst(source, completions, EditorCst.Options.DEFAULT, ParseOptions.DEFAULT.withObservations(true, false));\n    }\n"
            + "    /** 同じ。memo・字句入力方式などの解析の方針を {@code base} で選ぶ（観測と入力の終わりの扱いは固定）。 */\n"
            + "    public static EditorCst parseEditorCst(CharSequence source, List<String> completions, EditorCst.Options options, ParseOptions base) {\n"
            + "        ParseOptions observed = EditorCst.observed(base);\n"
            + "        return EditorCst.repair(source.toString(), completions, options, EditorRules.TABLE, " + !external + ", text -> parse(text, observed));\n    }\n";
    }
    private String driverSource() throws IOException {
        String operatorTypes = rules.values().stream().filter(r -> r.operator() != null && recipes.containsKey(r.symbolId()))
            .map(r -> typeName(recipes.get(r.symbolId()).resultTypeId()) + ".class")
            .distinct().collect(Collectors.joining(", "));
        String driver = resource("/templates/driver/Driver.java");
        // #179: 述語の文法は `options.predicates`（名前 → host の spec）から registry を作り、callback が見た候補を
        // `predicateCandidates` に出す。spec の意味は consumer の `DriverPredicate.test` が決める（Rust の driver_predicate）。
        driver = driver.replace("/*__PREDICATE_SETUP__*/", !semanticPredicates ? "" : String.join("\n",
                "// #179: `@predicate` の registry。null は registry 無し（入口で predicate_missing）。",
                "        var seen = new ArrayList<Object>();",
                "        generated.api.SemanticPredicates predicates = null;",
                "        Object rawPredicates = options.get(\"predicates\");",
                "        if (rawPredicates instanceof Map<?, ?> rawMap) {",
                "            predicates = generated.api.SemanticPredicates.of();",
                "            for (var predicate : rawMap.entrySet()) {",
                "                if (!(predicate.getValue() instanceof String spec)) throw new IllegalArgumentException(\"invalid predicates\");",
                "                predicates = predicates.with((String) predicate.getKey(), candidate -> {",
                "                    seen.add(List.of(candidate.text(), candidate.start(), candidate.end()));",
                "                    return generated.DriverPredicate.test(spec, candidate);",
                "                });",
                "            }",
                "        } else if (rawPredicates != null) throw new IllegalArgumentException(\"invalid predicates\");"))
            .replace("/*__PREDICATE_ARG__*/", semanticPredicates ? ", predicates" : "")
            .replace("/*__PREDICATE_RESPONSE__*/", semanticPredicates ? "response.put(\"predicateCandidates\", seen);" : "");
        if (mapped != null) driver = mapped.driver(driver, semanticPredicates);
        // 共通部分（api・internal・rt）は support、それ以外は文法の package（#270）。package 名に "generated." を含んでも
        // 置き換え直さないよう、1 回の走査で置き換える。
        return DRIVER_PACKAGE.matcher(driver).replaceAll(m -> java.util.regex.Matcher.quoteReplacement(
                m.group(1) != null ? support + "." + m.group(1) : pkg + "."))
            .replace("__PARSER__", parser).replace("__AST__", ast).replace("__OPERATOR_TYPES__", operatorTypes).replace("__BINDINGS__", bindings()).replace("__EXTERN_CLASSES__", externClasses())
            .replace("__CATALOGS__", catalogMetadata()).replace("__SCOPE_MODES__", scopeModes())
            .replace("__RULE_BODIES__", "Map.ofEntries(" + rules.values().stream()
                .map(r -> "Map.entry(" + q(r.symbolId()) + "," + q(r.body()) + ")").collect(Collectors.joining(",")) + ")")
            .replace("__TOKEN_EXPRESSIONS__", "Set.of(" + ir.semantics().expressions().stream()
                .filter(this::tokenOccurrence)
                .map(e -> q(e.id())).collect(Collectors.joining(",")) + ")");
    }
    private static final java.util.regex.Pattern DRIVER_PACKAGE = java.util.regex.Pattern.compile("generated\\.((?:api|internal|rt)\\.)?");
    private boolean tokenOccurrence(Expr expr) {
        return switch (expr.node().kind()) {
            case "literal", "any" -> true;
            case "tokenRef" -> {
                var spec = tokens.get(expr.node().symbolId()).spec();
                yield !Set.of("eof", "empty", "lookahead", "negativeLookahead").contains(spec.kind())
                    && !"EndOfSource".equals(spec.which());
            }
            default -> false;
        };
    }
    /** D-025: `@catalog` の静的表。規則宣言順、context は初出順、capture 名は重複除去・ソート。 */
    private String catalogMetadata() {
        var rows = new java.util.ArrayList<String>();
        for (Rule rule : rules.values()) {
            var contexts = new java.util.LinkedHashSet<String>();
            for (var catalog : ir.semantics().catalogs())
                if (catalog.ruleId().equals(rule.symbolId())) contexts.add(catalog.context());
            for (String context : contexts) {
                var sites = ir.semantics().catalogs().stream()
                    .filter(c -> c.ruleId().equals(rule.symbolId()) && c.context().equals(context))
                    .map(GrammarIr.Catalog::captureSiteId).toList();
                var names = ir.semantics().captures().stream().filter(c -> sites.contains(c.siteId()))
                    .map(GrammarIr.Capture::name).distinct().sorted().map(JavaEmitter::q).collect(Collectors.joining(", "));
                String name = ir.semantics().symbols().stream().filter(symbol -> symbol.id().equals(rule.symbolId()))
                    .findFirst().orElseThrow().name();
                rows.add("object(\"rule\", " + q(name) + ", \"context\", " + q(context) + ", \"captures\", List.of(" + names + "))");
            }
        }
        return "List.of(" + String.join(", ", rows) + ")";
    }
    /** D-025: 文法が宣言した scope mode（宣言順・重複除去）。 */
    private String scopeModes() {
        return "List.of(" + ir.semantics().scope().effects().stream().map(GrammarIr.ScopeEffect::mode)
            .distinct().map(JavaEmitter::q).collect(Collectors.joining(", ")) + ")";
    }
    private String externClasses() {
        return "Map.ofEntries(" + tokens.values().stream().map(Token::spec)
            .filter(spec -> "extern".equals(spec.kind()))
            .map(spec -> "Map.entry(" + q(spec.logicalId()) + "," + q(spec.originalClassName()) + ")")
            .distinct().collect(Collectors.joining(",")) + ")";
    }
    private String bindings() {
        var counts = new java.util.HashMap<String, Integer>();
        return "Map.ofEntries(" + ir.semantics().captures().stream().map(c -> {
            String rule = ir.semantics().symbols().stream().filter(symbol -> symbol.id().equals(c.ruleId())).findFirst().orElseThrow().name();
            int index = counts.merge(c.ruleId(), 1, Integer::sum) - 1;
            return "Map.entry(" + q(c.siteId()) + "," + q(rule + ":" + index) + ")";
        }).collect(Collectors.joining(",")) + ")";
    }
    private String catalogs() {
        return constant("Map<String,String>", "Map.ofEntries(" + ir.semantics().catalogs().stream().map(c -> "Map.entry(" + q(c.captureSiteId()) + "," + q(c.context()) + ")").collect(Collectors.joining(",")) + ")");
    }
    private void emitRule(StringBuilder out, Rule rule) {
        Recipe recipe = recipes.get(rule.symbolId());
        var memo = ir.plan().memo().entries().stream().filter(e -> e.exprId().equals(rule.body())).findFirst().orElse(null);
        boolean safe = safe(rule.body(), new java.util.HashSet<>());
        boolean success = memo == null ? safe : memo.cacheSuccess(); boolean failure = memo == null ? safe : memo.cacheFailure();
        var scope = ir.semantics().scope().effects().stream().filter(e -> e.ruleId().equals(rule.symbolId())).toList();
        String effects = scope.stream().flatMap(e -> e.events().stream().map(v -> "new Effect(" + q(v.when()) + "," + q(v.action()) + "," + q(v.captureSiteId()) + "," + q(v.name()) + "," + q(e.mode()) + ")")).collect(Collectors.joining(","));
        String fields = recipe == null ? "" : recipe.fields().stream().map(f -> "new Field(" + q(f.field()) + "," + strings(f.siteIds()) + "," + q(f.conversion()) + "," + q(f.cardinality()) + ")").collect(Collectors.joining(","));
        out.append("    private static Match ").append(ruleMethod(rule.symbolId())).append("(Session s, Frame f) {\n        return s.rule(f, ").append(ruleIds.get(rule.symbolId())).append(", ").append(exprIds.size() + ruleIds.get(rule.symbolId())).append(", ").append(success).append(", ").append(failure)
            .append(", ").append(goalBody(rule, namedBody(rule))).append(", ").append(q(recipe == null ? null : recipe.id())).append(", ").append(q(recipe == null || recipe.leafFallback() == null ? null : recipe.leafFallback().typeId())).append(", ").append(q(recipe == null ? null : recipe.kind()))
            .append(", ").append(constant("Fields", fields.isEmpty() ? "Fields.NONE" : "new Fields(" + fields + ")")).append(", ").append(constant("Effect[]", "new Effect[]{" + effects + "}")).append(", ").append(rule.skip()).append(", ")
            .append(kLabels(ir.semantics().recovery().stream().filter(r -> r.ruleId().equals(rule.symbolId())).flatMap(r -> r.resolvedSyncPatterns().stream()).distinct().map(hint -> "'" + hint + "'").toList())).append(", ").append(rightAssociativeSpan(rule)).append(", ").append(kLabels(diagnosticPlan.rule(rule.symbolId()))).append(");\n    }\n");
        Recovery recovery = entryRecovery(rule.symbolId());
        if (recovery != null) out.append("    private static Match ").append(ruleMethod(rule.symbolId())).append("$entry(Session s, Frame f) {\n        ")
            .append(recoveryCall(recovery, parser + "::" + ruleMethod(rule.symbolId()))).append("\n    }\n");
    }
    /** #180: 名前述語の規則は、本体の成功後に capture の名前を引く（Rust emit.rs の name_predicate と同じ）。 */
    private String namedBody(Rule rule) {
        String predicate = semanticPredicate(rule);
        if (predicate != null)
            // #179: 本体の成功後に候補で述語を呼ぶ（Rust emit.rs の semantic_predicate と同じ）。
            return "((Call) (s0, f0) -> s0.semanticPredicate(f0, " + call(rule.body()) + ", " + q(predicate) + ", " + (returnedLookaheads(rule.body()) != null) + "))";
        var annotation = namePredicate(rule);
        if (annotation == null) return call(rule.body());
        var arguments = annotation.arguments();
        String id = (String) arguments.get("snapshot"), version = (String) arguments.get("version"), name = (String) arguments.get("name"),
            kind = (String) arguments.get("kind");
        int requirement = 0;
        for (String[] r : nameRequirements()) { if (r[0].equals(id)) break; requirement++; }
        var sites = ir.semantics().captures().stream()
            .filter(c -> c.ruleId().equals(rule.symbolId()) && c.name().equals(name) && !c.skip()).map(Capture::siteId).toList();
        int code = kind.equals("type") ? 0 : kind.equals("value") ? 1 : 2;
        return "((Call) (s0, f0) -> s0.namePredicate(f0, " + call(rule.body()) + ", " + kStrings(sites) + ", " + requirement + ", " + code + ", "
            + q(kind + " name in snapshot " + id + "@" + version) + "))";
    }
    // `@rightAssoc` の span 補正は「rule 固有の trivia 方針がある」ときだけ掛ける。
    // 規則に同居する trivia 注釈が無い（＝ grammar 既定の trivia しかない）場合、旧実装の
    // 右再帰ノードは末尾 trivia を含む消費範囲をそのまま持つ
    // （unlaxer-dsl RightAssociativeMappingRuntimeTest: " 2 ^ 3 ^ 2 " で [5,11] / [9,11]）。
    // 規則局所の trivia があるときだけ significant end に切り替える
    // （rule-trivia/corpus.json:14 RightScoped: [11,12]）。Rust emit.rs と同一条件。
    private static boolean rightAssociativeSpan(Rule rule) {
        boolean rightAssoc = rule.annotations().stream().anyMatch(a -> a.name().equals("rightAssoc"));
        boolean localTrivia = rule.annotations().stream().anyMatch(a ->
            a.name().equals("interleave") || a.name().equals("whitespace") || a.name().equals("comment"));
        return rightAssoc && localTrivia;
    }
    private Set<String> scopeSiteIds;
    /** scope 効果が読む capture site（site が null の効果は出現表を読まない）。 */
    private Set<String> scopeSites() {
        if (scopeSiteIds == null) scopeSiteIds = ir.semantics().scope().effects().stream()
            .flatMap(e -> e.events().stream()).map(GrammarIr.ScopeEffectEventsItem::captureSiteId)
            .filter(java.util.Objects::nonNull).collect(Collectors.toSet());
        return scopeSiteIds;
    }
    /**
     * D-056: 認識専用の二段構えを許す文法か。@recover は RecoveryEvent と Recipe marker を
     * 認識結果にも載せるので対象外。scope 効果が反復下（quantified）の capture site を読む
     * 文法も、出現表を落とすと scope 観測が変わるので対象外にする。
     */
    private boolean twoMode() {
        if (!ir.semantics().recovery().isEmpty()) return false;
        var scoped = scopeSites();
        if (scoped.isEmpty()) return true;
        return expressions.values().stream().noneMatch(e ->
            Set.of("repeat", "optional", "separated").contains(e.node().kind())
                && e.captureSiteIds().stream().anyMatch(scoped::contains));
    }
    /**
     * D-075: 認識専用経路（{@code tree=false}）の成功値が情報を持たなくてよい文法か。
     * その経路で {@code Match} の区間・text・出現列を読むのは {@code Session.applyEffects}
     * （scope 効果）と {@code Session.wrap} の scoped site だけで、どちらも {@code @scope} 効果が
     * 1 つも無ければ存在しない（{@link #scopeSites} が空なら {@code capture} の包みは
     * {@code bypassCapture} で飛ぶ）。@mapping の field を読むのは AST 経路だけである。
     */
    private boolean plainRecognition() { return ir.semantics().scope().effects().isEmpty() && !namePredicates; }
    private Set<String> nameSiteIds;
    /**
     * #180: {@code @namePredicate} が本体の成功後に読む capture site。認識専用経路でも局所出現を残すので、
     * scope 効果の site と同じく包みを飛ばさない（Rust は event から読む）。
     */
    private Set<String> nameSites() {
        if (nameSiteIds == null) {
            var sites = new java.util.HashSet<String>();
            for (Rule rule : rules.values()) {
                String name = namePredicate(rule) == null ? null : (String) namePredicate(rule).arguments().get("name");
                if (name == null) continue;
                ir.semantics().captures().stream()
                    .filter(c -> c.ruleId().equals(rule.symbolId()) && c.name().equals(name) && !c.skip())
                    .forEach(c -> sites.add(c.siteId()));
            }
            nameSiteIds = sites;
        }
        return nameSiteIds;
    }
    /** #179: 規則の {@code @predicate} の名前。 */
    private static String semanticPredicate(Rule rule) {
        return rule.annotations().stream().filter(a -> a.name().equals("predicate")).map(a -> (String) a.arguments().get("name")).findFirst().orElse(null);
    }
    /** #179: 規則の宣言順で重複を除いた述語名（入口で登録を確かめる順。Rust predicates::requirements と同じ）。 */
    private List<String> predicateRequirements() {
        var out = new ArrayList<String>();
        for (Rule rule : rules.values()) {
            String name = semanticPredicate(rule);
            if (name != null && !out.contains(name)) out.add(name);
        }
        return out;
    }
    /**
     * #179: 述語の規則本体の choice の、候補ごとの先読み token の UTF-16 長（先読みでない候補は -1）。先読みの候補が
     * 無ければ null（Rust emit.rs の returned_lookaheads と同じ。Classic は choice が返した token を候補にする）。
     */
    private int[] returnedLookaheads(String choiceId) {
        if (rules.values().stream().noneMatch(r -> r.body().equals(choiceId) && semanticPredicate(r) != null)) return null;
        Expr expr = expressions.get(choiceId);
        if (!expr.node().kind().equals("choice")) return null;
        var alternatives = expr.node().alternatives();
        int[] lengths = new int[alternatives.size()];
        boolean any = false;
        for (int i = 0; i < lengths.length; i++) {
            var node = expressions.get(alternatives.get(i)).node();
            var spec = node.kind().equals("tokenRef") ? tokens.get(node.symbolId()).spec() : null;
            lengths[i] = spec != null && spec.kind().equals("lookahead") ? spec.pattern().length() : -1;
            any |= lengths[i] >= 0;
        }
        return any ? lengths : null;
    }
    /**
     * D-164（#248）: owned capture の子が消費せずに成功したとき、値を先読みした原文（matched の範囲）にするか。
     * Classic は子が返した結果の root の原文を値にするので、CAPTURE の引数そのもの・括弧なしの choice の候補・本体が
     * 括弧なしの choice の規則の参照をたどって正の LOOKAHEAD token に届くときだけ真。連接（規則本体の単一要素を
     * 含む）・群・Optional・反復・回復・{@code @f}・LABEL・CATCH・入れ子の CAPTURE は偽（Rust expressions.rs の
     * owned_result_span と同じ）。
     */
    private boolean ownedResultSpan(String child) {
        return ownedResultSpan(child, true, new HashSet<>());
    }
    private boolean ownedResultSpan(String id, boolean top, Set<String> seen) {
        Expr expr = expressions.get(id);
        if (!expr.captureSiteIds().isEmpty()) return false;
        ExprNode n = expr.node();
        return switch (n.kind()) {
            case "seq" -> top && n.items().size() == 1 && ownedResultSpan(n.items().get(0), false, seen);
            case "choice" -> n.alternatives().stream().anyMatch(a -> ownedResultSpan(a, false, seen));
            case "tokenRef" -> tokens.containsKey(n.symbolId()) && tokens.get(n.symbolId()).spec().kind().equals("lookahead");
            case "ruleRef" -> {
                if (ir.semantics().recovery().stream().anyMatch(r -> r.applicationSites().contains(id))) yield false;
                String body = rules.get(n.symbolId()).body();
                yield expressions.get(body).node().kind().equals("choice") && seen.add(body) && ownedResultSpan(body, false, seen);
            }
            default -> false;
        };
    }
    private static GrammarIr.Annotation namePredicate(Rule rule) {
        return rule.annotations().stream().filter(a -> a.name().equals("namePredicate")).findFirst().orElse(null);
    }
    /** #180: 文法の名前 snapshot の requirement（{id, version}、規則の宣言順の初出順）。 */
    private List<String[]> nameRequirements() {
        var out = new ArrayList<String[]>();
        for (Rule rule : rules.values()) {
            var annotation = namePredicate(rule);
            if (annotation == null) continue;
            String id = (String) annotation.arguments().get("snapshot"), version = (String) annotation.arguments().get("version");
            if (out.stream().noneMatch(r -> r[0].equals(id))) out.add(new String[]{id, version});
        }
        return out;
    }
    private boolean safe(String id, Set<String> visited) {
        if (!visited.add(id)) return true;
        Expr expr = expressions.get(id);
        if (expr.node().kind().equals("tokenRef")) { var token = tokens.get(expr.node().symbolId()); return token.memoSafety().success() && token.memoSafety().failure(); }
        if (expr.node().kind().equals("ruleRef")) return safe(rules.get(expr.node().symbolId()).body(), visited);
        return Validation.children(expr.node()).stream().allMatch(c -> safe(c, visited));
    }
    private void emitExpr(StringBuilder out, Expr expr) {
        String method = method(expr.id());
        out.append("    private static Match ").append(method).append("(Session s, Frame f) {\n");
        String terminal = diagnosticPlan.terminal(expr.id());
        // #269: 終端は、書いた規則と自身の capture も渡す。capture を持つほかの式は、終端を頼んだ解析でだけ文脈を積む。
        String ownCapture = expr.captureSiteIds().isEmpty() ? null : captures.get(expr.captureSiteIds().get(0)).name();
        if (terminal != null) out.append("        if (s.terminals) return s.terminal(f, ").append(q(terminal)).append(", ").append(q(ruleName(expr.ruleId())))
            .append(", ").append(ownCapture == null ? "null" : q(ownCapture)).append(", ").append(call(expr.id())).append(");\n");
        else if (ownCapture != null) out.append("        if (s.frames()) return s.frame(f, ").append(q(ruleName(expr.ruleId()))).append(", ").append(q(ownCapture))
            .append(", ").append(call(expr.id())).append(");\n");
        var memo = ir.plan().memo().entries().stream().filter(e -> e.exprId().equals(expr.id())).findFirst().orElse(null);
        // A rule body is memoized by Session.rule with the same key and flags; wrapping it again only doubles the table.
        boolean ruleBody = rules.values().stream().anyMatch(r -> r.body().equals(expr.id()));
        if (memo != null && (memo.cacheSuccess() || memo.cacheFailure()) && !ruleBody) {
            out.append("        return s.expression(f, ").append(exprIds.get(expr.id())).append(", ").append(memo.cacheSuccess()).append(", ").append(memo.cacheFailure())
                .append(", ").append(parser).append("::").append(method).append("Body);\n    }\n")
                .append("    private static Match ").append(method).append("Body(Session s, Frame f) {\n");
        }
        if (!(expr.node().kind().equals("repeat") && Integer.valueOf(0).equals(expr.node().max())) && expr.execution().entryFlag().equals("setFalse")) out.append("        f.reset = false;\n");
        // 認識専用経路（Match 木も診断も作らない）で capture の包みが恒等になる式は、包みを飛ばして
        // 中身を直に呼ぶ。到達位置の更新だけ同じ位置で行う（包みの中の progress と同じ）。
        // D-068: AST を作る経路でも、読まれる capture site を 1 つも持たない式は包みが
        // 「意味値の射影」だけになる。射影を生成側の定数に畳んで包みを飛ばす。
        if (treeBypassable(expr))
            out.append("        if (s.bypassWrap) { Match r = f.matched ? ").append(method).append("M(s, f) : ").append(method)
                .append("C(s, f); s.progress(f); ").append(projectTail(expr)).append(" }\n");
        else if (bypassable(expr))
            out.append("        if (s.bypassCapture) { Match r = f.matched ? ").append(method).append("M(s, f) : ").append(method)
                .append("C(s, f); s.progress(f); return r; }\n");
        out.append("        return s.capture(f, f.matched ? ").append(parser).append("::").append(method).append("M : ").append(parser).append("::").append(method).append("C, ")
            .append(capArgs(expr)).append(");\n    }\n");
        String body = expression(expr);
        // #172: nested capture の境界の式は、成功時に境界の木を局所出現として残す（Session.nest）。
        Integer nestKind = nestedKinds.get(expr.id());
        String inner = nestKind == null ? "" : "Nest";
        if (nestKind != null) for (String mode : List.of("C", "M")) out.append("    private static Match ").append(method).append(mode)
            .append("(Session s, Frame f) {\n        return s.nest(f, ").append(nestKind).append(", ").append(parser).append("::").append(method).append(mode).append(inner).append(");\n    }\n");
        // D-080: 走査は consumed mode（C）だけ。matchOnly mode（M）は参照経路のまま。
        for (String mode : List.of("C", "M")) out.append("    private static Match ").append(method).append(mode).append(inner).append("(Session s, Frame f) {\n        ")
            .append(mode.equals("C") ? scanning.fastPath(expr.id()) + ll1.fastPath(expr.id()) : "").append(body).append("\n    }\n");
    }
    /**
     * 意味形の種類。D-163: text の反復・省略の site で、項目の式がそれ自体省略・反復なら
     * {@code textOptionalItems}（空の一致の項目は出現が無いのと同じで値にしない。Rust の
     * {@code mapping.rs::optional_occurrence}）。
     */
    private String textKind(Expr expr) {
        String kind = semanticShapes.of(expr.id()).kind();
        if (!kind.equals("text")) return kind;
        var node = expr.node();
        String item = switch (node.kind()) {
            case "repeat", "optional" -> node.child();
            case "separated" -> node.element();
            default -> null;
        };
        // 1 要素の連接（反復の lower の helper）はたどる。群は空でも出現になるので、たどらない。
        while (item != null) {
            var n = expressions.get(item).node();
            if (n.kind().equals("seq") && n.items().size() == 1) item = n.items().get(0);
            else return Set.of("repeat", "optional", "separated").contains(n.kind()) ? "textOptionalItems" : kind;
        }
        return kind;
    }
    /** {@code Session.capture} / {@code Session.Cap} が共有する 12 引数（site 表・span 規則・意味形・失敗 hint）。 */
    private String capArgs(Expr expr) {
        var sites = expr.captureSiteIds().stream().map(captures::get).toList();
        return kStrings(expr.captureSiteIds()) + ", " + kStrings(sites.stream().map(Capture::name).toList()) + ", " + kStrings(sites.stream().map(Capture::spanRule).toList())
            + ", " + constant("boolean[]", "new boolean[]{" + sites.stream().map(c -> c.skip().toString()).collect(Collectors.joining(",")) + "}")
            + ", " + constant("boolean[]", "new boolean[]{" + sites.stream().map(c -> Boolean.toString(scopeSites().contains(c.siteId()) || nameSites().contains(c.siteId()))).collect(Collectors.joining(",")) + "}")
            + ", " + q(expr.ruleId()) + ", " + q(expr.id())
            + ", " + Set.of("repeat", "optional", "separated").contains(expr.node().kind())
            + ", " + Set.of("literal", "tokenRef", "any", "eof", "empty", "replay").contains(expr.node().kind())
            + ", " + q(sites.stream().anyMatch(c -> nested(c.valueType())) ? "nested" : textAlternatives.contains(expr.id()) ? "textAlternative" : textKind(expr))
            + ", " + unfolded(expr)
            + ", " + kLabels(diagnosticPlan.expression(expr.id()));
    }
    /**
     * mixed の意味値を一致範囲の字句 1 つに畳まない式（{@code Session.capture} の {@code semanticMany}）。
     * 値が列の式と、D-168 の値の境界でない連接・群（{@link #valueBoundaries}）。
     */
    private boolean unfolded(Expr expr) {
        String kind = expr.node().kind();
        return semanticShapes.of(expr.id()).many() || expr.id().contains("/lower/separated/")
            || (kind.equals("seq") || kind.equals("group")) && !valueBoundaries.contains(expr.id());
    }
    /**
     * #164: custom ADAPTER の文法で AST field の site を持つ式。field が投影・生成 source を拾ったかを
     * {@code Session.capture} が調べるので、認識専用経路でも包みを飛ばさない（Rust の noninput_guard と同じ条件）。
     */
    private boolean noninputGuard(Expr expr) {
        return customAdapters && expr.captureSiteIds().stream().map(captures::get).anyMatch(c -> !c.skip());
    }
    /** 認識専用経路（{@code Session.bypassCapture}）で capture の包みが恒等になる式か（D-059）。 */
    private boolean bypassable(Expr expr) {
        if (noninputGuard(expr)) return false;
        return expr.captureSiteIds().stream().map(captures::get)
            .noneMatch(c -> scopeSites().contains(c.siteId()) || nameSites().contains(c.siteId()));
    }
    /**
     * D-068: 公開出現表を要求しない AST 経路（{@code Session.bypassWrap}）で、capture の包みが
     * 「意味値の射影」だけになる式か。出現を 1 件も残さなくてよい条件は
     * 「この式が持つ capture site を、@mapping の field も scope 効果も読まない」こと。
     * 反復下の site は包みが項目ごとの Match を組み直すので、site を持つ反復は対象外にする。
     */
    private boolean treeBypassable(Expr expr) {
        if (noninputGuard(expr)) return false;
        var sites = expr.captureSiteIds();
        if (!sites.isEmpty() && Set.of("repeat", "optional", "separated").contains(expr.node().kind())) return false;
        return sites.stream().map(captures::get).noneMatch(c -> readSites().contains(c.siteId()) && (!c.skip() || scopeSites().contains(c.siteId())));
    }
    /** {@link #treeBypassable} の式が包みの代わりに行う射影（{@code Session.project}）。 */
    private String projectTail(Expr expr) {
        var shape = semanticShapes.of(expr.id());
        boolean many = unfolded(expr);
        // 認識専用経路（tree=false）では射影そのものが無いので、呼出しを出さずに畳む。
        if (textAlternatives.contains(expr.id())) return "return s.tree ? s.textAlternative(r) : r;";
        return shape.kind().equals("text") ? "return r;"
            : "return s.tree ? s.project(r, " + (shape.kind().equals("mixed") && !many) + ") : r;";
    }
    private Set<String> readSiteIds;
    /**
     * 実行時に capture 出現を読む site。@mapping の recipe field（{@code Session.rule} が
     * 局所出現から field 値を集める）と scope 効果（{@code Session.applyEffects}）の 2 つだけが読む。
     * {@code sameRuleText} は site ではなく名前で引くので、その mode があれば名前一致も読む側に数える。
     */
    private Set<String> readSites() {
        if (readSiteIds == null) {
            var read = new java.util.HashSet<>(scopeSites());
            read.addAll(nameSites());
            for (Recipe recipe : recipes.values()) for (var field : recipe.fields()) read.addAll(field.siteIds());
            // #174: nested の @typeof は private capture（mapping params に無い capture）も読む。
            for (var constraint : ir.semantics().typeofConstraints())
                if ("nestedOuterType".equals(constraint.comparisonKind())) { read.add(constraint.ownCapture()); read.add(constraint.referencedCapture()); }
            var byName = ir.semantics().scope().effects().stream().filter(e -> "sameRuleText".equals(e.mode()))
                .flatMap(e -> e.events().stream()).map(GrammarIr.ScopeEffectEventsItem::name)
                .filter(java.util.Objects::nonNull).collect(Collectors.toSet());
            if (!byName.isEmpty()) captures.values().stream().filter(c -> byName.contains(c.name())).forEach(c -> read.add(c.siteId()));
            readSiteIds = read;
        }
        return readSiteIds;
    }
    /** The label a primitive expression registers on failure (shared with Prediction). */
    String labelText(Expr expr) {
        ExprNode n = expr.node();
        String label = expr.diagnosticLabel();
        var display = ir.semantics().diagnostics().expectedDisplay().stream().filter(d -> d.exprId().equals(expr.id())).findFirst().orElse(null);
        if (display != null) label = display.java_();
        if (label == null) label = n.kind().equals("literal") ? "'" + n.value() + "'" : n.kind();
        return label;
    }
    private String expression(Expr expr) {
        ExprNode n = expr.node(); String boundary = boundaries(expr.id());
        String label = labelText(expr);
        if (mapped != null && mapped.depth(expr.id()) > 0) return mapped.site(expr.id(), plainExpression(expr, boundary, label));
        return plainExpression(expr, boundary, label);
    }
    private String plainExpression(Expr expr, String boundary, String label) {
        ExprNode n = expr.node();
        return switch (n.kind()) {
            case "seq" -> "return s.sequence(f, " + calls(n.items()) + ", " + boundary + ");";
            case "ownedCapture" -> "return s.ownedCapture(f, " + q(n.name()) + ", " + ownedResultSpan(n.child()) + ", " + call(n.child()) + ");";
            case "captureScope" -> "return s.captureScope(f, " + call(n.child()) + ");";
            case "commit" -> "return s.commit(f, " + call(n.child()) + ", " + q(n.message()) + ");";
            case "label" -> "return s.label(f, " + call(n.child()) + ", " + q(n.label()) + ");";
            case "catch" -> "return s.catchLabels(f, " + call(n.child()) + ", " + call(n.alternative()) + ", new String[] {"
                + String.join(", ", n.labels().stream().map(JavaEmitter::q).toList()) + "});";
            case "replay" -> "return s.replayOwned(f, " + q(n.name()) + ", " + label(label) + ");";
            case "group" -> expr.execution().transaction().equals("delegate") ? "return " + method(n.child()) + "(s, f);" : "return s.sequence(f, " + calls(List.of(n.child())) + ", " + boundary + ");";
            case "optional" -> "return s.optional(f, " + call(n.child()) + ");";
            case "repeat" -> "return s.repeat(f, " + call(n.child()) + ", " + n.min() + ", " + (n.max() == null ? "Integer.MAX_VALUE" : n.max()) + ", " + (n.terminator() == null ? "null" : call(n.terminator())) + ", " + boundary + ");";
            case "separated" -> "return s.separated(f, " + call(n.element()) + ", " + call(n.separator()) + ", " + n.min() + ", " + boundary + ");";
            case "choice" -> choice(expr);
            case "literal" -> streamEnabled(expr) && n.value().isEmpty() ? "return Match.empty(f.position(),f.position());" : streamGuard(expr, label) + (streamEnabled(expr) ? "return s.profileLiteral(f, " : "return s.literal(f, ") + q(n.value()) + ", " + n.caseSensitive() + ", " + Boolean.TRUE.equals(n.wordBoundary()) + ", " + label(label) + ");";
            case "ruleRef" -> {
                String call = parser + "::" + ruleMethod(n.symbolId());
                var recovery = ir.semantics().recovery().stream().filter(r -> r.applicationSites().contains(expr.id())).findFirst().orElse(null);
                yield recovery == null ? "return " + ruleMethod(n.symbolId()) + "(s, f);" : recoveryCall(recovery, call);
            }
            case "tokenRef" -> streamEnabled(expr) && tokens.get(n.symbolId()).spec().kind().equals("empty") ? "return Match.empty(f.position(),f.position());" : streamGuard(expr, diagnosticPlan.tokenLabel(expr.id())) + "return " + token(tokens.get(n.symbolId()).spec(), diagnosticPlan.tokenLabel(expr.id())) + ";";
            case "lookahead", "negativeLookahead" -> "return s.look(f, " + call(n.child()) + ", " + n.kind().equals("negativeLookahead") + ", " + label(label) + ");";
            case "any" -> "return s.any(f, " + label(label) + ");";
            case "eof" -> "return s.eof(f);"; case "empty" -> streamEnabled(expr) ? "return Match.empty(f.position(),f.position());" : "return s.empty(f);";
            case "error" -> "return s.error(" + (expr.execution().transaction().equals("once") ? "f.copy(true)" : "f") + ", " + label(n.message()) + ");";
            default -> throw new IllegalArgumentException(n.kind());
        };
    }
    // D-021 / D-018 recovery-projection 2: @recovery は @root（および直接の entry）にも適用する。
    // IR の applicationSites は rule 参照だけを持つので、entry 用の wrapper で同じ recover を通す。
    private Recovery entryRecovery(String ruleId) {
        return ir.semantics().recovery().stream().filter(r -> r.ruleId().equals(ruleId)).findFirst().orElse(null);
    }
    private String entryCall(String ruleId) {
        String call = parser + "::" + (entryRecovery(ruleId) == null ? ruleMethod(ruleId) : ruleMethod(ruleId) + "$entry");
        if (semanticPredicates)
            // #179: 述語の registry に文法の全 requirement があるかを先に入口で確かめる。
            return "((Call) (s0, f0) -> s0.predicateEntry(f0, " + call + ", " + kStrings(predicateRequirements()) + "))";
        if (!namePredicates) return call;
        // #180: 入口で文法の全 requirement を検証してから本体を解析する（Classic の root name scope）。
        String requirements = constant("String[][]", "new String[][]{" + nameRequirements().stream()
            .map(r -> "{" + q(r[0]) + "," + q(r[1]) + "}").collect(Collectors.joining(",")) + "}");
        return "((Call) (s0, f0) -> s0.nameEntry(f0, " + call + ", " + requirements + "))";
    }
    // design v1 §3.10: mode / 同期集合 / 同期文字列を消費するか / 未検出時の動作は
    // すべて IR が正本。ここで mode を推定し直すと backend ごとに受理が変わる。
    private String recoveryCall(Recovery recovery, String call) {
        List<String> patterns = recovery.resolvedSyncPatterns(); boolean consume = recovery.consumeSync();
        // §3.10: AUTO の FOLLOW が空なら既定の `;`。front は IR に載せて渡すが、
        // 手書き IR でも同じ規則にする。既定文字列は FOLLOW ではないので消費する。
        if (recovery.mode().equals("AUTO") && patterns.isEmpty()) { patterns = List.of(";"); consume = true; }
        return "return s.recover(f, " + call + ", " + q(recovery.ruleId()) + ", " + q(recovery.mode()) + ", "
            + strings(patterns) + ", " + consume + ", " + q(recovery.noSyncAction())
            + ", " + q(recovery.astProjection()) + ", " + q(recovery.recipeId()) + ");";
    }
    private boolean streamEnabled(Expr expr) {
        return ir.semantics().symbols().stream().filter(s -> s.id().equals(expr.ruleId()))
            .anyMatch(s -> ir.semantics().lexing().stream().anyMatch(p -> p.grammarId().equals(s.grammarId())));
    }
    private String streamInventory(int index) {
        var profile = ir.semantics().lexing().get(index);
        return constant("Session.StreamTerminal[]", "new Session.StreamTerminal[]{" + profile.inventory().stream().map(t ->
            "new Session.StreamTerminal(" + q(t.value()) + "," + (t.kind().equals("token") ? lexicalProgram(tokens.get(t.symbolId()).spec().expression()) : "null") + "," + q(t.kind().equals("token") ? ir.semantics().symbols().stream().filter(symbol -> symbol.id().equals(t.symbolId())).findFirst().orElseThrow().name() : t.value()) + ")").collect(Collectors.joining(",")) + "}");
    }
    private String prepareStream() {
        var out = new StringBuilder();
        for (int i = 0; i < ir.semantics().lexing().size(); i++) {
            var profile = ir.semantics().lexing().get(i);
            if (!profile.tokens()) continue;
            var grammar = ir.grammarUnits().stream().filter(g -> g.id().equals(profile.grammarId())).findFirst().orElseThrow();
            var rule = rules.values().stream().filter(r -> ir.semantics().symbols().stream().anyMatch(symbol -> symbol.id().equals(r.symbolId()) && symbol.grammarId().equals(profile.grammarId()))).findFirst();
            if (rule.isPresent()) out.append("        if (grammar.equals(").append(q(grammar.name())).append(")) s.prepareStream(").append(i).append(",").append(streamInventory(i)).append(",").append(delimiters(rule.get().triviaPolicyId())).append(",").append(grammar.rawSettings().whitespace() != null && !Set.of("javaStyle", "none").contains(grammar.rawSettings().whitespace())).append(");\n");
        }
        return out.toString();
    }
    /**
     * 字句 goal（#178、D-147）の実行用の番号。goal は 1 から、その後ろに「goal の無い位置で token mode が
     * 使う基本の集合」（{@code @lexicalContext} のある token stream 文法の inventory）が続く（Rust token_stream.rs と同じ）。
     */
    private final Map<String, Integer> goalRules = new java.util.LinkedHashMap<>(), goalBases = new java.util.LinkedHashMap<>();
    private final List<List<GrammarIr.LexingTerminal>> goalSets = new ArrayList<>();
    private final List<GrammarIr.LexingTerminal> goalTerminals = new ArrayList<>();
    private Set<String> goalReach = Set.of();
    private void prepareGoals() {
        for (var profile : ir.semantics().lexing()) for (var goal : profile.goals()) {
            goalSets.add(goal.terminals()); goalRules.put(goal.ruleId(), goalSets.size());
        }
        for (var profile : ir.semantics().lexing()) if (profile.tokens() && !profile.goals().isEmpty()) {
            goalSets.add(profile.inventory()); goalBases.put(profile.grammarId(), goalSets.size());
        }
        for (var set : goalSets) for (var terminal : set) if (!goalTerminals.contains(terminal)) goalTerminals.add(terminal);
        goalReach = Validation.goalReach(rules, expressions, goalRules.keySet()).stream().map(Rule::symbolId).collect(Collectors.toSet());
    }
    /** goal の集合の表（添字 0 は goal なし）。 */
    private String goalTable() {
        return constant("Session.GoalTerminal[][]", "new Session.GoalTerminal[][]{{}," + goalSets.stream().map(set -> "{" + set.stream().map(t ->
            "new Session.GoalTerminal(" + goalTerminals.indexOf(t) + "," + (t.kind().equals("token") ? "null," + lexicalProgram(tokens.get(t.symbolId()).spec().expression()) : q(t.value()) + ",null") + ")")
            .collect(Collectors.joining(",")) + "}").collect(Collectors.joining(",")) + "}");
    }
    /** 規則の本体の間だけ goal を切り替える包み。goal が無ければそのまま。 */
    private String goalBody(Rule rule, String body) {
        Integer goal = goalRules.get(rule.symbolId());
        return goal == null ? body : "((Call) (s0, f0) -> s0.withLexicalGoal(f0, " + goal + ", " + body + "))";
    }
    /** goal の下で評価され得る literal / 宣言的 token なら、goal から読む文（Rust の goal_site と同じ）。 */
    private String goalGuard(Expr expr, String label) {
        if (goalSets.isEmpty()) return "";
        boolean literal = expr.node().kind().equals("literal");
        if (literal ? expr.node().value().isEmpty() : !tokens.get(expr.node().symbolId()).spec().kind().equals("declarative")) return "";
        var symbol = ir.semantics().symbols().stream().filter(s -> s.id().equals(expr.ruleId())).findFirst().orElseThrow();
        boolean reached = goalReach.contains(expr.ruleId());
        Integer base = goalBases.get(symbol.grammarId());
        if (!reached && base == null) return "";
        String basis = base == null ? "0" : "(s.options.lexingMode().isTokens() ? " + base + " : 0)";
        String goal = !reached ? basis : base == null ? "s.lexicalGoal" : "s.lexicalGoal != 0 ? s.lexicalGoal : " + basis;
        int id = -1;
        for (int i = 0; i < goalTerminals.size(); i++) {
            var t = goalTerminals.get(i);
            if (literal ? t.kind().equals("literal") && t.value().equals(expr.node().value()) : t.kind().equals("token") && t.symbolId().equals(expr.node().symbolId())) id = i;
        }
        String call = "s.goalTerminal(f,goal," + goalTable() + "," + id + "," + !literal + "," + label(label) + ")";
        if (literal && streamEnabled(expr)) call = "s.profileText(" + call + ")";
        return "int goal = " + goal + "; if (goal != 0) return " + call + "; ";
    }
    private String streamGuard(Expr expr, String label) {
        String goal = goalGuard(expr, label);
        if (!goal.isEmpty()) return goal;
        var symbol = ir.semantics().symbols().stream().filter(s -> s.id().equals(expr.ruleId())).findFirst().orElseThrow();
        for (int i = 0; i < ir.semantics().lexing().size(); i++) {
            var profile = ir.semantics().lexing().get(i);
            if (!profile.grammarId().equals(symbol.grammarId())) continue;
            for (int j = 0; j < profile.inventory().size(); j++) {
                var terminal = profile.inventory().get(j);
                boolean same = terminal.kind().equals("literal") && expr.node().kind().equals("literal") && terminal.value().equals(expr.node().value())
                    || terminal.kind().equals("token") && expr.node().kind().equals("tokenRef") && terminal.symbolId().equals(expr.node().symbolId());
                if (!same) continue;
                String inventory = streamInventory(i);
                String call = "s.streamTerminal(f," + i + "," + inventory + "," + delimiters(rules.get(expr.ruleId()).triviaPolicyId()) + "," + j + "," + label(label) + ")";
                if (terminal.kind().equals("literal")) call = "s.profileText(" + call + ")";
                return "if(s.options.lexingMode().isTokens()) return " + call + ";";
            }
        }
        return "";
    }
    private String token(TokenSpec spec, String label) {
        return switch (spec.kind()) {
            case "adapter" -> adapterToken(spec.binding(), label);
            case "declarative" -> support + ".internal.LexicalExpression.parse(s,f,"
                + constant(support + ".internal.LexicalExpression", lexicalProgram(spec.expression())) + "," + label(label) + ")";
            case "builtin" -> "s.builtin(f," + q(spec.which()) + "," + constant("int[]", ints(spec.codePoints())) + "," + label(label) + ")";
            case "until" -> "s.until(f," + q(spec.terminator()) + ")";
            case "lookahead", "negativeLookahead" -> "s.look(f,(ss,ff)->ss.literal(ff," + q(spec.pattern()) + ",true," + label(label) + ")," + spec.kind().equals("negativeLookahead") + "," + label(label) + ")";
            case "negation" -> "s.range(f,0,1114111," + q(spec.excluded()) + "," + label(label) + ")";
            case "charRange" -> "s.range(f," + spec.min() + "," + spec.max() + ",null," + label(label) + ")";
            case "caseInsensitive" -> "s.literal(f," + q(spec.word()) + ",false," + Boolean.TRUE.equals(spec.wordBoundary()) + "," + label(label) + ")";
            case "regex" -> regex(spec, label);
            case "extern" -> "s.external(f," + q(spec.logicalId()) + "," + externIndex(spec.logicalId()) + ")";
            // D-027: 失敗候補の表示名は旧実装のクラス単純名（`WildCardCharacterParser`）。
            // UBNF の綴り `ANY` は表示名ではないので、診断 plan が出す label を使う。
            case "any" -> "s.any(f," + q(label) + ")"; case "eof" -> "s.eof(f)"; case "empty" -> "s.empty(f)";
            default -> throw new IllegalArgumentException(spec.kind());
        };
    }
    private String adapterToken(AdapterBinding binding, String label) {
        if (binding.kind().equals("custom")) {
            return "s.customAdapter(f," + binding.javaClass() + "::parse,"
                + q(binding.failure()) + "," + q(binding.consumes()) + "," + q(label) + ")";
        }
        return switch (binding.builtin()) {
            case "stringLiteral" -> "s.stringAdapter(f," + q(label) + ")";
            case "codeStart" -> "s.fenceAdapter(f,0," + q(label) + ")";
            case "codeEnd" -> "s.fenceAdapter(f,1," + q(label) + ")";
            case "longCodeBlock" -> "s.fenceAdapter(f,2," + q(label) + ")";
            default -> throw new IllegalArgumentException(binding.builtin());
        };
    }
    private final Map<String, Integer> externIndices = new LinkedHashMap<>();
    private String lexicalProgram(GrammarIr.LexicalExpression e) {
        String type = support + ".internal.LexicalExpression";
        return "new " + type + "(" + type + ".Op." + e.op() + "," + q(e.text()) + "," + e.min() + "," + e.max()
            + ",List.of(" + e.children().stream().map(this::lexicalProgram).collect(Collectors.joining(",")) + "))";
    }
    private int externIndex(String logicalId) { return externIndices.computeIfAbsent(logicalId, key -> externIndices.size()); }

    private String regex(TokenSpec spec, String label) {
        if (spec.dfa() != null) {
            var dfa = spec.dfa();
            String transitions = dfa.transitions().stream().flatMap(t -> t.ranges().stream()
                .map(r -> "new int[]{" + t.from() + "," + r.get(0) + "," + r.get(1) + "," + t.to() + "}"))
                .collect(Collectors.joining(","));
            return "s.dfa(f," + dfa.start() + "," + constant("int[]", ints(dfa.accepting())) + "," + constant("int[][]", "new int[][]{" + transitions + "}") + "," + label(label) + ")";
        }
        var token = tokens.values().stream().filter(t -> t.spec() == spec).findFirst().orElseThrow();
        var plan = ir.plan().lexical().stream().filter(p -> p.tokenId().equals(token.symbolId()) && p.dfa() != null).findFirst().orElse(null);
        if (plan != null) {
            String transitions = plan.dfa().states().stream().flatMap(state -> state.transitions().stream()
                .map(t -> "new int[]{" + state.id() + "," + t.range().start() + "," + t.range().end() + "," + t.target() + "}"))
                .collect(Collectors.joining(","));
            return "s.dfa(f," + plan.dfa().startState() + "," + constant("int[]", ints(plan.dfa().states().stream().filter(s -> s.accepting()).map(s -> s.id()).toList()))
                + "," + constant("int[][]", "new int[][]{" + transitions + "}") + "," + label(label) + ")";
        }
        return "s.regex(f," + constant("Pattern", "Pattern.compile(" + q(spec.pattern()) + ")") + "," + label(label) + ")";
    }
    private String boundaries(String id) {
        var policies = Validation.index(ir.semantics().trivia().policies(), TriviaPolicy::id);
        var plan = ir.semantics().trivia().insertionPlan().stream().filter(p -> p.boundary().ownerExprId().equals(id)).toList();
        if (plan.isEmpty()) return "Trivia.NONE";
        ExprNode node = expressions.get(id).node();
        int children = node.kind().equals("seq") ? node.items().size() : 1;
        var afterChild = new String[children]; java.util.Arrays.fill(afterChild, "null");
        var phases = new java.util.HashMap<String, String>();
        for (var p : plan) {
            Boundary b = p.boundary();
            String delimiters = delimiters(p.policyId());
            if (b.at().equals("afterChild")) afterChild[b.childIndex()] = delimiters;
            else if (phases.put(b.at(), delimiters) != null) throw new IllegalStateException("Duplicate trivia boundary " + b.at() + " at " + id);
        }
        boolean anyAfter = java.util.Arrays.stream(afterChild).anyMatch(v -> !v.equals("null"));
        return constant("Trivia", "new Trivia(" + phases.getOrDefault("entry", "null") + "," + phases.getOrDefault("helperEntry", "null") + ","
            + (anyAfter ? constant("Delimiters[]", "new Delimiters[]{" + String.join(",", afterChild) + "}") : "null") + ","
            + phases.getOrDefault("helperExit", "null") + "," + phases.getOrDefault("exit", "null") + ")");
    }
    static boolean usesFirstFilter(MayStart start) {
        return !start.certainty().equals("unknown") && start.includesTrivia() && start.zeroConsumeCondition().equals("never")
            && start.ranges().stream().allMatch(range -> range.end() - range.start() <= 256);
    }
    private String choice(Expr expr) {
        var plan = ir.plan().choices().stream().filter(p -> p.exprId().equals(expr.id())).findFirst().orElse(null);
        // D-129: unique-longest は専用の選択で、候補除外・因数分解をしない。
        if (expr.node().selection().equals("uniqueLongest")) return "return s.uniqueChoice(f," + calls(expr.node().alternatives()) + ");";
        boolean longest = expr.node().selection().equals("longest");
        boolean predict = expr.node().selection().equals("predictive") || plan != null && plan.strategy().equals("predict");
        String eligible = "null";
        if (predict) {
            var analyses = Validation.index(ir.analysis().expressions(), ExprAnalysis::exprId);
            eligible = "new boolean[]{" + expr.node().alternatives().stream().map(id -> {
                MayStart start = analyses.get(id).mayStart();
                if (!usesFirstFilter(start)) return "true";
                var points = new ArrayList<Integer>();
                for (var range : start.ranges()) for (int i = range.start(); i <= range.end(); i++) points.add(i);
                if (start.eof()) points.add(-1);
                if (points.isEmpty()) return "false";
                return "(switch (s.cp(f.reset ? f.c : f.position())) { case " + points.stream().map(Object::toString).collect(Collectors.joining(",")) + " -> true; default -> false; })";
            }).collect(Collectors.joining(",")) + "}";
        }
        // D-162: 入力の終わりでも候補を試す。Classic の PredictiveChoice は外れない候補が無いと全候補を
        // 宣言順に試し、その失敗を診断に残す（何も試さずに失敗すると期待の一部が消える）。
        String guards = "null";
        if (!predict && !longest && prediction.ordered(expr)) {
            var plans = expr.node().alternatives().stream().map(prediction::guard).toList();
            if (plans.stream().anyMatch(java.util.Objects::nonNull))
                guards = constant("Guard[]", "new Guard[]{" + plans.stream().map(this::guard).collect(Collectors.joining(",")) + "}");
        }
        // D-061: 先頭要素を共有する連続候補の左因数分解。候補除外の条件が一致する群だけを作る。
        String groups = "null";
        // #164: custom ADAPTER の文法は、field が投影・生成 source を拾ったかを capture で調べる。
        // 共有要素を付け替える因数分解の経路にはその検査が無いので使わない（最適化のみ。Rust と同じ）。
        // #180: 名前述語の文法も、名前の照会が読む capture site を付け替えないように使わない。
        // #179: 述語の文法も、候補の範囲・呼び出しを変えないように使わない。
        if (!predict && !longest && !customAdapters && !namePredicates && !semanticPredicates && prediction.ordered(expr)) {
            var keys = expr.node().alternatives().stream().map(id -> guardKey(prediction.guard(id))).toList();
            var factored = factoring.plan(expr.node().alternatives(), keys);
            if (!factored.isEmpty()) groups = constant("Group[]", "new Group[]{" + factored.stream()
                .map(g -> group(expr.node().alternatives(), g)).collect(Collectors.joining(",")) + "}");
        }
        String tail = groups.equals("null") ? (guards.equals("null") ? "" : "," + guards) : "," + guards + "," + groups;
        // #179: 述語の規則本体の choice は、選んだ候補が先読み token ならその長さを残す。
        int[] lookaheads = returnedLookaheads(expr.id());
        String alternatives = lookaheads == null ? calls(expr.node().alternatives()) : constant("Call[]", "new Call[]{" + java.util.stream.IntStream.range(0, lookaheads.length)
            .mapToObj(i -> "((Call) (s0, f0) -> { Match r = " + parser + "." + method(expr.node().alternatives().get(i)) + "(s0, f0); if (r != null) s0.returned = " + lookaheads[i] + "; return r; })")
            .collect(Collectors.joining(",")) + "}");
        return exclusiveMiss(expr, plan) + "return s.choice(f," + alternatives + "," + longest + "," + eligible + "," + (predict && (plan == null || plan.fallback().equals("fullChoice"))) + tail + ");";
    }
    /**
     * D-066: front が {@code exclusiveCandidates} を証明した選択（{@code strategy=predict} かつ
     * {@code fallback=none}）で、呼出し位置の文字がどの候補の先頭でもないときに候補を 1 つも呼ばずに
     * 失敗する短絡。Rust backend の {@code expressions.rs::predict_literals} と同じ条件で、
     * 診断モードでは {@code Session#exclusiveReady} が偽になるので従来どおり全候補を走らせる。
     */
    private String exclusiveMiss(Expr expr, ChoicePlan plan) {
        if (plan == null || !plan.strategy().equals("predict") || !plan.fallback().equals("none")) return "";
        if (plan.proof() == null || !plan.proof().kind().equals("exclusiveCandidates")) return "";
        var firsts = new java.util.TreeSet<Integer>();
        for (String id : expr.node().alternatives()) {
            ExprNode alternative = expressions.get(id).node();
            // 証明の内容（単一 code point・case sensitive）を生成時にもう一度確かめる。
            if (!alternative.kind().equals("literal") || !Boolean.TRUE.equals(alternative.caseSensitive())) return "";
            String value = alternative.value();
            if (value == null || value.codePointCount(0, value.length()) != 1) return "";
            if (!firsts.add(value.codePointAt(0))) return "";
        }
        if (firsts.isEmpty()) return "";
        return "if (s.exclusiveReady(f) && switch (s.cp(f.c)) { case "
            + firsts.stream().map(String::valueOf).collect(Collectors.joining(", "))
            + " -> false; default -> true; }) return s.exclusiveFail(f); ";
    }
    /** 候補除外の条件の同一性（群にできるのは条件が一致する候補だけ）。 */
    private static String guardKey(Prediction.Guard guard) {
        if (guard == null) return "";
        var out = new StringBuilder();
        for (int[] range : guard.allowed().items()) out.append(range[0]).append(':').append(range[1]).append(',');
        return out.append('|').append(guard.labels()).append('|').append(guard.triviaPolicyId())
            .append('|').append(guard.suffix()).append('|').append(guard.maxRuleDepth()).toString();
    }
    private String group(List<String> alternatives, Factoring.Group g) {
        Expr first = expressions.get(alternatives.get(g.start()));
        int width = 0;
        for (int k = g.start(); k < g.end(); k++) width = Math.max(width, expressions.get(alternatives.get(k)).node().items().size());
        return "new Group(" + g.start() + "," + g.end() + "," + first.execution().entryFlag().equals("setFalse") + ","
            + boundaries(first.id()) + "," + width + "," + level(alternatives, g, 0, new int[0]) + ")";
    }
    /** 群の 1 段（index {@code depth} の要素を共有し、次の段で分岐する）。 */
    private String level(List<String> alternatives, Factoring.Group g, int depth, int[] evaluated) {
        Expr head = expressions.get(alternatives.get(g.start()));
        int[] next = java.util.Arrays.copyOf(evaluated, depth + 1); next[depth] = g.start();
        String branches = factoring.level(alternatives, g, depth + 1).stream()
            .map(sub -> sub.end() - sub.start() >= 2 ? "new Branch(" + level(alternatives, sub, depth + 1, next) + ")"
                : branch(alternatives, sub.start(), depth + 1, next))
            .collect(Collectors.joining(","));
        return "new Level(" + call(head.node().items().get(depth)) + "," + boundaries(head.id()) + "," + depth + "," + branches + ")";
    }
    /** 単独候補になった枝（残りの要素・出口 trivia・capture の包み・共有要素の付け替え）。 */
    private String branch(List<String> alternatives, int k, int from, int[] evaluated) {
        Expr candidate = expressions.get(alternatives.get(k));
        List<String> items = candidate.node().items();
        var retags = new ArrayList<String>();
        boolean any = false;
        for (int d = 0; d < from; d++) {
            Expr element = expressions.get(items.get(d));
            var site = element.captureSiteIds().stream().map(captures::get).filter(c -> !c.skip() || scopeSites().contains(c.siteId())).findFirst().orElse(null);
            if (evaluated[d] == k || site == null) { retags.add("null"); retags.add("null"); continue; }
            any = true; retags.add(q(site.siteId())); retags.add(q(site.name()));
        }
        return "new Branch(" + calls(items.subList(from, items.size())) + "," + boundaries(candidate.id()) + "," + from + ","
            + constant("Cap", "new Cap(" + capArgs(candidate) + "," + bypassable(candidate) + "," + treeBypassable(candidate) + ")") + ","
            + (any ? constant("String[]", "new String[]{" + String.join(",", retags) + "}") : "null") + ")";
    }
    /** Static replay plan of one excluded alternative; see Prediction. */
    private String guard(Prediction.Guard plan) {
        if (plan == null) return "null";
        var bounds = new ArrayList<Integer>();
        for (int[] range : plan.allowed().items()) { bounds.add(range[0]); bounds.add(range[1]); }
        String labels = "new Label[]{" + plan.labels().stream()
            .map(text -> Prediction.TRIVIA_LABEL.equals(text) ? "null" : "Label.of(" + q(text) + ")").collect(Collectors.joining(",")) + "}";
        String trivia = plan.triviaPolicyId() == null ? "null" : delimiters(plan.triviaPolicyId());
        return constant("Guard", "new Guard(" + constant("int[]", ints(bounds)) + "," + constant("Label[]", labels) + ","
            + trivia + "," + constant("int[]", ints(plan.suffix())) + "," + plan.maxRuleDepth() + ")");
    }
    private String delimiters(String policyId) {
        TriviaPolicy policy = Validation.index(ir.semantics().trivia().policies(), TriviaPolicy::id).get(policyId);
        return constant("Delimiters", "new Delimiters(" + Boolean.TRUE.equals(policy.tokenStream()) + (policy.effectiveDelimiterSet().isEmpty() ? "" : ",") + policy.effectiveDelimiterSet().stream()
            .map(d -> "new Delimiter(" + q(d.kind()) + "," + q(d.open()) + "," + q(d.close()) + "," + ints(d.codePoints()) + "," + (d.expression() == null ? "null" : lexicalProgram(d.expression())) + "," + q(d.label()) + ")").collect(Collectors.joining(",")) + ")");
    }
    private void emitBuild(StringBuilder out) {
        if (recipes.values().stream().noneMatch(r -> r.resultTypeId() != null && !Set.of("transparent", "text", "skip").contains(r.kind()))) {
            out.append("    private static Object build(AstEvent r, Session s) { if (r.id().equals(\"#recovery\")) return null; throw s.mapping(r.start(), r.end(), \"No AST recipe\", null); }\n");
            return;
        }
        // D-079: recipe ごとに 1 つの static method を出し、field の取り出しと変換を直に書く。
        // 以前は s.scalar(r, i, name, v -> ...) に r / s を捕捉する lambda を渡していたので、
        // 1 field ごとに lambda 実体を確保し、Session 側の呼出しは recipe 数ぶんの型を見る
        // megamorphic な interface 呼出しになっていた（inline されない）。
        out.append("    private static Object build(AstEvent r, Session s) {\n        if (s.hasBuilt(r)) return s.built(r);\n        if (r.id().equals(\"#recovery\")) return s.remember(r, null);\n        try {\n        Object node = switch (r.id()) {\n");
        var fallbacks = new LinkedHashMap<String, String>();
        var methods = new StringBuilder();
        int methodIndex = 0;
        for (Recipe recipe : recipes.values()) {
            if (recipe.resultTypeId() == null || Set.of("transparent", "text", "skip").contains(recipe.kind())) continue;
            AstType type = types.get(recipe.resultTypeId());
            String leaf = recipe.leafFallback() == null ? null : fallbacks.computeIfAbsent(
                recipe.leafFallback().typeId(), id -> "leaf" + fallbacks.size());
            out.append("            case ").append(q(recipe.id())).append(" -> ");
            if (type.kind().equals("enum")) {
                out.append("switch (s.source.substring(r.start(), r.end()).strip()) {\n");
                for (var variant : type.variants()) out.append("                case ").append(q(variant.literal())).append(" -> ").append(typeName(type.id())).append('.').append(enumNames(type).get(variant.literal())).append(";\n");
                out.append("                default -> throw s.mapping(r.start(), r.end(), \"Unknown enum literal\", null);\n            };\n");
                continue;
            }
            String method = "b" + methodIndex++;
            out.append(method).append("(r, s);\n");
            int methodStart = methods.length();
            boolean unchecked = false;
            methods.append("    private static Object ").append(method).append("(AstEvent r, Session s) {\n")
                .append("        ValueFields positions = s.valueFields();\n");
            var locals = new LinkedHashMap<String, String>();
            for (AstField field : type.fields()) {
                int n = locals.size();
                String local = "field" + n; locals.put(field.name(), local);
                var mapping = recipe.fields().stream().filter(f -> f.field().equals(field.name())).findFirst().orElseThrow();
                // Session.rule は recipe.fields() の順で値列を詰めるので、添字は生成時に確定する。
                int index = recipe.fields().indexOf(mapping);
                String javaType = fieldType(field);
                String path = q("/fields/" + field.name().replace("~", "~0").replace("/", "~1"));
                if (nested(field.valueType())) {
                    // #172: 境界の木から値を作る（Session.nested）。境界は mapping の順に公開する。
                    String site = mapping.siteIds().isEmpty() ? null : mapping.siteIds().get(0);
                    // #173: 葉の種類（text・i32・node・mixed）と、葉の値を AST の値にする関数。
                    ValueType leafType = org.unlaxer.ubnfc.java.ir.NestedBoundaries.leaf(field.valueType());
                    String nestedValue = pkg + "." + ast + ".NestedValue";
                    String[] kind = switch (leafType.kind()) {
                        case "number" -> integerCapture(leafType) ? new String[]{"Session.LEAF_INTEGER", "null"} : new String[]{"Session.LEAF_TEXT", "null"};
                        case "node" -> new String[]{"Session.LEAF_NODE", "(k, v) -> build((AstEvent) v, s)"};
                        case "mixed" -> new String[]{"Session.LEAF_MIXED", "(k, v) -> switch (k) { case Session.LEAF_TEXT -> new " + nestedValue
                            + ".TextValue((java.lang.String) v); case Session.LEAF_INTEGER -> new " + nestedValue + ".IntegerValue((java.lang.Integer) v); default -> new "
                            + nestedValue + ".NodeValue(build((AstEvent) v, s)); }"};
                        default -> new String[]{"Session.LEAF_TEXT", "null"};
                    };
                    unchecked = true;
                    methods.append("        ").append(javaType).append(' ').append(local).append(" = (").append(nestedType(field.valueType()))
                        .append(") s.nested(s.firstValue(r,").append(index).append("), ").append(q(site)).append(", ")
                        .append(q(captures.get(site).name())).append(", ").append(kind[0]).append(", ").append(kind[1]).append(");\n");
                    continue;
                }
                switch (mapping.cardinality()) {
                    case "scalar" -> methods.append("        AstEvent.Value v").append(n).append(" = s.scalarValue(r,").append(index).append(',').append(q(field.name())).append(");\n")
                        .append("        ").append(javaType).append(' ').append(local).append(" = s.present(")
                        .append(convert(field.valueType(), mapping.conversion(), "v" + n, leaf)).append(", v").append(n).append(");\n")
                        .append("        if (positions != null) s.addValuePosition(positions, ").append(path)
                        .append(", -1, v").append(n).append(", ").append(local).append(");\n");
                    case "optional" -> methods.append("        AstEvent.Value v").append(n).append(" = s.firstValue(r,").append(index).append(");\n")
                        .append("        ").append(javaType).append(' ').append(local).append(" = v").append(n).append(" == null ? java.util.Optional.empty() : java.util.Optional.ofNullable(")
                        .append(convert(field.valueType(), mapping.conversion(), "v" + n, leaf)).append(");\n")
                        .append("        if (positions != null && ").append(local).append(".isPresent()) s.addValuePosition(positions, ").append(path)
                        .append(", -1, v").append(n).append(", ").append(local).append(".get());\n");
                    case "list" -> methods.append("        List<AstEvent.Value> l").append(n).append(" = s.fieldValues(r,").append(index).append(");\n")
                        .append("        Object[] a").append(n).append(" = l").append(n).append(".isEmpty() ? null : new Object[l").append(n).append(".size()]; int k").append(n).append(" = 0;\n")
                        .append("        for (int i = 0, n = l").append(n).append(".size(); i < n; i++) {\n")
                        .append("            AstEvent.Value v = l").append(n).append(".get(i);\n")
                        .append("            Object x = ").append(convert(field.valueType(), mapping.conversion(), "v", leaf)).append(";\n")
                        .append("            if (x != null) {\n")
                        .append("                if (positions != null) s.addValuePosition(positions, ").append(path).append(", k").append(n).append(", v, x);\n")
                        .append("                a").append(n).append("[k").append(n).append("++] = x;\n")
                        .append("            }\n        }\n")
                        .append("        ").append(javaType).append(' ').append(local).append(" = s.listOf(a").append(n).append(", k").append(n).append(");\n");
                    default -> throw new IllegalArgumentException(mapping.cardinality());
                }
            }
            // #174: 公開 field の後に、nested の @typeof の private capture（mapping params に無い nested の
            // capture）を束縛する（Classic と同じ順。境界の木も公開する。値は使わない）。
            var privateSites = new java.util.LinkedHashSet<String>();
            for (var constraint : ir.semantics().typeofConstraints()) {
                if (!"nestedOuterType".equals(constraint.comparisonKind())) continue;
                for (String site : List.of(constraint.ownCapture(), constraint.referencedCapture())) {
                    Capture capture = captures.get(site);
                    if (capture.ruleId().equals(recipe.ruleId()) && nested(capture.valueType()) && !locals.containsKey(capture.name()))
                        privateSites.add(site);
                }
            }
            for (String site : privateSites) {
                Capture capture = captures.get(site);
                ValueType leafType = org.unlaxer.ubnfc.java.ir.NestedBoundaries.leaf(capture.valueType());
                String leafKind = switch (leafType.kind()) {
                    case "number" -> integerCapture(leafType) ? "Session.LEAF_INTEGER" : "Session.LEAF_TEXT";
                    case "node" -> "Session.LEAF_NODE";
                    case "mixed" -> "Session.LEAF_MIXED";
                    default -> "Session.LEAF_TEXT";
                };
                methods.append("        s.nestedPrivate(r, ").append(q(site)).append(", ").append(q(capture.name())).append(", ").append(leafKind)
                    .append(", (k, v) -> k == Session.LEAF_NODE ? build((AstEvent) v, s) : v);\n");
            }
            for (var constraint : ir.semantics().typeofConstraints()) {
                Capture own = captures.get(constraint.ownCapture()), referenced = captures.get(constraint.referencedCapture());
                if (own.ruleId().equals(recipe.ruleId()) && "nestedOuterType".equals(constraint.comparisonKind())) {
                    // #174: nested の所有規則は外側の意味型の浅い比較（private capture も出現から読む）。
                    methods.append("        s.nestedTypeof(").append(q(own.name())).append(", ").append(typeofKey(own)).append(", ")
                        .append(q(referenced.name())).append(", ").append(typeofKey(referenced)).append(");\n");
                    continue;
                }
                if (own.ruleId().equals(recipe.ruleId())) methods.append("        s.typeof(r, ")
                    .append(q(own.name())).append(',').append(locals.get(own.name())).append(',')
                    .append(q(referenced.name())).append(',').append(locals.get(referenced.name())).append(");\n");
            }
            if (unchecked) methods.insert(methodStart, "    @SuppressWarnings(\"unchecked\")\n");
            methods.append("        if (positions != null) s.rememberValueFields(r, positions);\n")
                .append("        return new ").append(typeName(type.id())).append('(')
                .append(String.join(", ", locals.values())).append(");\n    }\n");
        }
        for (String fallback : fallbacks.keySet()) out.append("            case ").append(q("#leaf:" + fallback)).append(" -> new ").append(typeName(fallback)).append("(null, List.of(s.source.substring(r.start(), r.end()).strip()), List.of());\n");
        out.append("            default -> throw s.mapping(r.start(), r.end(), \"Cannot build recipe: \" + r.id(), null);\n        };\n        return s.remember(r, node);\n        } catch (Session.RecoveredNodeMissing missing) { return s.remember(r, null); }\n    }\n");
        out.append(methods);
        // leaf fallback も認識済み capture から直接構築する。捨てられた枝はこの段へ来ない。
        for (var leaf : fallbacks.entrySet()) out.append("    private static Object ").append(leaf.getValue())
            .append("(AstEvent.Value v, Session s) {\n        return s.rememberLeaf(new ").append(typeName(leaf.getKey()))
            .append("(null, List.of(s.source.substring(v.start(), v.end()).strip()), List.of()), v.start(), v.end());\n    }\n");
    }
    private String convert(ValueType type, String conversion, String v, String leaf) {
        String java = javaType(type, true);
        String node = "build(s.node(" + v + ", r), s)";
        if (leaf != null) node = "(s.direct && " + v + ".nodes().isEmpty() ? " + leaf + "(" + v + ", s) : " + node + ")";
        return switch (conversion) {
            case "text" -> "s.text(" + v + ")";
            case "number" -> (integerCapture(type) ? "s.number(" : "s.text(") + v + ")";
            case "node" -> (java.equals("java.lang.Object") ? "" : "(" + java + ") ") + node;
            case "mixed" -> {
                boolean text = type.members().stream().anyMatch(t ->
                    t.kind().equals("text") || (t.kind().equals("number") && !integerCapture(t)));
                boolean number = type.members().stream().anyMatch(JavaEmitter::integerCapture);
                String scalar = text ? "s.text(" + v + ")" : number ? "s.number(" + v + ")" : "null";
                yield (java.equals("java.lang.Object") ? "" : "(" + java + ") ") + "(" + v + ".nodes().isEmpty() ? " + scalar + " : build(s.node(" + v + ", r), s))";
            }
            default -> throw new IllegalArgumentException(conversion);
        };
    }
}
