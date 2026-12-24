package __PACKAGE__;

import java.util.List;
import java.util.Map;

/** 生成サーバーが使う LSP の値。項目の並びはそのまま JSON の key の並びになる。 */
public final class Protocol {
    private Protocol() {}

    /** 0 起点の行と、UTF-16 code unit で数えた桁。 */
    public record Position(int line, int character) implements Json.Value, Comparable<Position> {
        static Position from(Object value) {
            var object = Json.object(value);
            return new Position(Json.integer(object, "line", 0), Json.integer(object, "character", 0));
        }
        @Override public int compareTo(Position other) {
            return line != other.line ? Integer.compare(line, other.line) : Integer.compare(character, other.character);
        }
        @Override public Map<String, Object> toJson() { return Json.of("line", line, "character", character); }
    }

    /** 半開区間。 */
    public record Range(Position start, Position end) implements Json.Value {
        static Range from(Object value) {
            var object = Json.object(value);
            return new Range(Position.from(object.get("start")), Position.from(object.get("end")));
        }
        @Override public Map<String, Object> toJson() { return Json.of("start", start, "end", end); }
    }

    public record Location(String uri, Range range) implements Json.Value {
        @Override public Map<String, Object> toJson() { return Json.of("uri", uri, "range", range); }
    }

    public record TextEdit(Range range, String newText) implements Json.Value {
        @Override public Map<String, Object> toJson() { return Json.of("range", range, "newText", newText); }
    }

    /** 宣言順が LSP の番号（1 起点）。 */
    public enum DiagnosticSeverity {
        Error, Warning, Information, Hint;
        public int number() { return ordinal() + 1; }
    }

    public record RelatedInformation(Location location, String message) implements Json.Value {
        @Override public Map<String, Object> toJson() { return Json.of("location", location, "message", message); }
    }

    /** {@code code}・{@code related}・{@code data} は無ければ null。 */
    public record Diagnostic(Range range, DiagnosticSeverity severity, String code, String source, String message,
                             List<RelatedInformation> related, Map<String, Object> data) implements Json.Value {
        public Diagnostic(Range range, DiagnosticSeverity severity, String code, String source, String message) {
            this(range, severity, code, source, message, null, null);
        }
        @Override public Map<String, Object> toJson() {
            return Json.of("range", range, "severity", severity.number(), "code", code, "source", source,
                "message", message, "relatedInformation", related, "data", data);
        }
    }

    /** {@code kind} は LSP の {@code CompletionItemKind} の番号。 */
    public record CompletionItem(String label, int kind, String detail) implements Json.Value {
        public static final int VARIABLE = 6;
        public static final int KEYWORD = 14;
        public static final int OPERATOR = 24;
        @Override public Map<String, Object> toJson() { return Json.of("label", label, "kind", kind, "detail", detail); }
    }

    /** {@code markdown} を本文とする hover。 */
    public record Hover(String markdown, Range range) implements Json.Value {
        @Override public Map<String, Object> toJson() {
            return Json.of("contents", Json.of("kind", "markdown", "value", markdown), "range", range);
        }
    }

    /** {@code kind} は {@code "comment"} か null。 */
    public record FoldingRange(int startLine, int endLine, int startCharacter, int endCharacter, String kind)
            implements Json.Value {
        @Override public Map<String, Object> toJson() {
            return Json.of("startLine", startLine, "endLine", endLine, "startCharacter", startCharacter,
                "endCharacter", endCharacter, "kind", kind);
        }
    }
}
