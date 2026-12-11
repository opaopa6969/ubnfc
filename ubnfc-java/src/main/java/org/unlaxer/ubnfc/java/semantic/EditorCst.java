package org.unlaxer.ubnfc.java.semantic;

import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import org.unlaxer.ubnfc.java.ir.Json;
import org.unlaxer.ubnfc.java.semantic.SemanticModel.Span;

/**
 * 意味規則の入力にする共通の CST（#186。固定 Classic d3ea73e8 の EditorCst の結果の型、MIT）。
 *
 * <p>生成 parser の {@code api.EditorCst.canonicalJson()}（Rust も同じ形）を {@link #fromJson} で読むか、同じ process の
 * 生成 parser の結果から直接作る。位置は原文の Unicode コードポイントで、補完用に足した文字は span にも text にも
 * 現れない（{@code synthetic} と {@code MISSING} の欠陥だけが残る）。
 */
public record EditorCst(String source, Status status, Reason reason, List<Node> nodes, List<Defect> defects) {
    public enum Status { COMPLETE, PARTIAL, FAILED }
    public enum Reason { NONE, REPAIRED, SYNTAX, LIMIT, NO_COMPLETION, UNSAFE }
    public enum DefectKind { MISSING, ERROR }
    public record Capture(String name, Span span, boolean synthetic, String text) {}
    public record Node(String rule, Span span, boolean synthetic, List<Capture> captures) {
        public Node { captures = List.copyOf(captures); }
    }
    public record Defect(DefectKind kind, Span span, List<String> candidateRules) {
        public Defect { candidateRules = List.copyOf(candidateRules); }
    }

    /** FAILED は node と欠陥を持たない。 */
    public EditorCst {
        Objects.requireNonNull(source); Objects.requireNonNull(status); Objects.requireNonNull(reason);
        nodes = List.copyOf(nodes); defects = List.copyOf(defects);
        if (status == Status.FAILED && !(nodes.isEmpty() && defects.isEmpty()))
            throw new IllegalArgumentException("a failed editor CST has no nodes");
    }

    /** 生成 parser の正準 JSON を、解析した原文と合わせて読む。 */
    public static EditorCst fromJson(String source, String json) {
        try {
            Map<String, Object> root = Json.object(Json.read(json));
            if (number(root.get("sourceLength")) != source.codePointCount(0, source.length()))
                throw new IllegalArgumentException("editor CST belongs to another source");
            var nodes = new ArrayList<Node>();
            for (Object item : Json.array(root.get("nodes"))) {
                var node = Json.object(item);
                var captures = new ArrayList<Capture>();
                for (Object value : Json.array(node.get("captures"))) {
                    var capture = Json.object(value);
                    captures.add(new Capture(text(capture.get("name")), span(capture.get("span")), flag(capture.get("synthetic")), text(capture.get("text"))));
                }
                nodes.add(new Node(text(node.get("rule")), span(node.get("span")), flag(node.get("synthetic")), captures));
            }
            var defects = new ArrayList<Defect>();
            for (Object item : Json.array(root.get("defects"))) {
                var defect = Json.object(item);
                defects.add(new Defect(DefectKind.valueOf(text(defect.get("kind"))), span(defect.get("span")),
                    Json.array(defect.get("candidateRules")).stream().map(EditorCst::text).toList()));
            }
            return new EditorCst(source, Status.valueOf(text(root.get("status"))), Reason.valueOf(text(root.get("reason"))), nodes, defects);
        } catch (ClassCastException | NullPointerException | ArithmeticException | IndexOutOfBoundsException e) {
            throw new IllegalArgumentException("invalid editor CST JSON", e);
        }
    }
    private static String text(Object value) { return Objects.requireNonNull((String) value); }
    private static boolean flag(Object value) { return (Boolean) value; }
    private static int number(Object value) { return ((BigDecimal) value).intValueExact(); }
    private static Span span(Object value) {
        var ends = Json.array(value);
        return new Span(number(ends.get(0)), number(ends.get(1)));
    }
}
