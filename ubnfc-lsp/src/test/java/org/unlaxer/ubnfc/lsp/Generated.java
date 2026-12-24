package org.unlaxer.ubnfc.lsp;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import javax.tools.ToolProvider;

/** 生成物のコンパイル。サーバ本体は、第三者の jar が 1 つも無い classpath で通す（#267）。 */
final class Generated {
    private Generated() {}

    /** {@code sources} 以下を、JDK と {@code classes} だけを見せてコンパイルする。 */
    static void compile(Path sources, Path classes) throws IOException {
        try (var paths = Files.walk(sources)) {
            compile(paths.filter(p -> p.toString().endsWith(".java")).sorted().toList(), classes, classes.toString());
        }
    }

    /** lsp4j のクライアントや JUnit を使う台本を、コンパイル済みの生成物に足す。 */
    static void compileScenarios(List<Path> files, Path classes) throws IOException {
        compile(files, classes, classes + java.io.File.pathSeparator
            + System.getProperty("surefire.test.class.path", System.getProperty("java.class.path")));
    }

    private static void compile(List<Path> files, Path classes, String classpath) throws IOException {
        Files.createDirectories(classes);
        var compiler = ToolProvider.getSystemJavaCompiler();
        assertNotNull(compiler, "JDK が必要です");
        try (var manager = compiler.getStandardFileManager(null, null, null)) {
            var options = List.of("--release", "21", "-encoding", "UTF-8", "-proc:none", "-classpath", classpath, "-d", classes.toString());
            assertEquals(true, compiler.getTask(null, manager, null, options, null,
                manager.getJavaFileObjectsFromPaths(files)).call(), "生成物のコンパイル");
        }
    }
}
