package __PACKAGE__;

import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * LSP / DAP の通信に使う JSON の読み書き。標準ライブラリだけで動く。
 *
 * <p>値は {@code Map<String,Object>}・{@code List<Object>}・{@code String}・{@code BigDecimal}・
 * {@code Boolean}・{@code null} で表す。object は書かれた順を保つ。読み取りは厳密で、
 * key の重複・末尾の余分な文字・深さ 512 超を拒む。
 */
public final class Json {
    /** JSON object として書き出せる値。 */
    public interface Value { Map<String, Object> toJson(); }

    /** 値の形（型・必須の key）が合わない。JSON-RPC の InvalidParams に写す。 */
    public static final class ShapeException extends IllegalArgumentException {
        private static final long serialVersionUID = 1L;
        ShapeException(String message) { super(message); }
    }

    private final String source;
    private int at;

    private Json(String source) { this.source = source; }

    // ---- 組み立てと取り出し -------------------------------------------------

    /** key と値を交互に並べて object を作る。値が null の key は省く。 */
    public static Map<String, Object> of(Object... pairs) {
        var result = new LinkedHashMap<String, Object>();
        for (int i = 0; i < pairs.length; i += 2)
            if (pairs[i + 1] != null) result.put((String) pairs[i], pairs[i + 1]);
        return result;
    }

    /** object として読む。null は空の object とみなす。 */
    public static Map<String, Object> object(Object value) {
        if (value == null) return Map.of();
        if (!(value instanceof Map<?, ?> map)) throw new ShapeException("JSON object が必要です");
        var result = new LinkedHashMap<String, Object>();
        map.forEach((key, item) -> result.put((String) key, item));
        return result;
    }

    /** array として読む。null は空の array とみなす。 */
    public static List<?> array(Object value) {
        if (value == null) return List.of();
        if (value instanceof List<?> list) return list;
        throw new ShapeException("JSON array が必要です");
    }

    /** 文字列の項目。無い・null なら null。 */
    public static String text(Map<String, Object> object, String key) {
        Object value = object.get(key);
        if (value == null || value instanceof String) return (String) value;
        throw new ShapeException(key + " は文字列で指定してください");
    }

    /** 必須の文字列の項目。 */
    public static String required(Map<String, Object> object, String key) {
        String value = text(object, key);
        if (value == null) throw new ShapeException(key + " が必要です");
        return value;
    }

    /** 32 bit 整数の項目。無い・null なら null。 */
    public static Integer integer(Map<String, Object> object, String key) {
        Object value = object.get(key);
        if (value == null) return null;
        try {
            if (value instanceof BigDecimal number) return number.intValueExact();
        } catch (ArithmeticException error) { /* 小数・範囲外 */ }
        throw new ShapeException(key + " は 32 bit 整数で指定してください");
    }

    /** 32 bit 整数の項目。無い・null なら {@code absent}。 */
    public static int integer(Map<String, Object> object, String key, int absent) {
        Integer value = integer(object, key);
        return value == null ? absent : value;
    }

    // ---- 読み取り -----------------------------------------------------------

    public static Object read(String source) {
        var parser = new Json(source);
        Object value = parser.value(0);
        parser.space();
        if (parser.at != source.length()) throw parser.error("末尾に余分な入力があります");
        return value;
    }

    /** 単引用符か二重引用符で囲んだ文字列リテラルの中身。escape は JSON と同じで、{@code \'} も読む。 */
    static String unquote(String literal) {
        var parser = new Json(literal);
        String value = parser.string(literal.startsWith("'") ? '\'' : '"');
        if (parser.at != literal.length()) throw parser.error("末尾に余分な入力があります");
        return value;
    }

    private Object value(int depth) {
        if (depth > 512) throw error("入れ子が 512 を超えました");
        space();
        if (at == source.length()) throw error("値がありません");
        char ch = source.charAt(at);
        if (ch == '"') return string('"');
        if (ch == '{') {
            at++;
            var result = new LinkedHashMap<String, Object>();
            space();
            if (take('}')) return result;
            do {
                space();
                String key = string('"');
                space();
                require(':');
                if (result.containsKey(key)) throw error("key の重複: " + key);
                result.put(key, value(depth + 1));
                space();
                if (take('}')) return result;
                require(',');
            } while (true);
        }
        if (ch == '[') {
            at++;
            var result = new ArrayList<Object>();
            space();
            if (take(']')) return result;
            do {
                result.add(value(depth + 1));
                space();
                if (take(']')) return result;
                require(',');
            } while (true);
        }
        for (String word : List.of("true", "false", "null"))
            if (source.startsWith(word, at)) {
                at += word.length();
                return word.equals("null") ? null : Boolean.valueOf(word);
            }
        int start = at;
        take('-');
        if (!take('0')) digits();
        if (take('.')) digits();
        if (take('e') || take('E')) {
            if (!take('+')) take('-');
            digits();
        }
        try {
            return new BigDecimal(source.substring(start, at));
        } catch (NumberFormatException error) {
            throw error("数値が不正です");
        }
    }

    private String string(char quote) {
        require(quote);
        var out = new StringBuilder();
        while (at < source.length()) {
            char ch = source.charAt(at++);
            if (ch == quote) return out.toString();
            if (ch < 0x20) throw error("制御文字は escape してください");
            out.append(ch == '\\' ? escape() : ch);
        }
        throw error("文字列が閉じていません");
    }

    private char escape() {
        if (at == source.length()) throw error("escape が途中です");
        char escape = source.charAt(at++);
        return switch (escape) {
            case '"', '\'', '\\', '/' -> escape;
            case 'b' -> '\b';
            case 'f' -> '\f';
            case 'n' -> '\n';
            case 'r' -> '\r';
            case 't' -> '\t';
            case 'u' -> {
                int code = 0;
                for (int i = 0; i < 4; i++) {
                    int digit = at < source.length() ? Character.digit(source.charAt(at++), 16) : -1;
                    if (digit < 0) throw error("Unicode escape が不正です");
                    code = code * 16 + digit;
                }
                yield (char) code;
            }
            default -> throw error("escape が不正です");
        };
    }

    private void digits() {
        int start = at;
        while (at < source.length() && source.charAt(at) >= '0' && source.charAt(at) <= '9') at++;
        if (at == start) throw error("値が不正です");
    }

    private void space() { while (at < source.length() && " \t\r\n".indexOf(source.charAt(at)) >= 0) at++; }

    private boolean take(char ch) {
        if (at >= source.length() || source.charAt(at) != ch) return false;
        at++;
        return true;
    }

    private void require(char ch) { if (!take(ch)) throw error(ch + " が必要です"); }

    private IllegalArgumentException error(String text) {
        return new IllegalArgumentException("JSON の " + at + " 文字目: " + text);
    }

    // ---- 書き出し -----------------------------------------------------------

    public static String write(Object value) {
        var out = new StringBuilder();
        write(value, out);
        return out.toString();
    }

    private static void write(Object value, StringBuilder out) {
        if (value == null || value instanceof Boolean || value instanceof Number) out.append(value);
        else if (value instanceof String text) write(text, out);
        else if (value instanceof Value object) write(object.toJson(), out);
        else if (value instanceof Map<?, ?> map) {
            char separator = '{';
            for (var entry : map.entrySet()) {
                out.append(separator);
                write((String) entry.getKey(), out);
                out.append(':');
                write(entry.getValue(), out);
                separator = ',';
            }
            out.append(map.isEmpty() ? "{}" : "}");
        } else if (value instanceof Collection<?> items) {
            char separator = '[';
            for (var item : items) {
                out.append(separator);
                write(item, out);
                separator = ',';
            }
            out.append(items.isEmpty() ? "[]" : "]");
        } else throw new IllegalArgumentException("JSON に書けない型です: " + value.getClass());
    }

    /** {@code < > & = '} なども escape する。これまでの応答（Gson の既定）と同じバイト列を保つため。 */
    private static void write(String text, StringBuilder out) {
        out.append('"');
        for (int i = 0; i < text.length(); i++) {
            char ch = text.charAt(i);
            switch (ch) {
                case '"' -> out.append("\\\"");
                case '\\' -> out.append("\\\\");
                case '\n' -> out.append("\\n");
                case '\r' -> out.append("\\r");
                case '\t' -> out.append("\\t");
                case '\b' -> out.append("\\b");
                case '\f' -> out.append("\\f");
                default -> {
                    if (ch < 0x20 || "<>&='\u2028\u2029".indexOf(ch) >= 0) out.append(String.format("\\u%04x", (int) ch));
                    else out.append(ch);
                }
            }
        }
        out.append('"');
    }
}
