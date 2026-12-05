package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.*;
import com.google.gson.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import javax.tools.ToolProvider;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/** Rust の cargo test と同じ fixture を、生成 Java の実 stdio に流す。 */
class RustParityTest {
    @Test void stdio(@TempDir Path work) throws Exception {
        Path fixture = Path.of("../fixtures/lsp");
        Path sources = work.resolve("sources"), classes = work.resolve("classes");
        Files.createDirectories(classes);
        Path ir = fixture.resolve("parity.ir.json");
        org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir",ir.toString(),"--out",sources.toString(),"--package","parity.generated","--no-emit-driver"});
        new LspEmitter(IrReader.read(ir),"parity.lsp","parity.generated","parity",null,null,null).write(sources);
        String cp = System.getProperty("surefire.test.class.path",System.getProperty("java.class.path"));
        var compiler = ToolProvider.getSystemJavaCompiler();
        try (var manager=compiler.getStandardFileManager(null,null,null); var paths=Files.walk(sources)) {
            assertTrue(compiler.getTask(null,manager,null,List.of("--release","21","-encoding","UTF-8","-classpath",cp,"-d",classes.toString()),null,
                manager.getJavaFileObjectsFromPaths(paths.filter(p->p.toString().endsWith(".java")).sorted().toList())).call());
        }
        var process=new ProcessBuilder(Path.of(System.getProperty("java.home"),"bin/java").toString(),"-cp",classes+File.pathSeparator+cp,"parity.lsp.ServerMain").redirectError(ProcessBuilder.Redirect.INHERIT).start();
        var pool=Executors.newSingleThreadExecutor();
        try (var input=process.getInputStream(); var output=process.getOutputStream()) {
            var rows=JsonParser.parseString(Files.readString(fixture.resolve("stdio.json"))).getAsJsonObject().getAsJsonArray("exchanges");
            for (var element:rows) {
                var row=element.getAsJsonObject();
                byte[] body=row.get("request").toString().getBytes(StandardCharsets.UTF_8);
                output.write(("Content-Length: "+body.length+"\r\n\r\n").getBytes(StandardCharsets.US_ASCII)); output.write(body); output.flush();
                for (var expected:row.getAsJsonArray("expected")) {
                    JsonObject actual=pool.submit(()->read(input)).get(30,TimeUnit.SECONDS);
                    if (row.getAsJsonObject("request").get("method").getAsString().equals("initialize")) {
                        // B1 の比較対象は同期契約。既存 Java の他の能力は後続 issue で比較する。
                        JsonObject caps=actual.getAsJsonObject("result").getAsJsonObject("capabilities");
                        JsonObject selected=new JsonObject(); selected.add("textDocumentSync",caps.get("textDocumentSync"));
                        JsonObject result=new JsonObject(); result.add("capabilities",selected); actual.add("result",result);
                    }
                    assertEquals(expected,actual,row.get("request").toString());
                }
            }
        } finally {
            process.destroyForcibly(); assertTrue(process.waitFor(30,TimeUnit.SECONDS)); pool.shutdownNow();
        }
    }
    private static JsonObject read(InputStream input) throws IOException {
        var header=new ByteArrayOutputStream(); int b;
        while ((b=input.read())!=-1) {
            header.write(b);
            if (header.toString(StandardCharsets.US_ASCII).endsWith("\r\n\r\n")) break;
        }
        int length=-1;
        for (String line:header.toString(StandardCharsets.US_ASCII).split("\r\n"))
            if (line.toLowerCase(Locale.ROOT).startsWith("content-length:")) length=Integer.parseInt(line.substring(15).trim());
        if (length<0) throw new EOFException("応答ヘッダーがありません");
        byte[] body=input.readNBytes(length);
        if (body.length!=length) throw new EOFException("応答本文が途中です");
        return JsonParser.parseString(new String(body,StandardCharsets.UTF_8)).getAsJsonObject();
    }
}
