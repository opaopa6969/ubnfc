package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.*;

import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.JsonPrimitive;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import javax.tools.ToolProvider;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/** 同じ要求と期待応答を生成 Java の stdio と Rust の cargo test で照合する。 */
class RustDapParityTest {
    @Test void forward(@TempDir Path work) throws Exception {
        run(work, "forward");
    }

    @Test void breakpoints(@TempDir Path work) throws Exception {
        run(work, "breakpoints");
    }

    @Test void variables(@TempDir Path work) throws Exception {
        run(work, "variables");
    }

    @Test void ubnfVariables(@TempDir Path work) throws Exception {
        run(work, "variables-ubnf");
    }

    @Test void logpoints(@TempDir Path work) throws Exception {
        run(work, "logpoints");
    }

    @Test void reverse(@TempDir Path work) throws Exception {
        run(work, "reverse");
    }

    @Test void vscodeP4(@TempDir Path work) throws Exception {
        run(work, "vscode-p4");
    }

    private static void run(Path work, String name) throws Exception {
        Path path = Path.of("../fixtures/dap", name + ".json");
        var fixture = JsonParser.parseString(Files.readString(path)).getAsJsonObject();
        Path ir = Path.of("..").resolve(fixture.get("ir").getAsString());
        Path sources = Files.createDirectories(work.resolve("sources"));
        Path classes = Files.createDirectories(work.resolve("classes"));
        org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir", ir.toString(), "--out", sources.toString(),
            "--package", "parity.generated", "--no-emit-driver"});
        String scanner = null;
        if (fixture.has("scanner")) {
            scanner = "parity.P4Scanners";
            Files.writeString(sources.resolve("P4Scanners.java"), Files.readString(Path.of(
                "../examples/p4-java/src/main/java/org/unlaxer/ubnfc/examples/p4/P4Scanners.java"))
                .replace("org.unlaxer.ubnfc.examples.p4.generated", "parity.generated")
                .replace("org.unlaxer.ubnfc.examples.p4", "parity"));
        }
        var lsp = new LspEmitter(IrReader.read(ir), "parity.lsp", "parity.generated", null, scanner, null, null);
        lsp.write(sources);
        var dap = new DapEmitter(lsp, null);
        dap.write(sources);
        if (fixture.has("provider")) {
            Files.copy(path.resolveSibling("providers").resolve(fixture.get("provider").getAsString() + ".java"),
                sources.resolve("Stage5Bridge.java"));
        }
        String cp = System.getProperty("surefire.test.class.path", System.getProperty("java.class.path"));
        var compiler = ToolProvider.getSystemJavaCompiler();
        try (var manager = compiler.getStandardFileManager(null, null, null); var paths = Files.walk(sources)) {
            var files = paths.filter(p -> p.toString().endsWith(".java")).sorted().toList();
            var options = List.of("--release", "21", "-encoding", "UTF-8", "-classpath", cp, "-d", classes.toString());
            assertTrue(compiler.getTask(null, manager, null, options, null, manager.getJavaFileObjectsFromPaths(files)).call());
        }
        var command = List.of(Path.of(System.getProperty("java.home"), "bin/java").toString(),
            "-cp", classes + File.pathSeparator + cp, dap.mainClass());
        boolean update = Boolean.getBoolean("ubnfc.golden.update");
        for (var item : fixture.getAsJsonArray("sessions")) {
            var session = item.getAsJsonObject();
            Path program;
            if (session.has("input")) {
                program = Path.of("..").resolve(session.get("input").getAsString()).toRealPath();
            } else {
                program = work.resolve(session.get("name").getAsString() + ".demo");
                Files.writeString(program, session.get("text").getAsString());
            }
            var sessionCommand = new ArrayList<>(command);
            if (session.has("bridge")) {
                sessionCommand.addAll(List.of("--evaluator", "parity.lsp.dap." + session.get("bridge").getAsString()));
            }
            var actual = exchange(sessionCommand, program.toString(), session.getAsJsonArray("requests"));
            if (update) session.add("expected", actual);
            else assertEquals(session.get("expected"), actual, session.get("name").getAsString());
        }
        if (update) Files.writeString(path, new GsonBuilder().disableHtmlEscaping().setPrettyPrinting()
            .create().toJson(fixture) + "\n", StandardCharsets.UTF_8);
    }

    private static JsonArray exchange(List<String> command, String program, JsonArray requests) throws Exception {
        var process = new ProcessBuilder(command).redirectError(ProcessBuilder.Redirect.INHERIT).start();
        var pool = Executors.newSingleThreadExecutor();
        try (var input = process.getInputStream(); var output = process.getOutputStream()) {
            var messages = new JsonArray();
            String quotedPath = new JsonPrimitive(program).toString();
            String escapedPath = quotedPath.substring(1, quotedPath.length() - 1);
            int seq = 0;
            for (var request : requests) {
                var row = request.getAsJsonArray();
                var object = new JsonObject();
                object.addProperty("seq", ++seq);
                object.addProperty("type", "request");
                object.add("command", row.get(0));
                object.add("arguments", row.get(1));
                byte[] body = object.toString().replace("<program>", escapedPath).getBytes(StandardCharsets.UTF_8);
                output.write(("Content-Length: " + body.length + "\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
                output.write(body);
                output.flush();
                for (;;) {
                    var response = pool.submit(() -> RustParityTest.read(input)).get(30, TimeUnit.SECONDS);
                    messages.add(JsonParser.parseString(response.toString().replace(escapedPath, "<program>")));
                    if (response.get("type").getAsString().equals("response")) {
                        assertEquals(seq, response.get("request_seq").getAsInt());
                        break;
                    }
                }
            }
            assertTrue(process.waitFor(30, TimeUnit.SECONDS));
            assertEquals(0, process.exitValue());
            assertEquals(-1, input.read(), "余分な応答");
            return messages;
        } finally {
            process.destroyForcibly();
            assertTrue(process.waitFor(30, TimeUnit.SECONDS));
            pool.shutdownNow();
        }
    }
}
