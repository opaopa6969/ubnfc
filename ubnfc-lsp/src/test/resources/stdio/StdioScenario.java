import static org.junit.jupiter.api.Assertions.*;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import stdio.lsp.Json;
import stdio.lsp.LanguageServerImpl;
import stdio.lsp.StdioFrames;

/** 生成サーバの stdio 層を、クライアントのライブラリを使わず生のバイト列で確かめる。 */
public final class StdioScenario {
    private static final String OPEN = "{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{\"textDocument\":"
        + "{\"uri\":\"file:///a\",\"languageId\":\"x\",\"version\":1,\"text\":\"let  n=1;\"}}}";

    public static void run() throws Exception {
        bytes();
        errors();
        cancel();
        exit();
        frames();
        json();
    }

    /** lsp4j + Gson 版が返していたバイト列（key の順・escape・数値の形）と同じ。 */
    private static void bytes() throws Exception {
        String open = OPEN.replace("let  n=1;", "let n = 1");
        String range = "{\"start\":{\"line\":0,\"character\":9},\"end\":{\"line\":0,\"character\":9}}";
        assertEquals(frame("{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/publishDiagnostics\",\"params\":{\"uri\":\"file:///a\","
            + "\"diagnostics\":[{\"range\":" + range + ",\"severity\":1,\"code\":\"Let\",\"source\":\"ubnfc\","
            + "\"message\":\"構文エラー: \\u0027;\\u0027 を期待しました\",\"relatedInformation\":[{\"location\":{\"uri\":\"file:///a\","
            + "\"range\":" + range + "},\"message\":\"最深規則: Let\"}]}]}}")
            + frame("{\"jsonrpc\":\"2.0\",\"id\":\"q\",\"result\":null}"),
            serve(1, frame(open) + frame(request("\"q\"", "textDocument/signatureHelp", at()))));
    }

    private static void errors() throws Exception {
        assertEquals(List.of(error("1", -32601), error("\"b\"", -32602), error("3", -32602), error("null", -32700),
                error("null", -32600), "{\"id\":12345678901,\"result\":[]}", "{\"id\":null,\"result\":null}"),
            summary(serve(0, frame(request("1", "textDocument/unknown", "{}")) + frame(request("\"b\"", "textDocument/hover", "{}"))
                + frame(request("3", "textDocument/hover", "[1]")) + frame("{") + frame("[]")
                // 応答・知らない通知・知らない要求の取り消しは黙って読み捨てる。
                + frame("{\"jsonrpc\":\"2.0\",\"id\":9,\"result\":1}") + frame("{\"jsonrpc\":\"2.0\",\"method\":\"$/setTrace\"}")
                + frame("{\"jsonrpc\":\"2.0\",\"method\":\"$/cancelRequest\",\"params\":{\"id\":77}}")
                // 壊れた通知のあとも続ける。
                + frame("{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":{}}")
                + frame(request("12345678901", "textDocument/documentSymbol", at())) + frame(request("null", "shutdown", "{}")))));
    }

    /** 処理中の要求と待っている要求の両方を取り消せる。取り消していない要求は順に続く。 */
    private static void cancel() throws Exception {
        var started = new CountDownLatch(1);
        var release = new CountDownLatch(1);
        var server = new LanguageServerImpl(Map.of(), null, null, document -> {
            started.countDown();
            try {
                assertTrue(release.await(30, TimeUnit.SECONDS));
            } catch (InterruptedException error) {
                throw new IllegalStateException(error);
            }
            return "let n = 1;";
        });
        var executor = Executors.newSingleThreadExecutor();
        try (var toServer = new PipedOutputStream(); var input = new PipedInputStream(toServer, 65536)) {
            var output = new ByteArrayOutputStream();
            var done = executor.submit(() -> server.serve(input, output));
            send(toServer, frame(OPEN) + frame(request("1", "textDocument/formatting", at()))
                + frame(request("\"two\"", "textDocument/formatting", at())) + frame(request("3", "textDocument/hover", at())));
            assertTrue(started.await(30, TimeUnit.SECONDS));
            // 取り消しは順番を待たずに効く。その次のフレームまで読み終えるのを、書いた分が無くなることで待つ。
            send(toServer, frame(cancel("1")) + frame(cancel("\"two\"")) + frame(request("4", "shutdown", "{}")));
            while (input.available() > 0) Thread.sleep(5);
            Thread.sleep(200);
            release.countDown();
            send(toServer, frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}"));
            assertEquals(0, done.get(30, TimeUnit.SECONDS));
            var answers = summary(output.toString(StandardCharsets.UTF_8));
            assertEquals(List.of(error("1", -32800), error("\"two\"", -32800)), answers.subList(1, 3));
            assertTrue(answers.get(3).startsWith("{\"id\":3,\"result\":{\"contents\""), answers.get(3));
            assertEquals("{\"id\":4,\"result\":null}", answers.get(4));
            assertEquals(5, answers.size());
        } finally {
            executor.shutdownNow();
        }
    }

    private static void exit() throws Exception {
        String exit = frame("{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}");
        assertEquals("", serve(1, exit));
        assertEquals(1, summary(serve(0, frame(request("1", "shutdown", "{}")) + exit + "読まない")).size());
        assertEquals("", serve(1, ""));
    }

    private static void frames() throws Exception {
        assertEquals("😀", read("content-length: 4\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n😀"));
        assertNull(read(""));
        for (String broken : List.of("Content-Length: 4\r\n", "Content-Length: 4\r\n\r\nab", "Content-Length: x\r\n\r\n",
                "Content-Length: -1\r\n\r\n", "Content-Length: 1\r\nContent-Length: 1\r\n\r\na", "X: 1\r\n\r\n", "abc\r\n\r\n",
                "X: " + "a".repeat(9000) + "\r\n\r\n"))
            assertThrows(IOException.class, () -> read(broken), broken);
    }

    private static void json() {
        String text = "{\"b\":[1,-0.5,1E+3,true,null,{}],\"a\":\"\\\"\\\\\\n\\t\\b\\f\\r\\u0001\\u003c😀\\u2028\"}";
        assertEquals(text, Json.write(Json.read(text)));
        assertEquals("{\"x\":0}", Json.write(Json.of("n", null, "x", 0)));
        for (String broken : List.of("", "{", "[1,]", "{\"a\":1,\"a\":2}", "01", "1.", "'a'", "\"\\x\"", "\"\n\"", "1 2",
                "[".repeat(600) + "]".repeat(600)))
            assertThrows(IllegalArgumentException.class, () -> Json.read(broken), broken);
        // 指数の大きな数を整数へ広げない。
        for (String number : List.of("1.5", "1e999999999", "2147483648", "\"1\""))
            assertThrows(Json.ShapeException.class, () -> Json.integer(Json.object(Json.read("{\"n\":" + number + "}")), "n"), number);
    }

    private static String serve(int exitCode, String input) throws Exception {
        var output = new ByteArrayOutputStream();
        assertEquals(exitCode, new LanguageServerImpl(Map.of())
            .serve(new ByteArrayInputStream(input.getBytes(StandardCharsets.UTF_8)), output));
        return output.toString(StandardCharsets.UTF_8);
    }

    /** 応答を {@code id} と {@code result}・{@code error.code} だけにする。 */
    private static List<String> summary(String output) throws IOException {
        var input = new ByteArrayInputStream(output.getBytes(StandardCharsets.UTF_8));
        var out = new ArrayList<String>();
        for (String body; (body = StdioFrames.read(input)) != null; ) {
            var message = Json.object(Json.read(body));
            message.remove("jsonrpc");
            if (message.containsKey("error")) message.put("error", Json.object(message.get("error")).get("code"));
            out.add(Json.write(message));
        }
        return out;
    }

    private static String error(String id, int code) { return "{\"id\":" + id + ",\"error\":" + code + "}"; }
    private static String at() { return "{\"textDocument\":{\"uri\":\"file:///a\"},\"position\":{\"line\":0,\"character\":5}}"; }
    private static String cancel(String id) { return "{\"jsonrpc\":\"2.0\",\"method\":\"$/cancelRequest\",\"params\":{\"id\":" + id + "}}"; }
    private static String request(String id, String method, String params) {
        return "{\"jsonrpc\":\"2.0\",\"id\":" + id + ",\"method\":\"" + method + "\",\"params\":" + params + "}";
    }
    private static String frame(String body) {
        return "Content-Length: " + body.getBytes(StandardCharsets.UTF_8).length + "\r\n\r\n" + body;
    }
    private static void send(OutputStream output, String frames) throws IOException {
        output.write(frames.getBytes(StandardCharsets.UTF_8));
        output.flush();
    }
    private static String read(String bytes) throws IOException {
        return StdioFrames.read(new ByteArrayInputStream(bytes.getBytes(StandardCharsets.UTF_8)));
    }
}
