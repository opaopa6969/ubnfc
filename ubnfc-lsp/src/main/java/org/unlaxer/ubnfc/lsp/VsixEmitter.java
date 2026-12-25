package org.unlaxer.ubnfc.lsp;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;
import org.unlaxer.ubnfc.java.ir.IrReader;
import org.unlaxer.ubnfc.java.ir.Json;

/**
 * VS Code の拡張（VSIX）を、Node.js・npm を使わずに JDK だけで組む（#271）。
 *
 * <p>VSIX は zip で、{@code extension.vsixmanifest}・{@code [Content_Types].xml}・{@code extension/} のフォルダーを持つ。
 * {@code extension/} には、package.json、言語によらない client（{@code client/extension.js}。VS Code の API と
 * Node.js の標準の機能だけで書いたもの）と、その設定 {@code client/ubnfc-client.json}、生成サーバーの jar、TextMate 文法を入れる。
 *
 * <p>package.json は、言語の値から生成するか、{@code --package-json} で手書きのものを渡す。手書きのときは、
 * {@code main} が {@code ./client/extension.js} を指し、参照するファイル（文法・言語の設定）が VSIX に入ることを確かめる。
 *
 * <p>生成する package.json の説明とコマンドの題は {@code %鍵%} にし、文を {@code package.nls.json}（日本語）と
 * {@code package.nls.en.json}（英語）に書く。VS Code が表示言語で選ぶ（#297）。英語のほかの表示言語では、今までと同じ日本語になる。
 * 手書きの package.json が {@code %鍵%} を使うなら、{@code --add} で入れた {@code package.nls.json} に鍵があることを確かめる。
 */
public final class VsixEmitter {
    static final String USAGE = """
        usage: ubnfc-lsp --emit-vsix <out.vsix> --server-jar <jar> --language-id <id> [options]
          --package-json <file>        手書きの package.json を使う（main は ./client/extension.js）。無ければ生成する
          --file-extension <.ext>      生成する package.json の拡張子（反復可。--package-json が無ければ必須）
          --name <name>                拡張の名前（既定: ubnfc-<language-id>）
          --display-name <text>        表示名（既定: <language-id> (ubnfc)）
          --description <text>         説明
          --publisher <id>             発行者（既定: ubnfc）
          --extension-version <v>      拡張の版（既定: 0.1.0）
          --config-section <section>   設定の接頭辞（既定: ubnfc + language-id を camelCase にしたもの）
          --dap-main-class <fqcn>      文法デバッガ（DAP）を登録する。生成する package.json に debuggers を足す
          --java-version <n>           サーバーに要る Java の版（既定: 21）
          --ir <grammar.ir.json>       TextMate 文法をこの IR から生成して入れる
          --tmlanguage <file>          TextMate 文法のファイルを入れる（--ir と一緒には使わない）
          --language-configuration <file>  言語の設定（無ければ括弧だけの最小のものを書く）
          --add <file>[=<path>]        ほかのファイル（README.md・LICENSE など）を extension/<path> に入れる（反復可）
        jar は extension/server/<jar の名前> に入る。client は VS Code の API と Node.js の標準の機能だけを使う。""";

    /** zip の時刻。同じ入力から、時間帯によらず同じ VSIX ができるよう固定する。 */
    private static final java.time.LocalDateTime FIXED_TIME = java.time.LocalDateTime.of(1980, 1, 2, 0, 0);

    private Path out;
    private Path serverJar;
    private String languageId;
    private Path packageJson;
    private final List<String> fileExtensions = new ArrayList<>();
    private String name;
    private String displayName;
    private String description;
    private String publisher;
    private String extensionVersion;
    private String section;
    private String dapMainClass;
    private int javaVersion = 21;
    private Path ir;
    private Path tmLanguage;
    private Path languageConfiguration;
    private final Map<String, Path> added = new LinkedHashMap<>();
    /** 生成する package.json の文。鍵 → {日本語, 英語}（#297）。 */
    private final Map<String, String[]> nls = new LinkedHashMap<>();

    private VsixEmitter() {}

    /** {@code --emit-vsix} の引数を読む。{@link Main} から呼ぶ。 */
    public static void main(String[] args) throws IOException {
        parse(args).write();
    }

    static VsixEmitter parse(String[] args) {
        var emitter = new VsixEmitter();
        for (int i = 0; i < args.length; i++) {
            String option = args[i];
            if (i + 1 == args.length) throw new IllegalArgumentException("Missing value for " + option);
            String value = args[++i];
            switch (option) {
                case "--emit-vsix" -> emitter.out = once(emitter.out, option, Path.of(value));
                case "--server-jar" -> emitter.serverJar = once(emitter.serverJar, option, Path.of(value));
                case "--language-id" -> emitter.languageId = once(emitter.languageId, option, value);
                case "--package-json" -> emitter.packageJson = once(emitter.packageJson, option, Path.of(value));
                case "--file-extension" -> emitter.fileExtensions.add(value.startsWith(".") ? value : "." + value);
                case "--name" -> emitter.name = once(emitter.name, option, value);
                case "--display-name" -> emitter.displayName = once(emitter.displayName, option, value);
                case "--description" -> emitter.description = once(emitter.description, option, value);
                case "--publisher" -> emitter.publisher = once(emitter.publisher, option, value);
                case "--extension-version" -> emitter.extensionVersion = once(emitter.extensionVersion, option, value);
                case "--config-section" -> emitter.section = once(emitter.section, option, value);
                case "--dap-main-class" -> emitter.dapMainClass = once(emitter.dapMainClass, option, value);
                case "--java-version" -> emitter.javaVersion = Integer.parseInt(value);
                case "--ir" -> emitter.ir = once(emitter.ir, option, Path.of(value));
                case "--tmlanguage" -> emitter.tmLanguage = once(emitter.tmLanguage, option, Path.of(value));
                case "--language-configuration" ->
                    emitter.languageConfiguration = once(emitter.languageConfiguration, option, Path.of(value));
                case "--add" -> {
                    int split = value.indexOf('=');
                    Path file = Path.of(split < 0 ? value : value.substring(0, split));
                    String target = split < 0 ? file.getFileName().toString() : value.substring(split + 1);
                    if (emitter.added.put(normalize(target), file) != null)
                        throw new IllegalArgumentException("--add の行き先が重なっています: " + target);
                }
                default -> throw new IllegalArgumentException("Unknown option for --emit-vsix: " + option);
            }
        }
        if (emitter.out == null || emitter.serverJar == null || emitter.languageId == null)
            throw new IllegalArgumentException("--emit-vsix・--server-jar・--language-id が要ります\n" + USAGE);
        // languageId は VSIX の中のパス（syntaxes/<id>.tmLanguage.json）にも使う。
        if (!emitter.languageId.matches("[A-Za-z0-9][A-Za-z0-9_.+-]*") || emitter.languageId.contains(".."))
            throw new IllegalArgumentException("--language-id は英数字と _ . + - だけにしてください: " + emitter.languageId);
        if (emitter.ir != null && emitter.tmLanguage != null)
            throw new IllegalArgumentException("--ir と --tmlanguage は一緒に使えません");
        if (emitter.packageJson == null && emitter.fileExtensions.isEmpty())
            throw new IllegalArgumentException("package.json を生成するには --file-extension が要ります（または --package-json）");
        if (emitter.packageJson != null) for (var option : new Object[] {emitter.name, emitter.displayName,
                emitter.description, emitter.publisher, emitter.extensionVersion})
            if (option != null) throw new IllegalArgumentException(
                "--package-json のときは --name・--display-name・--description・--publisher・--extension-version を package.json に書いてください");
        if (!emitter.fileExtensions.isEmpty() && emitter.packageJson != null)
            throw new IllegalArgumentException("--file-extension は package.json を生成するときだけ使えます");
        return emitter;
    }

    private static <T> T once(T current, String option, T value) {
        if (current != null) throw new IllegalArgumentException("Duplicate " + option);
        return value;
    }

    private static String normalize(String target) {
        String path = target.replace('\\', '/');
        while (path.startsWith("./")) path = path.substring(2);
        if (path.isEmpty() || path.startsWith("/") || path.contains("../") || path.equals(".."))
            throw new IllegalArgumentException("extension の中の相対パスにしてください: " + target);
        return path;
    }

    /** 既定の設定の接頭辞。{@code tinyexpression-p4} は {@code ubnfcTinyexpressionP4}。 */
    static String defaultSection(String languageId) {
        var out = new StringBuilder("ubnfc");
        for (String part : languageId.split("[^A-Za-z0-9]+"))
            if (!part.isEmpty()) out.append(Character.toUpperCase(part.charAt(0))).append(part.substring(1));
        return out.toString();
    }

    // ---- 組み立て ------------------------------------------------------------------------

    /** extension/ の下に入れるファイル（パス → 中身）。 */
    Map<String, byte[]> files() throws IOException {
        var files = new TreeMap<String, byte[]>();
        String jarPath = "server/" + serverJar.getFileName();
        files.put(jarPath, Files.readAllBytes(serverJar));
        files.put("client/extension.js", clientScript());

        String grammarPath = null, scopeName = null;
        if (ir != null) {
            var grammarIr = IrReader.read(ir);
            String grammar = grammarIr.grammarUnits().stream().filter(g -> g.id().equals(grammarIr.entry().grammarId()))
                .findFirst().orElseThrow(() -> new IllegalArgumentException("entry の grammarUnit がありません")).name();
            var tm = new TmLanguageEmitter(grammarIr, languageId, grammar);
            grammarPath = "syntaxes/" + tm.fileName();
            scopeName = tm.scopeName();
            files.put(grammarPath, tm.json().getBytes(StandardCharsets.UTF_8));
        } else if (tmLanguage != null) {
            byte[] bytes = Files.readAllBytes(tmLanguage);
            grammarPath = "syntaxes/" + languageId + ".tmLanguage.json";
            Object scope = Json.object(Json.read(new String(bytes, StandardCharsets.UTF_8))).get("scopeName");
            if (!(scope instanceof String s)) throw new IllegalArgumentException("scopeName のない TextMate 文法: " + tmLanguage);
            scopeName = s;
            files.put(grammarPath, bytes);
        }
        files.put("language-configuration.json", languageConfiguration != null
            ? Files.readAllBytes(languageConfiguration) : DEFAULT_LANGUAGE_CONFIGURATION.getBytes(StandardCharsets.UTF_8));
        for (var entry : added.entrySet()) {
            String target = entry.getKey();
            if (files.containsKey(target) || target.equals("package.json") || target.startsWith("client/"))
                throw new IllegalArgumentException("--add の行き先 " + target + " は --emit-vsix が書くファイルと重なります");
            files.put(target, Files.readAllBytes(entry.getValue()));
        }

        Map<String, Object> manifest;
        if (packageJson != null) {
            byte[] bytes = Files.readAllBytes(packageJson);
            manifest = Json.object(Json.read(new String(bytes, StandardCharsets.UTF_8)));
            files.put("package.json", bytes);
        } else {
            nls.clear();
            manifest = generatedPackageJson(grammarPath, scopeName);
            files.put("package.json", (pretty(manifest, "") + "\n").getBytes(StandardCharsets.UTF_8));
            for (int language = 0; language < 2; language++) {
                String file = language == 0 ? NLS_DEFAULT : "package.nls.en.json";
                if (files.containsKey(file))
                    throw new IllegalArgumentException("--add の行き先 " + file + " は package.json を生成するときに --emit-vsix が書きます");
                var texts = new LinkedHashMap<String, Object>();
                for (var entry : nls.entrySet()) texts.put(entry.getKey(), entry.getValue()[language]);
                files.put(file, (pretty(texts, "") + "\n").getBytes(StandardCharsets.UTF_8));
            }
        }
        String resolvedSection = section != null ? section : defaultSection(languageId);
        String title = text(manifest, "displayName", text(manifest, "name", languageId));
        var client = new LinkedHashMap<String, Object>();
        client.put("languageId", languageId);
        client.put("name", title);
        client.put("section", resolvedSection);
        client.put("serverJar", jarPath);
        client.put("dapMainClass", dapMainClass);
        // server.classpath（差し込み部品の jar）を使うときは -jar で起動できないので、jar の Main-Class を -cp で指す（#277）。
        client.put("lspMainClass", mainClassOf(serverJar));
        client.put("javaVersion", javaVersion);
        files.put("client/ubnfc-client.json", (pretty(client, "") + "\n").getBytes(StandardCharsets.UTF_8));
        check(manifest, files, resolvedSection);
        return files;
    }

    /** jar の manifest の Main-Class。無ければ null。 */
    static String mainClassOf(Path jar) throws IOException {
        try (var file = new java.util.jar.JarFile(jar.toFile())) {
            var manifest = file.getManifest();
            String main = manifest == null ? null : manifest.getMainAttributes().getValue(java.util.jar.Attributes.Name.MAIN_CLASS);
            return main == null || main.isBlank() ? null : main.trim();
        }
    }

    private static byte[] clientScript() throws IOException {
        try (InputStream in = VsixEmitter.class.getResourceAsStream("/vscode-client/extension.js")) {
            if (in == null) throw new IOException("同梱の client（/vscode-client/extension.js）が見つかりません");
            return in.readAllBytes();
        }
    }

    /** 手書き・生成のどちらの package.json も、VS Code が読む値と参照先のファイルがそろっているかを確かめる。 */
    private void check(Map<String, Object> manifest, Map<String, byte[]> files, String resolvedSection) {
        var problems = new ArrayList<String>();
        for (String key : List.of("name", "publisher", "version"))
            if (!(manifest.get(key) instanceof String s) || s.isBlank()) problems.add(key + " がありません");
        if (!(Json.object(orEmpty(manifest.get("engines"))).get("vscode") instanceof String))
            problems.add("engines.vscode がありません");
        Object main = manifest.get("main");
        if (!"./client/extension.js".equals(main) && !"client/extension.js".equals(main))
            problems.add("main を ./client/extension.js にしてください（今は " + main + "）");
        var contributes = Json.object(orEmpty(manifest.get("contributes")));
        boolean declared = false;
        for (Object language : Json.array(orEmptyList(contributes.get("languages")))) {
            var map = Json.object(language);
            if (languageId.equals(map.get("id"))) declared = true;
            if (map.get("configuration") instanceof String file) requireFile(files, file, problems);
        }
        if (!declared) problems.add("contributes.languages に id " + languageId + " がありません");
        for (Object grammar : Json.array(orEmptyList(contributes.get("grammars"))))
            if (Json.object(grammar).get("path") instanceof String file) requireFile(files, file, problems);
        var properties = Json.object(orEmpty(Json.object(orEmpty(contributes.get("configuration"))).get("properties")));
        for (String key : List.of("java.path", "server.jarPath", "server.jvmArgs", "server.backend"))
            if (!properties.containsKey(resolvedSection + "." + key))
                problems.add("contributes.configuration に " + resolvedSection + "." + key + " がありません（--config-section を確かめてください）");
        if (dapMainClass != null) {
            // VS Code は、package.json で宣言していない debugger の factory の登録を拒む。
            boolean debugger = false;
            for (Object item : Json.array(orEmptyList(contributes.get("debuggers"))))
                if (languageId.equals(Json.object(item).get("type"))) debugger = true;
            if (!debugger) problems.add("--dap-main-class には contributes.debuggers に type " + languageId + " が要ります");
        }
        checkLocalized(manifest, files, problems);
        if (!problems.isEmpty())
            throw new IllegalArgumentException("package.json の誤り:\n  " + String.join("\n  ", problems));
    }

    /** 既定の言語（日本語）の文。VS Code は表示言語の {@code package.nls.<言語>.json} が無ければこれを使う。 */
    static final String NLS_DEFAULT = "package.nls.json";

    /**
     * package.json の {@code %鍵%} が {@code package.nls.json} にあり、{@code package.nls.<言語>.json} が同じ鍵を持つか（#297）。
     * VS Code は鍵の無い {@code %鍵%} をそのまま表示する。
     */
    private static void checkLocalized(Object manifest, Map<String, byte[]> files, List<String> problems) {
        var keys = new java.util.TreeSet<String>();
        placeholders(manifest, keys);
        var defaults = nlsTexts(files, NLS_DEFAULT);
        if (defaults == null) {
            if (!keys.isEmpty()) problems.add("package.json の " + keys + " を使うには " + NLS_DEFAULT + " が要ります（--add で入れてください）");
            return;
        }
        for (String key : keys)
            if (!(defaults.get(key) instanceof String)) problems.add(NLS_DEFAULT + " に鍵 " + key + " がありません");
        for (String file : files.keySet()) {
            if (!file.matches("package\\.nls\\.[^/]+\\.json")) continue;
            var texts = nlsTexts(files, file);
            if (!texts.keySet().equals(defaults.keySet()))
                problems.add(file + " の鍵が " + NLS_DEFAULT + " と違います");
        }
    }

    private static void placeholders(Object value, java.util.Set<String> keys) {
        if (value instanceof String text && text.length() > 2 && text.startsWith("%") && text.endsWith("%"))
            keys.add(text.substring(1, text.length() - 1));
        else if (value instanceof Map<?, ?> map) for (Object item : map.values()) placeholders(item, keys);
        else if (value instanceof List<?> list) for (Object item : list) placeholders(item, keys);
    }

    private static Map<String, Object> nlsTexts(Map<String, byte[]> files, String file) {
        byte[] bytes = files.get(file);
        return bytes == null ? null : Json.object(Json.read(new String(bytes, StandardCharsets.UTF_8)));
    }

    /** {@code %鍵%} を既定の言語の文にする。VSIX の manifest（Marketplace の表示）に使う。 */
    private static String localized(String value, Map<String, byte[]> files) {
        if (value == null || value.length() <= 2 || !value.startsWith("%") || !value.endsWith("%")) return value;
        var defaults = nlsTexts(files, NLS_DEFAULT);
        return defaults != null && defaults.get(value.substring(1, value.length() - 1)) instanceof String text ? text : value;
    }

    /** 生成する package.json の文を一覧に足し、VS Code が言語で選ぶ {@code %鍵%} を返す。 */
    private String localized(String key, String japanese, String english) {
        nls.put(key, new String[] {japanese, english});
        return "%" + key + "%";
    }

    private static void requireFile(Map<String, byte[]> files, String file, List<String> problems) {
        String path = file.replace('\\', '/');
        while (path.startsWith("./")) path = path.substring(2);
        if (!files.containsKey(path)) problems.add(file + " が VSIX に入っていません");
    }

    private static Object orEmpty(Object value) { return value == null ? Map.of() : value; }

    private static Object orEmptyList(Object value) { return value == null ? List.of() : value; }

    private static String text(Map<String, Object> map, String key, String fallback) {
        return map.get(key) instanceof String s && !s.isBlank() ? s : fallback;
    }

    private static final String DEFAULT_LANGUAGE_CONFIGURATION = """
        {
          "brackets": [["(", ")"], ["[", "]"], ["{", "}"]],
          "autoClosingPairs": [
            { "open": "(", "close": ")" },
            { "open": "[", "close": "]" },
            { "open": "{", "close": "}" }
          ]
        }
        """;

    private Map<String, Object> generatedPackageJson(String grammarPath, String scopeName) {
        String resolvedSection = section != null ? section : defaultSection(languageId);
        String title = displayName != null ? displayName : languageId + " (ubnfc)";
        var json = new LinkedHashMap<String, Object>();
        json.put("name", name != null ? name : "ubnfc-" + languageId);
        json.put("displayName", title);
        // --description の文は利用者が書いたものなので、そのまま使う。
        json.put("description", description != null ? description
            : localized("description", title + " の LSP（ubnfc が生成したサーバー）", "LSP for " + title + " (a server generated by ubnfc)"));
        json.put("version", extensionVersion != null ? extensionVersion : "0.1.0");
        json.put("publisher", publisher != null ? publisher : "ubnfc");
        json.put("engines", Map.of("vscode", "^1.85.0"));
        json.put("categories", List.of("Programming Languages"));
        var activation = new ArrayList<Object>(List.of("onLanguage:" + languageId));
        if (dapMainClass != null) activation.add("onDebugResolve:" + languageId);
        json.put("activationEvents", activation);
        json.put("main", "./client/extension.js");

        var contributes = new LinkedHashMap<String, Object>();
        var language = new LinkedHashMap<String, Object>();
        language.put("id", languageId);
        language.put("aliases", List.of(title));
        language.put("extensions", List.copyOf(fileExtensions));
        language.put("configuration", "./language-configuration.json");
        contributes.put("languages", List.of(language));
        if (grammarPath != null) {
            var grammar = new LinkedHashMap<String, Object>();
            grammar.put("language", languageId);
            grammar.put("scopeName", scopeName);
            grammar.put("path", "./" + grammarPath);
            contributes.put("grammars", List.of(grammar));
        }
        var command = new LinkedHashMap<String, Object>();
        command.put("command", resolvedSection + ".restartServer");
        command.put("title", localized("command.restartServer", title + ": サーバーを再起動", title + ": Restart the server"));
        contributes.put("commands", List.of(command));
        if (dapMainClass != null) {
            contributes.put("breakpoints", List.of(Map.of("language", languageId)));
            var launch = new LinkedHashMap<String, Object>();
            launch.put("type", languageId);
            launch.put("request", "launch");
            launch.put("name", title + " grammar debugger");
            launch.put("program", "${file}");
            launch.put("stopOnEntry", true);
            var program = new LinkedHashMap<String, Object>();
            program.put("type", "string");
            program.put("description", localized("debugger.program", "デバッグするファイル（生成パーサで解析し、型付き AST を前順で歩く）",
                "The file to debug (parsed by the generated parser; the typed AST is walked in preorder)"));
            program.put("default", "${file}");
            var stop = new LinkedHashMap<String, Object>();
            stop.put("type", "boolean");
            stop.put("description", localized("debugger.stopOnEntry", "根の AST 節点で止まる", "Stop at the root AST node"));
            stop.put("default", true);
            var debuggerProperties = new LinkedHashMap<String, Object>();
            debuggerProperties.put("program", program);
            debuggerProperties.put("stopOnEntry", stop);
            var debugger = new LinkedHashMap<String, Object>();
            debugger.put("type", languageId);
            debugger.put("label", title + " grammar debugger");
            debugger.put("languages", List.of(languageId));
            debugger.put("configurationAttributes", Map.of("launch",
                ordered("required", List.of("program"), "properties", debuggerProperties)));
            debugger.put("initialConfigurations", List.of(launch));
            contributes.put("debuggers", List.of(debugger));
        }
        var properties = new LinkedHashMap<String, Object>();
        properties.put(resolvedSection + ".java.path", setting("string", "java", localized("config.java.path",
            "サーバーを起動する java。既定の java が Java " + javaVersion + " より古いときは、よくある置き場所から探す",
            "The java that starts the server. When the default java is older than Java " + javaVersion
                + ", it is looked for in the usual places")));
        properties.put(resolvedSection + ".server.jarPath", setting("string", "", localized("config.server.jarPath",
            "サーバーの jar（空なら拡張に同梱の server/" + serverJar.getFileName() + "）",
            "The server jar (when empty, server/" + serverJar.getFileName() + " bundled with the extension)")));
        properties.put(resolvedSection + ".server.jvmArgs", arraySetting(localized("config.server.jvmArgs",
            "サーバーの JVM への追加の引数（-jar / -cp より前に入る）", "Extra arguments to the server's JVM (placed before -jar / -cp)")));
        var protocols = dapMainClass != null ? List.of("lsp", "dap") : List.of("lsp");
        for (String protocol : protocols) {
            String name = protocol.toUpperCase(Locale.ROOT);
            String example = protocol.equals("lsp") ? "[\"--signature-help\", \"com.example.Signatures\"]" : "[\"--evaluator\", \"com.example.Evaluator\"]";
            properties.put(resolvedSection + ".server." + protocol + "Args", arraySetting(localized("config.server." + protocol + "Args",
                "Java の " + name + " サーバーへの追加の引数（起動行の末尾に、配列の各要素をそのまま渡す。例: " + example + "）",
                "Extra arguments to the Java " + name + " server (each element is passed as is at the end of the command line, e.g. "
                    + example + ")")));
        }
        var classpath = arraySetting(localized("config.server.classpath",
            "差し込み部品の jar などの絶対パス。サーバーの jar の後ろに classpath として足す（空でなければ LSP も -jar でなく -cp で起動する）",
            "Absolute paths of jars such as plug-in parts, added to the classpath after the server jar "
                + "(when not empty, the LSP server is also started with -cp instead of -jar)"));
        classpath.put("scope", "machine");
        properties.put(resolvedSection + ".server.classpath", classpath);
        var backend = setting("string", "java", localized("config.server.backend",
            "LSP / DAP の backend。変えるとサーバーを起動し直す", "The backend of LSP / DAP. Changing it restarts the server"));
        backend.put("enum", List.of("java", "rust"));
        backend.put("scope", "window");
        properties.put(resolvedSection + ".server.backend", backend);
        for (String protocol : protocols) {
            String name = protocol.toUpperCase(Locale.ROOT);
            var executable = setting("string", "", localized("config.rust." + protocol + "Path",
                "生成した Rust の " + name + " の実行ファイルの絶対パス（Rust を選んだときは必須）",
                "The absolute path of the generated Rust " + name + " executable (required when Rust is selected)"));
            executable.put("scope", "machine");
            properties.put(resolvedSection + ".rust." + protocol + "Path", executable);
            properties.put(resolvedSection + ".rust." + protocol + "Args", arraySetting(localized("config.rust." + protocol + "Args",
                "Rust の " + name + " への追加の引数（配列の各要素をそのまま渡す）",
                "Extra arguments to the Rust " + name + " (each element is passed as is)")));
        }
        contributes.put("configuration", ordered("title", title, "properties", properties));
        json.put("contributes", contributes);
        return json;
    }

    private static LinkedHashMap<String, Object> setting(String type, Object value, String text) {
        return ordered("type", type, "default", value, "description", text);
    }

    private static LinkedHashMap<String, Object> arraySetting(String text) {
        return ordered("type", "array", "items", Map.of("type", "string"), "default", List.of(), "description", text);
    }

    private static LinkedHashMap<String, Object> ordered(Object... pairs) {
        var map = new LinkedHashMap<String, Object>();
        for (int i = 0; i < pairs.length; i += 2) map.put((String) pairs[i], pairs[i + 1]);
        return map;
    }

    /** 2 字下げの JSON。値は Map・List・String・Number・Boolean・null。 */
    static String pretty(Object value, String indent) {
        if (value instanceof Map<?, ?> map) {
            if (map.isEmpty()) return "{}";
            var parts = new ArrayList<String>();
            String inner = indent + "  ";
            for (var entry : map.entrySet())
                parts.add(inner + Json.write(entry.getKey()) + ": " + pretty(entry.getValue(), inner));
            return "{\n" + String.join(",\n", parts) + "\n" + indent + "}";
        }
        if (value instanceof List<?> list) {
            if (list.isEmpty()) return "[]";
            if (list.stream().allMatch(item -> item instanceof String))
                return "[" + String.join(", ", list.stream().map(Json::write).toList()) + "]";
            var parts = new ArrayList<String>();
            String inner = indent + "  ";
            for (Object item : list) parts.add(inner + pretty(item, inner));
            return "[\n" + String.join(",\n", parts) + "\n" + indent + "]";
        }
        return Json.write(value);
    }

    // ---- VSIX（zip） ----------------------------------------------------------------------

    void write() throws IOException {
        var files = files();
        var manifest = Json.object(Json.read(new String(files.get("package.json"), StandardCharsets.UTF_8)));
        if (out.getParent() != null) Files.createDirectories(out.getParent());
        try (OutputStream stream = Files.newOutputStream(out)) { write(stream, files, manifest); }
    }

    static void write(OutputStream stream, Map<String, byte[]> files, Map<String, Object> manifest) throws IOException {
        var zip = new ZipOutputStream(stream, StandardCharsets.UTF_8);
        put(zip, "extension.vsixmanifest", vsixManifest(manifest, files).getBytes(StandardCharsets.UTF_8));
        put(zip, "[Content_Types].xml", contentTypes(files.keySet()).getBytes(StandardCharsets.UTF_8));
        for (var entry : files.entrySet()) put(zip, "extension/" + entry.getKey(), entry.getValue());
        zip.finish();
    }

    private static void put(ZipOutputStream zip, String path, byte[] bytes) throws IOException {
        var entry = new ZipEntry(path);
        entry.setTimeLocal(FIXED_TIME);
        zip.putNextEntry(entry);
        zip.write(bytes);
        zip.closeEntry();
    }

    private static final Map<String, String> MIME = Map.ofEntries(
        Map.entry(".json", "application/json"), Map.entry(".js", "application/javascript"),
        Map.entry(".jar", "application/java-archive"), Map.entry(".md", "text/markdown"),
        Map.entry(".txt", "text/plain"), Map.entry(".png", "image/png"), Map.entry(".svg", "image/svg+xml"),
        Map.entry(".xml", "text/xml"), Map.entry(".vsixmanifest", "text/xml"));

    static String contentTypes(Iterable<String> paths) {
        var defaults = new TreeMap<String, String>();
        defaults.put(".vsixmanifest", "text/xml");
        var overrides = new TreeMap<String, String>();
        for (String path : paths) {
            String file = path.substring(path.lastIndexOf('/') + 1);
            int dot = file.lastIndexOf('.');
            if (dot <= 0) overrides.put("/extension/" + path, "text/plain");
            else {
                String extension = file.substring(dot).toLowerCase(Locale.ROOT);
                defaults.put(extension, MIME.getOrDefault(extension, "application/octet-stream"));
            }
        }
        var out = new StringBuilder("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
            + "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n");
        defaults.forEach((extension, type) -> out.append("  <Default Extension=\"").append(xml(extension))
            .append("\" ContentType=\"").append(type).append("\"/>\n"));
        overrides.forEach((part, type) -> out.append("  <Override PartName=\"").append(xml(part))
            .append("\" ContentType=\"").append(type).append("\"/>\n"));
        return out.append("</Types>\n").toString();
    }

    static String vsixManifest(Map<String, Object> manifest, Map<String, byte[]> files) {
        String name = text(manifest, "name", "");
        String displayName = text(manifest, "displayName", name);
        String engine = (String) Json.object(orEmpty(manifest.get("engines"))).get("vscode");
        var categories = new ArrayList<String>();
        for (Object category : Json.array(orEmptyList(manifest.get("categories")))) categories.add(String.valueOf(category));
        var tags = new ArrayList<String>();
        for (Object language : Json.array(orEmptyList(Json.object(orEmpty(manifest.get("contributes"))).get("languages")))) {
            var map = Json.object(language);
            if (map.get("id") instanceof String id) tags.add(id);
            for (Object extension : Json.array(orEmptyList(map.get("extensions"))))
                tags.add("__ext_" + String.valueOf(extension).replaceFirst("^\\.", ""));
        }
        var out = new StringBuilder();
        out.append("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n")
            .append("<PackageManifest Version=\"2.0.0\" xmlns=\"http://schemas.microsoft.com/developer/vsx-schema/2011\"")
            .append(" xmlns:d=\"http://schemas.microsoft.com/developer/vsx-schema-design/2011\">\n")
            .append("  <Metadata>\n")
            .append("    <Identity Language=\"en-US\" Id=\"").append(xml(name)).append("\" Version=\"")
            .append(xml(text(manifest, "version", ""))).append("\" Publisher=\"").append(xml(text(manifest, "publisher", ""))).append("\"/>\n")
            .append("    <DisplayName>").append(xml(displayName)).append("</DisplayName>\n")
            .append("    <Description xml:space=\"preserve\">").append(xml(localized(text(manifest, "description", ""), files)))
            .append("</Description>\n")
            .append("    <Tags>").append(xml(String.join(",", tags))).append("</Tags>\n")
            .append("    <Categories>").append(xml(String.join(",", categories))).append("</Categories>\n")
            .append("    <GalleryFlags>Public</GalleryFlags>\n")
            .append("    <Properties>\n")
            .append("      <Property Id=\"Microsoft.VisualStudio.Code.Engine\" Value=\"").append(xml(engine == null ? "*" : engine)).append("\"/>\n")
            .append("      <Property Id=\"Microsoft.VisualStudio.Code.ExtensionDependencies\" Value=\"\"/>\n")
            .append("      <Property Id=\"Microsoft.VisualStudio.Code.ExtensionPack\" Value=\"\"/>\n")
            .append("      <Property Id=\"Microsoft.VisualStudio.Code.ExtensionKind\" Value=\"workspace\"/>\n")
            .append("      <Property Id=\"Microsoft.VisualStudio.Code.LocalizedLanguages\" Value=\"\"/>\n")
            .append("      <Property Id=\"Microsoft.VisualStudio.Services.GitHubFlavoredMarkdown\" Value=\"true\"/>\n")
            .append("      <Property Id=\"Microsoft.VisualStudio.Services.Content.Pricing\" Value=\"Free\"/>\n")
            .append("    </Properties>\n");
        String license = files.containsKey("LICENSE") ? "LICENSE" : files.containsKey("LICENSE.txt") ? "LICENSE.txt"
            : files.containsKey("LICENSE.md") ? "LICENSE.md" : null;
        if (license != null) out.append("    <License>extension/").append(license).append("</License>\n");
        out.append("  </Metadata>\n")
            .append("  <Installation>\n    <InstallationTarget Id=\"Microsoft.VisualStudio.Code\"/>\n  </Installation>\n")
            .append("  <Dependencies/>\n")
            .append("  <Assets>\n")
            .append("    <Asset Type=\"Microsoft.VisualStudio.Code.Manifest\" Path=\"extension/package.json\" Addressable=\"true\"/>\n");
        if (files.containsKey("README.md"))
            out.append("    <Asset Type=\"Microsoft.VisualStudio.Services.Content.Details\" Path=\"extension/README.md\" Addressable=\"true\"/>\n");
        if (license != null)
            out.append("    <Asset Type=\"Microsoft.VisualStudio.Services.Content.License\" Path=\"extension/").append(license)
                .append("\" Addressable=\"true\"/>\n");
        return out.append("  </Assets>\n</PackageManifest>\n").toString();
    }

    private static String xml(String text) {
        return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;");
    }

    /** 試験用: VSIX を byte 列で返す。 */
    byte[] bytes() throws IOException {
        var files = files();
        var manifest = Json.object(Json.read(new String(files.get("package.json"), StandardCharsets.UTF_8)));
        var buffer = new ByteArrayOutputStream();
        write(buffer, files, manifest);
        return buffer.toByteArray();
    }
}
