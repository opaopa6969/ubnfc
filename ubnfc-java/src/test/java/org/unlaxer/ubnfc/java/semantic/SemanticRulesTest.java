package org.unlaxer.ubnfc.java.semantic;

import java.nio.file.*;
import java.util.*;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.Test;
import org.unlaxer.ubnfc.java.ir.Json;
import static org.junit.jupiter.api.Assertions.*;

class SemanticRulesTest {
    private static final Path FIXTURES=Path.of("../fixtures/classic/semantic-rules");
    private static SemanticRules.Inventory inventory(String source) throws Exception {
        Path grammar=Files.createTempFile("semantic-inventory-", ".ubnf"), log=Files.createTempFile("semantic-inventory-", ".json");
        try {
            Files.writeString(grammar,source);
            Process process=new ProcessBuilder("cargo","run","--quiet","-p","ubnfc-front","--bin","ubnfc","--","semantic-inventory",grammar.toString()).directory(Path.of("..").toFile()).redirectOutput(log.toFile()).redirectError(ProcessBuilder.Redirect.INHERIT).start();
            try {assertTrue(process.waitFor(120,TimeUnit.SECONDS));assertEquals(0,process.exitValue());}
            finally {if(process.isAlive()){process.descendants().forEach(ProcessHandle::destroyForcibly);process.destroyForcibly();process.waitFor();}}
            return SemanticRulesLoader.inventory(Files.readString(log));
        } finally {Files.deleteIfExists(grammar);Files.deleteIfExists(log);}
    }
    @Test void classicLoaderCases() throws Exception {
        String model=Files.readString(FIXTURES.resolve("model.ubnf"));
        Map<String,SemanticRules.Inventory> inventories=Map.of("",inventory(model),"removeField",inventory(model.replace("@mapping(Field, params=[name, type])","@mapping(Field, params=[type])")),"addField",inventory(model.replace("@mapping(Field, params=[name, type])","@mapping(Field, params=[name, type, ghost])")));
        var cases=Json.array(Json.read(Files.readString(FIXTURES.resolve("schema-cases.json"))));assertEquals(38,cases.size());
        for(Object row:cases){var c=Json.object(row);var error=assertThrows(SemanticRules.SchemaException.class,()->SemanticRulesLoader.load((String)c.get("json"),inventories.get(c.get("grammarChange"))),c.get("id").toString());assertEquals(c.get("code"),error.code(),c.get("id").toString());assertEquals(c.get("path"),error.path(),c.get("id").toString());}
        var program=SemanticRulesLoader.load(Files.readString(FIXTURES.resolve("rules.json")),inventories.get(""));assertEquals(9,program.rules().size());assertEquals(Set.of("?"),program.unknownLiterals());
        var expected=Json.object(Json.read(Files.readString(FIXTURES.resolve("program.json"))));
        assertEquals(SemanticRulesLoader.inventory(Json.write(expected.get("inventory"))),program.inventory());
        List<Object> actualRules=new ArrayList<>();
        for(var rule:program.rules()) {
            Map<String,Object> selectors=new TreeMap<>();
            rule.selectors().forEach((key,selector)->selectors.put(key,Map.of("source",selector.source().name(),"name",selector.name())));
            actualRules.add(Map.of("id",rule.id(),"node",rule.node(),"emit",rule.emit().name(),"dependsOn",rule.dependsOn(),"selectors",selectors,"owner",rule.owner(),"visibility",rule.visibility()));
        }
        assertEquals(expected.get("rules"),actualRules);
        assertEquals(expected.get("unknownLiterals"),new ArrayList<>(program.unknownLiterals()));
        assertEquals(inventories.get(""),inventory(model.replace("\n","\r\n")));
        assertEquals(Set.of("fields","kind","name","parents"),program.inventory().nodes().get("TypeDecl").captures());
        for(String number:List.of("1.0","1e0","1E+0")) {
            var error=assertThrows(SemanticRules.SchemaException.class,()->SemanticRulesLoader.load(Files.readString(FIXTURES.resolve("rules.json")).replace("\"schemaVersion\": 1", "\"schemaVersion\": "+number),inventories.get("")));
            assertEquals("SCHEMA_VERSION",error.code());
        }
        assertThrows(UnsupportedOperationException.class,()->program.inventory().nodes().clear());
    }

    @Test void inventoryTransferPreservesTheProgramNodeAndSlotLimits() throws Exception {
        StringBuilder source=new StringBuilder("grammar Inventory {\n");
        for(int i=0;i<4096;i++)source.append("R").append(i).append(" ::= 'a' @a 'b' @b 'c' @c 'd' @d;\n");
        source.append("}\n");
        var inventory=inventory(source.toString());
        var program=SemanticRulesLoader.load("{\"schemaVersion\":1,\"grammar\":\"Inventory\",\"profile\":\"portableNominal/1\",\"rules\":[],\"unknownLiterals\":[]}",inventory);
        assertEquals(4096,program.inventory().nodes().size());
        assertEquals(16384,program.inventory().nodes().values().stream().mapToInt(shape->shape.captures().size()).sum());
    }
}
