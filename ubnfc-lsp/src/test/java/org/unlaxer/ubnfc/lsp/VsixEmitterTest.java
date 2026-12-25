package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Pattern;
import java.util.zip.ZipInputStream;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.Json;

/** npm を使わずに VSIX を組む（#271）。VSIX の中身・manifest・手書きの package.json の検査。 */
class VsixEmitterTest {
    private static final Path IR = Path.of("src", "test", "resources", "doc-demo.ir.json");

    @TempDir Path temp;

    private Path jar() throws IOException {
        Path jar = temp.resolve("demo-lsp-server.jar");
        if (!Files.exists(jar)) Files.write(jar, new byte[] {'P', 'K', 5, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0});
        return jar;
    }

    private static Map<String, byte[]> unzip(byte[] vsix) throws IOException {
        var out = new LinkedHashMap<String, byte[]>();
        try (var zip = new ZipInputStream(new ByteArrayInputStream(vsix))) {
            for (var entry = zip.getNextEntry(); entry != null; entry = zip.getNextEntry()) out.put(entry.getName(), zip.readAllBytes());
        }
        return out;
    }

    private static Map<String, Object> json(Map<String, byte[]> files, String name) {
        return Json.object(Json.read(new String(files.get(name), StandardCharsets.UTF_8)));
    }

    private byte[] emit(String... options) throws IOException {
        var args = new ArrayList<>(List.of("--emit-vsix", temp.resolve("out.vsix").toString(), "--server-jar", jar().toString()));
        args.addAll(List.of(options));
        return VsixEmitter.parse(args.toArray(String[]::new)).bytes();
    }

    @Test
    void 既定の設定の接頭辞() {
        assertEquals("ubnfcStax", VsixEmitter.defaultSection("stax"));
        assertEquals("ubnfcUbnf", VsixEmitter.defaultSection("ubnf"));
        assertEquals("ubnfcTinyexpressionP4", VsixEmitter.defaultSection("tinyexpression-p4"));
    }

    @Test
    void package_json_を生成して_VSIX_を組む() throws IOException {
        var files = unzip(emit("--language-id", "doc-demo", "--file-extension", "demo", "--ir", IR.toString()));
        assertEquals(List.of("extension.vsixmanifest", "[Content_Types].xml", "extension/client/extension.js",
            "extension/client/ubnfc-client.json", "extension/language-configuration.json", "extension/package.json",
            "extension/server/demo-lsp-server.jar", "extension/syntaxes/doc-demo.tmLanguage.json"), List.copyOf(files.keySet()));

        var manifest = json(files, "extension/package.json");
        assertEquals("ubnfc-doc-demo", manifest.get("name"));
        assertEquals("ubnfc", manifest.get("publisher"));
        assertEquals("./client/extension.js", manifest.get("main"));
        assertEquals(List.of("onLanguage:doc-demo"), manifest.get("activationEvents"));
        assertFalse(manifest.containsKey("dependencies"));
        var contributes = Json.object(manifest.get("contributes"));
        var language = Json.object(Json.array(contributes.get("languages")).get(0));
        assertEquals(List.of(".demo"), language.get("extensions"));
        var grammar = Json.object(Json.array(contributes.get("grammars")).get(0));
        assertEquals("source.doc-demo", grammar.get("scopeName"));
        assertEquals("source.doc-demo", json(files, "extension/syntaxes/doc-demo.tmLanguage.json").get("scopeName"));
        assertFalse(contributes.containsKey("debuggers"));
        var properties = Json.object(Json.object(contributes.get("configuration")).get("properties"));
        assertTrue(properties.containsKey("ubnfcDocDemo.server.backend"));
        assertTrue(properties.containsKey("ubnfcDocDemo.rust.lspPath"));
        assertFalse(properties.containsKey("ubnfcDocDemo.rust.dapPath"));
        // Java のサーバーへの引数（#277）。名前は rust.*Args に揃え、既定は空。
        var lspArgs = Json.object(properties.get("ubnfcDocDemo.server.lspArgs"));
        assertEquals("array", lspArgs.get("type"));
        assertEquals(List.of(), lspArgs.get("default"));
        assertFalse(properties.containsKey("ubnfcDocDemo.server.dapArgs"), "DAP が無ければ dapArgs も無い");
        var classpath = Json.object(properties.get("ubnfcDocDemo.server.classpath"));
        assertEquals(List.of(), classpath.get("default"));
        assertEquals("machine", classpath.get("scope"));

        var client = json(files, "extension/client/ubnfc-client.json");
        assertEquals("doc-demo", client.get("languageId"));
        assertEquals("ubnfcDocDemo", client.get("section"));
        assertEquals("server/demo-lsp-server.jar", client.get("serverJar"));
        assertNull(client.get("dapMainClass"));
        assertNull(client.get("lspMainClass"), "Main-Class の無い jar");

        String vsixManifest = new String(files.get("extension.vsixmanifest"), StandardCharsets.UTF_8);
        assertTrue(vsixManifest.contains("<Identity Language=\"en-US\" Id=\"ubnfc-doc-demo\" Version=\"0.1.0\" Publisher=\"ubnfc\"/>"), vsixManifest);
        assertTrue(vsixManifest.contains("Microsoft.VisualStudio.Code.Engine\" Value=\"^1.85.0\""));
        String types = new String(files.get("[Content_Types].xml"), StandardCharsets.UTF_8);
        for (String extension : List.of(".vsixmanifest", ".js", ".json", ".jar"))
            assertTrue(types.contains("Extension=\"" + extension + "\""), types);
    }

    @Test
    void 同梱の_client_は_VS_Code_と_Node_js_の標準の_module_だけを読む() throws IOException {
        String script = new String(unzip(emit("--language-id", "demo", "--file-extension", ".demo"))
            .get("extension/client/extension.js"), StandardCharsets.UTF_8);
        var matcher = Pattern.compile("require\\('([^']+)'\\)").matcher(script);
        var modules = new ArrayList<String>();
        while (matcher.find()) modules.add(matcher.group(1));
        assertFalse(modules.isEmpty());
        assertTrue(List.of("vscode", "child_process", "fs", "os", "path").containsAll(modules), modules.toString());
    }

    @Test
    void DAP_を付けると_debuggers_と_breakpoints_を足す() throws IOException {
        var files = unzip(emit("--language-id", "demo", "--file-extension", ".demo", "--dap-main-class", "x.dap.DapMain",
            "--config-section", "demoSection", "--name", "demo-ext", "--publisher", "me", "--extension-version", "1.2.3"));
        var manifest = json(files, "extension/package.json");
        assertEquals(List.of("onLanguage:demo", "onDebugResolve:demo"), manifest.get("activationEvents"));
        var contributes = Json.object(manifest.get("contributes"));
        assertEquals("demo", Json.object(Json.array(contributes.get("debuggers")).get(0)).get("type"));
        assertTrue(Json.object(Json.object(contributes.get("configuration")).get("properties")).containsKey("demoSection.rust.dapPath"));
        assertEquals("x.dap.DapMain", json(files, "extension/client/ubnfc-client.json").get("dapMainClass"));
        var properties = Json.object(Json.object(contributes.get("configuration")).get("properties"));
        assertEquals(List.of(), Json.object(properties.get("demoSection.server.dapArgs")).get("default"));
        assertTrue(properties.containsKey("demoSection.server.lspArgs"));
        assertTrue(new String(files.get("extension.vsixmanifest"), StandardCharsets.UTF_8)
            .contains("Id=\"demo-ext\" Version=\"1.2.3\" Publisher=\"me\""));
    }

    @Test
    void jar_の_Main_Class_を_client_の設定に書く() throws IOException {
        var manifest = new java.util.jar.Manifest();
        manifest.getMainAttributes().put(java.util.jar.Attributes.Name.MANIFEST_VERSION, "1.0");
        manifest.getMainAttributes().put(java.util.jar.Attributes.Name.MAIN_CLASS, "x.lsp.ServerMain");
        try (var out = new java.util.jar.JarOutputStream(Files.newOutputStream(temp.resolve("demo-lsp-server.jar")), manifest)) {
            out.putNextEntry(new java.util.zip.ZipEntry("x/lsp/ServerMain.class"));
            out.closeEntry();
        }
        var files = unzip(emit("--language-id", "demo", "--file-extension", ".demo"));
        assertEquals("x.lsp.ServerMain", json(files, "extension/client/ubnfc-client.json").get("lspMainClass"));
    }

    @Test
    void 同じ入力から同じ_VSIX() throws IOException {
        String[] options = {"--language-id", "doc-demo", "--file-extension", ".demo", "--ir", IR.toString()};
        assertArrayEquals(emit(options), emit(options));
    }

    @Test
    void 手書きの_package_json_と_ほかのファイル() throws IOException {
        Path packageJson = temp.resolve("package.json");
        Files.writeString(packageJson, """
            {"name": "hand", "publisher": "me", "version": "0.2.0", "engines": {"vscode": "^1.85.0"},
             "main": "./client/extension.js",
             "contributes": {"languages": [{"id": "demo", "configuration": "./language-configuration.json"}],
               "grammars": [{"language": "demo", "path": "./syntaxes/demo.tmLanguage.json"}],
               "configuration": {"properties": {"hand.java.path": {}, "hand.server.jarPath": {}, "hand.server.jvmArgs": {}, "hand.server.backend": {}}}}}
            """);
        Path tm = temp.resolve("demo.tm.json");
        Files.writeString(tm, "{\"scopeName\": \"source.demo\", \"patterns\": []}");
        Path readme = temp.resolve("README.md");
        Files.writeString(readme, "# demo\n");
        Path license = temp.resolve("LICENSE");
        Files.writeString(license, "MIT\n");
        var files = unzip(emit("--language-id", "demo", "--package-json", packageJson.toString(), "--config-section", "hand",
            "--tmlanguage", tm.toString(), "--add", readme.toString(), "--add", license + "=LICENSE"));
        assertArrayEquals(Files.readAllBytes(packageJson), files.get("extension/package.json"), "手書きの package.json はそのまま入れる");
        assertTrue(files.containsKey("extension/syntaxes/demo.tmLanguage.json"));
        assertTrue(files.containsKey("extension/README.md"));
        String vsixManifest = new String(files.get("extension.vsixmanifest"), StandardCharsets.UTF_8);
        assertTrue(vsixManifest.contains("<License>extension/LICENSE</License>"));
        assertTrue(vsixManifest.contains("Path=\"extension/README.md\""));
        String types = new String(files.get("[Content_Types].xml"), StandardCharsets.UTF_8);
        assertTrue(types.contains("<Override PartName=\"/extension/LICENSE\" ContentType=\"text/plain\"/>"), types);
        assertEquals("hand", json(files, "extension/client/ubnfc-client.json").get("section"));
    }

    @Test
    void 手書きの_package_json_の誤りを知らせる() throws IOException {
        Path packageJson = temp.resolve("package.json");
        Files.writeString(packageJson, """
            {"name": "hand", "publisher": "me", "version": "0.2.0", "engines": {"vscode": "^1.85.0"},
             "main": "./out/extension.js",
             "contributes": {"languages": [{"id": "other"}], "grammars": [{"path": "./syntaxes/missing.json"}]}}
            """);
        var error = assertThrows(IllegalArgumentException.class,
            () -> emit("--language-id", "demo", "--package-json", packageJson.toString()));
        for (String expected : List.of("main を ./client/extension.js", "id demo", "./syntaxes/missing.json", "ubnfcDemo.server.backend"))
            assertTrue(error.getMessage().contains(expected), error.getMessage());
        var dap = assertThrows(IllegalArgumentException.class,
            () -> emit("--language-id", "other", "--package-json", packageJson.toString(), "--dap-main-class", "x.DapMain"));
        assertTrue(dap.getMessage().contains("contributes.debuggers に type other"), dap.getMessage());
    }

    /** scripts/build-vsix.sh と同じ引数で、例の手書きの package.json が検査を通る。 */
    @Test
    void 例の_P4_と_UBNF_の_package_json() throws IOException {
        for (String[] example : List.of(
                new String[] {"p4-vscode", "tinyexpression-p4", "ubnfcP4", "../ir/frozen/tinyexpression-p4-f86ce8a5.ir.json",
                    "org.unlaxer.ubnfc.examples.p4.lsp.dap.DapMain"},
                new String[] {"ubnf-vscode", "ubnf", "ubnfcUbnf", "../ir/fixtures/unlaxer-dsl__grammar__ubnf.ubnf.ir.json",
                    "org.unlaxer.ubnfc.examples.ubnf.lsp.dap.DapMain"})) {
            Path directory = Path.of("..", "examples", example[0]);
            var files = unzip(emit("--language-id", example[1], "--package-json", directory.resolve("package.json").toString(),
                "--config-section", example[2], "--dap-main-class", example[4], "--ir", example[3],
                "--language-configuration", directory.resolve("language-configuration.json").toString(),
                "--add", directory.resolve("README.md").toString()));
            var manifest = json(files, "extension/package.json");
            assertFalse(manifest.containsKey("dependencies") || manifest.containsKey("devDependencies") || manifest.containsKey("scripts"),
                example[0] + " に npm の項目が残っている");
            assertEquals(example[4], json(files, "extension/client/ubnfc-client.json").get("dapMainClass"));
        }
    }

    @Test
    void 引数の誤り() {
        assertThrows(IllegalArgumentException.class, () -> emit("--language-id", "demo"), "--file-extension が要る");
        assertThrows(IllegalArgumentException.class,
            () -> emit("--language-id", "demo", "--file-extension", ".d", "--ir", IR.toString(), "--tmlanguage", "x.json"));
        assertThrows(IllegalArgumentException.class, () -> emit("--language-id", "demo", "--file-extension", ".d", "--add", "x=../y"));
        assertThrows(IllegalArgumentException.class, () -> emit("--language-id", "demo", "--file-extension", ".d", "--bogus", "1"));
        assertThrows(IllegalArgumentException.class, () -> emit("--language-id", "../../outside", "--file-extension", ".d"),
            "languageId は VSIX の中のパスにも使うので / を許さない");
        assertThrows(IllegalArgumentException.class, () -> emit("--language-id", "demo", "--file-extension", ".d",
            "--add", IR + "=client/extension.js"), "同梱の client を上書きしない");
        assertThrows(IllegalArgumentException.class, () -> emit("--language-id", "demo", "--file-extension", ".d",
            "--add", IR + "=server/demo-lsp-server.jar"), "サーバーの jar を上書きしない");
    }

    @Test
    void Main_の_emit_vsix() throws IOException {
        Path out = temp.resolve("sub/main.vsix");
        Main.main(new String[] {"--emit-vsix", out.toString(), "--server-jar", jar().toString(), "--language-id", "demo",
            "--file-extension", ".demo"});
        assertTrue(unzip(Files.readAllBytes(out)).containsKey("extension/package.json"));
    }
}
