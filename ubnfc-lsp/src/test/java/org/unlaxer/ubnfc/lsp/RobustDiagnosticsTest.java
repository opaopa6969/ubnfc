package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.*;

import java.nio.file.*;
import java.util.*;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/**
 * 生成 LSP の診断の堅さ（#280）: 改行と BOM の位置、確かめられない文書、変更が続くあいだの待ち、誤り 2 万件の時間。
 * 台本は scripts/check-lsp-robust.py で、Rust（crates/ubnfc-rust/tests/lsp.rs）も同じものを使う。
 */
class RobustDiagnosticsTest {
    @Test void fixtureAndTyping(@TempDir Path work) throws Exception {
        Path fixture = Path.of("../fixtures/lsp/robust.json");
        var server = server(work, Path.of("../fixtures/lsp/robust.ir.json"), true);
        var command = new ArrayList<>(List.of("fixture", fixture.toString()));
        if (Boolean.getBoolean("ubnfc.golden.update")) command.add("--record");
        check(command, server);
        check(List.of("typing"), server);
        check(List.of("many", "use a#;"), server);
    }

    /**
     * 成功する前半が無いか遠い文書で、前半探しの解析の量が文書の長さに比例する（#294）。
     * JSON（入口に EOF がある）の閉じていない配列と、入口に EOF の無い文法の、遠い前半。
     */
    @Test void unclosedDocuments(@TempDir Path work) throws Exception {
        check(List.of("unclosed", "[", "1,", "none"), server(work.resolve("json"), Path.of("../ir/examples/json-v2.ir.json"), false));
        var robust = server(work.resolve("robust"), Path.of("../fixtures/lsp/robust.ir.json"), false);
        check(List.of("unclosed", "use", " \n", "none"), robust);
        check(List.of("unclosed", "let a; use b; use", " \n", "14"), robust);
    }

    @Test void manyRecoveries(@TempDir Path work) throws Exception {
        check(List.of("many", "😀;"), server(work, Path.of("../ubnfc-java/src/test/resources/ir/m3/recovery-sync.ir.json"), false));
    }

    static List<String> server(Path work, Path ir, boolean faults) throws Exception {
        Path sources = work.resolve("sources"), classes = work.resolve("classes");
        org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir", ir.toString(), "--out", sources.toString(),
            "--package", "robust.generated", "--no-emit-driver"});
        new LspEmitter(IrReader.read(ir), "robust.lsp", "robust.generated", "robust", null, null, null).write(sources);
        // 解析器の内部エラーと長い解析は、ふつうの文法では起こせないので、解析の入口に仕掛けを足す。
        // 解析の量を数える仕掛け（#294）は、環境変数 UBNFC_PARSE_LOG があるときだけ動く。
        Path analysis;
        try (var paths = Files.walk(sources)) {
            analysis = paths.filter(path -> path.endsWith("lsp/Analysis.java")).findFirst().orElseThrow();
        }
        String entry = "private static ParseResult<?> parse(String source, ParseOptions options) {";
        String code = Files.readString(analysis);
        assertTrue(code.contains(entry));
        String hooks = """

                String parseLog = System.getenv("UBNFC_PARSE_LOG");
                if (parseLog != null) try {
                    java.nio.file.Files.writeString(java.nio.file.Path.of(parseLog), source.codePointCount(0, source.length()) + "\\n",
                        java.nio.file.StandardOpenOption.APPEND);
                } catch (java.io.IOException e) { throw new java.io.UncheckedIOException(e); }
            """;
        if (faults) hooks += """
                if (source.contains("BOOM")) throw new StackOverflowError("試験");
                if (source.contains("SLOW")) try { Thread.sleep(1500); } catch (InterruptedException e) { throw new IllegalStateException(e); }
            """;
        Files.writeString(analysis, code.replace(entry, entry + hooks));
        Generated.compile(sources, classes);
        return List.of(Path.of(System.getProperty("java.home"), "bin/java").toString(), "-cp", classes.toString(), "robust.lsp.ServerMain");
    }

    static void check(List<String> script, List<String> server) throws Exception {
        var command = new ArrayList<>(List.of("python3", "-B", "../scripts/check-lsp-robust.py"));
        command.addAll(script);
        command.add("--");
        command.addAll(server);
        var process = new ProcessBuilder(command).inheritIO().start();
        try {
            assertTrue(process.waitFor(300, TimeUnit.SECONDS), "時間切れ: " + script);
            assertEquals(0, process.exitValue(), script.toString());
        } finally {
            process.destroyForcibly();
        }
    }
}
