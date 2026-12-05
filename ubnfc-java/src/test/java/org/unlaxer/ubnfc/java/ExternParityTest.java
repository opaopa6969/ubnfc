package org.unlaxer.ubnfc.java;

import static org.junit.jupiter.api.Assertions.*;
import static org.unlaxer.ubnfc.java.CompilerHarness.*;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Proxy;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Map;
import java.util.concurrent.atomic.AtomicInteger;
import org.junit.jupiter.api.Test;
import org.unlaxer.ubnfc.java.ir.IrReader;
import org.unlaxer.ubnfc.java.ir.Json;

class ExternParityTest {
    @Test void sharedScannerObservationsAndDiagnosticRetry() throws Exception {
        String previous = System.getProperty("ubnfc.factor");
        System.setProperty("ubnfc.factor", "false");
        try {
            var ir = IrReader.read(Path.of("../fixtures/driver-parity/extern.ir.json"));
            String id = "ExternProbe::SCAN";
            try (var h = new CompilerHarness(ir, "test.externparity")) {
                var scannerType = h.loader.loadClass(h.pkg + ".api.TokenScanner");
                var resultType = h.loader.loadClass(h.pkg + ".api.TokenScanner$ScanResult");
                var resultCtor = resultType.getConstructor(boolean.class, int.class, int.class, int.class, int.class, List.class, List.class);
                var diagnosticCtor = h.loader.loadClass(h.pkg + ".api.TokenScanner$ScanDiagnostic").getConstructor(int.class, String.class);
                var effectCtor = h.loader.loadClass(h.pkg + ".api.TokenScanner$Effect").getConstructor(String.class, String.class, int.class, int.class);
                for (Object item : Json.array(Json.read(Files.readString(Path.of("../fixtures/driver-parity/extern.json"))))) {
                    var row = Json.object(item);
                    String input = (String) row.get("input");
                    for (boolean memo : List.of(false, true)) for (boolean diagnostics : List.of(false, true)) {
                        var calls = new AtomicInteger();
                        Object scanner = Proxy.newProxyInstance(h.loader, new Class<?>[]{scannerType}, (proxy, method, args) -> {
                            calls.incrementAndGet();
                            assertEquals(0, get(args[1], "consumed"));
                            boolean ok = input.startsWith("'");
                            int end = ok ? input.lastIndexOf('\'') + 1 : 0;
                            if (ok) assertEquals(((Number) row.get("scannerEndUtf16")).intValue(), end);
                            return resultCtor.newInstance(ok, end, end, ok ? 1 : 0, ok ? end - 1 : 0,
                                ok ? List.of() : List.of(diagnosticCtor.newInstance(input.length(), "SCAN")),
                                ok ? List.of(effectCtor.newInstance("declare", "value", 1, 1)) : List.of());
                        });
                        Object options = h.options(true, true, false, memo, Map.of(id, scanner));
                        options = h.options.getMethod("withObservations", boolean.class, boolean.class).invoke(options, true, diagnostics);
                        Object result = h.parse(input, options);
                        assertEquals(row.get("accepted"), ok(result), input);
                        assertEquals(((Number) row.get("consumed")).intValue(), get(result, "consumedCp"));
                        assertEquals(((Number) row.get("matched")).intValue(), get(result, "matchedCp"));
                        assertEquals(((Number) row.get("calls")).intValue() * (!ok(result) && !diagnostics ? 2 : 1), calls.get());
                        var declarations = (List<?>) get(get(result, "scope"), "declarations");
                        assertEquals(((Number) row.get("declarations")).intValue(), declarations.size());
                        if (ok(result)) {
                            assertEquals(row.get("text"), Json.object(Json.object(h.canonical(result)).get("fields")).get("text"));
                            Object span = get(((List<?>) get(result, "captures")).getFirst(), "span");
                            assertEquals(((Number) Json.array(row.get("capture")).get(0)).intValue(), get(span, "start"));
                            assertEquals(((Number) Json.array(row.get("capture")).get(1)).intValue(), get(span, "end"));
                            assertEquals("value", get(declarations.getFirst(), "name"));
                            assertEquals(1, get(declarations.getFirst(), "offsetCp"));
                        } else {
                            Object diag = get(result, "diagnostics");
                            assertEquals(((Number) row.get("farthest")).intValue(), get(diag, "farthestCp"));
                            assertEquals(row.get("expected"), get(diag, "farthestExpected"));
                        }
                    }
                }
                // JVM stack 上限を scanner から模擬し、別 Thread で再実行しないことを固定する。
                var overflowCalls = new AtomicInteger();
                Object overflow = Proxy.newProxyInstance(h.loader, new Class<?>[]{scannerType}, (proxy, method, args) -> {
                    overflowCalls.incrementAndGet(); throw new StackOverflowError("契約テスト");
                });
                Object limited = h.parse("'😀'y", h.options(false, true, false, true, Map.of(id, overflow)));
                assertFalse(ok(limited)); assertEquals(1, overflowCalls.get());
                assertEquals("syntax", get(get(limited, "diagnostics"), "kind"));
                assertTrue(get(get(limited, "diagnostics"), "farthestExpected").toString().contains("JVM stack limit"));
                // 登録のない Java API は設定エラー。Rust の RejectExtern は構文失敗。
                var error = assertThrows(InvocationTargetException.class, () -> h.parse("'😀'y", h.options(false, true, false, true, Map.of())));
                assertInstanceOf(IllegalArgumentException.class, error.getCause());
                assertEquals("Missing TokenScanner: " + id, error.getCause().getMessage());
            }
        } finally {
            if (previous == null) System.clearProperty("ubnfc.factor"); else System.setProperty("ubnfc.factor", previous);
        }
    }
}
