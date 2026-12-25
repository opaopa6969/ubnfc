package org.unlaxer.ubnfc.java.emit;

import java.io.IOException;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;
import org.unlaxer.ubnfc.java.ir.GrammarIr;
import org.unlaxer.ubnfc.java.ir.GrammarIr.*;

/**
 * 写像された候補の snapshot（#189、D-150）。IR に {@code sourceProjection} があるときだけ、呼出し位置の
 * 記録（{@code Session.site}）と専用の入口（{@code parseMapped*}）を生成する。Rust は {@code mapped.rs}。
 */
final class Mapped {
    private final GrammarIr ir;
    private final SourceProjection projection;
    /** 式の id → 呼出し位置の深さ。 */
    private final Map<String, Integer> depths = new LinkedHashMap<>();

    Mapped(GrammarIr ir) {
        this.ir = ir;
        this.projection = ir.semantics().sourceProjection();
        for (var site : projection.callSites()) depths.put(site.exprId(), site.depth());
    }
    int depth(String expr) { return depths.getOrDefault(expr, 0); }
    /** {@code return <式>;} の式の結果に、呼出し位置の深さを足す。 */
    String site(String expr, String body) {
        if (!body.startsWith("return ") || !body.endsWith(";")) throw new IllegalStateException("call site body: " + body);
        return "return s.site(" + body.substring("return ".length(), body.length() - 1) + ", " + depth(expr) + ");";
    }
    private static String replaced(String source, String from, String to) {
        if (!source.contains(from)) throw new IllegalStateException("template: " + from);
        return source.replace(from, to);
    }
    /** {@code Session} に規則の出現の記録を足す。 */
    static String session(String source, String pkg) throws IOException {
        source = replaced(source, "import " + pkg + ".api.MappingException;\n", "import " + pkg + ".api.MappedTree;\nimport " + pkg + ".api.MappingException;\n");
        source = replaced(source, "    public record Trace(String rule, String expr, int start, int end, List<Trace> children, String token) {}\n",
            "    public record Trace(String rule, String expr, int start, int end, List<Trace> children, String token, int id, int depth, List<AstEvent> nodes) {\n"
                + "        public Trace(String rule, String expr, int start, int end, List<Trace> children, String token) { this(rule, expr, start, end, children, token, 0, 0, List.of()); }\n    }\n");
        source = replaced(source, "        } else {\n            if (diag) {\n                int localFarthest = diagnostics.localFarthest();",
            "            if (snapshot) result = visited(result, id, c, f.c, made);\n"
                + "        } else {\n            if (diag) {\n                int localFarthest = diagnostics.localFarthest();");
        int close = source.lastIndexOf('}');
        return source.substring(0, close) + JavaEmitter.resource("/templates/internal/MappedMethods.java") + source.substring(close);
    }
    /** 専用の入口と、規則の表。 */
    String entries(String grammar, String entry, String ast, boolean predicates) {
        String tree = "MappedTree<" + ast + ">";
        String parameter = predicates ? ", SemanticPredicates predicates" : "", argument = predicates ? ", callbacks(predicates)" : "";
        var out = new StringBuilder();
        out.append("    private static final class Mapped {\n        final MappedTree.Limits limits; ").append(tree).append(" tree;\n        Mapped(MappedTree.Limits limits) { this.limits = limits; }\n    }\n")
            .append("    /** 文法の入口で解析し、写像された候補の snapshot を作る（#189、D-150）。通常の解析の結果は変えない。 */\n")
            .append("    public static ").append(tree).append(" parseMappedTree(CharSequence source").append(parameter).append(") {\n")
            .append("        return parseMappedEntry(").append(JavaEmitter.q(grammar)).append(", ").append(JavaEmitter.q(entry)).append(", source, ParseOptions.DEFAULT, MappedTree.Limits.DEFAULT").append(predicates ? ", predicates" : "").append(");\n    }\n")
            .append("    /** {@code parseEntry} と同じ入口の指定で、候補の snapshot を作る。 */\n")
            .append("    public static ").append(tree).append(" parseMappedEntry(String grammar, String entry, CharSequence source, ParseOptions options, MappedTree.Limits limits").append(parameter).append(") {\n")
            .append("        var mapped = new Mapped(limits);\n")
            .append("        // 候補の深さは式ごとに数えるので、式を畳む経路を使わない（診断を記録する経路が参照経路）。\n")
            .append("        var snapshot = new ParseOptions(true, options.requireFullInput(), false, options.memo(), options.scanners(), options.maxDepth(), false, true, false, false, options.bindings(), options.lexingMode());\n")
            .append("        var result = parseEntryInternal(grammar, entry, source, snapshot, false").append(argument).append(", mapped);\n")
            .append("        if (mapped.tree != null) return mapped.tree;\n")
            .append("        if (!result.ok()) throw new MappedTree.Failure(MappedTree.Stage.PARSE, \"syntax error\", result, null);\n")
            .append("        throw new MappedTree.Failure(MappedTree.Stage.RECOVERY, \"recovered input\", result, null);\n    }\n")
            .append("    private static ").append(tree).append(" mappedTree(Session s, Match match, ParseResult<").append(ast).append("> syntax, MappedTree.Limits limits) {\n")
            .append("        var candidates = new java.util.ArrayList<MappedTree.Candidate<").append(ast).append(">>();\n")
            .append("        for (var visit : s.mapped(match, MAPPED_RULES, limits, syntax)) {\n")
            .append("            var trace = visit.trace(); var rule = visit.rule();\n")
            .append("            try {\n")
            .append("                if (trace.nodes().size() != 1 || !(build(trace.nodes().get(0), s) instanceof ").append(ast).append(" value))\n")
            .append("                    throw new MappedTree.Failure(MappedTree.Stage.MAP, \"candidate \" + rule.id() + \" did not produce one AST value\", syntax, null);\n")
            .append("                candidates.add(new MappedTree.Candidate<>(rule.name() != null ? rule.name() : mappedName(trace.nodes().get(0).id()), rule.id(), visit.depth(), s.span(trace.start(), trace.end()), value));\n")
            .append("            } catch (MappingException error) { throw new MappedTree.Failure(MappedTree.Stage.MAP, error.getMessage(), syntax, error); }\n")
            .append("        }\n        return new MappedTree<>(s.source, candidates, s.spans());\n    }\n")
            .append("    /** 節点を作る recipe の AST の型の単純名。 */\n    private static String mappedName(String recipe) {\n        return switch (recipe) {\n");
        var types = ir.semantics().astTypes().stream().collect(Collectors.toMap(AstType::id, t -> t));
        for (Recipe recipe : ir.semantics().recipes()) {
            if (recipe.resultTypeId() == null || Set.of("transparent", "text", "skip").contains(recipe.kind())) continue;
            String name = types.get(recipe.resultTypeId()).name();
            out.append("            case ").append(JavaEmitter.q(recipe.id())).append(" -> ").append(JavaEmitter.q(name.substring(name.lastIndexOf('.') + 1))).append(";\n");
        }
        out.append("            default -> recipe;\n        };\n    }\n    private static final MappedRule[] MAPPED_RULES = {\n");
        for (Rule rule : ir.semantics().rules()) out.append("        ").append(rule(rule)).append(",\n");
        return out.append("    };\n").toString();
    }
    private String rule(Rule rule) {
        var candidate = projection.candidateRules().stream().filter(c -> c.ruleId().equals(rule.symbolId())).findFirst().orElse(null);
        boolean recovery = ir.semantics().recovery().stream().anyMatch(r -> r.ruleId().equals(rule.symbolId()));
        var expressions = ir.semantics().expressions().stream().filter(e -> e.ruleId().equals(rule.symbolId())).map(Expr::id).collect(Collectors.toSet());
        int sole = projection.callSites().stream().filter(s -> s.soleDepth() != null && expressions.contains(s.exprId()))
            .mapToInt(s -> Math.max(0, s.depth() - s.soleDepth())).findFirst().orElse(0);
        return "new MappedRule(" + JavaEmitter.q(rule.symbolId()) + ", " + (candidate != null) + ", " + rule.skip() + ", " + (recovery ? 1 : 0) + ", " + sole
            + ", " + JavaEmitter.q(candidate == null ? null : candidate.name()) + ")";
    }
    /** 通常の解析の結果が出た所で、要求があれば候補を集める。 */
    String collect() {
        return "        if (mapped != null) {\n"
            + "            if (syntax.ok() && match.recoveries().isEmpty()) mapped.tree = mappedTree(s, match, syntax, mapped.limits);\n"
            + "            return syntax;\n        }\n";
    }
    /** driver に {@code options.mapped} の対応を足す（Rust は {@code mapped_driver.rs}）。 */
    String driver(String source, boolean predicates) throws IOException {
        String argument = predicates ? ", predicates" : "";
        source = replaced(source, "        var prefix = __PARSER__.parseEntry(", "        var mapped = options.containsKey(\"mapped\") ? mapped(() -> __PARSER__.parseMappedEntry(grammar, entry, input, mappedOptions, mappedLimits(options)"
            + argument + "), options) : null;\n        var prefix = __PARSER__.parseEntry(");
        source = replaced(source, "        if (Boolean.TRUE.equals(options.get(\"lexemes\")))", "        var mappedOptions = fullOptions;\n        if (Boolean.TRUE.equals(options.get(\"lexemes\")))");
        source = replaced(source, "        if (value != UNOBSERVED) response.put(\"value\", value);", "        if (mapped != null) {\n            response.put(\"mapped\", mapped.get());\n            if (retained != null) response.put(\"mappedRetained\", retained.get());\n            retained = mapped;\n        }\n        if (value != UNOBSERVED) response.put(\"value\", value);");
        int close = source.lastIndexOf('}');
        return source.substring(0, close) + JavaEmitter.resource("/templates/driver/MappedMethods.java") + source.substring(close);
    }
}
