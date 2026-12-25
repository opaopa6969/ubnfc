package __PACKAGE__;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.function.Function;
import __PACKAGE__.Protocol.Position;

/**
 * 1 つの文書を範囲ごとに別の文法で読む LSP サーバー（#275）。
 *
 * <p>{@link RegionProvider} が返す範囲ごとに、範囲の文字列を 1 つの文書として子のサーバーに開かせる
 * （uri は {@code <文書の uri>#ubnfc-region-<番号>}）。子のサーバーは JSON-RPC の 1 通を受けて出す通を返す関数で、
 * 生成サーバーなら {@link LanguageServerImpl#exchange}。別の文法の生成 package のサーバーも同じ形で登録できる。
 * 子の応答の位置（診断・補完・hover・定義・参照・記号・折りたたみ・semantic tokens・inlay hint・編集）は
 * 文書全体の位置に直して返す。
 *
 * <p>決まり:
 * <ul>
 *   <li>範囲は重なってよい。位置を指す要求（hover・補完・定義など）は、その位置を含む（終わりの位置も含む）
 *       <b>最後の</b>範囲へ送る。範囲の外や、登録の無い文法の範囲では空の結果を返す。</li>
 *   <li>文書全体の結果（診断・記号・折りたたみ・semantic tokens・inlay hint）は範囲の順に並べ、始まりが
 *       後の範囲の中（半開区間）にあるものは捨てる。外枠が読まない区画の中身は、区画の範囲の結果だけになる。
 *       整形の編集は、後の範囲に重なるものを捨てる。</li>
 *   <li>登録の無い文法の範囲には、範囲全体に警告を 1 つ出す（{@code code: "region"}）。</li>
 *   <li>定義・参照・rename は範囲の中で閉じる（範囲をまたぐ名前は見ない）。診断の {@code data} は子の値のまま。</li>
 *   <li>変更が続くあいだは待ち、最後の版だけを子に渡して診断を送る（{@link #withDiagnosticsDelay}、#280）。待っているあいだに
 *       要求が来たら、先に最後の版を子に渡してから答える。</li>
 *   <li>範囲の口が失敗したら文書の先頭に、子が失敗したらその範囲の先頭に「確かめられませんでした」（{@code code: "unchecked"}）を出す。</li>
 * </ul>
 */
public final class RegionServer {
    private static final String SUFFIX = "#ubnfc-region-";

    private final RegionProvider provider;
    private final Map<String, Function<String, List<String>>> languages = new LinkedHashMap<>();
    private final Map<String, Document> documents = new TreeMap<>();
    /** 子の uri → (文書の uri, 範囲の番号)。 */
    private final Map<String, Slot> owners = new LinkedHashMap<>();
    /** 届いたが、まだ範囲に分けていない版（文書の uri → 本文と版）。 */
    private final Map<String, Change> changes = new LinkedHashMap<>();
    private int diagnosticsDelay = LanguageServerImpl.DEFAULT_DIAGNOSTICS_DELAY_MS;
    private long nextId;
    /** 編集者に見せる文の言語（{@code initialize} の {@code locale}、#272）。子にも同じ {@code initialize} を渡す。 */
    private Messages.Locale locale = Messages.Locale.JA;
    private JsonRpc client;

    private record Change(String text, Object version) {}

    private record Slot(String uri, int index) {}

    /** 範囲 1 つ。{@code positions} は範囲の文字列の座標。 */
    private record Child(int startCp, int endCp, String language, String uri, String text, Positions positions) {}

    private static final class Document {
        String text;
        Object version;
        Positions positions;
        List<Child> regions = List.of();
        /** 範囲の口が失敗した版か。 */
        boolean failed;
        /** 区切りの位置（昇順）と、その区間を含む最後の範囲の番号（無ければ -1）。 */
        int[] edges = {0};
        int[] last = {-1};
        final Map<Integer, List<Object>> diagnostics = new TreeMap<>();
    }

    public RegionServer(RegionProvider provider) {
        this.provider = provider;
    }

    /** 変更が止まってから解析して診断を送るまでの待ち時間（ミリ秒）。0 なら変更ごとにすぐ送る。 */
    public RegionServer withDiagnosticsDelay(int millis) {
        if (millis < 0) throw new IllegalArgumentException("診断の待ち時間は 0 以上です: " + millis);
        this.diagnosticsDelay = millis;
        return this;
    }

    /** 文法 {@code name} のサーバーを登録する。初期化は登録の順に送り、能力は先に登録したものを優先して合わせる。 */
    public RegionServer language(String name, Function<String, List<String>> server) {
        if (languages.putIfAbsent(name, server) != null) throw new IllegalArgumentException("文法の名前の重複: " + name);
        return this;
    }

    /** 同じ package の生成サーバーを登録する。 */
    public RegionServer language(String name, LanguageServerImpl server) { return language(name, server::exchange); }

    /** 1 本の接続を {@code exit} か入力の終わりまで処理する。戻り値はプロセスの終了値。 */
    public int serve(InputStream input, OutputStream output) throws IOException {
        client = new JsonRpc(output);
        boolean[] shutdown = {false};
        client.serve(input, new JsonRpc.Handler() {
            @Override public Object request(String method, Map<String, Object> params) throws IOException {
                if (method.equals("shutdown")) shutdown[0] = true;
                apply(uriOf(params));
                return RegionServer.this.request(method, params);
            }
            @Override public void notify(String method, Map<String, Object> params) throws IOException {
                RegionServer.this.notify(method, params);
            }
            @Override public String change(Map<String, Object> params) {
                var rows = Json.array(params.get("contentChanges"));
                var document = object(params.get("textDocument"));
                String uri = text(document.get("uri"));
                String text = rows.isEmpty() ? null : text(object(rows.get(rows.size() - 1)).get("text"));
                if (uri == null || text == null) return null;
                changes.put(uri, new Change(text, document.get("version")));
                return uri;
            }
            @Override public void settle(String uri) throws IOException {
                apply(uri);
                publish(uri);
            }
        }, diagnosticsDelay);
        return shutdown[0] ? 0 : 1;
    }

    // ---- 要求 ---------------------------------------------------------------

    private Object request(String method, Map<String, Object> params) throws IOException {
        return switch (method) {
            case "initialize" -> initialize(params);
            case "shutdown" -> {
                for (String language : languages.keySet()) call(language, "shutdown", null);
                yield null;
            }
            case "textDocument/hover" -> at(method, params, null, (child, result) -> {
                if (!(result instanceof Map<?, ?>)) return result;
                var hover = object(result);
                if (hover.get("range") != null) hover.put("range", range(child, hover.get("range")));
                return hover;
            });
            case "textDocument/completion", "textDocument/definition", "textDocument/references",
                 "textDocument/signatureHelp", "textDocument/rename", "textDocument/codeAction" -> forward(method, params);
            case "textDocument/documentSymbol", "textDocument/foldingRange", "textDocument/semanticTokens/full",
                 "textDocument/inlayHint", "textDocument/formatting" -> gather(method, params);
            default -> throw new JsonRpc.UnknownMethod(method);
        };
    }

    private Object initialize(Map<String, Object> params) throws IOException {
        locale = Messages.Locale.of(params.get("locale"));
        Map<String, Object> first = null;
        var capabilities = new LinkedHashMap<String, Object>();
        for (String language : languages.keySet()) {
            var result = object(call(language, "initialize", params));
            if (first == null) first = result;
            object(result.get("capabilities")).forEach((key, value) -> {
                if (value != null) capabilities.putIfAbsent(key, value);
            });
        }
        var out = new LinkedHashMap<String, Object>(first == null ? Map.of() : first);
        out.put("capabilities", capabilities);
        return out;
    }

    /** 位置を指す要求: その位置の範囲の子へ送り、応答の位置を直す。 */
    private Object forward(String method, Map<String, Object> params) throws IOException {
        return switch (method) {
            case "textDocument/completion" -> at(method, params, List.of(), (child, result) -> {
                if (result instanceof Map<?, ?> list) {
                    var out = object(list);
                    out.put("items", completionItems(child, out.get("items")));
                    return out;
                }
                return completionItems(child, result);
            });
            case "textDocument/definition", "textDocument/references" -> at(method, params, List.of(), this::locations);
            case "textDocument/signatureHelp" -> at(method, params, null, (child, result) -> result);
            case "textDocument/rename" -> at(method, params, Json.of("changes", Map.of()), this::workspaceEdit);
            case "textDocument/codeAction" -> codeAction(params);
            default -> throw new JsonRpc.UnknownMethod(method);
        };
    }

    @FunctionalInterface
    private interface Mapping { Object apply(Child child, Object result); }

    private Object at(String method, Map<String, Object> params, Object empty, Mapping mapping) throws IOException {
        var document = document(params);
        if (document == null) return empty;
        int cp = offset(document, params.get("position"));
        var child = regionAt(document, cp);
        if (child == null || !languages.containsKey(child.language())) return empty;
        var forwarded = new LinkedHashMap<String, Object>(params);
        forwarded.put("textDocument", Json.of("uri", child.uri()));
        forwarded.put("position", toChild(document, child, params.get("position")));
        return mapping.apply(child, call(child.language(), method, forwarded));
    }

    private Object codeAction(Map<String, Object> params) throws IOException {
        var document = document(params);
        if (document == null) return List.of();
        var requested = object(params.get("range"));
        int start = offset(document, requested.get("start"));
        int end = offset(document, requested.get("end"));
        var child = regionAt(document, start);
        if (child == null || !languages.containsKey(child.language())) return List.of();
        int index = document.regions.indexOf(child);
        // 範囲の今の診断と同じもの（範囲・重さ・code・source・文・data）だけを子へ送る。文法を切り替える前の診断を、
        // 新しい文法の子が自分の診断と取り違えないため。
        var current = new java.util.HashSet<String>();
        for (Object row : document.diagnostics.getOrDefault(index, List.of())) current.add(identity(object(row)));
        var context = new LinkedHashMap<String, Object>(object(params.get("context")));
        var diagnostics = new ArrayList<Object>();
        for (Object item : Json.array(context.get("diagnostics"))) {
            var diagnostic = object(item);
            var range = object(diagnostic.get("range"));
            int from = offset(document, range.get("start"));
            int to = offset(document, range.get("end"));
            if (from < child.startCp() || to > child.endCp()) continue;
            var local = diagnosticToChild(document, child, diagnostic);
            if (current.contains(identity(local))) diagnostics.add(local);
        }
        context.put("diagnostics", diagnostics);
        var forwarded = new LinkedHashMap<String, Object>(params);
        forwarded.put("textDocument", Json.of("uri", child.uri()));
        forwarded.put("range", Json.of("start", toChild(document, child, requested.get("start")),
            "end", toChild(document, child, Math.min(end, child.endCp()))));
        forwarded.put("context", context);
        var out = new ArrayList<Object>();
        for (Object item : Json.array(call(child.language(), "textDocument/codeAction", forwarded))) {
            if (!(item instanceof Map<?, ?>)) {
                out.add(item);
                continue;
            }
            var action = object(item);
            if (action.get("diagnostics") instanceof List<?> rows) {
                var mapped = new ArrayList<Object>();
                for (Object row : rows) mapped.add(diagnostic(document, child, object(row)));
                action.put("diagnostics", mapped);
            }
            if (action.get("edit") != null) action.put("edit", workspaceEdit(child, action.get("edit")));
            out.add(action);
        }
        return out;
    }

    /** 文書全体の要求: 範囲ごとに子へ送り、範囲の順に合わせる。 */
    private Object gather(String method, Map<String, Object> params) throws IOException {
        var document = document(params);
        if (method.equals("textDocument/semanticTokens/full")) return Json.of("data", document == null ? List.of() : tokens(document, params));
        var out = new ArrayList<Map<String, Object>>();
        if (document == null) return out;
        int from = 0;
        int to = document.positions.lengthCp();
        if (method.equals("textDocument/inlayHint")) {
            var requested = object(params.get("range"));
            from = offset(document, requested.get("start"));
            to = offset(document, requested.get("end"));
        }
        for (int index = 0; index < document.regions.size(); index++) {
            var child = document.regions.get(index);
            if (!languages.containsKey(child.language())) continue;
            var forwarded = new LinkedHashMap<String, Object>(params);
            forwarded.put("textDocument", Json.of("uri", child.uri()));
            if (method.equals("textDocument/inlayHint")) {
                if (to < child.startCp() || child.endCp() < from) continue;
                forwarded.put("range", Json.of("start", toChild(document, child, Math.max(from, child.startCp())),
                    "end", toChild(document, child, Math.min(to, child.endCp()))));
            }
            Object result;
            try {
                result = call(child.language(), method, forwarded);
            } catch (JsonRpc.Failure failure) {
                continue;
            }
            for (Object item : Json.array(result)) {
                var row = object(item);
                switch (method) {
                    case "textDocument/documentSymbol" -> {
                        var mapped = symbol(document, index, child, row);
                        if (!ownedByLater(document, index, document.positions.offsetOf(start(mapped)))) out.add(mapped);
                    }
                    case "textDocument/foldingRange" -> {
                        var start = point(document, child, row, "startLine", "startCharacter");
                        var end = point(document, child, row, "endLine", "endCharacter");
                        if (ownedByLater(document, index, document.positions.offsetOf(start))) continue;
                        row.put("startLine", start.line());
                        if (row.get("startCharacter") != null) row.put("startCharacter", start.character());
                        row.put("endLine", end.line());
                        if (row.get("endCharacter") != null) row.put("endCharacter", end.character());
                        out.add(row);
                    }
                    case "textDocument/inlayHint" -> {
                        int cp = docOffset(document, child, row.get("position"));
                        if (cp < from || cp >= to || ownedByLater(document, index, cp)) continue;
                        var at = document.positions.positionOf(cp);
                        row.put("position", Json.of("line", at.line(), "character", at.character()));
                        if (row.get("textEdits") instanceof List<?> edits) row.put("textEdits", textEdits(child, edits));
                        if (row.get("label") instanceof List<?> parts) {
                            var mapped = new ArrayList<Object>();
                            for (Object part : parts) {
                                var label = object(part);
                                if (label.get("location") != null) label.put("location", location(child, label.get("location")));
                                mapped.add(part instanceof Map<?, ?> ? label : part);
                            }
                            row.put("label", mapped);
                        }
                        out.add(row);
                    }
                    default -> { // formatting
                        var range = object(range(child, row.get("range")));
                        int start = offset(document, range.get("start"));
                        int end = offset(document, range.get("end"));
                        if (overlapsLater(document, index, start, end, false)) continue;
                        row.put("range", range);
                        out.add(row);
                    }
                }
            }
        }
        // 記号と折りたたみは文書の順に並べる（同じ位置なら範囲の順）。
        if (method.equals("textDocument/documentSymbol"))
            out.sort(Comparator.comparingInt((Map<String, Object> row) -> start(row).line()).thenComparingInt(row -> start(row).character()));
        if (method.equals("textDocument/foldingRange"))
            out.sort(Comparator.comparingInt((Map<String, Object> row) -> integer(row.get("startLine")))
                .thenComparingInt(row -> integer(row.get("startCharacter")))
                .thenComparingInt(row -> integer(row.get("endLine")))
                .thenComparingInt(row -> integer(row.get("endCharacter"))));
        return out;
    }

    /** 記号の始まり（DocumentSymbol の range か、SymbolInformation の location の range）。 */
    private static Position start(Map<String, Object> symbol) {
        var range = object(symbol.containsKey("location") ? object(symbol.get("location")).get("range") : symbol.get("range"));
        return position(range.get("start"));
    }

    private Position point(Document document, Child child, Map<String, Object> row, String line, String character) {
        int cp = child.positions().offsetOf(new Position(integer(row.get(line)), row.get(character) == null ? 0 : integer(row.get(character))));
        return document.positions.positionOf(child.startCp() + cp);
    }

    /** semantic tokens: 子の相対座標を絶対座標にして直し、文書の順に並べて相対座標に戻す。 */
    private List<Object> tokens(Document document, Map<String, Object> params) throws IOException {
        // 後の範囲にかかる字句は捨てる（semantic tokens は重ねられない）。
        record Token(int line, int character, int length, int type, int modifiers) {}
        var all = new ArrayList<Token>();
        for (int index = 0; index < document.regions.size(); index++) {
            var child = document.regions.get(index);
            if (!languages.containsKey(child.language())) continue;
            var forwarded = new LinkedHashMap<String, Object>(params);
            forwarded.put("textDocument", Json.of("uri", child.uri()));
            Object result;
            try {
                result = call(child.language(), "textDocument/semanticTokens/full", forwarded);
            } catch (JsonRpc.Failure failure) {
                continue;
            }
            var data = Json.array(object(result).get("data"));
            int line = 0;
            int character = 0;
            for (int i = 0; i + 4 < data.size(); i += 5) {
                int deltaLine = integer(data.get(i));
                line += deltaLine;
                character = deltaLine == 0 ? character + integer(data.get(i + 1)) : integer(data.get(i + 1));
                int cp = child.startCp() + child.positions().offsetOf(new Position(line, character));
                int end = child.startCp() + child.positions().offsetOf(new Position(line, character + integer(data.get(i + 2))));
                if (ownedByLater(document, index, cp) || overlapsLater(document, index, cp, end, true)) continue;
                var at = document.positions.positionOf(cp);
                all.add(new Token(at.line(), at.character(), integer(data.get(i + 2)), integer(data.get(i + 3)), integer(data.get(i + 4))));
            }
        }
        all.sort(Comparator.comparingInt(Token::line).thenComparingInt(Token::character));
        var out = new ArrayList<Object>();
        int line = 0;
        int character = 0;
        for (var token : all) {
            out.add(token.line() - line);
            out.add(token.line() == line ? token.character() - character : token.character());
            out.add(token.length());
            out.add(token.type());
            out.add(token.modifiers());
            line = token.line();
            character = token.character();
        }
        return out;
    }

    // ---- 通知 ---------------------------------------------------------------

    /** 待っている版を子に渡す（診断はまだ送らない）。 */
    private void apply(String uri) {
        var change = uri == null ? null : changes.remove(uri);
        if (change != null) update(uri, change.text(), change.version());
    }

    private void notify(String method, Map<String, Object> params) throws IOException {
        // 開く・閉じる・全文の変更は、待っている版を上書きする。ほかは、待っている版を先に渡す。
        if (method.equals("textDocument/didOpen") || method.equals("textDocument/didClose") || method.equals("textDocument/didChange"))
            changes.remove(uriOf(params));
        else for (String uri : List.copyOf(changes.keySet())) apply(uri);
        switch (method) {
            case "initialized" -> {
                for (String language : languages.keySet()) send(language, message(null, method, params));
            }
            case "textDocument/didOpen" -> {
                var document = object(params.get("textDocument"));
                show(text(document.get("uri")), text(document.get("text")), document.get("version"));
            }
            case "textDocument/didChange" -> {
                var changes = Json.array(params.get("contentChanges"));
                if (changes.isEmpty()) return;
                var document = object(params.get("textDocument"));
                show(text(document.get("uri")), text(object(changes.get(changes.size() - 1)).get("text")), document.get("version"));
            }
            case "textDocument/didSave" -> {
                String uri = uriOf(params);
                var document = document(params);
                if (document == null) return;
                for (var child : document.regions)
                    if (languages.containsKey(child.language()))
                        send(child.language(), message(null, method, Json.of("textDocument", Json.of("uri", child.uri()))));
                publish(uri);
            }
            case "textDocument/didClose" -> {
                String uri = uriOf(params);
                var document = uri == null ? null : documents.remove(uri);
                if (document == null) return;
                for (var child : document.regions) {
                    owners.remove(child.uri());
                    if (languages.containsKey(child.language()))
                        send(child.language(), message(null, method, Json.of("textDocument", Json.of("uri", child.uri()))));
                }
                client.publish(uri, Json.of("uri", uri, "diagnostics", List.of()));
            }
            case "workspace/didChangeConfiguration", "workspace/didChangeWatchedFiles" -> {
                for (String language : languages.keySet()) send(language, message(null, method, params));
                for (String uri : documents.keySet()) publish(uri);
            }
            default -> { /* exit は JsonRpc が受ける。そのほかの通知は使わない。 */ }
        }
    }

    private void show(String uri, String text, Object version) throws IOException {
        if (uri == null || text == null) return;
        update(uri, text, version);
        publish(uri);
    }

    /** 範囲を数え直し、子の文書を開く・変える・閉じる。 */
    private void update(String uri, String text, Object version) {
        // 口が例外を投げたら、範囲は無いものとし、前の版の診断を残さずに「確かめられませんでした」を出す（#280）。
        List<RegionProvider.Region> found = null;
        boolean failed = false;
        try {
            found = provider.regions(uri, text);
        } catch (RuntimeException | StackOverflowError error) {
            error.printStackTrace();
            failed = true;
        }
        var positions = new Positions(text);
        var document = documents.computeIfAbsent(uri, key -> new Document());
        var previous = document.regions;
        document.text = text;
        document.version = version;
        document.failed = failed;
        document.positions = positions;
        int length = positions.lengthCp();
        int[] points = text.codePoints().toArray();
        var regions = new ArrayList<Child>();
        for (var region : found == null ? List.<RegionProvider.Region>of() : found) {
            if (region == null || region.language() == null) continue;
            int start = inside(points, region.startCp());
            int end = inside(points, region.endCp());
            if (end < start) continue;
            String slice = positions.slice(start, end);
            regions.add(new Child(start, end, region.language(), uri + SUFFIX + regions.size(), slice, new Positions(slice)));
        }
        document.regions = List.copyOf(regions);
        cover(document);
        for (int index = 0; index < regions.size(); index++) {
            var child = regions.get(index);
            var old = index < previous.size() ? previous.get(index) : null;
            owners.put(child.uri(), new Slot(uri, index));
            // 子が新しい診断を返さなければ、範囲の診断は無い（前の中身の診断を残さない）。
            document.diagnostics.remove(index);
            if (old != null && old.language().equals(child.language()) && languages.containsKey(child.language())) {
                send(child.language(), message(null, "textDocument/didChange", Json.of(
                    "textDocument", versioned(child.uri(), version), "contentChanges", List.of(Json.of("text", child.text())))));
                continue;
            }
            if (old != null && languages.containsKey(old.language()))
                send(old.language(), message(null, "textDocument/didClose", Json.of("textDocument", Json.of("uri", old.uri()))));
            document.diagnostics.remove(index);
            if (languages.containsKey(child.language())) {
                var opened = versioned(child.uri(), version);
                opened.put("languageId", child.language());
                opened.put("text", child.text());
                send(child.language(), message(null, "textDocument/didOpen", Json.of("textDocument", opened)));
            }
        }
        for (int index = regions.size(); index < previous.size(); index++) {
            var old = previous.get(index);
            owners.remove(old.uri());
            document.diagnostics.remove(index);
            if (languages.containsKey(old.language()))
                send(old.language(), message(null, "textDocument/didClose", Json.of("textDocument", Json.of("uri", old.uri()))));
        }
    }

    /** 位置 → その位置を含む最後の範囲の表を作る（診断ごとに全部の範囲を探さない、#280）。 */
    private static void cover(Document document) {
        var regions = document.regions;
        document.edges = java.util.stream.IntStream.concat(java.util.stream.IntStream.of(0),
            regions.stream().flatMapToInt(child -> java.util.stream.IntStream.of(child.startCp(), child.endCp()))).sorted().distinct().toArray();
        document.last = new int[document.edges.length];
        var starting = new java.util.HashMap<Integer, List<Integer>>();
        for (int index = 0; index < regions.size(); index++)
            starting.computeIfAbsent(regions.get(index).startCp(), key -> new ArrayList<>()).add(index);
        var open = new java.util.PriorityQueue<Integer>(Comparator.reverseOrder());
        for (int i = 0; i < document.edges.length; i++) {
            int edge = document.edges[i];
            open.addAll(starting.getOrDefault(edge, List.of()));
            while (!open.isEmpty() && regions.get(open.peek()).endCp() <= edge) open.poll();
            document.last[i] = open.isEmpty() ? -1 : open.peek();
        }
    }

    /** 範囲の端を文書の中へ丸め、CRLF の間に落ちた端は改行の後ろへ寄せる。 */
    private static int inside(int[] points, int cp) {
        int at = Math.max(0, Math.min(cp, points.length));
        return at > 0 && at < points.length && points[at - 1] == '\r' && points[at] == '\n' ? at + 1 : at;
    }

    private static Map<String, Object> versioned(String uri, Object version) {
        var out = new LinkedHashMap<String, Object>();
        out.put("uri", uri);
        if (version != null) out.put("version", version);
        return out;
    }

    /** 範囲ごとの診断を文書の位置に直して 1 つにする。 */
    private void publish(String uri) throws IOException {
        var document = documents.get(uri);
        if (document == null) return;
        var out = new ArrayList<Object>();
        if (document.failed)
            out.add(Diagnostics.unchecked(locale, Messages.REGIONS_FAILED));
        for (int index = 0; index < document.regions.size(); index++) {
            var child = document.regions.get(index);
            if (!languages.containsKey(child.language())) {
                out.add(Json.of("range", document.positions.rangeOf(child.startCp(), child.endCp()), "severity", 2,
                    "source", "ubnfc", "code", "region",
                    "message", Messages.REGION_UNKNOWN.in(locale, child.language())));
                continue;
            }
            for (Object item : document.diagnostics.getOrDefault(index, List.of())) {
                var mapped = diagnostic(document, child, object(item));
                var range = object(mapped.get("range"));
                // 確かめられなかった範囲は、先頭が後の範囲に覆われていても知らせる。
                if (Diagnostics.UNCHECKED.equals(mapped.get("code"))
                    || !ownedByLater(document, index, document.positions.offsetOf(position(range.get("start"))))) out.add(mapped);
            }
        }
        client.publish(uri, Json.of("uri", uri, "diagnostics", out));
    }

    // ---- 子との通信 ---------------------------------------------------------

    private static Map<String, Object> message(Object id, String method, Object params) {
        var out = new LinkedHashMap<String, Object>();
        out.put("jsonrpc", "2.0");
        if (id != null) out.put("id", id);
        out.put("method", method);
        if (params != null) out.put("params", params);
        return out;
    }

    /** 子へ要求を送り、結果を返す。子が誤りを返したら {@link JsonRpc.Failure}。 */
    private Object call(String language, String method, Object params) throws IOException {
        long id = ++nextId;
        Map<String, Object> response = null;
        for (var output : send(language, message(id, method, params)))
            if (!output.containsKey("method") && output.get("id") instanceof BigDecimal number && number.longValue() == id) response = output;
        if (response == null) throw new JsonRpc.Failure(JsonRpc.INTERNAL_ERROR, Messages.REGION_NO_RESPONSE.in(locale, language));
        if (response.get("error") != null) {
            var error = object(response.get("error"));
            throw new JsonRpc.Failure(integer(error.get("code")), String.valueOf(error.get("message")));
        }
        return response.get("result");
    }

    /** 子へ 1 通を送り、出た通を返す。診断の通知は範囲ごとに覚える。 */
    private List<Map<String, Object>> send(String language, Map<String, Object> message) {
        var out = new ArrayList<Map<String, Object>>();
        List<String> outputs;
        try {
            outputs = languages.get(language).apply(Json.write(message));
        } catch (RuntimeException | StackOverflowError failure) {
            // 子が失敗しても、ほかの範囲の開閉を続ける。
            failure.printStackTrace();
            unchecked(language, message);
            return out;
        }
        for (String text : outputs == null ? List.<String>of() : outputs) {
            Map<String, Object> output;
            try {
                output = object(Json.read(text));
            } catch (IllegalArgumentException | NullPointerException broken) {
                System.err.println("文法 " + language + " のサーバーの出力を読めません: " + broken.getMessage());
                unchecked(language, message);
                continue;
            }
            if ("textDocument/publishDiagnostics".equals(output.get("method"))) {
                var params = object(output.get("params"));
                var slot = owners.get(text(params.get("uri")));
                var document = slot == null ? null : documents.get(slot.uri());
                if (document != null) document.diagnostics.put(slot.index(), List.copyOf(Json.array(params.get("diagnostics"))));
                continue;
            }
            out.add(output);
        }
        return out;
    }

    /** 本文を渡した子が失敗した範囲を「確かめられませんでした」にする。 */
    private void unchecked(String language, Map<String, Object> message) {
        if (!"textDocument/didOpen".equals(message.get("method")) && !"textDocument/didChange".equals(message.get("method"))) return;
        var slot = owners.get(uriOf(object(message.get("params"))));
        var document = slot == null ? null : documents.get(slot.uri());
        if (document != null)
            document.diagnostics.put(slot.index(), List.of(Json.read(Json.write(Diagnostics.unchecked(locale,
                Messages.REGION_FAILED, language)))));
    }

    // ---- 位置の写し ---------------------------------------------------------

    /** その位置を含む最後の範囲（終わりの位置も含む）。 */
    private static Child regionAt(Document document, int cp) {
        for (int index = document.regions.size() - 1; index >= 0; index--) {
            var child = document.regions.get(index);
            if (child.startCp() <= cp && cp <= child.endCp()) return child;
        }
        return null;
    }

    /**
     * 範囲 {@code index} の結果の位置が、後の範囲の中（半開区間）にあるか。範囲の終わりの位置（入力の終わりの誤りなど）は
     * 自分の範囲のものとする。
     */
    private static boolean ownedByLater(Document document, int index, int cp) {
        if (cp >= document.regions.get(index).endCp()) return false;
        int found = java.util.Arrays.binarySearch(document.edges, Math.max(0, cp));
        return document.last[found >= 0 ? found : -found - 2] > index;
    }

    /**
     * 後の範囲に重なるか。空の範囲は、その位置を真に含むときだけ重なるとする。{@code skipEmpty} なら空の範囲は見ない
     * （semantic tokens: 空の範囲は字を持たない）。整形では見る（空の範囲の子が同じ位置に挿入を返すと編集が重なる）。
     */
    private static boolean overlapsLater(Document document, int index, int start, int end, boolean skipEmpty) {
        for (int later = index + 1; later < document.regions.size(); later++) {
            var child = document.regions.get(later);
            if (skipEmpty && child.startCp() == child.endCp()) continue;
            if (start < child.endCp() && child.startCp() < end || start == end && child.startCp() <= start && start < child.endCp())
                return true;
        }
        return false;
    }

    private Map<String, Object> toChild(Document document, Child child, Object position) {
        return toChild(document, child, offset(document, position));
    }

    /** クライアントの位置 → 文書の code point。行の外の桁は行末に丸める（次の行の範囲へ送らない）。 */
    private static int offset(Document document, Object value) {
        var position = position(value);
        int line = Math.max(0, Math.min(position.line(), document.positions.lineCount() - 1));
        int character = Math.max(0, Math.min(position.character(), document.positions.columnsOf(line)));
        return document.positions.offsetOf(new Position(line, character));
    }

    /** 診断を照合する値（範囲・重さ・code・source・文・data）。key の順と数の書き方によらない。 */
    private static String identity(Map<String, Object> diagnostic) {
        var out = new StringBuilder();
        for (String key : List.of("range", "severity", "code", "source", "message", "data"))
            canonical(diagnostic.get(key), out.append(key).append('='));
        return out.toString();
    }

    private static void canonical(Object value, StringBuilder out) {
        if (value instanceof Map<?, ?> map) {
            out.append('{');
            new TreeMap<>(Json.object(map)).forEach((key, item) -> canonical(item, out.append(key).append(':')));
            out.append('}');
        } else if (value instanceof List<?> list) {
            out.append('[');
            for (Object item : list) canonical(item, out.append(','));
            out.append(']');
        } else if (value instanceof Number number) {
            out.append(new BigDecimal(number.toString()).stripTrailingZeros().toPlainString());
        } else out.append(Json.write(value));
    }

    private static Map<String, Object> toChild(Document document, Child child, int cp) {
        var at = child.positions().positionOf(Math.max(child.startCp(), Math.min(cp, child.endCp())) - child.startCp());
        return Json.of("line", at.line(), "character", at.character());
    }

    private static int docOffset(Document document, Child child, Object position) {
        return child.startCp() + child.positions().offsetOf(position(position));
    }

    private Map<String, Object> toDocument(Child child, Object position) {
        var document = documents.get(owners.get(child.uri()).uri());
        var at = document.positions.positionOf(docOffset(document, child, position));
        return Json.of("line", at.line(), "character", at.character());
    }

    private Object range(Child child, Object range) {
        if (!(range instanceof Map<?, ?>)) return range;
        var out = object(range);
        out.put("start", toDocument(child, out.get("start")));
        out.put("end", toDocument(child, out.get("end")));
        return out;
    }

    private Object rangeToChild(Document document, Child child, Object range) {
        if (!(range instanceof Map<?, ?>)) return range;
        var out = object(range);
        out.put("start", toChild(document, child, out.get("start")));
        out.put("end", toChild(document, child, out.get("end")));
        return out;
    }

    private Map<String, Object> diagnostic(Document document, Child child, Map<String, Object> row) {
        var out = new LinkedHashMap<String, Object>(row);
        out.put("range", range(child, row.get("range")));
        if (row.get("relatedInformation") instanceof List<?> related) {
            var mapped = new ArrayList<Object>();
            for (Object item : related) {
                var info = object(item);
                if (info.get("location") != null) info.put("location", location(child, info.get("location")));
                mapped.add(info);
            }
            out.put("relatedInformation", mapped);
        }
        return out;
    }

    private Map<String, Object> diagnosticToChild(Document document, Child child, Map<String, Object> row) {
        var out = new LinkedHashMap<String, Object>(row);
        out.put("range", rangeToChild(document, child, row.get("range")));
        if (row.get("relatedInformation") instanceof List<?> related) {
            var mapped = new ArrayList<Object>();
            for (Object item : related) {
                var info = object(item);
                var location = object(info.get("location"));
                if (owners.get(child.uri()).uri().equals(location.get("uri"))) {
                    location.put("uri", child.uri());
                    location.put("range", rangeToChild(document, child, location.get("range")));
                    info.put("location", location);
                }
                mapped.add(info);
            }
            out.put("relatedInformation", mapped);
        }
        return out;
    }

    private Object location(Child child, Object value) {
        var location = object(value);
        if (child.uri().equals(location.get("uri"))) {
            location.put("uri", owners.get(child.uri()).uri());
            location.put("range", range(child, location.get("range")));
        }
        return location;
    }

    private Object locations(Child child, Object result) {
        if (result instanceof Map<?, ?>) return location(child, result);
        if (!(result instanceof List<?> rows)) return result;
        var out = new ArrayList<Object>();
        for (Object row : rows) out.add(location(child, row));
        return out;
    }

    private Object completionItems(Child child, Object items) {
        if (!(items instanceof List<?> rows)) return items;
        var out = new ArrayList<Object>();
        for (Object row : rows) {
            var item = object(row);
            if (item.get("textEdit") != null) {
                var edit = object(item.get("textEdit"));
                for (String key : List.of("range", "insert", "replace"))
                    if (edit.get(key) != null) edit.put(key, range(child, edit.get(key)));
                item.put("textEdit", edit);
            }
            if (item.get("additionalTextEdits") instanceof List<?> edits) item.put("additionalTextEdits", textEdits(child, edits));
            out.add(item);
        }
        return out;
    }

    private List<Object> textEdits(Child child, List<?> edits) {
        var out = new ArrayList<Object>();
        for (Object row : edits) {
            var edit = object(row);
            edit.put("range", range(child, edit.get("range")));
            out.add(edit);
        }
        return out;
    }

    private Object workspaceEdit(Child child, Object value) {
        if (!(value instanceof Map<?, ?>)) return value;
        var edit = object(value);
        String uri = owners.get(child.uri()).uri();
        if (edit.get("changes") instanceof Map<?, ?> changes) {
            var out = new LinkedHashMap<String, Object>();
            object(changes).forEach((key, edits) ->
                out.put(key.equals(child.uri()) ? uri : key, key.equals(child.uri()) ? textEdits(child, Json.array(edits)) : edits));
            edit.put("changes", out);
        }
        if (edit.get("documentChanges") instanceof List<?> changes) {
            var out = new ArrayList<Object>();
            for (Object row : changes) {
                var change = object(row);
                var target = object(change.get("textDocument"));
                if (child.uri().equals(target.get("uri")) && change.get("edits") instanceof List<?> edits) {
                    target.put("uri", uri);
                    change.put("textDocument", target);
                    change.put("edits", textEdits(child, edits));
                }
                out.add(change);
            }
            edit.put("documentChanges", out);
        }
        return edit;
    }

    /** 記号の位置を直す。入れ子の記号のうち、始まりが後の範囲の中にあるものは捨てる。 */
    private Map<String, Object> symbol(Document document, int index, Child child, Map<String, Object> row) {
        if (row.get("location") != null) row.put("location", location(child, row.get("location")));
        if (row.get("range") != null) row.put("range", range(child, row.get("range")));
        if (row.get("selectionRange") != null) row.put("selectionRange", range(child, row.get("selectionRange")));
        if (row.get("children") instanceof List<?> children) {
            var out = new ArrayList<Object>();
            for (Object item : children) {
                var mapped = symbol(document, index, child, object(item));
                if (!ownedByLater(document, index, document.positions.offsetOf(start(mapped)))) out.add(mapped);
            }
            row.put("children", out);
        }
        return row;
    }

    // ---- JSON の値 ----------------------------------------------------------

    private static Map<String, Object> object(Object value) {
        return value instanceof Map<?, ?> ? Json.object(value) : new LinkedHashMap<>();
    }

    private static String text(Object value) { return value instanceof String text ? text : null; }

    private static int integer(Object value) { return value instanceof Number number ? number.intValue() : 0; }

    private static Position position(Object value) {
        var position = object(value);
        return new Position(integer(position.get("line")), integer(position.get("character")));
    }

    private static String uriOf(Map<String, Object> params) { return text(object(params.get("textDocument")).get("uri")); }

    /** 要求の文書。uri が無い・開いていなければ null。 */
    private Document document(Map<String, Object> params) {
        String uri = uriOf(params);
        return uri == null ? null : documents.get(uri);
    }
}
