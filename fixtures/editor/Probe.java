package parity.lsp;
import java.nio.file.*;
import java.util.*;
/** 同じ fixture を Java LSP の公開関数へ流す。 */
public final class Probe {
    public static void main(String[] args) throws Exception {
        for (var element : Json.array(Json.read(Files.readString(Path.of(args[0]))))) {
            var request = Json.object(Json.object(element).get("request"));
            var analysis = Analysis.of("file:///editor.stax", Json.required(request, "text"), Map.of());
            var position = analysis.positions().positionOf(Json.integer(request, "cursor", 0));
            Object result = switch (Json.required(request, "method")) {
                case "diagnostics" -> Diagnostics.of(analysis).stream().map(d -> Json.of("range", d.range(),
                    "skippedRange", d.data() == null ? null : d.data().get("skippedRange"))).toList();
                case "semantic_tokens" -> Json.of("data", SemanticTokens.data(analysis),
                    "tokenTypes", SemanticTokens.legend().get("tokenTypes"));
                case "completions" -> Completion.at(analysis, position, Map.of());
                case "hover" -> Hovers.at(analysis, position);
                default -> throw new IllegalArgumentException("未知の要求");
            };
            System.out.println(Json.write(result));
        }
    }
}
