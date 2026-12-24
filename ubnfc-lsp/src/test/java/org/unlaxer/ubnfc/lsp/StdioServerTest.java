package org.unlaxer.ubnfc.lsp;

import java.net.URLClassLoader;
import java.nio.file.Path;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/** 生成 LSP に同梱する stdio・JSON-RPC・JSON の層（#267）。 */
class StdioServerTest {
    @Test void framesCancellationAndErrors(@TempDir Path work) throws Exception {
        Path ir = Path.of("../examples/stage5-debug/stage5.ir.json");
        Path sources = work.resolve("sources");
        Path classes = work.resolve("classes");
        org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir", ir.toString(), "--out", sources.toString(),
            "--package", "stdio.generated", "--no-emit-driver"});
        new LspEmitter(IrReader.read(ir), "stdio.lsp", "stdio.generated", "stage5", null, null, null).write(sources);
        Generated.compile(sources, classes);
        Generated.compileScenarios(List.of(Path.of("src/test/resources/stdio/StdioScenario.java")), classes);
        try (var loader = new URLClassLoader(new java.net.URL[]{classes.toUri().toURL()}, getClass().getClassLoader())) {
            loader.loadClass("StdioScenario").getMethod("run").invoke(null);
        }
    }
}
