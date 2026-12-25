package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.*;

import java.net.URLClassLoader;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.stream.Stream;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/**
 * #270: パーサーを {@code --support-package} で生成したとき、LSP・DAP は共通部分（api・rt）をその package から使う。
 * 2 つの文法のパーサー・LSP と、片方の DAP を同じ出力先に生成し、共通部分 1 組でコンパイルして stdio の台本を通す。
 */
class SupportPackageTest {
    private static final String SUPPORT = "stdio.support";

    @Test void twoServersShareOneSupport(@TempDir Path work) throws Exception {
        Path stage5 = Path.of("../examples/stage5-debug/stage5.ir.json");
        Path tiny = Path.of("../ir/examples/tinycalc.ir.json");
        Path sources = work.resolve("sources");
        Path classes = work.resolve("classes");
        org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir", stage5.toString(), "--out", sources.toString(),
            "--package", "stdio.generated", "--no-emit-driver", "--support-package", SUPPORT});
        org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir", tiny.toString(), "--out", sources.toString(),
            "--package", "tiny.generated", "--no-emit-driver", "--support-package", SUPPORT});
        Main.main(new String[]{"--emit-lsp", "--emit-dap", "--ir", stage5.toString(), "--out", sources.toString(),
            "--package", "stdio.lsp", "--parser-package", "stdio.generated", "--language-id", "stage5", "--support-package", SUPPORT});
        var lsp = new LspEmitter(IrReader.read(tiny), "tiny.lsp", "tiny.generated", null, null, null, null).supportPackage(SUPPORT);
        assertEquals(SUPPORT, lsp.supportPackage());
        lsp.write(sources);

        try (Stream<Path> files = Files.walk(sources)) {
            var paths = files.filter(Files::isRegularFile).map(p -> sources.relativize(p).toString().replace('\\', '/')).toList();
            assertTrue(paths.contains("stdio/support/api/Span.java"));
            assertTrue(paths.stream().noneMatch(p -> p.matches("(stdio|tiny)/generated/(api|internal|rt)/.*")), paths.toString());
            for (String path : paths) {
                if (path.startsWith("stdio/support/")) continue;
                String source = Files.readString(sources.resolve(path));
                assertFalse(source.matches("(?s).*generated\\.(api|internal|rt)\\..*"), "共通部分を指す: " + path);
            }
        }
        Generated.compile(sources, classes);
        Generated.compileScenarios(List.of(Path.of("src/test/resources/stdio/StdioScenario.java")), classes);
        try (var loader = new URLClassLoader(new java.net.URL[]{classes.toUri().toURL()}, getClass().getClassLoader())) {
            loader.loadClass("StdioScenario").getMethod("run").invoke(null);
        }
    }

    @Test void withoutSupportPackageTheTemplatesUseTheParserPackage() throws Exception {
        Path tiny = Path.of("../ir/examples/tinycalc.ir.json");
        var plain = new LspEmitter(IrReader.read(tiny), "tiny.lsp", "tiny.generated", null, null, null, null);
        assertEquals("tiny.generated", plain.supportPackage());
        assertEquals(plain.sources(), new LspEmitter(IrReader.read(tiny), "tiny.lsp", "tiny.generated", null, null, null, null)
            .supportPackage(null).sources());
        assertTrue(plain.sources().values().stream().anyMatch(s -> s.contains("tiny.generated.api.")));
        assertThrows(IllegalArgumentException.class, () -> plain.supportPackage("a.1b"));
    }
}
