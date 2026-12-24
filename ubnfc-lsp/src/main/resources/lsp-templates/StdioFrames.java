package __PACKAGE__;

import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;

/** LSP と DAP に共通の {@code Content-Length} フレーム。長さは UTF-8 の byte 数。 */
public final class StdioFrames {
    private static final int MAX_HEADER = 8192;

    private StdioFrames() {}

    /** 1 フレームの本文。フレームの境目で入力が終わっていれば null。 */
    public static String read(InputStream input) throws IOException {
        int length = -1;
        var line = new StringBuilder();
        for (int size = 0; ; size++) {
            int next = input.read();
            if (next < 0) {
                if (size == 0) return null;
                throw new EOFException("ヘッダーの途中で入力が終わりました");
            }
            if (size >= MAX_HEADER) throw new IOException("ヘッダーが長すぎます");
            if (next != '\n') {
                line.append((char) next);
                continue;
            }
            String header = line.toString().strip();
            line.setLength(0);
            if (header.isEmpty()) break;
            int colon = header.indexOf(':');
            if (colon < 0) throw new IOException("ヘッダーが不正です");
            if (!header.substring(0, colon).strip().equalsIgnoreCase("Content-Length")) continue;
            if (length >= 0) throw new IOException("Content-Length が重複しています");
            length = length(header.substring(colon + 1).strip());
        }
        if (length < 0) throw new IOException("Content-Length がありません");
        byte[] body = input.readNBytes(length);
        if (body.length != length) throw new EOFException("本文の途中で入力が終わりました");
        return new String(body, StandardCharsets.UTF_8);
    }

    private static int length(String value) throws IOException {
        try {
            int length = Integer.parseInt(value);
            if (length >= 0) return length;
        } catch (NumberFormatException error) { /* 下で断る */ }
        throw new IOException("Content-Length が不正です");
    }

    public static void write(OutputStream output, Object message) throws IOException {
        byte[] body = Json.write(message).getBytes(StandardCharsets.UTF_8);
        output.write(("Content-Length: " + body.length + "\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
        output.write(body);
        output.flush();
    }
}
