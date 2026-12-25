package org.unlaxer.ubnfc.java;

import static org.junit.jupiter.api.Assertions.*;
import java.io.IOException;
import java.net.URLClassLoader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.stream.Stream;
import javax.tools.ToolProvider;
import org.junit.jupiter.api.Test;
import org.unlaxer.ubnfc.java.emit.JavaEmitter;
import org.unlaxer.ubnfc.java.ir.IrReader;
import org.unlaxer.ubnfc.java.ir.Json;

/**
 * #270: {@code --support-package} で、複数の文法の共通部分（api・internal・rt）を 1 組にする。
 * 共通部分は文法によらず同じ bytes で、版の印（{@code api/SupportVersion}）を持つ。別の版の共通部分と混ざったら、
 * 生成時（出力先に違う bytes がある）とパーサーの読み込み時（指紋が違う）に分かる誤りにする。
 */
class SupportPackageTest {
    private static final Path TINY = Path.of("../ir/examples/tinycalc.ir.json");
    private static final Path OPERATORS = Path.of("src/test/resources/ir/operators.ir.json");
    private static final String SUPPORT = "com.example.shared.ubnfc";
    private static final String SUPPORT_DIR = SUPPORT.replace('.', '/');

    private static Path temp() throws IOException { return Files.createTempDirectory("ubnfc-support"); }
    private static void delete(Path root) throws IOException {
        if (!Files.exists(root)) return;
        try (Stream<Path> files = Files.walk(root)) {
            for (Path p : files.sorted(Comparator.reverseOrder()).toList()) Files.delete(p);
        }
    }
    private static void generate(Path ir, Path out, String... extra) throws Exception {
        var args = new ArrayList<>(List.of("--ir", ir.toString(), "--out", out.toString()));
        args.addAll(List.of(extra));
        Main.main(args.toArray(String[]::new));
    }
    /** 相対パス → 内容。 */
    private static Map<String, String> tree(Path root) throws IOException {
        var result = new TreeMap<String, String>();
        try (Stream<Path> files = Files.walk(root)) {
            for (Path p : files.filter(Files::isRegularFile).toList())
                result.put(root.relativize(p).toString().replace('\\', '/'), Files.readString(p, StandardCharsets.UTF_8));
        }
        return result;
    }
    private static Path compile(Path src) throws IOException {
        var compiler = ToolProvider.getSystemJavaCompiler(); assertNotNull(compiler);
        var messages = new javax.tools.DiagnosticCollector<javax.tools.JavaFileObject>();
        Path classes = Files.createDirectories(src.resolveSibling("classes"));
        try (var manager = compiler.getStandardFileManager(messages, null, StandardCharsets.UTF_8); var walk = Files.walk(src)) {
            var files = walk.filter(p -> p.toString().endsWith(".java")).sorted().map(Path::toFile).toList();
            boolean ok = compiler.getTask(null, manager, messages,
                List.of("--release", "17", "-Xlint:all", "-Werror", "-d", classes.toString()), null, manager.getJavaFileObjectsFromFiles(files)).call();
            assertTrue(ok, messages.getDiagnostics().toString());
            assertTrue(messages.getDiagnostics().isEmpty(), messages.getDiagnostics().toString());
        }
        return classes;
    }
    /** {@code parse(input)} の結果の canonical JSON。 */
    private static Object canonical(ClassLoader loader, String grammarPackage, String grammar, String api, String input) throws Exception {
        Class<?> parser = loader.loadClass(grammarPackage + "." + grammar + "Parser");
        Object result = parser.getMethod("parse", CharSequence.class).invoke(null, input);
        Class<?> json = loader.loadClass(api + ".Json");
        return Json.read((String) json.getMethod("canonical", loader.loadClass(api + ".ParseResult")).invoke(null, result));
    }
    private static List<String> inputs(Path corpus) throws IOException {
        var inputs = new ArrayList<String>();
        for (Object row : (List<?>) Json.read(Files.readString(corpus))) inputs.add((String) ((Map<?, ?>) row).get("input"));
        assertFalse(inputs.isEmpty());
        return inputs;
    }

    @Test void twoGrammarsShareOneSupportAndParseLikeBefore() throws Exception {
        Path shared = temp(), tiny = temp(), operators = temp();
        try {
            generate(TINY, shared.resolve("src"), "--support-package", SUPPORT);
            generate(OPERATORS, shared.resolve("src"), "--support-package", SUPPORT);
            var files = tree(shared.resolve("src"));
            // 共通部分は 1 組だけ（文法の package の下に api・internal・rt がない）。
            for (String path : files.keySet()) {
                if (path.startsWith(SUPPORT_DIR + "/")) continue;
                assertFalse(path.matches(".*/(api|internal|rt)/.*"), path);
            }
            assertEquals(1, files.keySet().stream().filter(p -> p.endsWith("/api/Span.java")).count());
            assertTrue(files.containsKey(SUPPORT_DIR + "/" + JavaEmitter.SUPPORT_VERSION_FILE));
            assertTrue(files.containsKey("org/unlaxer/tinycalc/generated/TinyCalcParser.java"));
            assertTrue(files.containsKey("org/example/operators/OperatorsParser.java"));
            for (var file : files.entrySet()) {
                if (!file.getKey().startsWith(SUPPORT_DIR + "/"))
                    assertFalse(file.getValue().matches("(?s).*(generated|operators)\\.(api|internal|rt)\\..*"), "文法の側は共通部分を指す: " + file.getKey());
            }

            Path sharedClasses = compile(shared.resolve("src"));
            generate(TINY, tiny.resolve("src"));
            generate(OPERATORS, operators.resolve("src"));
            try (var sharedLoader = new URLClassLoader(new java.net.URL[]{sharedClasses.toUri().toURL()}, ClassLoader.getPlatformClassLoader());
                 var tinyLoader = new URLClassLoader(new java.net.URL[]{compile(tiny.resolve("src")).toUri().toURL()}, ClassLoader.getPlatformClassLoader());
                 var operatorsLoader = new URLClassLoader(new java.net.URL[]{compile(operators.resolve("src")).toUri().toURL()}, ClassLoader.getPlatformClassLoader())) {
                // 既存の試験（BackendTest）と同じ入力で、文法ごとの共通部分を持つ生成物と同じ結果を返す。
                for (String input : inputs(Path.of("src/test/resources/golden/tinycalc.json")))
                    assertEquals(canonical(tinyLoader, "org.unlaxer.tinycalc.generated", "TinyCalc", "org.unlaxer.tinycalc.generated.api", input),
                        canonical(sharedLoader, "org.unlaxer.tinycalc.generated", "TinyCalc", SUPPORT + ".api", input), input);
                for (String input : inputs(Path.of("../examples/handwritten-target/java/src/test/resources/corpus/operators.json")))
                    assertEquals(canonical(operatorsLoader, "org.example.operators", "Operators", "org.example.operators.api", input),
                        canonical(sharedLoader, "org.example.operators", "Operators", SUPPORT + ".api", input), input);
            }
        } finally { delete(shared); delete(tiny); delete(operators); }
    }

    @Test void supportIsTheSameBytesForEveryGrammarAndRegenerationKeepsIt() throws Exception {
        Path a = temp(), b = temp();
        try {
            generate(TINY, a, "--support-package", SUPPORT, "--no-emit-driver");
            generate(OPERATORS, b, "--support-package", SUPPORT);
            var supportA = tree(a.resolve(SUPPORT_DIR));
            assertEquals(supportA, tree(b.resolve(SUPPORT_DIR)), "共通部分は文法と driver の有無によらない");
            assertEquals(JavaEmitter.supportSources(SUPPORT).size(), supportA.size());
            var before = tree(a);
            generate(TINY, a, "--support-package", SUPPORT, "--no-emit-driver");
            generate(OPERATORS, a, "--support-package", SUPPORT, "--no-emit-driver");
            generate(TINY, a, "--support-package", SUPPORT, "--no-emit-driver");
            var after = tree(a);
            assertEquals(supportA, tree(a.resolve(SUPPORT_DIR)), "2 回目以降の生成で共通部分は変わらない");
            for (var file : before.entrySet()) assertEquals(file.getValue(), after.get(file.getKey()), file.getKey());
        } finally { delete(a); delete(b); }
    }

    @Test void withoutTheOptionNothingChanges() throws Exception {
        var ir = IrReader.read(TINY);
        var plain = new JavaEmitter(ir, null, true, false, false).sources();
        assertEquals(plain, new JavaEmitter(ir, null, true, false, false, null).sources());
        assertTrue(plain.keySet().stream().allMatch(p -> p.startsWith("org/unlaxer/tinycalc/generated/")), plain.keySet().toString());
        assertTrue(plain.keySet().stream().noneMatch(p -> p.endsWith("SupportVersion.java")));
        assertTrue(plain.values().stream().noneMatch(s -> s.contains("SupportVersion")));
    }

    @Test void generationRefusesToMixWithAnotherVersion() throws Exception {
        Path out = temp();
        try {
            generate(TINY, out, "--support-package", SUPPORT, "--no-emit-driver");
            // 別の版の ubnfc が出した共通部分を真似る: 中身の 1 ファイルと版の印が違う。
            Path session = out.resolve(SUPPORT_DIR + "/internal/Session.java");
            Files.writeString(session, Files.readString(session) + "// older ubnfc\n");
            Path mark = out.resolve(SUPPORT_DIR + "/" + JavaEmitter.SUPPORT_VERSION_FILE);
            String fingerprint = JavaEmitter.supportFingerprint(SUPPORT);
            Files.writeString(mark, Files.readString(mark).replace(fingerprint, "0123456789abcdef"));
            var before = tree(out);
            var error = assertThrows(IOException.class, () -> generate(OPERATORS, out, "--support-package", SUPPORT, "--no-emit-driver"));
            assertTrue(error.getMessage().contains("0123456789abcdef"), error.getMessage());
            assertTrue(error.getMessage().contains(fingerprint), error.getMessage());
            assertTrue(error.getMessage().contains("生成し直してください"), error.getMessage());
            assertEquals(before, tree(out), "何も書かない（2 つ目の文法も出さない）");
        } finally { delete(out); }
    }

    @Test void parserRefusesSupportWithAnotherFingerprintAtLoadTime() throws Exception {
        Path out = temp();
        try {
            generate(TINY, out.resolve("src"), "--support-package", SUPPORT, "--no-emit-driver");
            // 共通部分だけを別の版と差し替えた（別々にコンパイルした jar を混ぜた）状況。
            Path mark = out.resolve("src/" + SUPPORT_DIR + "/" + JavaEmitter.SUPPORT_VERSION_FILE);
            Files.writeString(mark, Files.readString(mark).replace(JavaEmitter.supportFingerprint(SUPPORT), "0123456789abcdef"));
            Path classes = compile(out.resolve("src"));
            try (var loader = new URLClassLoader(new java.net.URL[]{classes.toUri().toURL()}, ClassLoader.getPlatformClassLoader())) {
                var error = assertThrows(ExceptionInInitializerError.class,
                    () -> Class.forName("org.unlaxer.tinycalc.generated.TinyCalcParser", true, loader));
                assertInstanceOf(IllegalStateException.class, error.getCause());
                String message = error.getCause().getMessage();
                assertTrue(message.contains("org.unlaxer.tinycalc.generated.TinyCalcParser"), message);
                assertTrue(message.contains("0123456789abcdef") && message.contains(JavaEmitter.supportFingerprint(SUPPORT)), message);
            }
        } finally { delete(out); }
    }

    @Test void supportPackageIsValidated() {
        assertThrows(IllegalArgumentException.class, () -> generate(TINY, Path.of("unused"), "--support-package", "com.example.1bad"));
        assertThrows(IllegalArgumentException.class, () -> generate(TINY, Path.of("unused"), "--support-package", "a.b", "--support-package", "c.d"));
    }
}
