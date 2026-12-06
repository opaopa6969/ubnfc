package org.unlaxer.ubnfc.java.ir;

import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import org.unlaxer.ubnfc.java.ir.GrammarIr.Capture;
import org.unlaxer.ubnfc.java.ir.GrammarIr.Expr;
import org.unlaxer.ubnfc.java.ir.GrammarIr.ValueType;

/**
 * {@code @nestedCaptures} の capture boundary（#172）。Rust の {@code ubnfc_front::ir::nested} と同じ規則の写し。
 * capture の式から下へ、値の形の container 列に沿って辿る。1 要素の並び・group・{@code CAPTURE} /
 * {@code CAPTURE_SCOPE} / {@code COMMIT} / {@code LABEL} は透過し、optional の container には {@code optional}
 * 式か上限 1 の反復、list には反復が対応する。形の葉に着いた式が value 境界。
 */
public final class NestedBoundaries {
    private NestedBoundaries() {}
    /** 境界の種類（Rust の cell の種類と同じ番号）。 */
    public static final int VALUE = 0, OPTIONAL = 1, LIST = 2;

    /** 値の形が nested か（container を持つか、i32 の整数）。text だけのスカラーは flat と同じ。 */
    public static boolean nested(ValueType value) {
        return value.kind().equals("optional") || value.kind().equals("list")
            || value.kind().equals("number") && "int32".equals(value.rust());
    }
    /** container を外した葉の型。 */
    public static ValueType leaf(ValueType value) {
        while (value.kind().equals("optional") || value.kind().equals("list")) value = value.element();
        return value;
    }
    /** 葉が text か i32 の組で、外側の container が cardinality と一致するか。 */
    public static boolean wellFormed(ValueType value, String cardinality) {
        boolean leafOk = leafOk(leaf(value));
        String outer = value.kind().equals("optional") || value.kind().equals("list") ? value.kind() : "scalar";
        return leafOk && outer.equals(cardinality);
    }
    /** 葉は text・i32 の組・node（mapped / enum）・その和の mixed（#173）。 */
    private static boolean leafOk(ValueType leaf) {
        return switch (leaf.kind()) {
            case "text", "node" -> true;
            case "number" -> "int32Exact".equals(leaf.java_()) && "int32".equals(leaf.rust());
            case "mixed" -> !leaf.members().isEmpty() && leaf.members().stream().allMatch(m -> !m.kind().equals("mixed") && leafOk(m));
            default -> false;
        };
    }
    /** {@code e (sep e)*} に下ろした区切り付き反復の item の式（同じ式 ID の e）。無ければ null。 */
    private static String separatedItem(Map<String, Expr> expressions, GrammarIr.ExprNode node) {
        if (!node.kind().equals("seq") || node.items().size() != 2) return null;
        Expr repeat = expressions.get(node.items().get(1));
        if (repeat == null || !repeat.node().kind().equals("repeat") || repeat.node().min() == null || repeat.node().min() != 0
            || repeat.node().max() != null || repeat.node().terminator() != null) return null;
        Expr pair = expressions.get(repeat.node().child());
        if (pair == null || !pair.node().kind().equals("seq") || pair.node().items().size() != 2) return null;
        return pair.node().items().get(1).equals(node.items().get(0)) ? node.items().get(0) : null;
    }
    /** capture の境界（式 ID → 種類、capture の式から下への前順）。形と式が合わなければ例外。 */
    public static Map<String, Integer> boundaries(Map<String, Expr> expressions, Capture capture) {
        var out = new LinkedHashMap<String, Integer>();
        String id = capture.exprId();
        ValueType type = capture.valueType();
        for (int guard = 0; guard <= expressions.size(); guard++) {
            Expr expr = expressions.get(id);
            if (expr == null) throw new IllegalArgumentException(capture.siteId() + ": missing nested expression " + id);
            var node = expr.node();
            switch (node.kind()) {
                case "seq" -> {
                    if (node.items().size() == 1) { id = node.items().get(0); continue; }
                }
                case "group", "ownedCapture", "captureScope", "commit", "label" -> { id = node.child(); continue; }
                default -> {}
            }
            switch (type.kind()) {
                case "optional" -> {
                    boolean optional = node.kind().equals("optional")
                        || node.kind().equals("repeat") && Integer.valueOf(1).equals(node.max());
                    if (!optional) throw new IllegalArgumentException(capture.siteId() + ": nested container does not match " + id);
                    out.put(id, OPTIONAL); id = node.child(); type = type.element();
                }
                case "list" -> {
                    String item = separatedItem(expressions, node);
                    if (!node.kind().equals("repeat") && item == null) throw new IllegalArgumentException(capture.siteId() + ": nested container does not match " + id);
                    out.put(id, LIST); id = item != null ? item : node.child(); type = type.element();
                }
                case "text", "number", "node", "mixed" -> { out.put(id, VALUE); return out; }
                default -> throw new IllegalArgumentException(capture.siteId() + ": nested leaf must be text or int32");
            }
        }
        throw new IllegalArgumentException(capture.siteId() + ": nested boundaries do not terminate");
    }
    /** mixed の葉（#173）の候補の種類。text・i32・mapped node / enum。選択の候補の印は {@code MARK + 種類}。 */
    public static final int LEAF_TEXT = 0, LEAF_INTEGER = 1, LEAF_NODE = 2, MARK = 3;

    /**
     * mixed の value 境界 {@code exprId} の選択の候補（式 ID → 葉の種類、候補の順）。Rust の
     * {@code ubnfc_front::ir::nested::mixed_alternatives} と同じ規則。境界の式から 1 要素の並び・group・
     * {@code CAPTURE} / {@code CAPTURE_SCOPE} / {@code COMMIT} / {@code LABEL}・写像の無い規則の参照を透過して
     * 選択に着く。各候補も同じく透過し、写像のある規則の参照は node、{@code NumberParser} /
     * {@code DigitParser} の token は i32、ほかは text。
     */
    public static Map<String, Integer> mixedAlternatives(Map<String, Expr> expressions, GrammarIr.Semantics semantics, String exprId) {
        var out = new LinkedHashMap<String, Integer>();
        Expr choice = expressions.get(through(expressions, semantics, exprId));
        if (choice == null || !choice.node().kind().equals("choice")) return out;
        for (String alternative : choice.node().alternatives()) {
            Expr expr = expressions.get(through(expressions, semantics, alternative));
            int kind = LEAF_TEXT;
            if (expr != null && expr.node().kind().equals("ruleRef")) {
                String symbol = expr.node().symbolId();
                if (semantics.rules().stream().anyMatch(r -> r.symbolId().equals(symbol) && r.mappingTypeId() != null && !Boolean.TRUE.equals(r.skip())))
                    kind = LEAF_NODE;
            } else if (expr != null && expr.node().kind().equals("tokenRef")) {
                String symbol = expr.node().symbolId();
                if (semantics.tokens().stream().anyMatch(t -> t.symbolId().equals(symbol) && t.spec().kind().equals("builtin")
                    && ("Number".equals(t.spec().which()) || "Digit".equals(t.spec().which()))))
                    kind = LEAF_INTEGER;
            }
            out.putIfAbsent(alternative, kind);
        }
        return out;
    }
    private static String through(Map<String, Expr> expressions, GrammarIr.Semantics semantics, String id) {
        for (int guard = 0; guard <= expressions.size(); guard++) {
            Expr expr = expressions.get(id);
            if (expr == null) return id;
            var node = expr.node();
            String next = switch (node.kind()) {
                case "seq" -> node.items().size() == 1 ? node.items().get(0) : null;
                case "group", "ownedCapture", "captureScope", "commit", "label" -> node.child();
                case "ruleRef" -> semantics.rules().stream()
                    .filter(r -> r.symbolId().equals(node.symbolId()) && r.mappingTypeId() == null && !Boolean.TRUE.equals(r.skip()))
                    .map(GrammarIr.Rule::body).findFirst().orElse(null);
                default -> null;
            };
            if (next == null || !expressions.containsKey(next)) return id;
            id = next;
        }
        return id;
    }
    /** 全 nested capture の境界（式 ID → 種類）。同じ式が別の種類の境界になる IR は拒否する。 */
    public static Map<String, Integer> all(Map<String, Expr> expressions, List<Capture> captures) {
        var out = new LinkedHashMap<String, Integer>();
        for (Capture capture : captures) {
            if (!nested(capture.valueType())) continue;
            for (var entry : boundaries(expressions, capture).entrySet()) {
                Integer prior = out.putIfAbsent(entry.getKey(), entry.getValue());
                if (prior != null && !prior.equals(entry.getValue()))
                    throw new IllegalArgumentException("conflicting nested boundary: " + entry.getKey());
            }
        }
        return out;
    }
}
