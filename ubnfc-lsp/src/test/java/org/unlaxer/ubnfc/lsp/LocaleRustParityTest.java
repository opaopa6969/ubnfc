package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.*;
import com.google.gson.JsonParser;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import java.util.regex.Pattern;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/** 生成 LSP の文の言語（#272）: {@code initialize} の {@code locale} での選び方と、Java と Rust の文の一覧の一致。 */
class LocaleRustParityTest {
    private static final Path IR = Path.of("../fixtures/lsp/locale.ir.json");

    /** 同じ入力の診断・hover・補完を、日本語と英語の両方で比べる。Rust の試験も同じ fixture を使う。 */
    @Test void fixture(@TempDir Path work) throws Exception {
        var command = new ArrayList<>(List.of("fixture", "../fixtures/lsp/locale.json"));
        if (Boolean.getBoolean("ubnfc.golden.update")) command.add("--record");
        RobustDiagnosticsTest.check(command, RobustDiagnosticsTest.server(work, IR, true));
    }

    /**
     * 両方の生成器が実際に出したソースから鍵と文を読み、互いに、また一覧のファイルと比べる。Java は LSP の {@code Messages} と
     * 文法デバッガの package の {@code Messages}（鍵が {@code DAP_} で始まる文だけ、#297）に分かれるので、つないで比べる。
     */
    @Test void sameTableInJavaAndRust(@TempDir Path work) throws Exception {
        var lsp = new LspEmitter(IrReader.read(IR), "demo.lsp", "demo", null, null, null, null);
        String constant = "(?m)^    ([A-Z_]+)\\((\".*\"),\\n\\s+(\".*\")\\)[,;]";
        var java = table(lsp.sources().get("demo/lsp/Messages.java"), constant);
        var dap = table(new DapEmitter(lsp, null).sources().get("demo/lsp/dap/Messages.java"), constant);
        assertFalse(dap.isEmpty());
        assertTrue(dap.keySet().stream().allMatch(key -> key.startsWith("DAP_")), dap.keySet().toString());
        assertTrue(java.keySet().stream().noneMatch(key -> key.startsWith("DAP_")), "LSP の Messages に DAP の文が入っている");
        java.putAll(dap);
        var rust = table(rustMessages(work), "(?m)^pub const ([A-Z_]+): Message = Message \\{\\n    ja: (\".*\"),\\n    en: (\".*\"),");
        assertEquals(java, rust);
        var listed = Files.readAllLines(Path.of("../crates/ubnfc-rust/templates/messages.txt")).stream()
            .filter(line -> !line.isEmpty() && !line.startsWith("#")).toList();
        var expected = new LinkedHashMap<String, List<String>>();
        for (int i = 0; i < listed.size(); i += 3)
            expected.put(listed.get(i), List.of(listed.get(i + 1).substring(4), listed.get(i + 2).substring(4)));
        assertFalse(expected.isEmpty());
        assertEquals(expected, java);
        assertEquals(List.copyOf(expected.keySet()), List.copyOf(java.keySet()), "並び");
        assertEquals(List.copyOf(expected.keySet()), List.copyOf(rust.keySet()), "並び");
    }

    /** ソースの定数（鍵・日本語・英語）。文字列リテラルは JSON と同じ書き方の範囲（引用符と逆斜線の escape）だけを使う。 */
    private static Map<String, List<String>> table(String source, String constant) {
        var out = new LinkedHashMap<String, List<String>>();
        var matcher = Pattern.compile(constant).matcher(source);
        while (matcher.find())
            assertNull(out.put(matcher.group(1), List.of(JsonParser.parseString(matcher.group(2)).getAsString(),
                JsonParser.parseString(matcher.group(3)).getAsString())), "鍵の重複: " + matcher.group(1));
        return out;
    }

    private static String rustMessages(Path work) throws Exception {
        var process = new ProcessBuilder("cargo", "run", "--quiet", "--bin", "ubnfc-rust", "--", "--ir",
            IR.toAbsolutePath().normalize().toString(), "--out", work.resolve("rust").toString(), "--emit-lsp")
            .directory(Path.of("..").toFile()).redirectErrorStream(true).start();
        process.getOutputStream().close();
        String output = new String(process.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
        assertEquals(0, process.waitFor(), output);
        return Files.readString(work.resolve("rust/messages.rs"));
    }
}
