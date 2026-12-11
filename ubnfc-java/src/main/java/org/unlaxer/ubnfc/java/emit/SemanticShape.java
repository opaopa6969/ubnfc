package org.unlaxer.ubnfc.java.emit;

import java.util.HashMap;
import java.util.Map;
import java.util.Set;
import org.unlaxer.ubnfc.java.ir.GrammarIr.Expr;
import org.unlaxer.ubnfc.java.ir.GrammarIr.Rule;
import org.unlaxer.ubnfc.java.ir.Validation;

/**
 * Value boundaries in transparent helpers; punctuation is not a semantic value.
 * 再帰する規則も含めた全体の固定点を先に求める（D-155）。有限の導出がまだ分からない枝
 * （{@code null}）と、何も作らない枝（{@code EMPTY}）は、文字列の候補と区別する。
 */
final class SemanticShape {
    record Shape(String kind, boolean many) {}
    private static final Shape TEXT = new Shape("text", false), EMPTY = new Shape("empty", false);
    private final Map<String, Expr> expressions;
    private Map<String, Shape> ruleShapes = new HashMap<>();
    SemanticShape(Map<String, Expr> expressions, Map<String, Rule> rules) {
        this.expressions = expressions;
        for (int round = 0; ; round++) {
            if (round > 4 * rules.size() + 4) throw new IllegalArgumentException("E-RECURSIVE-SHAPE: transparent shape analysis did not converge");
            var next = new HashMap<String, Shape>();
            // @skip 規則は値を作らないので text（Rust の expressions::rule_shapes と同じ、D-156）。
            rules.forEach((id, rule) -> next.put(id, Boolean.TRUE.equals(rule.skip()) ? TEXT
                : rule.mappingTypeId() != null ? new Shape("node", false) : solve(rule.body())));
            if (next.equals(ruleShapes)) break;
            ruleShapes = next;
        }
    }
    Shape of(String id) {
        Shape shape = solve(id);
        return shape == null || shape.equals(EMPTY) ? TEXT : shape;
    }
    private Shape solve(String id) {
        var node = expressions.get(id).node();
        if (node.kind().equals("ruleRef")) return ruleShapes.get(node.symbolId());
        var children = node.kind().equals("separated") ? java.util.List.of(node.element()) : Validation.children(node);
        if (children.isEmpty()) return TEXT;
        boolean sequence = node.kind().equals("seq");
        if (sequence) {
            Shape result = EMPTY;
            boolean text = false;
            for (String child : children) {
                Shape shape = solve(child);
                if (shape == null) return null;
                if (shape.kind().equals("text")) text = true;
                else if (result.equals(EMPTY)) result = shape;
                else if (!shape.equals(EMPTY)) result = join(result, shape, true);
            }
            return text && result.equals(EMPTY) ? TEXT : result;
        }
        Shape result = null;
        for (String child : children) {
            Shape shape = solve(child);
            if (shape == null) continue;
            result = result == null || result.equals(EMPTY) ? shape : shape.equals(EMPTY) ? result : join(result, shape, false);
        }
        boolean repeated = Set.of("repeat", "separated").contains(node.kind());
        if (result == null) return node.kind().equals("optional") || node.kind().equals("repeat") && node.min() == 0 ? EMPTY : null;
        return repeated && !result.kind().equals("text") && !result.equals(EMPTY) ? new Shape(result.kind(), true) : result;
    }
    private static Shape join(Shape a, Shape b, boolean sequence) {
        return new Shape(a.kind().equals(b.kind()) ? a.kind() : "mixed", a.many() || b.many() || sequence);
    }
}
