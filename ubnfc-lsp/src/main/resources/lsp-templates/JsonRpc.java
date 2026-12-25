package __PACKAGE__;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;

/**
 * LSP の JSON-RPC 2.0 を stdio で受ける。
 *
 * <p>読み取りだけを別のスレッドで行い、要求と通知は<b>届いた順に 1 つずつ</b>処理する。
 * {@code $/cancelRequest} は順番を待たずに効き、まだ応答していない要求を {@code RequestCancelled} で返す。
 *
 * <p>待ち時間を渡すと、{@code didChange} の解析と診断を、変更が止まってからその時間が過ぎるまで待つ（#280）。
 * 診断を送る直前に、その文書の新しい変更か閉じる通知がもう届いていれば、古い診断なので送らない。
 */
final class JsonRpc {
    private static final String DID_CHANGE = "textDocument/didChange";
    static final int PARSE_ERROR = -32700;
    static final int INVALID_REQUEST = -32600;
    static final int METHOD_NOT_FOUND = -32601;
    static final int INVALID_PARAMS = -32602;
    static final int INTERNAL_ERROR = -32603;
    static final int REQUEST_CANCELLED = -32800;

    /** 知らない method。 */
    static final class UnknownMethod extends RuntimeException {
        private static final long serialVersionUID = 1L;
        UnknownMethod(String method) { super("Unsupported request method: " + method, null, false, false); }
    }

    /** 子のサーバーが返した誤りを、そのまま要求の応答にする（範囲の振り分け、#275）。 */
    static final class Failure extends RuntimeException {
        private static final long serialVersionUID = 1L;
        final int code;
        Failure(int code, String message) {
            super(message, null, false, false);
            this.code = code;
        }
    }

    interface Handler {
        /** 要求の結果（JSON の値）。知らない method は {@link UnknownMethod}。 */
        Object request(String method, Map<String, Object> params) throws IOException;

        /** 通知。知らない method は無視する。 */
        void notify(String method, Map<String, Object> params) throws IOException;

        /** {@code didChange} の本文だけを受け取り、解析は {@link #settle} まで待つ。戻り値は文書の uri（何も変えなければ null）。 */
        String change(Map<String, Object> params) throws IOException;

        /** 変更が止まった文書を解析し、診断を送る。 */
        void settle(String uri) throws IOException;
    }

    private static final class Message {
        final Object id;
        final boolean request;
        final String method;
        final Object params;
        volatile boolean cancelled;

        Message(Map<String, Object> json) {
            id = json.get("id");
            request = json.containsKey("id");
            method = (String) json.get("method");
            params = json.get("params");
        }

        /** 対象の文書の uri。無ければ null。 */
        String uri() {
            return params instanceof Map<?, ?> map && map.get("textDocument") instanceof Map<?, ?> document
                && document.get("uri") instanceof String uri ? uri : null;
        }
    }

    private record Invalid(int code, String message) {}
    private record End(IOException error) {}

    private final OutputStream output;
    private final LinkedBlockingQueue<Object> queue = new LinkedBlockingQueue<>();
    private final Map<Object, Message> waiting = new ConcurrentHashMap<>();
    /** 解析を待っている文書 → 待ち終わる時刻（{@code System.nanoTime}）。 */
    private final Map<String, Long> pending = new LinkedHashMap<>();
    private long delay;

    JsonRpc(OutputStream output) { this.output = new BufferedOutputStream(output); }

    /** 文書の診断を送る。待ち時間があり、その文書の次の版（か閉じる通知）がもう届いていれば送らない。 */
    void publish(String uri, Object params) throws IOException {
        if (delay > 0 && superseded(uri)) return;
        StdioFrames.write(output, Json.of("jsonrpc", "2.0", "method", "textDocument/publishDiagnostics", "params", params));
    }

    private boolean superseded(String uri) {
        for (Object next : queue)
            if (next instanceof Message message && !message.request && uri.equals(message.uri())
                    && (message.method.equals(DID_CHANGE) || message.method.equals("textDocument/didClose"))) return true;
        return false;
    }

    /** 次の 1 通を待つ。待っているあいだに変更が落ち着いた文書は、ここで解析して診断を送る。 */
    private Object next(Handler handler) throws IOException, InterruptedException {
        for (;;) {
            if (pending.isEmpty()) return queue.take();
            long now = System.nanoTime();
            long wait = Long.MAX_VALUE;
            String due = null;
            for (var entry : pending.entrySet()) {
                long left = entry.getValue() - now;
                if (left <= 0 && !superseded(entry.getKey())) {
                    due = entry.getKey();
                    break;
                }
                wait = Math.min(wait, Math.max(0, left));
            }
            if (due != null) {
                pending.remove(due);
                try {
                    handler.settle(due);
                } catch (RuntimeException | StackOverflowError failure) {
                    failure.printStackTrace();
                }
                continue;
            }
            Object next = queue.poll(wait, TimeUnit.NANOSECONDS);
            if (next != null) return next;
        }
    }

    /** 待っている解析を、通知に合わせて足す・取り消す。取り消すのは、その通知が今の版の診断を送るとき。 */
    private void notification(Message message, Handler handler) throws IOException {
        if (delay <= 0 || !message.method.equals(DID_CHANGE)) {
            announce(message.method, message.params, handler);
            if (message.method.startsWith("workspace/didChange")) pending.clear();
            else if (message.method.startsWith("textDocument/did") && message.uri() != null) pending.remove(message.uri());
            return;
        }
        String[] changed = {null};
        guard(message.method, () -> changed[0] = handler.change(Json.object(message.params)));
        // 形の壊れた変更でも、これが来たために送らなかった診断があるかもしれないので、今の版の診断を送る。
        String uri = changed[0] != null ? changed[0] : message.uri();
        if (uri != null) pending.put(uri, System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(delay));
    }

    /**
     * {@code exit} か入力の終わりまで処理する。戻り値は {@code exit} を受けたか。
     * {@code delay} は {@code didChange} の後に解析を待つ時間（ミリ秒）。0 なら変更ごとにすぐ解析して送る。
     */
    boolean serve(InputStream input, Handler handler, long delay) throws IOException {
        this.delay = delay;
        var reader = new Thread(() -> read(new BufferedInputStream(input)), "lsp-reader");
        reader.setDaemon(true);
        reader.start();
        try {
            for (;;) {
                Object next = next(handler);
                if (next instanceof End end) {
                    if (end.error() != null) throw end.error();
                    return false;
                }
                if (next instanceof Invalid invalid) reply(null, "error", error(invalid.code(), invalid.message()));
                else if (next instanceof Message message) {
                    if (message.request) handle(message, handler);
                    else if ("exit".equals(message.method)) return true;
                    else notification(message, handler);
                }
            }
        } catch (InterruptedException error) {
            Thread.currentThread().interrupt();
            return false;
        }
    }

    private void read(InputStream input) {
        IOException failure = null;
        try {
            for (String body; (body = StdioFrames.read(input)) != null; ) accept(body);
        } catch (IOException error) {
            failure = error;
        } finally {
            queue.add(new End(failure));
        }
    }

    private void accept(String body) {
        Object json;
        try {
            json = Json.read(body);
        } catch (IllegalArgumentException error) {
            queue.add(new Invalid(PARSE_ERROR, error.getMessage()));
            return;
        }
        if (!(json instanceof Map<?, ?>)) {
            queue.add(new Invalid(INVALID_REQUEST, "JSON object ではありません"));
            return;
        }
        var object = Json.object(json);
        if (!(object.get("method") instanceof String)) {
            // このサーバーは要求を送らないので、応答は読み捨てる。
            if (!object.containsKey("result") && !object.containsKey("error"))
                queue.add(new Invalid(INVALID_REQUEST, "method がありません"));
            return;
        }
        var message = new Message(object);
        if (!message.request && message.method.equals("$/cancelRequest")) {
            Object id = message.params instanceof Map<?, ?> params ? params.get("id") : null;
            var target = id == null ? null : waiting.get(id);
            if (target != null) target.cancelled = true;
            return;
        }
        if (message.id != null) waiting.put(message.id, message);
        queue.add(message);
    }

    private void handle(Message message, Handler handler) throws IOException {
        var response = message.cancelled ? null : answer(message.id, message.method, message.params, handler);
        if (message.id != null) waiting.remove(message.id, message);
        if (message.cancelled) response = response(message.id, "error", error(REQUEST_CANCELLED, "The request has been cancelled"));
        StdioFrames.write(output, response);
    }

    /** 要求 1 つを処理した応答（{@code jsonrpc}・{@code id} と、{@code result} か {@code error}）。 */
    static Map<String, Object> answer(Object id, String method, Object params, Handler handler) throws IOException {
        Object result = null;
        Object error = null;
        try {
            result = handler.request(method, Json.object(params));
        } catch (Failure failure) {
            error = error(failure.code, failure.getMessage());
        } catch (UnknownMethod unknown) {
            error = error(METHOD_NOT_FOUND, unknown.getMessage());
        } catch (Json.ShapeException shape) {
            error = error(INVALID_PARAMS, shape.getMessage());
        } catch (RuntimeException | StackOverflowError failure) {
            failure.printStackTrace();
            error = error(INTERNAL_ERROR, "Internal error.");
        }
        return error == null ? response(id, "result", result) : response(id, "error", error);
    }

    /** 通知 1 つを処理する。通知には応答できないので、誤りは標準エラーに書いて続ける。 */
    static void announce(String method, Object params, Handler handler) throws IOException {
        guard(method, () -> handler.notify(method, Json.object(params)));
    }

    @FunctionalInterface
    private interface Step { void run() throws IOException; }

    private static void guard(String method, Step step) throws IOException {
        try {
            step.run();
        } catch (Json.ShapeException shape) {
            System.err.println(method + ": " + shape.getMessage());
        } catch (RuntimeException | StackOverflowError failure) {
            // 通知には応答できない。サーバーは続ける。
            failure.printStackTrace();
        }
    }

    private static Map<String, Object> error(int code, String message) { return Json.of("code", code, "message", message); }

    /** {@code id} と {@code result} は null でも書く。 */
    private void reply(Object id, String key, Object value) throws IOException {
        StdioFrames.write(output, response(id, key, value));
    }

    private static Map<String, Object> response(Object id, String key, Object value) {
        var response = new LinkedHashMap<String, Object>();
        response.put("jsonrpc", "2.0");
        response.put("id", id);
        response.put(key, value);
        return response;
    }
}
