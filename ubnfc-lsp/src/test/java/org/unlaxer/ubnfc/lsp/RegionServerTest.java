package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.*;

import com.google.gson.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/**
 * #275: 1 つの文書を範囲ごとに別の文法で読む生成サーバー（{@code RegionServer}）。
 *
 * <p>examples/multi-grammar の外枠 Sheet と子 Items・Calc を、共通部分 1 組（#270 の {@code --support-package}）で
 * 同じ出力先に生成し、1 つのサーバー（Sheet の ServerMain に {@code --regions}）で fixtures/lsp/regions.json を流す。
 * Rust（crates/ubnfc-rust/tests/lsp.rs）も同じ fixture に一致する。
 */
class RegionServerTest {
    static final String SUPPORT = "example.multi.support";
    static final Path EXAMPLE = Path.of("../examples/multi-grammar");
    static final Path FIXTURE = Path.of("../fixtures/lsp/regions.json");
    static final Path SCRIPTED = Path.of("../fixtures/lsp/regions-scripted.json");

    @Test void oneServerReadsEachRegionWithItsGrammar(@TempDir Path work) throws Exception {
        Path sources = work.resolve("sources"), classes = work.resolve("classes");
        for (String grammar : List.of("sheet", "items", "calc")) {
            Path ir = EXAMPLE.resolve(grammar + ".ir.json");
            org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir", ir.toString(), "--out", sources.toString(),
                "--package", "example.multi." + grammar, "--no-emit-driver", "--support-package", SUPPORT});
            new LspEmitter(IrReader.read(ir), "example.multi." + grammar + ".lsp", "example.multi." + grammar,
                null, null, null, null).supportPackage(SUPPORT).write(sources);
        }
        try (var paths = Files.list(EXAMPLE.resolve("java"))) {
            Path target = Files.createDirectories(sources.resolve("example/multi"));
            for (Path source : paths.sorted().toList()) Files.copy(source, target.resolve(source.getFileName()));
            // 決まった応答を返す子（生成した文法では出しにくい経路の試験）。
            Files.copy(Path.of("src/test/resources/regions/ScriptedRegions.java"), target.resolve("ScriptedRegions.java"));
        }
        Generated.compile(sources, classes);

        var fixture = JsonParser.parseString(Files.readString(FIXTURE)).getAsJsonObject();
        for (var element : fixture.getAsJsonArray("sessions")) {
            var session = element.getAsJsonObject();
            String mode = session.get("provider").getAsString();
            var command = new ArrayList<>(List.of(Path.of(System.getProperty("java.home"), "bin/java").toString(), "-cp", classes.toString()));
            switch (mode) {
                case "regions" -> command.addAll(List.of("example.multi.sheet.lsp.ServerMain", "--regions", "example.multi.SheetRegions"));
                case "sections" -> command.addAll(List.of("example.multi.items.lsp.ServerMain", "--regions", "example.multi.ItemSections"));
                default -> command.add("example.multi.items.lsp.ServerMain");
            }
            exchange(command, mode, session.getAsJsonArray("exchanges"));
        }
        if (Boolean.getBoolean("ubnfc.golden.update"))
            Files.writeString(FIXTURE, new GsonBuilder().serializeNulls().setPrettyPrinting().disableHtmlEscaping().create().toJson(fixture) + "\n");
        isolated(fixture);

        var scripted = JsonParser.parseString(Files.readString(SCRIPTED)).getAsJsonObject();
        var command = List.of(Path.of(System.getProperty("java.home"), "bin/java").toString(), "-cp", classes.toString(),
            "example.multi.ScriptedRegions", SCRIPTED.toString());
        exchange(command, "scripted", scripted.getAsJsonArray("exchanges"));
        if (Boolean.getBoolean("ubnfc.golden.update"))
            Files.writeString(SCRIPTED, new GsonBuilder().serializeNulls().setPrettyPrinting().disableHtmlEscaping().create().toJson(scripted) + "\n");
        // 変更が続くあいだの待ち（#280）。
        RobustDiagnosticsTest.check(List.of("regions", SCRIPTED.toString()), command);
    }

    /**
     * 区画の口の効き目: sections では、書きかけの行の外の診断が、書きかけの前の診断を 1 行ずらしたものと同じ。
     * plain（区画に切らない）では、書きかけの行より下の誤りが消える（巻き込まれる）ことも確かめ、比べる意味があることを示す。
     */
    static void isolated(JsonObject fixture) {
        int line = fixture.get("isolatedLine").getAsInt();
        var sessions = new HashMap<String, Map<String, JsonArray>>();
        for (var element : fixture.getAsJsonArray("sessions")) {
            var session = element.getAsJsonObject();
            var notes = new HashMap<String, JsonArray>();
            for (var row : session.getAsJsonArray("exchanges"))
                if (row.getAsJsonObject().has("note"))
                    notes.put(row.getAsJsonObject().get("note").getAsString(), row.getAsJsonObject().getAsJsonArray("expected")
                        .get(0).getAsJsonObject().getAsJsonObject("params").getAsJsonArray("diagnostics"));
            sessions.put(session.get("provider").getAsString(), notes);
        }
        var sections = sessions.get("sections");
        var outside = new JsonArray();
        boolean inside = false;
        for (var diagnostic : sections.get("after")) {
            int start = diagnostic.getAsJsonObject().getAsJsonObject("range").getAsJsonObject("start").get("line").getAsInt();
            if (start == line) inside = true;
            else outside.add(diagnostic);
        }
        assertTrue(inside, "書きかけの行に誤りが出ていない");
        var shifted = sections.get("before").deepCopy();
        for (var diagnostic : shifted) shift(diagnostic.getAsJsonObject(), line);
        assertFalse(shifted.isEmpty(), "比べる誤りが無い");
        assertEquals(shifted, outside, "書きかけの行がほかの区画の誤りを変えた");
        var plain = sessions.get("plain");
        var plainShifted = plain.get("before").deepCopy();
        for (var diagnostic : plainShifted) shift(diagnostic.getAsJsonObject(), line);
        assertFalse(plainShifted.isEmpty());
        for (var diagnostic : plainShifted)
            assertFalse(plain.get("after").contains(diagnostic), "区画に切らないときは、書きかけの行より下の誤りが巻き込まれる: " + diagnostic);
    }

    /** {@code line} 以降の行の位置を 1 行下げる（related の位置も）。 */
    private static void shift(JsonElement value, int line) {
        if (value.isJsonArray()) for (var item : value.getAsJsonArray()) shift(item, line);
        if (!value.isJsonObject()) return;
        var object = value.getAsJsonObject();
        if (object.has("line") && object.has("character") && object.get("line").getAsInt() >= line)
            object.addProperty("line", object.get("line").getAsInt() + 1);
        for (var entry : object.entrySet()) shift(entry.getValue(), line);
    }

    private static void exchange(List<String> command, String mode, JsonArray rows) throws Exception {
        var process = new ProcessBuilder(command).redirectError(ProcessBuilder.Redirect.INHERIT).start();
        var pool = Executors.newSingleThreadExecutor();
        try (var input = process.getInputStream(); var output = process.getOutputStream()) {
            for (var element : rows) {
                var row = element.getAsJsonObject();
                byte[] body = row.get("request").toString().getBytes(StandardCharsets.UTF_8);
                output.write(("Content-Length: " + body.length + "\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
                output.write(body);
                output.flush();
                for (var expected : row.getAsJsonArray("expected")) {
                    JsonObject actual = pool.submit(() -> RustParityTest.read(input)).get(30, TimeUnit.SECONDS);
                    if (row.getAsJsonObject("request").get("method").getAsString().equals("initialize")) {
                        // fixture が宣言した能力だけを比べる（Rust の試験と同じ投影）。
                        JsonObject caps = actual.getAsJsonObject("result").getAsJsonObject("capabilities");
                        JsonObject selected = new JsonObject();
                        for (String key : expected.getAsJsonObject().getAsJsonObject("result").getAsJsonObject("capabilities").keySet())
                            if (caps.has(key)) selected.add(key, caps.get(key));
                        for (String key : List.of("signatureHelpProvider", "documentFormattingProvider", "codeActionProvider"))
                            if (caps.has(key)) selected.add(key, caps.get(key));
                        JsonObject result = new JsonObject();
                        result.add("capabilities", selected);
                        actual.add("result", result);
                    }
                    if (Boolean.getBoolean("ubnfc.golden.update")) {
                        var saved = expected.getAsJsonObject();
                        new ArrayList<>(saved.keySet()).forEach(saved::remove);
                        actual.entrySet().forEach(e -> saved.add(e.getKey(), e.getValue()));
                    } else assertEquals(expected, actual, mode + ": " + row.get("request"));
                }
            }
            assertTrue(process.waitFor(10, TimeUnit.SECONDS), "exit の後もサーバーが動いている");
            assertEquals(0, process.exitValue());
        } finally {
            process.destroyForcibly();
            assertTrue(process.waitFor(30, TimeUnit.SECONDS));
            pool.shutdownNow();
        }
    }
}
