package org.unlaxer.ubnfc.java.semantic;

import java.nio.charset.StandardCharsets;
import java.util.*;
import org.unlaxer.ubnfc.java.semantic.SemanticRules.*;

/** 文法の構文木から得た inventory に対し、別入力の意味規則 JSON を検証する。 */
public final class SemanticRulesLoader {
    private SemanticRulesLoader() {}
    public static Program load(String json, Inventory inventory) {
        Map<String,Object> root=object(parse(json),"",Set.of("schemaVersion","grammar","profile","unknownLiterals","rules"));
        if (!(root.get("schemaVersion") instanceof SemanticJson.NumberToken version) || !version.text().equals("1")) throw error("SCHEMA_VERSION","schemaVersion");
        List<Rule> rules=new ArrayList<>(); int index=0;
        for(Object element:array(root,"rules","rules")) {
            String path="rules["+index+++"]";
            var value=object(element,path,Set.of("id","node","emit","dependsOn","name","kind","parents","owner","type","visibility","parameters","result","arguments"));
            String id=text(value,"id",path+".id"),node=text(value,"node",path+".node");
            String name=text(value,"emit",path+".emit"); Emit emit;
            try {if(!name.matches("[a-zA-Z]+"))throw new IllegalArgumentException();emit=Emit.valueOf(name.toUpperCase(Locale.ROOT));}
            catch(IllegalArgumentException e){throw error("INVALID_EMIT",id);}
            Map<String,Selector> selectors=new TreeMap<>();
            for(String key:List.of("name","kind","parents","type","parameters","result","arguments")) if(value.containsKey(key)) {
                var selector=object(value.get(key),id+"."+key,Set.of("capture","field","literal"));
                if(selector.size()!=1)throw error("INVALID_SELECTOR",id+"."+key);
                String source=selector.keySet().iterator().next();
                selectors.put(key,new Selector(Source.valueOf(source.toUpperCase(Locale.ROOT)),text(selector,source,id+"."+key)));
            }
            rules.add(new Rule(id,node,emit,strings(value,"dependsOn",id+".dependsOn",true),selectors,optional(value,"owner",id+".owner"),optional(value,"visibility",id+".visibility")));
        }
        return new Program(1,text(root,"grammar","grammar"),text(root,"profile","profile"),strings(root,"unknownLiterals","unknownLiterals",false),rules,inventory);
    }
    /** ubnfc semantic-inventory が最適化前の構文木から出力する inventory を読む。 */
    public static Inventory inventory(String json) {
        var root=object(parseInventory(json),"inventory",Set.of("grammar","nodes"));
        if(!(root.get("nodes") instanceof Map<?,?> nodes))throw error("SCHEMA_TYPE","inventory.nodes");
        Map<String,Shape> shapes=new TreeMap<>();
        for(var entry:nodes.entrySet()) {
            String name=(String)entry.getKey();
            var shape=object(entry.getValue(),name,Set.of("captures","fields"));
            shapes.put(name,new Shape(new TreeSet<>(strings(shape,"captures",name+".captures",false)),new TreeSet<>(strings(shape,"fields",name+".fields",false))));
        }
        return new Inventory(text(root,"grammar","inventory.grammar"),shapes);
    }
    private static String optional(Map<String,Object> value,String key,String path){return value.containsKey(key)?text(value,key,path):"";}
    private static List<String> strings(Map<String,Object> value,String key,String path,boolean optional){
        if(optional&&!value.containsKey(key))return List.of();List<String> result=new ArrayList<>();
        for(Object item:array(value,key,path)){if(!(item instanceof String s))throw error("SCHEMA_TYPE",path);result.add(s);}return result;
    }
    private static String text(Map<String,Object> value,String key,String path){if(!(value.get(key) instanceof String s))throw error("SCHEMA_TYPE",path);return s;}
    private static List<?> array(Map<String,Object> value,String key,String path){if(!(value.get(key) instanceof List<?> a))throw error("SCHEMA_TYPE",path);return a;}
    private static Map<String,Object> object(Object value,String path,Set<String> allowed){
        if(!(value instanceof Map<?,?> map))throw error("SCHEMA_TYPE",path);
        var result=new TreeMap<String,Object>();for(var entry:map.entrySet()){if(!allowed.contains(entry.getKey()))throw error("UNKNOWN_PROPERTY",path);result.put((String)entry.getKey(),entry.getValue());}return result;
    }
    private static Object parseInventory(String json){
        // Program の UTF-8 text budget 1 MiB が JSON escape と整形で増える分を許す。
        if(json.getBytes(StandardCharsets.UTF_8).length>8*1048576)throw error("LIMIT","inventory");
        try{return SemanticJson.readInventory(json);}catch(SchemaException e){throw e;}catch(IllegalArgumentException e){throw error("INVALID_JSON","");}
    }
    private static Object parse(String json){
        if(json.getBytes(StandardCharsets.UTF_8).length>1048576)throw error("LIMIT","");
        try{return SemanticJson.read(json);}catch(SchemaException e){throw e;}catch(IllegalArgumentException e){throw error("INVALID_JSON","");}
    }
    private static SchemaException error(String code,String path){return new SchemaException(code,path);}
}
