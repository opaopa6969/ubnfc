package parity.lsp;
import com.google.gson.*;
import java.nio.file.*;
import java.util.*;
/** 同じ fixture を Java LSP の公開関数へ流す。 */
public final class Probe {
    public static void main(String[] args) throws Exception {
        var gson=new Gson();
        for (var element:JsonParser.parseString(Files.readString(Path.of(args[0]))).getAsJsonArray()) {
            var row=element.getAsJsonObject(); var request=row.getAsJsonObject("request");
            String text=request.get("text").getAsString();
            var analysis=Analysis.of("file:///editor.stax",text,Map.of());
            var position=analysis.positions().positionOf(request.has("cursor")?request.get("cursor").getAsInt():0);
            JsonElement result=switch(request.get("method").getAsString()) {
                case "diagnostics" -> {var values=new JsonArray();for(var d:Diagnostics.of(analysis)){var v=new JsonObject();v.add("range",gson.toJsonTree(d.getRange()));if(d.getData() instanceof Map<?,?> data && data.containsKey("skippedRange"))v.add("skippedRange",gson.toJsonTree(data.get("skippedRange")));values.add(v);}yield values;}
                case "semantic_tokens" -> {var value=new JsonObject();value.add("data",gson.toJsonTree(SemanticTokens.data(analysis)));value.add("tokenTypes",gson.toJsonTree(SemanticTokens.legend().getTokenTypes()));yield value;}
                case "completions" -> {var values=new JsonArray(); for(var item:Completion.at(analysis,position,Map.of())){var v=new JsonObject();v.addProperty("label",item.getLabel());v.addProperty("kind",item.getKind().getValue());v.addProperty("detail",item.getDetail());values.add(v);}yield values;}
                case "hover" -> {var h=Hovers.at(analysis,position); if(h==null)yield JsonNull.INSTANCE;var v=new JsonObject();v.add("contents",gson.toJsonTree(h.getContents().getRight()));v.add("range",gson.toJsonTree(h.getRange()));yield v;}
                default -> throw new IllegalArgumentException("未知の要求");
            };
            System.out.println(result);
        }
    }
}
