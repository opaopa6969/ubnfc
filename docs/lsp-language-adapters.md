# 生成 Java LSP の言語アダプター

アダプターを別の jar に置くときは、`java -jar` では classpath を足せないので
`java -cp server.jar<区切り>adapters.jar <LSP の main class> --signature-help …` で起動する。
VS Code の拡張では `<section>.server.classpath` と `<section>.server.lspArgs` の設定で同じことができる
（[Java のサーバーへの引数と差し込み部品](vscode-java-server-args.md)、#277）。

## Signature help

言語側で、生成 LSP パッケージの `SignatureHelpProvider` を実装する。
公開の引数なしコンストラクターを持つクラスをサーバーのクラスパスに置き、
`java -jar server.jar --signature-help 完全修飾クラス名` で指定する。
サーバーを組み込む場合は `LanguageServerImpl(scanners, validator, provider)` に直接渡せる。
アダプターを指定したサーバーが `signatureHelpProvider` を通知する。
`triggerCharacters()` を実装すると `(` や `,` などの自動表示の起点を指定できる。

`at(Analysis document, int cursorCp)` には編集中の全文スナップショットと
カーソルの code point オフセットが渡る。全文解析に失敗した文書でも呼び出される。
実装はカーソルを含む最内側の呼び出しを選び、次の値を `Call` に入れて返す。

- カーソルを含められる範囲の開始・終了 code point オフセット。両端を含む。
  例えば開始は開き括弧の直後、終了は閉じ括弧の直前とし、末尾で未完なら文書末尾を含める。
- 言語側で定義したシグネチャのラベルと、宣言順の引数ラベル。
- 0 起点の現在の引数番号。引数のない呼び出しでは `-1`。

カーソルが呼び出しの外にある場合や、最内側の呼び出しのシグネチャが未知の場合は
`null` を返す。LSP の UTF-16 座標からの変換は生成サーバーが行う。

[テストで動くアダプター例](../ubnfc-lsp/src/test/resources/stage5/DemoSignatureHelp.java)は、
`sum(1, |` で `sum(left, right)` の第 2 引数を選ぶ。
`sum(1, inc(|2))` では、内側の `inc(value)` の第 1 引数を選ぶ。

### 組み込みの signature help（capture の説明、#269）

アダプターを指定しなくても、文法に capture の説明（規則の注釈 `@doc('@名前 説明')`、
[UBNF v2 §9](design/06-ubnf-v2.md)）を書いていれば、生成サーバーは組み込みの signature help を出す
（`signatureHelpProvider` の trigger は空白）。カーソルの位置で書いている規則と capture を生成パーサーの
`cursorContexts` で引き、`Item(name, value)` のように規則の名前と capture の並びを signature に、
capture の説明を引数の説明に、規則の `@doc` を signature の説明にして、カーソルの capture を active にする。
hover にも、記号・終端の始まりで書いている capture の説明を足す。Rust の生成 LSP も同じ応答を返す
（`fixtures/lsp/capture-docs.json`）。アダプターを指定したときは、アダプターの結果だけを使う。
説明を書いていない文法の応答と capability は変わらない。

## Document formatting

言語側で生成 LSP パッケージの `DocumentFormatter` を実装する。公開の引数なし
コンストラクターを持つクラスをサーバーのクラスパスに置き、
`java -jar server.jar --formatter 完全修飾クラス名` で指定する。組み込み時は
`LanguageServerImpl(scanners, validator, signatures, formatter)` に渡せる。
設定すると `documentFormattingProvider` を通知する。

`format(Analysis document)` はコメント、文字列、意味を保持した整形後の全文を返す。
適用できない場合は `null`、整形済みの場合は元の文字列を返す。
書式規則は言語側で固定する。生成サーバーは入力の全文解析が回復なしで成功した
ときにだけ呼び出し、出力の全文解析と位置を除いた構文・トークン列の一致を確認する。
空白によって意味が変わる文法では、整形規則がその意味を保持する必要がある。
変更が必要なら文書全体を置換する UTF-16 範囲の編集を 1 件返す。

[Stage5 用のサンプル](../ubnfc-lsp/src/test/resources/stage5/DemoDocumentFormatter.java)では
`let  total=5;` を `let total = 5;` に整形する。文のトークンは半角空白 1 個で
区切り、セミコロンの直前に空白を入れない。文末や波括弧の位置で行を分け、
ブロック 1 段につき半角空白 2 個で字下げする。各コメントをその深さの独立した行に置き、
文字列とコメントは字句の内容と出現順を保持する。字句の外の改行には LF を使う。

## 構文診断の quick fix

言語側で生成 LSP パッケージの `SyntaxQuickFix` を実装する。公開の引数なし
コンストラクターを持つクラスをサーバーのクラスパスに置き、
`java -jar server.jar --syntax-quick-fix 完全修飾クラス名` で指定する。組み込み時は
`LanguageServerImpl(scanners, validator, signatures, formatter, quickFix)` に渡せる。
設定すると `codeActionProvider` に `quickfix` が含まれる。

`forDiagnostic(Analysis document, Diagnostic diagnostic)` は、生成パーサーが出した
主構文診断の種類 `kind`、最深規則 `deepestRule`、期待ラベル `expected`、
その位置で実際に書ける終端 `expectedTerminals`（D-171）、code point 座標などを使って判定する。挿入が一意に決まる場合は編集の表示名と挿入文字列を
`Insertion` で返し、候補がない場合や複数ある場合は `null` を返す。

クライアントは通知された診断の `data.quickFixDiagnosticId` を code action の
`context.diagnostics` に引き継ぐ。生成サーバーは開いている文書の最新スナップショットで
診断 ID・`source`・`code`・`range` を照合し、要求範囲が診断の開始位置を含むことを
確認する。ID はサーバーのセッション内で文書の更新と再オープンごとに変わる。
候補は現在の本文の診断開始位置に仮挿入し、全文を再解析する。回復なしで構文解析に
成功した候補だけを、同じ文書 URI とバージョンを持つ `documentChanges` の編集として
返す。クライアントにはバージョン付き文書編集のサポートが必要。

[Stage5 用のサンプル](../ubnfc-lsp/src/test/resources/stage5/DemoSyntaxQuickFix.java)は
`let n = 1` のように `Let` の構文診断が末尾を指し、期待ラベルに `';'` がある場合に
セミコロンを提案する。`let n =` のように文の内容が決まらない場合や、閉じ波括弧も不足し
セミコロンの挿入だけでは全文が解析できない場合は編集が空になる。

## 意味の診断・補完の候補・hover・意味の直し方（#268）

構文の外にある意味（規則の漏れ、データの名前、直し方）は、次の 4 つの口で足す。
Java と Rust の生成 LSP は、同じ口に同じ入力を渡すと同じ応答を返す
（共通の fixture は [`fixtures/lsp/semantic.json`](../fixtures/lsp/semantic.json)、
試験用の実装は [Java](../fixtures/lsp/providers/TestSemantic.java) と
[Rust](../crates/ubnfc-rust/tests/support/lsp_semantic_server.rs)）。口を 1 つも渡さないサーバーの応答は変わらない。

| 口 | Java（生成 LSP パッケージ） | 起動の引数 | Rust（`lsp::Server` の builder） |
| --- | --- | --- | --- |
| 意味の診断 | `SemanticValidator` | `--semantic-validator` | `with_semantic_validator(Box<dyn editor::Validator>)` |
| 補完の候補 | `CompletionProvider` | `--completion-provider` | `with_completion_provider(Box<dyn editor::CompletionProvider>)` |
| hover | `HoverProvider` | `--hover-provider` | `with_hover_provider(Box<dyn editor::HoverProvider>)` |
| 意味の直し方 | `SemanticQuickFix` | `--semantic-quick-fix` | `with_semantic_quick_fix(Box<dyn lsp::SemanticQuickFix>)` |

Java は、公開の引数なしコンストラクターを持つクラスを引数に完全修飾名で渡す（1 つのクラスが複数の口を実装してよい）。
組み込むときは `new LanguageServerImpl(…).withSemanticValidator(…).withCompletionProvider(…)` のように、
`serve` の前に設定する。Rust は、生成 crate に依存する自分の bin で
`serve_with(Server::default().with_semantic_validator(…), stdin, stdout)` を呼ぶ（Rust には名前で読む仕組みがない）。
Rust の意味の診断・補完の候補・hover の trait は、Editor（wasm）と同じ `editor::Validator`・`CompletionProvider`・`HoverProvider`。

- **意味の診断** — `validate(Analysis document)`（Rust は `validate(text, parsed)`、`parsed` は AST を含む解析結果）が
  `SemanticDiagnostic(startCp, endCp, message, severity)` の列を返す。範囲は code point の半開区間で文書の中へ丸め、
  severity は LSP の 1〜4 へ寄せる。構文が通らない文書でも呼ぶ。サーバーは構文・scope・catalog の診断のあとに
  `code: "semantic"` の診断として足す。
- **補完の候補** — `identifiers(document, cursorCp)` がカーソル位置の名前の候補を返す。サーバーは、カーソル下の綴りで絞り、
  生成した候補と重なるものを除き、**カーソル下の語の前までの前半にその名前を書いて、解析がその名前の終わりまで進むものだけ**を
  `kind: 6`・`detail: "識別子"` の候補として足す。これで、名前の直後（例: `price` の直後）に別の語を出して 1 語にくっつける候補や、
  数を書く位置の名前は出ない。前半が手前の位置で通らない文書では、言語側の候補は出ない。
- **hover** — `documentation(document, cursorCp)` が markdown を返す。生成した説明の後ろに段落として足す。
  生成した説明が無い位置では、範囲なしの hover になる。`null`（Rust は `None`）や空白だけなら何も足さない。
- **意味の直し方** — `forDiagnostic(document, diagnostic)` が、意味の診断 1 件に対して
  `Replacement(title, startCp, endCp, text)`（code point の半開区間の置き換え）を返す。意味の診断の口と組で使う。
  設定すると `codeActionProvider` に `quickfix` が含まれ、意味の診断の `data` に `quickFixDiagnosticId`（版の識別子）と
  `semanticIndex`（その版での診断の番号）が付く。サーバーは code action の要求で、最新の版の意味の診断を数え直して
  `source`・`code`・`range`・`data` を照合し、要求範囲が診断に重なるものだけを扱う。置き換えた全文が回復なしで解析できない直し方、
  題が空の直し方、何も変えない直し方は出さない。構文の quick fix と同じく、版付きの文書編集（`documentChanges`）に対応した
  クライアントが要る。構文の直し方と両方あるときは、構文の直し方を先に、意味の直し方を診断の順に並べる。

Java の口が例外を投げたときは、その口が何も返さなかったものとして扱う（サーバーは止まらない）。

補完の候補の確かめ方は、[生成 crate の試験](../crates/ubnfc-rust/tests/support/lsp_semantic_assertions.rs)が
fixture の全位置で確かめている: 候補はカーソル下の語の続きであり（直前の語とくっつかない）、その場に書いた全文の解析が
候補の終わりより手前で止まらない。生成した候補（書ける終端）は、前半が通る位置でだけこの確かめに入れている（前半が手前で止まる位置の弱点は #284）。
fixture の要求は [`scripts/make-lsp-semantic-fixture.py`](../scripts/make-lsp-semantic-fixture.py) で作り、
期待値は Java の応答で埋める（`-Dubnfc.golden.update=true`）。
