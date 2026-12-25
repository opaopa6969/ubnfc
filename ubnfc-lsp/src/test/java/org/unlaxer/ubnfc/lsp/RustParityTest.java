package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.*;
import com.google.gson.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/** Rust の cargo test と同じ fixture を、生成 Java の実 stdio に流す。classpath は生成物だけ（#267）。 */
class RustParityTest {
    @Test void catalog(@TempDir Path work) throws Exception { run(work,"catalog","catalog"); }
    @Test void validation(@TempDir Path work) throws Exception { run(work,"ubnf","validation"); }
    @Test void stdio(@TempDir Path work) throws Exception { run(work,"parity","stdio"); }
    @Test void extensions(@TempDir Path work) throws Exception { run(work,"extensions","extensions"); }
    @Test void quickfix(@TempDir Path work) throws Exception { run(work,"extensions","quickfix"); }
    /** 意味の診断・補完の候補・hover・意味の直し方の口（#268）。 */
    @Test void semantic(@TempDir Path work) throws Exception { run(work,"semantic","semantic"); }
    @Test void navigationScope(@TempDir Path work) throws Exception { run(work,"navigation-scope","navigation-scope"); }
    @Test void navigationLexical(@TempDir Path work) throws Exception { run(work,"navigation-lexical","navigation-lexical"); }
    /** capture の説明を signature help と hover に出す（#269）。 */
    @Test void captureDocs(@TempDir Path work) throws Exception { run(work,"capture-docs","capture-docs"); }

    @Test void diagnostics(@TempDir Path work) throws Exception {
        for (String name : List.of("diagnostics", "line-diagnostics", "expected-terminals", "recovery-auto", "recovery-sync", "recovery-skip"))
            run(work.resolve(name), name, name);
    }
    @Test void presentation(@TempDir Path work) throws Exception {
        for (String name : List.of("presentation", "presentation-empty")) run(work.resolve(name), name, name);
    }
    @Test void language(@TempDir Path work) throws Exception {
        for (String name : List.of("language-doc", "language-ubnf", "language-p4", "language-scope")) run(work.resolve(name), name, name);
    }
    /** 補完の候補は、カーソル下の語の始まりに書けるものだけ（#284）。回復と COMMIT のある文法。 */
    @Test void completion(@TempDir Path work) throws Exception {
        for (String name : List.of("completion-sync", "completion-auto", "completion-commit")) run(work.resolve(name), name, name);
    }
    /** 宣言の種別（--declaration-context）を付けた stax の同名フィールドと補完（#276）。 */
    @Test void declarationContext(@TempDir Path work) throws Exception {
        var fixtureJson = JsonParser.parseString(Files.readString(Path.of("../fixtures/lsp/declaration-context.json"))).getAsJsonObject();
        var sources = fixtureJson.getAsJsonArray("sources");
        for (int i = 0; i < sources.size(); i++)
            assertEquals(Files.readString(Path.of("..").resolve(sources.get(i).getAsString())), fixtureJson.getAsJsonArray("exchanges")
                .get(i + 1).getAsJsonObject().getAsJsonObject("request").getAsJsonObject("params").getAsJsonObject("textDocument").get("text").getAsString());
        run(work, "declaration-context", "declaration-context");
    }
    @Test void vscodeExamples(@TempDir Path work) throws Exception {
        for (String name : List.of("vscode-p4", "vscode-ubnf", "vscode-stax"))
            run(work.resolve(name), name, name);
    }
    private void run(Path work, String grammar, String fixtureName) throws Exception {
        Path fixture = Path.of("../fixtures/lsp");
        Path sources = work.resolve("sources"), classes = work.resolve("classes");
        Files.createDirectories(classes);
        var fixtureJson=JsonParser.parseString(Files.readString(fixture.resolve(fixtureName+".json"))).getAsJsonObject();
        Path ir = fixtureJson.has("ir") ? Path.of("..").resolve(fixtureJson.get("ir").getAsString()) : fixture.resolve(grammar+".ir.json");
        org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir",ir.toString(),"--out",sources.toString(),"--package","parity.generated","--no-emit-driver"});
        String scanner = null;
        if (fixtureJson.has("scanner")) {
            scanner = "parity.P4Scanners";
            Files.writeString(sources.resolve("P4Scanners.java"), Files.readString(Path.of(
                "../examples/p4-java/src/main/java/org/unlaxer/ubnfc/examples/p4/P4Scanners.java"))
                .replace("org.unlaxer.ubnfc.examples.p4.generated", "parity.generated")
                .replace("org.unlaxer.ubnfc.examples.p4", "parity"));
        }
        var emitter = new LspEmitter(IrReader.read(ir),"parity.lsp","parity.generated","parity",scanner,null,null);
        if (fixtureJson.has("declarationContexts"))
            for (var context : fixtureJson.getAsJsonArray("declarationContexts")) emitter.declarationContext(context.getAsString());
        emitter.write(sources);
        if (fixtureName.equals("extensions") || fixtureName.equals("quickfix") || fixtureName.equals("semantic")) {
            try (var paths=Files.list(fixture.resolve("providers"))) {
                for (Path source:paths.sorted().toList()) Files.copy(source,sources.resolve(source.getFileName()));
            }
        }
        Generated.compile(sources, classes);
        if (fixtureName.equals("stdio")) {
            var rejected = new ProcessBuilder(Path.of(System.getProperty("java.home"), "bin/java").toString(), "-cp",
                classes.toString(), "parity.lsp.ServerMain", "--validator", "/unused-front")
                .redirectError(ProcessBuilder.Redirect.DISCARD).start();
            assertTrue(rejected.waitFor(20, TimeUnit.SECONDS));
            assertNotEquals(0, rejected.exitValue()); assertEquals(0, rejected.getInputStream().readAllBytes().length);
        }
        if (fixtureName.equals("validation") || fixtureName.equals("catalog")) {
            var build = new ProcessBuilder("cargo", "build", "--bin", "ubnfc", "--message-format=json")
                .directory(Path.of("..").toFile()).redirectError(ProcessBuilder.Redirect.INHERIT).start();
            Path front = null;
            try (var output = build.inputReader(StandardCharsets.UTF_8)) {
                String line;
                while ((line = output.readLine()) != null) {
                    var artifact = JsonParser.parseString(line).getAsJsonObject();
                    if (artifact.has("executable") && !artifact.get("executable").isJsonNull()
                            && artifact.getAsJsonObject("target").get("name").getAsString().equals("ubnfc"))
                        front = Path.of(artifact.get("executable").getAsString()).toAbsolutePath();
                }
            }
            assertEquals(0, build.waitFor()); assertNotNull(front);
            var command = new ArrayList<>(List.of("python3", "../scripts/check-lsp-validation.py", "--fixture", fixture.resolve(fixtureName+".json").toString(),
                "--front", front.toString(), "--backend", "java"));
            if (Boolean.getBoolean("ubnfc.golden.update")) command.add("--record");
            command.addAll(List.of("--", Path.of(System.getProperty("java.home"),"bin/java").toString(), "-cp", classes.toString(), "parity.lsp.ServerMain"));
            var process = new ProcessBuilder(command).inheritIO().start();
            assertTrue(process.waitFor(180, TimeUnit.SECONDS)); assertEquals(0, process.exitValue());
            return;
        }
        // 実機のクライアントは TransportKind.stdio で --stdio を足して起動する。
        if (fixtureJson.has("exchanges")) exchange(classes,fixtureName.startsWith("vscode-") ? "stdio" : "none",fixtureJson.getAsJsonArray("exchanges"),false);
        else for (var session:fixtureJson.getAsJsonArray("sessions")) {
            var object=session.getAsJsonObject();
            exchange(classes,object.get("provider").getAsString(),object.getAsJsonArray("exchanges"),true);
        }
        if (Boolean.getBoolean("ubnfc.golden.update"))
            Files.writeString(fixture.resolve(fixtureName+".json"), new GsonBuilder().serializeNulls().setPrettyPrinting().disableHtmlEscaping().create().toJson(fixtureJson)+"\n");
    }
    private static void exchange(Path classes, String mode, JsonArray rows, boolean extensions) throws Exception {
        var command=new ArrayList<>(List.of(Path.of(System.getProperty("java.home"),"bin/java").toString(),"-cp",classes.toString(),"parity.lsp.ServerMain"));
        if (mode.equals("stdio")) command.add("--stdio");
        else if (mode.equals("semantic")) for (String option : List.of("--semantic-validator", "--completion-provider", "--hover-provider", "--semantic-quick-fix"))
            command.addAll(List.of(option, "parity.lsp.TestSemantic"));
        else if (mode.startsWith("quickfix")) {
            String provider = switch (mode) { case "quickfix-invalid" -> "$Invalid"; case "quickfix-empty" -> "$Empty"; case "quickfix-blank" -> "$Blank"; default -> ""; };
            command.addAll(List.of("--syntax-quick-fix", "parity.lsp.TestQuickFix" + provider));
        } else if (!mode.equals("none")) {
            String formatter=switch(mode) {case "mutating" -> "MutatingFormatter"; case "invalid" -> "InvalidFormatter"; default -> "TestFormatter";};
            command.addAll(List.of("--signature-help","parity.lsp.TestSignatures","--formatter","parity.lsp."+formatter));
        }
        var process=new ProcessBuilder(command).redirectError(ProcessBuilder.Redirect.INHERIT).start();
        var pool=Executors.newSingleThreadExecutor();
        try (var input=process.getInputStream(); var output=process.getOutputStream()) {
            for (var element:rows) {
                var row=element.getAsJsonObject();
                byte[] body=row.get("request").toString().getBytes(StandardCharsets.UTF_8);
                output.write(("Content-Length: "+body.length+"\r\n\r\n").getBytes(StandardCharsets.US_ASCII)); output.write(body); output.flush();
                for (var expected:row.getAsJsonArray(row.has("javaExpected") ? "javaExpected" : "expected")) {
                    JsonObject actual=pool.submit(()->read(input)).get(30,TimeUnit.SECONDS);
                    if (row.getAsJsonObject("request").get("method").getAsString().equals("initialize")) {
                        // fixture が宣言した能力を両 backend で同じように投影する。
                        JsonObject caps=actual.getAsJsonObject("result").getAsJsonObject("capabilities");
                        JsonObject selected=new JsonObject();
                        for (String key:expected.getAsJsonObject().getAsJsonObject("result").getAsJsonObject("capabilities").keySet())
                            if (caps.has(key)) selected.add(key,caps.get(key));
                        // provider 未設定時に余分な能力を通知していないことも確認する。
                        for (String key:List.of("signatureHelpProvider","documentFormattingProvider","codeActionProvider"))
                            if (caps.has(key)) selected.add(key,caps.get(key));
                        if (row.has("capabilityKeys")) for (var keyValue : row.getAsJsonArray("capabilityKeys")) {
                            String key=keyValue.getAsString();
                            if (caps.has(key)) selected.add(key,caps.get(key));
                        }
                        JsonObject result=new JsonObject(); result.add("capabilities",selected); actual.add("result",result);
                    }
                    if (row.has("projection") && row.get("projection").getAsString().equals("uri"))
                        actual.getAsJsonObject("params").remove("diagnostics");
                    if (Boolean.getBoolean("ubnfc.golden.update")) {
                        var saved=expected.getAsJsonObject();
                        new ArrayList<>(saved.keySet()).forEach(saved::remove);
                        actual.entrySet().forEach(e -> saved.add(e.getKey(), e.getValue()));
                    } else assertEquals(expected,actual,mode+": "+row.get("request"));
                }
            }
            // クライアントが入力を閉じなくても、exit 通知だけで終わる。
            var last=rows.get(rows.size()-1).getAsJsonObject().getAsJsonObject("request");
            if (last.get("method").getAsString().equals("exit")) {
                assertTrue(process.waitFor(10,TimeUnit.SECONDS),"exit の後もサーバーが動いている");
                assertEquals(0,process.exitValue());
            }
        } finally {
            process.destroyForcibly(); assertTrue(process.waitFor(30,TimeUnit.SECONDS)); pool.shutdownNow();
        }
    }
    static JsonObject read(InputStream input) throws IOException {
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
