package __PACKAGE__;

import java.io.InputStream;
import java.io.OutputStream;

/** stdio で話す LSP サーバの入口。VS Code 拡張は {@code java -jar <このjar>} で起動する。 */
public final class ServerMain {
    private ServerMain() {}

    public static void main(String[] args) throws Exception {
        String scannerClass = LanguageServerImpl.SCANNER_CLASS;
        java.nio.file.Path validator = null;
        String signatureHelpClass = null;
        String formatterClass = null;
        String quickFixClass = null;
        String semanticValidatorClass = null;
        String completionClass = null;
        String hoverClass = null;
        String semanticFixClass = null;
        String regionsClass = null;
        int delay = LanguageServerImpl.DEFAULT_DIAGNOSTICS_DELAY_MS;
        int maxDocument = LanguageServerImpl.DEFAULT_MAX_DOCUMENT_CHARS;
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
                case "--semantic-validator" -> semanticValidatorClass = args[i];
                case "--completion-provider" -> completionClass = args[i];
                case "--hover-provider" -> hoverClass = args[i];
                case "--semantic-quick-fix" -> semanticFixClass = args[i];
                case "--regions" -> regionsClass = args[i];
                case "--diagnostics-delay-ms" -> delay = Integer.parseInt(args[i]);
                case "--max-document-chars" -> maxDocument = Integer.parseInt(args[i]);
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
            loadProvider(quickFixClass, SyntaxQuickFix.class))
            .withSemanticValidator(loadProvider(semanticValidatorClass, SemanticValidator.class))
            .withCompletionProvider(loadProvider(completionClass, CompletionProvider.class))
            .withHoverProvider(loadProvider(hoverClass, HoverProvider.class))
            .withSemanticQuickFix(loadProvider(semanticFixClass, SemanticQuickFix.class))
            .withDiagnosticsDelay(delay).withMaxDocumentChars(maxDocument);
        if (regionsClass != null) {
            // #275: 範囲ごとに文法を選ぶ。このサーバーは言語 LANGUAGE_ID、子のサーバーは名前の順に足す。
            var provider = loadProvider(regionsClass, RegionProvider.class);
            var regions = new RegionServer(provider).withDiagnosticsDelay(delay).language(LanguageServerImpl.LANGUAGE_ID, server);
            new java.util.TreeMap<>(provider.languages()).forEach(regions::language);
            System.exit(regions.serve(in, out));
        }
        System.exit(server.serve(in, out));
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
