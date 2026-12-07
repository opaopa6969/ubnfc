package org.unlaxer.ubnfc.java;

import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.Test;
import static org.junit.jupiter.api.Assertions.*;

class ClassicParityTest {
    @Test
    void generatedJavaConsumersMatchThePinnedClassicFixtures() throws Exception {
        // 両 backend で同じ front・fixture・比較処理を使う。Maven の classes から Java を生成する。
        var classes = Path.of(Main.class.getProtectionDomain().getCodeSource().getLocation().toURI());
        var command = new ProcessBuilder("cargo", "test", "-p", "ubnfc-rust",
            "--test", "classic_parameterized", "--", "--nocapture")
            .directory(Path.of("..").toFile())
            .redirectErrorStream(true);
        command.environment().put("UBNFC_CLASSIC_JAVA_CLASSES", classes.toString());
        var report = java.nio.file.Files.createTempFile("classic-java-", ".log");
        try {
            var process = command.redirectOutput(report.toFile()).start();
            try {
                // 固定 corpus の全生成 consumer をコンパイルするため、共有 runner の負荷も含めて待つ。
                // タイムアウトでも比較結果を捨てず、どの test まで進んだかを CI に残す。
                assertTrue(process.waitFor(60, TimeUnit.MINUTES),
                    () -> "Classic の比較が時間内に終了しませんでした\n" + readReport(report));
                assertEquals(0, process.exitValue(),
                    () -> readReport(report));
            } finally {
                if (process.isAlive()) {
                    process.descendants().forEach(ProcessHandle::destroyForcibly);
                    process.destroyForcibly();
                    process.waitFor();
                }
            }
        } finally {
            java.nio.file.Files.deleteIfExists(report);
        }
    }

    private static String readReport(Path report) {
        try {
            return java.nio.file.Files.readString(report, StandardCharsets.UTF_8);
        } catch (java.io.IOException exception) {
            throw new java.io.UncheckedIOException(exception);
        }
    }
}
