package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;

import java.net.URLClassLoader;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.unlaxer.ubnfc.java.ir.IrReader;

/** 生成・コンパイル・JSON-RPC 往復を含む段階 5 の golden。更新後は必ず通常実行でも照合する。 */
class Stage5GoldenTest {
    private static final Path SCENARIOS = Path.of("src/test/resources/stage5");

    @Test void generatedCapabilitiesAndEvaluator(@TempDir Path work) throws Exception {
        Path sources = work.resolve("sources");
        Path classes = work.resolve("classes");
        Files.createDirectories(classes);
        Path example = Path.of("../examples/stage5-debug");
        generate(example.resolve("stage5.ir.json"), sources, "stage5", true);
        generate(Path.of("../ir/fixtures/unlaxer-dsl__grammar__ubnf.ubnf.ir.json"), sources, "ubnf", false);
        Files.copy(example.resolve("src/SumEvaluatorBridge.java"), sources.resolve("SumEvaluatorBridge.java"));
        for (String file : List.of("DemoSignatureHelp.java", "DemoDocumentFormatter.java", "DemoSyntaxQuickFix.java"))
            Files.copy(SCENARIOS.resolve(file), sources.resolve(file));
        Generated.compile(sources, classes);
        Generated.compileScenarios(List.of(SCENARIOS.resolve("Stage5Scenario.java"),
            SCENARIOS.resolve("QuickFixScenario.java")), classes);
        try (var loader = new URLClassLoader(new java.net.URL[]{classes.toUri().toURL()}, getClass().getClassLoader())) {
            Object result = loader.loadClass("Stage5Scenario").getMethod("run", Path.class).invoke(null, work);
            assertNotNull(result);
            for (var entry : ((Map<?, ?>) result).entrySet()) {
                Path golden = Path.of("src/test/resources/stage5", entry.getKey() + ".json");
                String actual = (String) entry.getValue();
                if (Boolean.getBoolean("ubnfc.golden.update")) Files.writeString(golden, actual);
                assertEquals(Files.readString(golden), actual, entry.getKey().toString());
            }
        }
    }

    private static void generate(Path ir, Path out, String name, boolean dap) throws Exception {
        String parser = "org.unlaxer.ubnfc.examples." + name + ".generated";
        org.unlaxer.ubnfc.java.Main.main(new String[]{"--ir", ir.toString(), "--out", out.toString(),
            "--package", parser, "--no-emit-driver"});
        var lsp = new LspEmitter(IrReader.read(ir), "org.unlaxer.ubnfc.examples." + name + ".lsp",
            parser, name, null, null, null);
        lsp.write(out);
        if (dap) new DapEmitter(lsp, null).write(out);
    }
}
