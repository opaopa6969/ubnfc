# Changelog

利用者に見える変更を版ごとに書く。形式は [Keep a Changelog](https://keepachangelog.com/ja/1.1.0/) に従う。

## [Unreleased]

### 追加

- `@recovery(sync='\n')` で改行を同期点にできる（#302、D-180。Classic #1212 と同じ）。誤りのある行を飛ばして、次の行から
  続ける。CRLF・CR も 1 つの改行として読むには `sync='\r\n,\n,\r'` と書く。これまでは黙って `;` に置き換わっていた。
  **互換性の注意:** 書いた値がすべて空の `sync`（`''`・空白やタブだけ・`,` だけ）は、`E-ANNOTATION-RECOVERY-SYNC` で
  拒否する。`;` で同期するなら `sync=';'` と書く。`sync=';,\n'` の改行の片は、これまで捨てていたが、同期文字列になる。
  値を書かない `@recovery(sync)` の既定（`;`）は変わらない。書き方は `docs/design/06-ubnf-v2.md` §11。
- token 宣言と規則宣言を、grammar の中で交互に置ける（#301、D-179。Classic #1215 と同じ）。規則の近くに、その規則で
  使う token を書ける。旧形式の `token N = …` も同じ。`@import` → 設定 → 宣言の順は変わらない。`token ::= 'a';` は
  これまでどおり、名前が `token` の規則。UBNF のコメントに `/* … */` も使える（入れ子にはならない）。
  どちらも `validate`・`ir`・`gen`・自己ホストの parser・UBNF の LSP / VS Code 拡張で同じ。これまでの文法の IR と生成物は
  変わらない。Classic の固定版を `298b9e8d` に上げ、自己ホストの parser は `@mapping` の修飾名・`@eval` の `=`・
  `@declares` の capture 名も受け付けるようになった。
- 生成 DAP（Java と Rust）と、VS Code の拡張に同梱の client の文も、表示言語に合わせて日本語と英語から選ぶ（#297、D-178）。
  DAP は `initialize` の `locale` で選び、選び方は LSP（#272）と同じ（`en` で始まるタグなら英語、ほかは日本語）。対象は
  止まらない breakpoint の理由、未対応の要求の誤り（Debug Console の `EvaluatorBridge` の案内を含む）、条件と logpoint の評価の
  失敗、launch の失敗と、解析に失敗した文書の診断。文は LSP と同じ一覧 `messages.txt` の鍵 `DAP_*` で、Java の DAP の生成物は
  `Messages.java` が増えて 6 ファイル。LSP の生成物は変わらない（Java は DAP の文を LSP の `Messages` に入れない）。
  client は出力チャネル・通知・設定の誤りの文を `vscode.env.language` で選ぶ。`--emit-vsix` が生成する package.json は、説明・
  コマンドの題・設定とデバッグ設定の説明を `%鍵%` にし、`package.nls.json`（日本語）と `package.nls.en.json`（英語）を VSIX に
  入れる。**英語表示の VS Code では、拡張の題・設定の説明・DAP の文も英語になる**。手書きの package.json の `%鍵%` は、
  `--add` で入れた `package.nls.json` に鍵があることを確かめる。`examples/p4-vscode`・`examples/ubnf-vscode` も同じ形にした。
  実機の確認の台本 `scripts/vscode-check/run.sh` は `UBNFC_CHECK_LOCALE` で表示言語を切り替える（台本 `locale`）。
- 生成 LSP（Java と Rust）の文を、client の表示言語に合わせて日本語と英語から選ぶ（#272、D-177）。`initialize` の `locale` が
  `en`・`en-US` のように `en` で始まるタグなら英語、`ja`・`ja-JP`・ほかの言語・指定なしなら日本語。対象は診断・関連情報・
  補完の説明・hover と、範囲ごとに文法を選ぶ `RegionServer` の文。VS Code の拡張に同梱の client は表示言語を送るので、
  **英語表示の VS Code では、LSP の文が英語に変わる**。`locale` を送らない client への応答は変わらない。
  文の一覧は `crates/ubnfc-rust/templates/messages.txt` の 1 つだけで、両方の生成器がこれを読む。Java の LSP の生成物は
  `Messages.java` が増えて 31 ファイル、Rust は `messages.rs` が増えた。Rust の Editor の JSON 境界（wasm の
  `ubnfc_editor_request` も）は、任意の `"locale"` で同じように選べる。DAP と拡張の client の文は日本語のまま（#297）。
- Rust の生成 LSP にも宣言規則の補完種別（#276）。`ubnfc-rust --emit-lsp --declaration-context Rule=context[,context]`
  （反復指定可、API は `EmitOptions::declaration_contexts`）。書式と拒否の条件（宣言規則でない・catalog に無い context・
  同じ規則の重複）は Java の `--declaration-context` と同じで、`--emit-lsp` なしの指定も拒否する。指定すると、補完は
  カーソルの位置で試した catalog の context に合う宣言だけを出し、`field` を含む宣言規則の同名の宣言は定義の候補に
  全部残る（stax の `.x` が 2 候補になる）。指定がなければ生成物は従来と byte 一致する。stax の種別は
  `examples/stax/lsp/declaration-contexts.txt` に置き、`examples/stax/scripts/build-lsp.sh`（Java）と
  `scripts/build-rust-vscode-servers.sh stax`（Rust）の両方がこれを渡す。

- VS Code の拡張の設定から、Java の LSP / DAP サーバーへ引数を渡せる（#277）。`<section>.server.lspArgs`・
  `<section>.server.dapArgs`（文字列の配列、既定は空。起動行の末尾にそのまま入る。名前は `rust.*Args` に揃えた）と、
  差し込み部品の jar を足す `<section>.server.classpath`（scope は `machine`。空でなければ LSP も `-jar` でなく
  `-cp <jar><区切り><jar…> <main class>` で起動する）。P4・UBNF の package.json と、`--emit-vsix` が生成する package.json（stax）にある。
  `--emit-vsix` は jar の `Main-Class` を `client/ubnfc-client.json` の `lspMainClass` に書く。どれも空なら起動行は変わらない。
- 解析が失敗した位置で実際に書ける終端を返す値。Java は `ParseOptions.withExpectedTerminals()` と `Diagnostic.expectedTerminals()`、
  Rust は `ParseOptions::expected_terminals` と `Diagnostic::expected_terminals`。頼んだときだけ付き、
  `expected` / `farthestExpected` は変わらない（#266、D-171）。
- カーソルの位置で今書いている規則と capture を返す API（#269、D-174）。Java は `<G>Parser.cursorContexts(source, cursorCp)`
  （入口と方針を選ぶ版も）と `ParseResult.CursorContext`、Rust は `cursor_contexts(text, cursor_cp)`・`cursor_contexts_entry` と
  `CursorContext`。書きかけの入力でも、最遠の失敗位置で書ける終端を囲む capture から返す。`Diagnostic.expectedContexts` /
  `expected_contexts` にも同じ値が載る（`expectedTerminals` を頼んだ解析だけ）。
- capture の説明を、規則の注釈 `@doc('@名前 説明')` に書ける（#269）。Classic がそのまま受理する綴りで、新しい構文は無い。
  IR では規則の `doc` 注釈の引数 `capture`。生成 LSP（Java と Rust）は、説明を書いた文法で組み込みの signature help
  （`Item(name, value)` の形、引数の説明が capture の説明）を出し、hover にも capture の説明を足す。説明を書いていない文法の
  IR と LSP の応答は変わらない。Java の LSP の生成物は `CaptureHelp.java` が増えて 28 ファイルになった。
- 生成 LSP（Java と Rust）に、意味の診断・補完の候補・hover・意味の直し方の 4 つの口（#268）。
  Java は `SemanticValidator`・`CompletionProvider`・`HoverProvider`・`SemanticQuickFix`（起動の引数
  `--semantic-validator`・`--completion-provider`・`--hover-provider`・`--semantic-quick-fix`、組み込みは `LanguageServerImpl.with…`）。
  Rust は `lsp::Server::with_semantic_validator`・`with_completion_provider`・`with_hover_provider`（Editor と同じ trait）と、
  新しい `lsp::SemanticQuickFix`（`with_semantic_quick_fix`）。言語側の補完の候補は、その場に書いて構文の誤りにならないものだけを出す。
  口を渡さないサーバーの応答は変わらない。Java の LSP の生成物は 27 ファイルになった。
- Rust の `editor::Editor::request`。口を注入した Editor の JSON 境界（#268）。
- 生成 LSP（Java と Rust）で、1 つの文書を範囲ごとに別の文法で読む `RegionServer` と、範囲を返す利用者の口 `RegionProvider`（#275、D-175）。
  外枠の文法と、区画ごとに違う子の文法が入る言語を 1 つのサーバーで扱い、診断・補完・hover・定義・参照・記号・折りたたみ・
  semantic tokens などの位置を文書全体の位置で返す。子の文法は文法に書かず（`@embedded` を使わず）口が選ぶ。
  1 つの文法でも、`RegionProvider.sections`（Rust は `lsp::sections`）で区画ごとに別々に解析し、書きかけの行の誤りがほかの区画に広がらない。
  - Java: 生成物に `RegionProvider`・`RegionServer` が増え（LSP は #269 の分と合わせて 30 ファイル）、`LanguageServerImpl.exchange(String)` と
    `ServerMain --regions <FQCN>` を足した。
  - Rust: `lsp::RegionServer`・`lsp::RegionProvider`・`lsp::Region`・`lsp::sections`・`lsp::serve_regions` と `lsp::Server::exchange` を足した
    （生成物に `lsp_regions.rs`）。
  - 口を渡さないサーバーの応答は変わらない。例は `examples/multi-grammar`（#270 の共通部分 1 組と組み合わせる）。
- `ubnfc-lsp --emit-vsix` が、VS Code の拡張（VSIX）を JDK だけで組む。Node.js・npm・vsce は要らない（#271）。
  package.json を言語の値から生成するか、`--package-json` で手書きのものを使う。VSIX には、VS Code の API と
  Node.js の標準の機能だけで書いた、言語によらない client を入れる（`vscode-languageclient` を使わない）。
  client は、続けて頼まれた再起動でサーバーを 2 つ残さず、`file` と `untitled` の scheme の文書だけを送り、
  PATH の java が古いときはよくある置き場所から新しいものを探し、JVM の標準出力を UTF-8 にする。
- 複数の文法を同じ出力先に生成するとき、共通部分を 1 組にできる（#270、D-173）。
  - Java: `ubnfc-java --support-package x.y` で api・internal・rt を `x.y` の下に、文法によらない同じ bytes で出す。
    `ubnfc-lsp` にも同じ値を `--support-package` で渡す。
  - Rust: `ubnfc-rust --support-module PATH --support-out DIR`（`EmitOptions::support_module`・`ubnfc_rust::write_support`）で `rt` を共有する。
    出力はモジュールとして取り込む形になり、`Cargo.toml` と bin は出さない。
  - 共通部分は版の印を持つ。別の版の ubnfc の共通部分と混ざると、生成時（出力先に違う bytes がある）と、
    Java はパーサーの読み込み時、Rust はコンパイル時に誤りになる。オプションを付けない生成物は変わらない。
- 生成 LSP（Java と Rust）の起動の引数 `--diagnostics-delay-ms` と `--max-document-chars`（#280、D-176）。組み込みは Java の
  `LanguageServerImpl.withDiagnosticsDelay`・`withMaxDocumentChars`・`RegionServer.withDiagnosticsDelay`、Rust の
  `Server::with_diagnostics_delay`・`with_max_document_chars`・`RegionServer::with_diagnostics_delay` と、待つ stdio の入口
  `lsp::serve_stdio`・`lsp::serve_regions_stdio`（生成物に `lsp_schedule.rs`）。
- Rust: `EmitError::InvalidOption`。`EmitError` を網羅的に `match` しているコードは腕の追加が要る。

### 変更

- AST・診断を要求しない認識が速くなった（#307、D-091・D-105）。LL(1) で選択が確定する範囲を、表の解釈でなく、状態ごとに
  生成した関数で読む。JSON では Rust が約 4 倍、Java が約 3 倍。受理・位置・AST・診断は変わらない。
  - Java の `ParseOptions.ll1` の既定が true になった。戻すには `withLl1(false)`。
  - 入れ子が深い入力で、上限に当たるたびに同じ範囲を読み直す遅さを直した（96 段の JSON で、Rust は約 15 倍速い）。
  - 生成物から Java の `internal/Ll1Machine.java` と、Rust の `LL1_TABLE` がなくなった。再生成するときは古いファイルを消す。
- Rust の生成 parser の typed AST が速くなった（#308、D-181）。誰も読まない event（区切り・空白・呼び捨ての規則など）を記録せず、
  直下の capture を集める全体の走査をなくした。命令数は JSON 100 KB で 34%、P4 の式で 14% 減り、1 MB の JSON の event の数は 28% になった。
  AST・範囲・診断は変わらない。`Statistics::recipes`（event の数）は小さくなり、`limits.arena_entries` を小さく指定しているときは、
  これまでより大きい入力まで解析できる。出現表（`occurrences` / `lexical`）を求めた解析は、これまでどおり全部を記録する。
- 生成 LSP（Java と Rust）の診断の送り方が変わった（#280、D-176。説明は `docs/lsp-language-adapters.md`）。
  - 変更が止まってから 250 ミリ秒後に、最後の版だけを解析して送る。前と同じく変更ごとに送るには `--diagnostics-delay-ms 0` を付ける。
    Rust で `serve_with`・`serve_regions` を呼んでいるサーバーは変わらない。待つようにするには `serve_stdio`・`serve_regions_stdio` に替える。
  - 解析中の例外（Rust は panic）と、4,194,304 文字を超える文書は、文書の先頭に `code: "unchecked"` の診断を出す。前の版の診断は残らない。
    Java の `code: "internal"` はこれに替わった。意味の診断の口・範囲の口・子のサーバーの失敗も同じ形で知らせる。
  - Rust のサーバーは、要求の処理が panic しても終わらず `-32603` を返す。LSP の 1 通の上限は 16 MiB から 256 MiB になった。
  - 誤りが多い文書で、診断の作成が誤りの数の 2 乗にならない（回復の番号を数える Java の生成パーサーの実行時部品も直した）。
- `ubnfc-lsp` が出す Java の LSP / DAP サーバーは、標準ライブラリだけで動く。lsp4j と Gson の依存は要らない（#267、D-172）。
  応答は lsp4j 版と同じ。移行は次のとおり。
  - 生成物は LSP が 22 ファイル（`Json`・`StdioFrames`・`JsonRpc`・`Protocol` が増えた）。server の pom から lsp4j を外せる。
  - `LanguageServerImpl` は lsp4j の interface を実装しない。`LSPLauncher` と `connect` の代わりに
    `new LanguageServerImpl(…).serve(in, out)` を呼ぶ。`DebugAdapter` も `serve(in, out)` になった。
  - `Positions`・`Diagnostics`・`Completion`・`Hovers`・`FoldingRanges` が返す値は、lsp4j の型から生成物の `Protocol` の record に変わった
    （`getLine()` は `line()`）。`SignatureHelpProvider`・`DocumentFormatter`・`SyntaxQuickFix`・`EvaluatorBridge` は変わらない。
  - `LspEmitter.LSP4J_VERSION` と `DapEmitter.LSP4J_DEBUG_VERSION` は無くなった。
- 生成 LSP（Java）は `$/cancelRequest` で未応答の要求を取り消す。
- 例の VS Code 拡張（`examples/p4-vscode`・`examples/ubnf-vscode`・`examples/stax/vscode`）は、npm・TypeScript・vsce を使わずに
  `--emit-vsix` で組む（#271）。手書きの `extension.ts` と `package-lock.json` は無くなった。拡張の中のサーバーの jar は
  `server-dist/` から `server/` に移った。設定の名前は変わらない。設定を変えると、ウィンドウを再読み込みしなくてもサーバーを起動し直す。
- 生成 LSP と Rust の editor の補完・構文診断が、この値を使う。`…Parser` のような内部名は出なくなり、
  その位置で書けない終端は補完の候補から外れる。
- Rust の生成 parser で `ParseOptions` / `Diagnostic` を全フィールド指定で組み立てているコードは、新しいフィールドの追加が要る
  （`..Default::default()` を使う `ParseOptions` はそのままでよい）。Java は従来の引数のコンストラクタを残した。
- Rust の生成 parser の `ParseResult` に、最遠の失敗位置 `farthest_cp` が増えた（#284。Java の `ParseResult.Failure.offset` と同じ値）。

### 直したもの

- 生成した LSP サーバー（Java・Rust）が `--stdio` を拒否し、`vscode-languageclient` から起動できなかった。
- 生成した Java の LSP サーバーが `exit` 通知で終了せず、エディターを閉じた後も残っていた。
- 生成した Java の LSP サーバーが `$/setTrace` を受けるたびに、例外を出力していた。
- 生成 LSP（Java・Rust）で、閉じていない括弧など、成功する前半が無い文書の診断に、文書の長さの 2 乗の時間がかかっていた（#294）。
  前半を探すときに解析する量を、文書の長さの 8 倍（少なくとも 65,536 字）までにした。上限に収まる文書の結果は変わらない。
  上限に達したら、入力の余りで失敗した前半は入口が読み終えた位置へ跳ぶ。JSON の `[1,1,1,…` は、Rust の release で
  4 千字 4.6 秒かかっていたのが、1 万字で Rust 0.06 秒・Java 0.24 秒になった。上限を超える長い文書では、入口に `EOF` のある文法で壊れた場所が
  前半から遠いとき、前半を見つけられず scope が空になることがある（`docs/lsp-language-adapters.md` の「成功する前半の探し方」）。
- 補完で、前半の解析がカーソル下の語の始まりより手前で止まると、手前の位置で書ける終端が候補に出ていた（#284）。
  生成 LSP（Java・Rust）と Rust の `editor::completions` は、終端の候補も、その場に書いて構文の誤りにならないものだけを出す。
  `@recovery` で手前の誤りから回復した後の位置では、言語側の補完の候補（#268）も出るようになった。

## [0.1.0] - 2026-12-20

最初の公開版。

### 公開したもの

- `org.unlaxer:ubnfc-java` — Grammar IR から、実行時依存のない Java パーサ（Java 17 以上）を作る。生成器は Java 21 以上で動く。
- `org.unlaxer:ubnfc-lsp` — Grammar IR から LSP / DAP サーバと TextMate 文法を作る。
- `ubnfc`・`ubnfc-rust`（Linux x86_64 のバイナリ、GitHub Release）— UBNF 文法を検査して Grammar IR を作る前段と、Rust パーサの生成器。

### 範囲

- 受け付ける文法は `unlaxer-parser` と同じ UBNF。一致を確かめた範囲と、意図して変えた点は
  [互換性の表](docs/compat-matrix.md) にある。
- 0.x の間は、生成される Java / Rust の型と Grammar IR の形式が版の間で変わることがある。`ubnfc` と `ubnfc-java` は同じ版を使う。
- Rust の crate は crates.io に公開していない。

[0.1.0]: https://github.com/opaopa6969/ubnfc/releases/tag/v0.1.0
