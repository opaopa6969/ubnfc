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
        ValueType leaf = leaf(value);
        boolean leafOk = leaf.kind().equals("text")
            || leaf.kind().equals("number") && "int32Exact".equals(leaf.java_()) && "int32".equals(leaf.rust());
        String outer = value.kind().equals("optional") || value.kind().equals("list") ? value.kind() : "scalar";
        return leafOk && outer.equals(cardinality);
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
                    if (!node.kind().equals("repeat")) throw new IllegalArgumentException(capture.siteId() + ": nested container does not match " + id);
                    out.put(id, LIST); id = node.child(); type = type.element();
                }
                case "text", "number" -> { out.put(id, VALUE); return out; }
                default -> throw new IllegalArgumentException(capture.siteId() + ": nested leaf must be text or int32");
            }
        }
        throw new IllegalArgumentException(capture.siteId() + ": nested boundaries do not terminate");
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
