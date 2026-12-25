package __PACKAGE__;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import __API_PACKAGE__.TokenScanner;
import __PACKAGE__.Protocol.Diagnostic;
import __PACKAGE__.Protocol.Location;
import __PACKAGE__.Protocol.Position;
import __PACKAGE__.Protocol.Range;
import __PACKAGE__.Protocol.TextEdit;

/**
 * __GRAMMAR__ 用に生成された LSP サーバ（段階 5）。
 *
 * <p>提供するもの: 診断（構文・scope・前半 scope）/ definition / references / document symbols /
 * semantic tokens / completion / hover / rename / folding range / inlay hints。増分解析は無い（D-060）。
 *
 * <p>言語側の口: signature help・整形・構文の直し方（コンストラクタ）と、意味の診断・補完の候補・hover・
 * 意味の直し方（{@code with…}、#268）。
 *
 * <p>1 つの文書を範囲ごとに別の文法で読む言語では、{@link RegionServer} がこのサーバーを子として
 * {@link #exchange} で呼ぶ（#275）。
 *
 * <p>生成パーサと同じく、標準ライブラリだけで動く。通信は {@link JsonRpc}、JSON は {@link Json} が受け持ち、
 * このクラスは要求の振り分けと文書の同期を行う。応答は JSON の値（{@link Protocol} の record か {@code Map}）で返す。
 *
 * <p>増分解析は無い。文書が変わったら<b>全文を解析し直す</b>。{@code didChange} が続くあいだは待ち、最後の版だけを解析して
 * 診断を送る（{@link #withDiagnosticsDelay}、#280）。要求が来たら、待たずに今の版を解析して答える。
 * 認識モード（D-023 の二段構え）で解析し、失敗したときだけ生成パーサ自身が診断モードで
 * 決定的に再解析する。lexical（semantic tokens 用）は要求されたときだけ解析し直す。
 */
public final class LanguageServerImpl {
    private static final int SYNC_FULL = 1;
    private static final int SYMBOL_NAMESPACE = 3;
    private static final int SYMBOL_VARIABLE = 13;

    /** 文法が要求する extern token scanner を持つクラス（{@code public static Map<String,TokenScanner> ALL}）。 */
    public static final String SCANNER_CLASS = "__SCANNER_CLASS__";
    public static final String LANGUAGE_ID = "__LANGUAGE_ID__";
    public static final String GRAMMAR = "__GRAMMAR__";
    public static final String ENTRY = "__ENTRY__";

    private final DocumentStore documents = new DocumentStore();
    private final Map<String, TokenScanner> scanners;
    private final java.nio.file.Path validator;
    private final CatalogDiagnostics catalogs = new CatalogDiagnostics();
    private final SignatureHelpProvider signatures;
    private final DocumentFormatter formatter;
    private final SyntaxQuickFix quickFix;
    private SemanticValidator semanticValidator;
    private CompletionProvider completionProvider;
    private HoverProvider hoverProvider;
    private SemanticQuickFix semanticQuickFix;
    private boolean versionedEdits;
    /** 編集者に見せる文の言語（{@code initialize} の {@code locale}、#272）。 */
    private Messages.Locale locale = Messages.Locale.JA;
    private boolean shutdown;
    private JsonRpc client;
    /** {@link #exchange} の間だけ、送る通知をここに溜める。 */
    private List<Object> outbox;
    private final JsonRpc.Handler handler = new JsonRpc.Handler() {
        @Override public Object request(String method, Map<String, Object> params) {
            return LanguageServerImpl.this.request(method, params);
        }
        @Override public void notify(String method, Map<String, Object> params) throws IOException {
            LanguageServerImpl.this.notify(method, params);
        }
        @Override public String change(Map<String, Object> params) { return LanguageServerImpl.this.change(params); }
        @Override public void settle(String uri) throws IOException { refresh(uri); }
    };

    /**
     * 変更が止まってから解析するまでの待ち時間の既定（ミリ秒）。続けて打つときの打鍵の間隔（およそ 100〜200 ms）より長く、
     * 手を止めてから待たされたと感じにくい長さ（#280）。
     */
    public static final int DEFAULT_DIAGNOSTICS_DELAY_MS = 250;
    /** 解析する文書の長さの上限の既定（code point）。 */
    public static final int DEFAULT_MAX_DOCUMENT_CHARS = 4 * 1024 * 1024;
    private int diagnosticsDelay = DEFAULT_DIAGNOSTICS_DELAY_MS;
    private int maxDocument = DEFAULT_MAX_DOCUMENT_CHARS;

    public LanguageServerImpl() { this(scanners(SCANNER_CLASS)); }

    public LanguageServerImpl(Map<String, TokenScanner> scanners) { this(scanners, null); }

    /** front は UBNF 編集用サーバでだけ有効。実行ファイルは起動側が指定する。 */
    public LanguageServerImpl(Map<String, TokenScanner> scanners, java.nio.file.Path validator) {
        this(scanners, validator, null);
    }

    public LanguageServerImpl(Map<String, TokenScanner> scanners, java.nio.file.Path validator,
                              SignatureHelpProvider signatures) {
        this(scanners, validator, signatures, null);
    }

    public LanguageServerImpl(Map<String, TokenScanner> scanners, java.nio.file.Path validator,
                              SignatureHelpProvider signatures, DocumentFormatter formatter) {
        this(scanners, validator, signatures, formatter, null);
    }

    public LanguageServerImpl(Map<String, TokenScanner> scanners, java.nio.file.Path validator,
                              SignatureHelpProvider signatures, DocumentFormatter formatter, SyntaxQuickFix quickFix) {
        this.scanners = Map.copyOf(scanners);
        this.formatter = formatter;
        this.quickFix = quickFix;
        this.signatures = signatures;
        if (validator != null && (!GRAMMAR.equals("UBNF") || !validator.isAbsolute()))
            throw new IllegalArgumentException("--validator は UBNF サーバに実行ファイルの絶対パスを指定してください");
        this.validator = validator;
    }

    /** 意味の診断の口（#268）。{@link #serve} の前に設定する。null なら使わない。 */
    public LanguageServerImpl withSemanticValidator(SemanticValidator validator) {
        this.semanticValidator = validator;
        return this;
    }

    /** 補完の候補の口（#268）。 */
    public LanguageServerImpl withCompletionProvider(CompletionProvider provider) {
        this.completionProvider = provider;
        return this;
    }

    /** hover の口（#268）。 */
    public LanguageServerImpl withHoverProvider(HoverProvider provider) {
        this.hoverProvider = provider;
        return this;
    }

    /** 意味の直し方の口（#268）。意味の診断の口と組で使う。 */
    public LanguageServerImpl withSemanticQuickFix(SemanticQuickFix fix) {
        this.semanticQuickFix = fix;
        return this;
    }

    /**
     * {@link #serve} で、{@code didChange} が止まってから解析して診断を送るまでの待ち時間（ミリ秒、#280）。0 なら変更ごとにすぐ送る。
     * {@link #exchange} はいつもすぐ返す。
     */
    public LanguageServerImpl withDiagnosticsDelay(int millis) {
        if (millis < 0) throw new IllegalArgumentException("診断の待ち時間は 0 以上です: " + millis);
        this.diagnosticsDelay = millis;
        return this;
    }

    /** 解析する文書の長さの上限（code point、#280）。超えた文書は解析せず、その旨の診断だけを出す。要求には空の結果を返す。 */
    public LanguageServerImpl withMaxDocumentChars(int chars) {
        if (chars < 0) throw new IllegalArgumentException("文書の長さの上限は 0 以上です: " + chars);
        this.maxDocument = chars;
        return this;
    }

    /** scanner クラスを反射で読む。生成パーサ側の型でしか表現できないので名前で結ぶ。 */
    @SuppressWarnings("unchecked")
    public static Map<String, TokenScanner> scanners(String className) {
        if (className == null || className.isBlank()) return Map.of();
        try {
            Object value = Class.forName(className).getField("ALL").get(null);
            return value instanceof Map<?, ?> map ? (Map<String, TokenScanner>) map : Map.of();
        } catch (ReflectiveOperationException | RuntimeException error) {
            throw new IllegalStateException("scanner クラスを読めません: " + className, error);
        }
    }

    /**
     * 1 本の接続を {@code exit} か入力の終わりまで処理する。戻り値はプロセスの終了値
     * （{@code shutdown} を受けた後なら 0、それ以外は 1）。
     */
    public int serve(InputStream input, OutputStream output) throws IOException {
        client = new JsonRpc(output);
        client.serve(input, handler, diagnosticsDelay);
        return shutdown ? 0 : 1;
    }

    /**
     * JSON-RPC の 1 通（要求か通知）を処理し、出す通（応答と、診断などの通知）を JSON の文字列で返す（#275）。
     * stdio を使わずに、{@link RegionServer} が子のサーバーとして呼ぶ。応答の形は {@link #serve} と同じ。
     * {@code exit} と、クライアントからの応答（{@code method} の無い通）は何もしない。
     */
    public synchronized List<String> exchange(String message) {
        Object json;
        try {
            json = Json.read(message);
        } catch (IllegalArgumentException error) {
            var response = new LinkedHashMap<String, Object>();
            response.put("jsonrpc", "2.0");
            response.put("id", null);
            response.put("error", Json.of("code", JsonRpc.PARSE_ERROR, "message", error.getMessage()));
            return List.of(Json.write(response));
        }
        if (!(json instanceof Map<?, ?>) || !(Json.object(json).get("method") instanceof String method)) return List.of();
        var object = Json.object(json);
        var out = new ArrayList<String>();
        outbox = new ArrayList<>();
        try {
            if (object.containsKey("id")) out.add(Json.write(JsonRpc.answer(object.get("id"), method, object.get("params"), handler)));
            else if (!method.equals("exit")) JsonRpc.announce(method, object.get("params"), handler);
            for (Object notification : outbox) out.add(Json.write(notification));
        } catch (IOException error) {
            throw new java.io.UncheckedIOException(error);
        } finally {
            outbox = null;
        }
        return out;
    }

    private Object request(String method, Map<String, Object> params) {
        return switch (method) {
            case "initialize" -> initialize(params);
            case "shutdown" -> { shutdown = true; yield null; }
            case "textDocument/definition" -> definition(params);
            case "textDocument/references" -> references(params);
            case "textDocument/rename" -> rename(params);
            case "textDocument/codeAction" -> codeAction(params);
            case "textDocument/formatting" -> formatting(params);
            case "textDocument/signatureHelp" -> signatureHelp(params);
            case "textDocument/inlayHint" -> inlayHint(params);
            case "textDocument/foldingRange" -> foldingRange(params);
            case "textDocument/documentSymbol" -> documentSymbol(params);
            case "textDocument/hover" -> hover(params);
            case "textDocument/completion" -> completion(params);
            case "textDocument/semanticTokens/full" -> semanticTokens(params);
            default -> throw new JsonRpc.UnknownMethod(method);
        };
    }

    private void notify(String method, Map<String, Object> params) throws IOException {
        switch (method) {
            case "textDocument/didOpen" -> {
                var document = document(params);
                update(Json.required(document, "uri"), Json.required(document, "text"), Json.integer(document, "version"));
            }
            case "textDocument/didChange" -> {
                String uri = change(params);
                if (uri != null) refresh(uri);
            }
            case "textDocument/didClose" -> {
                String uri = uri(params);
                documents.remove(uri);
                publish(uri, List.of());
            }
            case "textDocument/didSave" -> refresh(uri(params));
            case "workspace/didChangeConfiguration" -> {
                catalogs.configure(params.get("settings"));
                refresh();
            }
            case "workspace/didChangeWatchedFiles" -> refresh();
            default -> { /* initialized など、することのない通知。 */ }
        }
    }

    /** 変わった本文を覚え、文書の uri を返す。解析は、要求か診断が要るまでしない。 */
    private String change(Map<String, Object> params) {
        var changes = Json.array(params.get("contentChanges"));
        if (changes.isEmpty()) return null;
        // full sync: 最後の変更が文書全体。
        var document = document(params);
        String uri = Json.required(document, "uri");
        store(uri, Json.required(Json.object(changes.get(changes.size() - 1)), "text"), Json.integer(document, "version"));
        return uri;
    }

    private void refresh() throws IOException {
        for (String uri : new TreeSet<>(documents.uris())) refresh(uri);
    }

    private void refresh(String uri) throws IOException {
        var document = documents.snapshot(uri);
        if (document != null) publish(uri, diagnostics(document));
    }

    private static Map<String, Object> document(Map<String, Object> params) { return Json.object(params.get("textDocument")); }

    private static String uri(Map<String, Object> params) { return Json.required(document(params), "uri"); }

    /** 開いている文書の解析結果。開いていない・大きすぎて解析しない文書なら null。 */
    private Analysis opened(Map<String, Object> params) {
        var analysis = documents.get(uri(params));
        return analysis == null || analysis.skipped() ? null : analysis;
    }

    // ---- capability -------------------------------------------------------

    private Map<String, Object> initialize(Map<String, Object> params) {
        locale = Messages.Locale.of(params.get("locale"));
        catalogs.configure(params.get("initializationOptions"));
        var workspace = Json.object(Json.object(params.get("capabilities")).get("workspace"));
        versionedEdits = Boolean.TRUE.equals(Json.object(workspace.get("workspaceEdit")).get("documentChanges"));
        // 項目の順は LSP の ServerCapabilities の宣言順。
        var capabilities = Json.of(
            "textDocumentSync", Json.of("openClose", true, "change", SYNC_FULL, "save", Json.of("includeText", false)),
            "hoverProvider", true,
            "completionProvider", Json.of("resolveProvider", false),
            // #269: 言語側の口が無くても、capture の説明を書いた文法では組み込みの signature help を出す。
            "signatureHelpProvider", signatures != null ? Json.of("triggerCharacters", List.copyOf(signatures.triggerCharacters()))
                : CaptureHelp.enabled() ? Json.of("triggerCharacters", List.of(" ")) : null,
            "definitionProvider", true,
            "referencesProvider", true,
            "documentSymbolProvider", true,
            "codeActionProvider", quickFix == null && semanticQuickFix == null ? null : Json.of("codeActionKinds", List.of(CodeActions.QUICK_FIX)),
            "documentFormattingProvider", formatter == null ? null : true,
            "renameProvider", true,
            "foldingRangeProvider", true,
            "semanticTokensProvider", Json.of("legend", SemanticTokens.legend(), "range", false, "full", true),
            "inlayHintProvider", Meta.INLAY_LABELS.isEmpty() ? null : true);
        return Json.of("capabilities", capabilities,
            "serverInfo", Json.of("name", "__SERVER_NAME__", "version", "__SERVER_VERSION__"));
    }

    /** 要求の位置にある記号。無ければ null。 */
    private static Symbols.Symbol symbolAt(Analysis analysis, Map<String, Object> params) {
        return analysis.symbols().at(analysis.positions().offsetOf(Position.from(params.get("position"))));
    }

    private List<Location> definition(Map<String, Object> params) {
        var analysis = opened(params);
        var out = new ArrayList<Location>();
        var symbol = analysis == null ? null : symbolAt(analysis, params);
        if (symbol != null)
            for (var declaration : analysis.symbols().definitions(symbol))
                out.add(new Location(analysis.uri(),
                    analysis.positions().rangeOf(declaration.offsetCp(), declaration.endCp())));
        return out;
    }

    private List<Location> references(Map<String, Object> params) {
        var analysis = opened(params);
        var out = new ArrayList<Location>();
        var symbol = analysis == null ? null : symbolAt(analysis, params);
        if (symbol != null) {
            boolean includeDeclaration = Boolean.TRUE.equals(Json.object(params.get("context")).get("includeDeclaration"));
            for (var found : analysis.symbols().named(symbol.name()))
                if (!found.declaration() || includeDeclaration)
                    out.add(new Location(analysis.uri(), analysis.positions().rangeOf(found.offsetCp(), found.endCp())));
        }
        return out;
    }

    /** definition / references と同じ文書内・綴り単位の索引を使う。部分解析では変更を返さない。 */
    private Map<String, Object> rename(Map<String, Object> params) {
        var analysis = opened(params);
        String name = Json.text(params, "newName");
        var changes = new LinkedHashMap<String, List<TextEdit>>();
        if (analysis != null && analysis.primary() != null && analysis.primary().ok() && name != null && !name.isBlank()) {
            var symbol = symbolAt(analysis, params);
            if (symbol != null) {
                var ranges = new TreeMap<Integer, Symbols.Symbol>();
                for (var found : analysis.symbols().named(symbol.name())) ranges.putIfAbsent(found.offsetCp(), found);
                var edits = new ArrayList<TextEdit>();
                for (var found : ranges.values())
                    edits.add(new TextEdit(analysis.positions().rangeOf(found.offsetCp(), found.endCp()), name));
                if (!edits.isEmpty()) changes.put(analysis.uri(), edits);
            }
        }
        return Json.of("changes", changes);
    }

    /** 構文の直し方を先に、意味の直し方を診断の順に並べる。 */
    private List<Map<String, Object>> codeAction(Map<String, Object> params) {
        var document = quickFix == null && semanticQuickFix == null || !versionedEdits ? null : documents.snapshot(uri(params));
        if (document == null || document.version() == null || document.analysis().skipped()) return List.of();
        var out = new ArrayList<Map<String, Object>>();
        var action = quickFix == null ? null : CodeActions.at(document, params, quickFix);
        if (action != null) out.add(action);
        if (semanticQuickFix != null && semanticValidator != null)
            out.addAll(Semantics.actions(document, params, semanticValidator, semanticQuickFix));
        return out;
    }

    private List<TextEdit> formatting(Map<String, Object> params) {
        var analysis = opened(params);
        if (formatter == null || analysis == null || analysis.primary() == null || !analysis.primary().ok()
                || !analysis.primary().recoveries().isEmpty()) return List.of();

        String formatted = formatter.format(analysis);
        if (formatted == null || formatted.equals(analysis.text()) || !analysis.preservesSyntax(formatted)) return List.of();

        var positions = analysis.positions();
        return List.of(new TextEdit(positions.rangeOf(0, positions.lengthCp()), formatted));
    }

    private Map<String, Object> signatureHelp(Map<String, Object> params) {
        var analysis = opened(params);
        if (analysis == null) return null;

        int cursor = analysis.positions().offsetOf(Position.from(params.get("position")));
        if (signatures == null) return CaptureHelp.signatureHelp(analysis, cursor, scanners);
        var call = signatures.at(analysis, cursor);
        if (call == null || cursor < call.startCp() || cursor > call.endCp()
                || call.startCp() < 0 || call.endCp() > analysis.positions().lengthCp()) return null;

        var parameters = call.parameters().stream().map(label -> Json.of("label", label)).toList();
        int active = call.activeParameter();
        return Json.of("signatures", List.of(Json.of("label", call.label(), "parameters", parameters)),
            "activeSignature", 0, "activeParameter", active >= 0 && active < parameters.size() ? active : null);
    }

    private List<Map<String, Object>> inlayHint(Map<String, Object> params) {
        var analysis = opened(params);
        if (Meta.INLAY_LABELS.isEmpty() || analysis == null || analysis.primary() == null
                || !analysis.primary().ok() || !analysis.primary().recoveries().isEmpty()) return List.of();

        var positions = analysis.positions();
        var range = Range.from(params.get("range"));
        int start = positions.offsetOf(range.start());
        int end = positions.offsetOf(range.end());
        var hints = new ArrayList<Map<String, Object>>();
        for (var token : analysis.lexical()) {
            int offset = token.span().start();
            if (offset < start || offset >= end || token.span().end() <= offset) continue;
            String label = Meta.INLAY_LABELS.get(token.exprId());
            if (label != null)
                hints.add(Json.of("position", positions.positionOf(offset), "label", label, "paddingRight", true));
        }
        return hints;
    }

    private List<Protocol.FoldingRange> foldingRange(Map<String, Object> params) {
        var analysis = opened(params);
        return analysis == null ? List.of() : FoldingRanges.of(analysis);
    }

    private List<Map<String, Object>> documentSymbol(Map<String, Object> params) {
        var analysis = opened(params);
        var out = new ArrayList<Map<String, Object>>();
        if (analysis != null)
            for (var node : analysis.symbols().documentSymbols()) out.add(symbol(analysis, node));
        return out;
    }

    private static Map<String, Object> symbol(Analysis analysis, Symbols.Node node) {
        var positions = analysis.positions();
        var children = new ArrayList<Map<String, Object>>();
        for (var child : node.children()) children.add(symbol(analysis, child));
        return Json.of("name", node.name(),
            "kind", node.container() ? SYMBOL_NAMESPACE : SYMBOL_VARIABLE,
            "range", positions.rangeOf(node.startCp(), node.endCp()),
            "selectionRange", positions.rangeOf(node.nameStartCp(), node.nameStartCp() + node.nameLengthCp()),
            "detail", node.detail(),
            "children", children.isEmpty() ? null : children);
    }

    private Protocol.Hover hover(Map<String, Object> params) {
        var analysis = opened(params);
        if (analysis == null) return null;
        var position = Position.from(params.get("position"));
        var generated = CaptureHelp.hover(analysis, Hovers.at(analysis, position), scanners);
        return hoverProvider == null ? generated : Semantics.hover(analysis, position, generated, hoverProvider);
    }

    private List<Protocol.CompletionItem> completion(Map<String, Object> params) {
        var analysis = opened(params);
        if (analysis == null) return List.of();
        var position = Position.from(params.get("position"));
        var items = Completion.at(analysis, position, scanners);
        return completionProvider == null ? items
            : Semantics.completion(analysis, position, items, completionProvider, scanners);
    }

    private Map<String, Object> semanticTokens(Map<String, Object> params) {
        var analysis = opened(params);
        return Json.of("data", analysis == null ? List.of() : SemanticTokens.data(analysis));
    }

    // ---- 解析 --------------------------------------------------------------

    /** 1 文書を全文解析して診断を返す。テストからも直接呼べるように公開している。 */
    public List<Diagnostic> analyze(String uri, String text) {
        return diagnostics(store(uri, text, null));
    }

    /** 1 文書を解析して覚える。 */
    public Analysis analysis(String uri, String text) {
        return store(uri, text, null).analysis();
    }

    private DocumentStore.Snapshot store(String uri, String text, Integer version) {
        return documents.put(uri, () -> text.length() > maxDocument && text.codePointCount(0, text.length()) > maxDocument
            ? Analysis.skipped(uri, text, locale) : Analysis.of(uri, text, scanners, locale), version);
    }

    private void update(String uri, String text, Integer version) throws IOException {
        publish(uri, diagnostics(store(uri, text, version)));
    }

    /** 今の版の診断。どこで失敗しても、誤りが無いようには見せず「確かめられませんでした」を返す（#280）。 */
    private List<Diagnostic> diagnostics(DocumentStore.Snapshot document) {
        try {
            var analysis = document.analysis();
            if (analysis.skipped())
                return List.of(Diagnostics.unchecked(locale, Messages.TOO_LARGE,
                    analysis.text().codePointCount(0, analysis.text().length()), maxDocument));
            return analysis.failure() != null ? Diagnostics.of(analysis) : checked(document, analysis);
        } catch (RuntimeException | StackOverflowError error) {
            error.printStackTrace();
            return List.of(Diagnostics.unchecked(locale, Messages.INTERNAL));
        }
    }

    private List<Diagnostic> checked(DocumentStore.Snapshot document, Analysis analysis) {
        String diagnosticId = quickFix == null || document.version() == null ? null : document.diagnosticId();
        var out = new ArrayList<>(Diagnostics.of(analysis, diagnosticId));
        out.addAll(FrontValidation.of(analysis, validator));
        out.addAll(catalogs.of(analysis));
        if (semanticValidator != null) {
            String semanticId = semanticQuickFix == null || document.version() == null ? null : document.diagnosticId();
            out.addAll(Semantics.diagnostics(analysis, semanticValidator, semanticId));
        }
        return out;
    }

    private void publish(String uri, List<Diagnostic> diagnostics) throws IOException {
        var params = Json.of("uri", uri, "diagnostics", diagnostics);
        if (outbox != null) outbox.add(Json.of("jsonrpc", "2.0", "method", "textDocument/publishDiagnostics", "params", params));
        else client.publish(uri, params);
    }
}
