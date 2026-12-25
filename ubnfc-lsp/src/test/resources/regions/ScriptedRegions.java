package example.multi;

import example.multi.sheet.lsp.Json;
import example.multi.sheet.lsp.RegionProvider;
import example.multi.sheet.lsp.RegionServer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * #275 の試験: 決まった応答を返す子で {@code RegionServer} を動かす（fixtures/lsp/regions-scripted.json）。
 * Rust の crates/ubnfc-rust/tests/support/lsp_regions_scripted.rs と同じ決まり。
 *
 * <p>子は、要求には表の値を返す（{@code initialize} は表の capabilities、{@code codeAction} は受けた診断をそのまま返す
 * 直し方 1 つ、文字列 {@code $uri} は要求の文書の uri に置き換える）。{@code didOpen}・{@code didChange} には表の診断を、
 * {@code didClose} には空の診断を出す。表の {@code failOn} の method を受けると例外を投げる。範囲は表の文書ごとの一覧。
 */
public final class ScriptedRegions {
    private ScriptedRegions() {}

    public static void main(String[] args) throws Exception {
        var fixture = Json.object(Json.read(Files.readString(Path.of(args[0]))));
        var regions = Json.object(fixture.get("regions"));
        RegionProvider provider = (uri, text) -> {
            var out = new ArrayList<RegionProvider.Region>();
            for (Object row : Json.array(regions.get(text))) {
                var region = Json.array(row);
                out.add(new RegionProvider.Region(((Number) region.get(0)).intValue(), ((Number) region.get(1)).intValue(),
                    (String) region.get(2)));
            }
            return out;
        };
        var server = new RegionServer(provider);
        var children = Json.object(fixture.get("children"));
        for (Object name : Json.array(fixture.get("languages")))
            server.language((String) name, child((String) name, Json.object(children.get(name))));
        System.exit(server.serve(System.in, System.out));
    }

    private static java.util.function.Function<String, List<String>> child(String name, Map<String, Object> table) {
        return message -> {
            var request = Json.object(Json.read(message));
            String method = (String) request.get("method");
            var params = Json.object(request.get("params"));
            if (method.equals(table.get("failOn"))) throw new IllegalStateException(name + " は " + method + " で失敗する");
            String uri = (String) Json.object(params.get("textDocument")).get("uri");
            if (request.containsKey("id")) {
                Object result = switch (method) {
                    case "initialize" -> Json.of("capabilities", table.getOrDefault("capabilities", Map.of()));
                    case "shutdown" -> null;
                    case "textDocument/codeAction" -> List.of(Json.of("title", name + " の直し方", "kind", "quickfix",
                        "diagnostics", Json.array(Json.object(params.get("context")).get("diagnostics"))));
                    default -> replace(table.get(method), uri);
                };
                var response = new LinkedHashMap<String, Object>();
                response.put("jsonrpc", "2.0");
                response.put("id", request.get("id"));
                response.put("result", result);
                return List.of(Json.write(response));
            }
            List<?> diagnostics = switch (method) {
                case "textDocument/didOpen", "textDocument/didChange" -> Json.array(table.get("diagnostics"));
                case "textDocument/didClose" -> List.of();
                default -> null;
            };
            if (diagnostics == null) return List.of();
            return List.of(Json.write(Json.of("jsonrpc", "2.0", "method", "textDocument/publishDiagnostics",
                "params", Json.of("uri", uri, "diagnostics", diagnostics))));
        };
    }

    private static Object replace(Object value, String uri) {
        if ("$uri".equals(value)) return uri;
        if (value instanceof Map<?, ?> map) {
            var out = new LinkedHashMap<String, Object>();
            Json.object(map).forEach((key, item) -> out.put(key, replace(item, uri)));
            return out;
        }
        if (value instanceof List<?> list) {
            var out = new ArrayList<Object>();
            for (Object item : list) out.add(replace(item, uri));
            return out;
        }
        return value;
    }
}
