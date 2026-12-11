package org.unlaxer.ubnfc.java.semantic;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Strict JSON, without external dependencies. Duplicate keys and trailing input are errors. */
final class SemanticJson {
    record NumberToken(String text) {}
    private final String source;
    private int at;
    private int count;
    private final int maxValues;
    private SemanticJson(String source, int maxValues) { this.source = source; this.maxValues = maxValues; }
    public static Object read(String source) {
        return read(source, 16384);
    }
    static Object readInventory(String source) {
        // 4096 node の object/配列と 16384 slot を含む正常 inventory が通る上限。
        return read(source, 32768);
    }
    private static Object read(String source, int maxValues) {
        var parser = new SemanticJson(source, maxValues);
        Object value = parser.value(0);
        parser.space();
        if (parser.at != source.length()) throw parser.error("trailing input");
        return value;
    }
    public static Map<String, Object> object(Object value) {
        if (!(value instanceof Map<?, ?> map)) throw new IllegalArgumentException("Expected JSON object");
        var result = new LinkedHashMap<String, Object>();
        map.forEach((key, item) -> result.put((String) key, item));
        return result;
    }
    public static List<?> array(Object value) {
        if (value instanceof List<?> list) return list;
        throw new IllegalArgumentException("Expected JSON array");
    }
    private Object value(int depth) {
        if (depth > 64 || ++count > maxValues) throw new SemanticRules.SchemaException("LIMIT", "");
        space();
        if (at == source.length()) throw error("missing value");
        char ch = source.charAt(at);
        if (ch == '"') return string();
        if (ch == '{') {
            at++;
            var result = new LinkedHashMap<String, Object>();
            space();
            if (take('}')) return result;
            do {
                space();
                if (at == source.length() || source.charAt(at) != '"') throw error("missing key");
                String key = string(); space(); require(':');
                if (result.containsKey(key)) throw error("duplicate key: " + key);
                result.put(key, value(depth + 1)); space();
                if (take('}')) return result;
                require(',');
            } while (true);
        }
        if (ch == '[') {
            at++;
            var result = new ArrayList<Object>(); space();
            if (take(']')) return result;
            do {
                result.add(value(depth + 1)); space();
                if (take(']')) return result;
                require(',');
            } while (true);
        }
        for (String word : List.of("true", "false", "null")) {
            if (source.startsWith(word, at)) {
                at += word.length();
                return word.equals("null") ? null : Boolean.valueOf(word);
            }
        }
        int start = at;
        take('-');
        if (!take('0')) { if (!digit()) throw error("invalid number"); while (digit()) at++; }
        if (take('.')) { if (!digit()) throw error("missing fraction"); while (digit()) at++; }
        if (take('e') || take('E')) {
            if (!take('+')) take('-');
            if (!digit()) throw error("missing exponent");
            while (digit()) at++;
        }
        try { String number = source.substring(start, at); if (!Double.isFinite(Double.parseDouble(number))) throw error("number overflow"); return new NumberToken(number); }
        catch (NumberFormatException e) { throw error("invalid number"); }
    }
    private String string() {
        require('"'); var out = new StringBuilder();
        while (at < source.length()) {
            char ch = source.charAt(at++);
            if (ch == '"') { String value = out.toString(); if (value.codePoints().anyMatch(cp -> cp >= 0xD800 && cp <= 0xDFFF)) throw error("unpaired surrogate"); return value; }
            if (ch < 32) throw error("unescaped control character");
            if (ch == '\\') {
                if (at == source.length()) throw error("unfinished escape");
                char escape = source.charAt(at++);
                ch = switch (escape) {
                    case '"', '\\', '/' -> escape;
                    case 'b' -> '\b'; case 'f' -> '\f'; case 'n' -> '\n'; case 'r' -> '\r'; case 't' -> '\t';
                    case 'u' -> {
                        int code = 0;
                        for (int i = 0; i < 4; i++) {
                            if (at == source.length()) throw error("unfinished unicode escape");
                            int digit = Character.digit(source.charAt(at++), 16);
                            if (digit < 0) throw error("invalid unicode escape");
                            code = code * 16 + digit;
                        }
                        yield (char) code;
                    }
                    default -> throw error("invalid escape");
                };
            }
            out.append(ch);
        }
        throw error("unfinished string");
    }
    private boolean digit() { return at < source.length() && source.charAt(at) >= '0' && source.charAt(at) <= '9'; }
    private void space() { while (at < source.length() && " \t\r\n".indexOf(source.charAt(at)) >= 0) at++; }
    private boolean take(char ch) { if (at < source.length() && source.charAt(at) == ch) { at++; return true; } return false; }
    private void require(char ch) { if (!take(ch)) throw error("expected " + ch); }
    private IllegalArgumentException error(String text) { return new IllegalArgumentException("JSON at " + at + ": " + text); }

}
