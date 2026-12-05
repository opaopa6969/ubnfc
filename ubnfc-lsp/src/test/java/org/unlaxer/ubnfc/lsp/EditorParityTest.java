package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.*;
import com.google.gson.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.TimeUnit;
import javax.tools.ToolProvider;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/** #92 の native/wasm と共通の Stax fixture。 */
class EditorParityTest {
    @Test void stax(@TempDir Path work) throws Exception { run(work, Path.of("../ir/examples/stax.ir.json"),Path.of("../fixtures/editor/stax.json")); }
    @Test void lineEndings(@TempDir Path work) throws Exception { run(work,Path.of("../fixtures/editor/line-endings.ir.json"),Path.of("../fixtures/editor/line-endings.json")); }
    @Test void recoveries(@TempDir Path work) throws Exception {
        for(String mode:List.of("auto","sync","skip")) run(work.resolve(mode),Path.of("../ubnfc-java/src/test/resources/ir/m3/recovery-"+mode+".ir.json"),Path.of("../fixtures/editor/recovery-"+mode+".json"));
    }
    private void run(Path work,Path ir,Path fixture) throws Exception {
        Path sources=work.resolve("sources"),classes=work.resolve("classes");Files.createDirectories(classes);
        org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir",ir.toString(),"--out",sources.toString(),"--package","parity.generated","--no-emit-driver"});
        new LspEmitter(IrReader.read(ir),"parity.lsp","parity.generated","parity",null,null,null).write(sources);
        Files.copy(Path.of("../fixtures/editor/Probe.java"),sources.resolve("Probe.java"));
        String cp=System.getProperty("surefire.test.class.path",System.getProperty("java.class.path"));
        var compiler=ToolProvider.getSystemJavaCompiler();
        try(var manager=compiler.getStandardFileManager(null,null,null);var paths=Files.walk(sources)) {
            assertTrue(compiler.getTask(null,manager,null,List.of("--release","21","-encoding","UTF-8","-classpath",cp,"-d",classes.toString()),null,manager.getJavaFileObjectsFromPaths(paths.filter(p->p.toString().endsWith(".java")).sorted().toList())).call());
        }
        Path output=work.resolve("actual.jsonl");
        var process=new ProcessBuilder(Path.of(System.getProperty("java.home"),"bin/java").toString(),"-cp",classes+File.pathSeparator+cp,"parity.lsp.Probe",fixture.toAbsolutePath().toString()).redirectError(ProcessBuilder.Redirect.INHERIT).redirectOutput(output.toFile()).start();
        try { assertTrue(process.waitFor(60,TimeUnit.SECONDS)); assertEquals(0,process.exitValue()); }
        finally {process.destroyForcibly();process.waitFor(30,TimeUnit.SECONDS);}
        var lines=Files.readAllLines(output,StandardCharsets.UTF_8);
        var rows=JsonParser.parseString(Files.readString(fixture)).getAsJsonArray();assertEquals(rows.size(),lines.size());
        for(int i=0;i<rows.size();i++) {
            var row=rows.get(i).getAsJsonObject();var expected=row.get("expected").deepCopy();
            switch(row.getAsJsonObject("request").get("method").getAsString()) {
                case "diagnostics" -> {var ranges=new JsonArray();for(var d:expected.getAsJsonArray()){var projected=new JsonObject();var diagnostic=d.getAsJsonObject();projected.add("range",diagnostic.get("range"));if(diagnostic.has("skippedRange"))projected.add("skippedRange",diagnostic.get("skippedRange"));ranges.add(projected);}expected=ranges;}
                case "hover" -> {if(!expected.isJsonNull())expected.getAsJsonObject().remove("rangeCp");}
            }
            assertEquals(row.has("javaExpected")?row.get("javaExpected"):expected,JsonParser.parseString(lines.get(i)),"case "+i+": "+row.get("request"));
        }
    }
}
