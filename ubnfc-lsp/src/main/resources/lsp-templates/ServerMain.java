package __PACKAGE__;

import java.io.InputStream;
import java.io.OutputStream;
import org.eclipse.lsp4j.launch.LSPLauncher;

/** stdio で話す LSP サーバの入口。VS Code 拡張は {@code java -jar <このjar>} で起動する。 */
public final class ServerMain {
    private ServerMain() {}

    public static void main(String[] args) throws Exception {
        String scannerClass = LanguageServerImpl.SCANNER_CLASS;
        java.nio.file.Path validator = null;
        String signatureHelpClass = null;
        String formatterClass = null;
        String quickFixClass = null;
        for (int i = 0; i < args.length; i++) {
            String option = args[i];
            // vscode-languageclient は TransportKind.stdio のとき必ずこれを足す。転送は常に stdio。
            if (option.equals("--stdio")) continue;
            if (++i == args.length) throw new IllegalArgumentException(option + " の値が必要です");
            switch (option) {
                case "--scanners" -> scannerClass = args[i];
                case "--validator" -> validator = java.nio.file.Path.of(args[i]);
                case "--signature-help" -> signatureHelpClass = args[i];
                case "--formatter" -> formatterClass = args[i];
                case "--syntax-quick-fix" -> quickFixClass = args[i];
                default -> throw new IllegalArgumentException("不明な引数: " + option);
            }
        }
        InputStream in = System.in;
        OutputStream out = System.out;
        // stdout は JSON-RPC 専用。生成物の println が混ざらないよう stderr へ寄せる。
        System.setOut(new java.io.PrintStream(new java.io.FileOutputStream(java.io.FileDescriptor.err), true,
            java.nio.charset.StandardCharsets.UTF_8));
        var server = new LanguageServerImpl(LanguageServerImpl.scanners(scannerClass), validator,
            loadProvider(signatureHelpClass, SignatureHelpProvider.class),
            loadProvider(formatterClass, DocumentFormatter.class),
            loadProvider(quickFixClass, SyntaxQuickFix.class));
        var launcher = LSPLauncher.createServerLauncher(server, in, out);
        server.connect(launcher.getRemoteProxy());
        // lsp4j の実行スレッドは入力が閉じても約 60 秒残る。exit 通知と入力の終わりで確実に畳む。
        var listening = launcher.startListening();
        server.exited().thenAccept(System::exit);
        listening.get();
        System.exit(server.exitCode());
    }

    static <T> T loadProvider(String className, Class<T> type) {
        if (className == null) return null;
        try {
            return Class.forName(className).asSubclass(type).getConstructor().newInstance();
        } catch (ReflectiveOperationException | ClassCastException error) {
            throw new IllegalArgumentException(type.getSimpleName() + " を読み込めません: " + className, error);
        }
    }
}
