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
`serve_stdio(Server::default().with_semantic_validator(…))` を呼ぶ（Rust には名前で読む仕組みがない）。
Rust の意味の診断・補完の候補・hover の trait は、Editor（wasm）と同じ `editor::Validator`・`CompletionProvider`・`HoverProvider`。

- **意味の診断** — `validate(Analysis document)`（Rust は `validate(text, parsed)`、`parsed` は AST を含む解析結果）が
  `SemanticDiagnostic(startCp, endCp, message, severity)` の列を返す。範囲は code point の半開区間で文書の中へ丸め、
  severity は LSP の 1〜4 へ寄せる。構文が通らない文書でも呼ぶ。サーバーは構文・scope・catalog の診断のあとに
  `code: "semantic"` の診断として足す。
- **補完の候補** — `identifiers(document, cursorCp)` がカーソル位置の名前の候補を返す。サーバーは、カーソル下の綴りで絞り、
  生成した候補と重なるものを除き、**カーソル下の語の前までの前半にその名前を書いて、解析がその名前の終わりまで進むものだけ**を
  `kind: 6`・`detail: "識別子"` の候補として足す。これで、名前の直後（例: `price` の直後）に別の語を出して 1 語にくっつける候補や、
  数を書く位置の名前は出ない。前半が手前の位置で通らない文書では、言語側の候補は出ない
  （`@recovery` で回復できた誤りより後ろの位置では出る。#284）。
- **hover** — `documentation(document, cursorCp)` が markdown を返す。生成した説明の後ろに段落として足す。
  生成した説明が無い位置では、範囲なしの hover になる。`null`（Rust は `None`）や空白だけなら何も足さない。
- **意味の直し方** — `forDiagnostic(document, diagnostic)` が、意味の診断 1 件に対して
  `Replacement(title, startCp, endCp, text)`（code point の半開区間の置き換え）を返す。意味の診断の口と組で使う。
  設定すると `codeActionProvider` に `quickfix` が含まれ、意味の診断の `data` に `quickFixDiagnosticId`（版の識別子）と
  `semanticIndex`（その版での診断の番号）が付く。サーバーは code action の要求で、最新の版の意味の診断を数え直して
  `source`・`code`・`range`・`data` を照合し、要求範囲が診断に重なるものだけを扱う。置き換えた全文が回復なしで解析できない直し方、
  題が空の直し方、何も変えない直し方は出さない。構文の quick fix と同じく、版付きの文書編集（`documentChanges`）に対応した
  クライアントが要る。構文の直し方と両方あるときは、構文の直し方を先に、意味の直し方を診断の順に並べる。

口が例外を投げた（Rust は panic した）ときも、サーバーは止まらない。意味の診断の口なら、構文などの診断は残し、
「確かめられませんでした」の診断（`code: "unchecked"`、#280）を 1 つ足す。ほかの口は、Java ではその口が何も返さなかったものとして
扱い、Rust ではその要求に `-32603` を返す。

補完の候補の確かめ方は、[生成 crate の試験](../crates/ubnfc-rust/tests/support/lsp_semantic_assertions.rs)が
fixture の全位置で確かめている: 候補はカーソル下の語の続きであり（直前の語とくっつかない）、その場に書いた全文の解析が
候補の終わりより手前で止まらない。生成した終端の候補にも同じ確かめが入っていて、前半の解析がカーソル下の語の始まりまで
届かない位置では出ない（#284）。`@recovery` のある文法では、手前の誤りを回復した後の位置は届いた位置として扱う。
回復と `COMMIT` のある文法は、`fixtures/lsp/completion-{sync,auto,commit}.json`
（[`scripts/make-lsp-completion-fixture.py`](../scripts/make-lsp-completion-fixture.py)）の全位置で Java と Rust の応答を比べる。
fixture の要求は [`scripts/make-lsp-semantic-fixture.py`](../scripts/make-lsp-semantic-fixture.py) で作り、
期待値は Java の応答で埋める（`-Dubnfc.golden.update=true`）。

## 1 つの文書を範囲ごとに別の文法で読む（#275）

外枠の文法と、区画ごとに違う子の文法が 1 つの文書に入る言語は、`RegionServer` で 1 つのサーバーにまとめる。
どの範囲をどの文法で読むかは、文法に書かず（`@embedded` を使わず）、利用者の口 `RegionProvider` が決める。
Java と Rust の生成 LSP は、同じ口に同じ入力を渡すと同じ応答を返す（共通の fixture は
[`fixtures/lsp/regions.json`](../fixtures/lsp/regions.json)、例は [`examples/multi-grammar`](../examples/multi-grammar/README.md)）。
口を渡さないサーバーの応答は変わらない。

| | Java（生成 LSP パッケージ） | Rust（`lsp` モジュール） |
| --- | --- | --- |
| 範囲の口 | `RegionProvider.regions(uri, text)` → `List<Region(startCp, endCp, language)>` | `RegionProvider::regions(&self, uri, text)` → `Vec<Region>`（`Fn(&str, &str) -> Vec<Region>` でもよい） |
| 区画の切り出し | `RegionProvider.sections(text, startsSection, language)` | `sections(text, starts_section, language)` |
| まとめるサーバー | `new RegionServer(provider).language(name, server)`・`serve(in, out)` | `RegionServer::new(provider).language(name, server)`・`serve_regions_stdio(server)` |
| 子のサーバー | `LanguageServerImpl::exchange`（JSON-RPC の 1 通 → 出す通） | `Server::exchange`（同じ） |
| 起動の引数 | `ServerMain --regions <RegionProvider の FQCN>` | なし（自分の bin で組む） |

- **子のサーバー**は、JSON-RPC の 1 通（文字列）を受けて出す通（文字列の列）を返す関数で表す。生成サーバーは
  `exchange` でこの形になる。文法ごとに生成した別の package（Rust は別のモジュール）のサーバーも、型をまたがずに登録できる。
  意味の口（#268）などは、子のサーバーごとにふだんどおり設定する。
- Java の `--regions` では、`ServerMain` 自身のサーバー（起動の引数の口を含む）が言語 `LANGUAGE_ID`（既定は文法名の小文字）
  として登録され、`RegionProvider.languages()` が返す子のサーバーが名前の順に足される。
- **範囲**は code point の半開区間で、重なってよい。**後に並べた範囲が優先する**ので、外枠の範囲（文書全体）を先に、
  区画の範囲を後に並べる。範囲は文書を開いたときと変わるたびに数え直し、範囲ごとに子の文書
  `<文書の uri>#ubnfc-region-<番号>` を開く・変える・閉じる。
- **位置を指す要求**（hover・補完・定義・参照・rename・signature help・code action）は、その位置を含む（終わりの位置も含む）
  最後の範囲の子へ送る。範囲の外や、登録の無い文法の範囲では空の結果を返す。
- **文書全体の結果**（診断・記号・折りたたみ・semantic tokens・inlay hint）は、範囲ごとに子へ頼んで文書の位置に直し、
  始まりが後の範囲の中にあるものを捨てて 1 つにする。外枠が読まない区画の中身（例の `{ BODY }`）は、区画の子の結果だけになる。
  範囲の終わりの位置の結果（入力の終わりで出る誤りなど）は、その範囲のものとして残す。記号と折りたたみは位置の順に並べ直す。
  整形の編集は、後の範囲に重なるものを捨てる。
- 登録の無い文法の範囲には、範囲全体に警告を 1 つ出す（`code: "region"`）。
- 入れ子の記号（`children`）も、始まりが後の範囲の中にあるものは捨てる。semantic tokens は、後の範囲にかかる字句も捨てる
  （重ねられないため）。inlay hint の `textEdits` と、label の部品の `location` も文書の位置に直す。
- クライアントの位置の桁が行の外なら、行末に丸める（次の行の範囲へ送らない）。範囲の端が CRLF の `\r` と `\n` の間に落ちたら、
  改行の後ろへ寄せる。
- code action の要求では、その範囲の**今の**診断と同じもの（範囲・重さ・code・source・文・data）だけを子へ送る。
  範囲の文法を切り替える前の診断を、新しい文法の子が自分の診断と取り違えないため。
- 本文を渡した子のサーバーが例外を投げた（Rust は panic した）・読めない JSON を返したときは、その範囲の先頭に
  「確かめられませんでした」（`code: "unchecked"`、#280）を出して続ける（ほかの範囲の子の文書の開閉は崩れない）。
  この診断は、始まりが後の範囲の中にあっても捨てない。範囲の口が例外を投げた（panic した）ときは、範囲を無いものとし、
  文書の先頭に同じ診断を出す。どちらも、前の版の診断は残さない。
- 変更が続くあいだの待ち（#280）は、まとめるサーバーで 1 回だけ行う（`withDiagnosticsDelay`、Rust は `with_diagnostics_delay`）。
  子のサーバーの `exchange` は待たない。待っているあいだに要求が来たら、先に最後の版を子へ渡してから答える。
- 能力（`capabilities`）は、登録の順に子へ `initialize` を送り、先に登録したものを優先して合わせる。
- **範囲の中で閉じるもの**: 定義・参照・rename は範囲の中だけを見る（範囲をまたぐ名前は扱わない）。診断の `data` は子の値のまま
  （`indexedThroughCp` などは範囲の中の位置）。code action の要求では、その範囲に入る診断だけを範囲の位置に戻して子へ送る。

### 区画の切り出し

最初の誤りで止まる解析では、書きかけの 1 行が下の宣言を巻き込む。文や宣言の始まりを字句で見つけて区画に切ると、区画ごとに
別々に解析するので、書きかけの行の誤りはその区画の中に留まり、ほかの区画の診断・記号・補完は変わらない。`sections` は、
`startsSection` が真を返す行の頭で文書を切り、各区画を次の区画の前の改行の手前で終える（書きかけの行の「入力の終わり」の誤りが、
その行の上に出る）。試験（Java `RegionServerTest`、Rust `regions_match_shared_java_fixture`）は、区画に切ったときは
書きかけの行の外の診断が書きかけの前と同じで、切らないときは下の誤りが巻き込まれて消えることを確かめている。

fixture の要求は [`scripts/make-lsp-regions-fixture.py`](../scripts/make-lsp-regions-fixture.py) で作り、期待値は Java の応答で埋める
（`-Dubnfc.golden.update=true`）。生成した文法では出しにくい経路（入れ子の記号・整形・inlay hint・古い診断・子の途中の失敗・
CRLF の境界・行末を越えた桁）は、決まった応答を返す子で [`fixtures/lsp/regions-scripted.json`](../fixtures/lsp/regions-scripted.json) を流して
確かめる（Java [`ScriptedRegions`](../ubnfc-lsp/src/test/resources/regions/ScriptedRegions.java)、
Rust [`lsp_regions_scripted.rs`](../crates/ubnfc-rust/tests/support/lsp_regions_scripted.rs)）。

**この形で扱わないもの**: 外枠の整形が文書全体を置き換える編集を返すと、子の範囲に重なるので捨てられる（外枠の整形は、子の範囲の外の
編集を返すときだけ効く）。範囲をまたぐ名前の解決はしない。Rust の stdio の層の既存の挙動（読めないフレームで接続を終える、
`$/cancelRequest` を処理中の要求に効かせない、JSON の深さの上限が Java より浅い）は、生成した Rust サーバーと同じ。

## 診断を送る時期と、確かめられない文書（#280）

生成 LSP（Java と Rust）は、次のように診断を送る。

- **開いた・保存した・設定が変わった**ときは、すぐに解析して送る。
- **変更（`didChange`）**は、変更が止まってから 250 ミリ秒待ち、最後の版だけを解析して送る。打っているあいだは、途中の版の診断を送らない。
- 診断を送る直前に、その文書の次の変更か閉じる通知がもう届いていれば、その診断は送らない。
- hover や補完などの**要求は待たせない**。その時点の最新の版で答える。

待ち時間は変えられる。0 なら、変更ごとにすぐ解析して送る（送る直前の確かめもしない）。

| | Java | Rust |
| --- | --- | --- |
| 起動の引数 | `--diagnostics-delay-ms 250` | `--diagnostics-delay-ms 250`（生成した bin） |
| 組み込み | `LanguageServerImpl.withDiagnosticsDelay(250)` | `Server::with_diagnostics_delay(Duration)` と `serve_stdio(server)` |
| 文書の長さの上限 | `--max-document-chars N`・`withMaxDocumentChars(N)` | `--max-document-chars N`・`with_max_document_chars(N)` |

Rust で待つのは `serve_stdio`・`serve_regions_stdio` だけ。入力と出力を渡す `serve_with`・`serve_regions` は、これまでどおり変更ごとに
すぐ送る（渡された入力を別のスレッドで読めるとは限らないため）。`exchange` と `handle` も待たない。

**確かめられなかった文書**は「誤り 0 件」に見せず、文書の先頭に `code: "unchecked"`・severity 1 の診断を 1 つ出す。前の版の診断は残らない。

- 解析の中で例外が起きた（Java は `StackOverflowError` を含む。Rust は panic）。詳しい内容はサーバーの標準エラーに出る。
- 文書が長さの上限（既定は 4,194,304 文字、code point）を超えた。解析せず、要求には空の結果を返す。

Rust の生成サーバーは、要求の処理が panic しても終わらず、`-32603` を返して続ける（Java と同じ）。

**位置**は 0 起点の行と UTF-16 の桁で、行の区切りは LF・CRLF・CR の 3 つだけ、先頭の BOM（U+FEFF）は 1 文字として数える。

試験は Java と Rust で同じ台本 [`scripts/check-lsp-robust.py`](../scripts/check-lsp-robust.py) と共通の fixture
[`fixtures/lsp/robust.json`](../fixtures/lsp/robust.json) を使う。fixture の位置は、サーバーと別に数えた正解
（[`scripts/make-lsp-robust-fixture.py`](../scripts/make-lsp-robust-fixture.py)）と照らす。誤りが多い文書は、5 千件と 2 万件の CPU 時間を
比べ、ほぼ線形で終わることを確かめる。

### 成功する前半の探し方（#294）

全文が通らない文書では、単独で解析に成功する最長の前半を探し、scope（定義・参照・未定義の診断）と字句をそこから作る（D-062。
診断の `data.indexedThroughCp` がその長さ）。最遠の失敗位置（文書の末尾の 1 字手前まで）で切った前半から、1 字ずつ後退して試す。

- 解析した前半の長さの合計は、65,536 字と文書の長さの 8 倍の大きいほうまでにする。上限までは全部の切り方を試すので、
  上限に収まる文書（約 360 字までの文書と、壊れた場所の近くで前半が見つかる文書）の結果は、上限を入れる前と同じ。
- 上限に達したとき、最後に試した前半が**入力の余り**（`trailing_input`。入口の繰り返しが途中で止まった）で失敗していれば、
  次はその前半を入口が読み終えた位置で切る。入口に `EOF` の無い文法（`Root ::= { Stmt } ;`）では、壊れた文の手前まで 1 回で戻れる。
  この跳び方も同じ量まで続ける。それ以外の失敗か量の超過で、成功する前半は無いとみなす。

1 字ずつ全部試すと、閉じていない括弧のように、どの前半も成功しない文書で文書の長さの 2 乗の時間がかかっていた
（JSON の `[1,1,1,…` を開いて診断が届くまで、Rust の release で 4 千字 4.6 秒）。今は、同じ文書の 1 万字が Rust の release で 0.06 秒・
Java（温まった JVM）で 0.24 秒、10 万字が 0.46 秒・1.4 秒（2026-12-26、共有マシンの実時間）。
その代わり、上限を超える文書では、次のとき前半を見つけられないか、短い前半になる。

- 入口に `EOF` のある文法で、壊れた場所が成功する前半の末尾から遠い（文書の長さの 8 倍の量を試しても届かない）。scope が空になる。
- 跳んだ先と跳ぶ前の間で切った前半だけが通る文法（省略できる部分が末尾の 1 字を取ってしまう、先読みの否定など）。

試験（Java `RobustDiagnosticsTest.unclosedDocuments`、Rust `unclosed_documents_parse_linearly`）は、`check-lsp-robust.py unclosed` で
1 千・1 万・10 万字の文書を開き、解析した文書の長さの合計が文書の長さに比例することと、見つかる前半の長さを確かめる
（時間は共有マシンで揺れるので表示だけ）。

## 文の言語（#272）

生成 LSP（Java と Rust）は、`initialize` の `locale`（client の表示言語）で、編集者に見せる文の言語を選ぶ。

| `locale` | 文 |
| --- | --- |
| `en`・`en-US`・`en-GB` など、先頭の部分が `en`（大文字と小文字は区別しない） | 英語 |
| `ja`・`ja-JP`・ほかの言語・無い・文字列でない | 日本語 |

選ぶのは、診断の文と関連情報、補完の候補の説明（`detail`）、hover の見出し。VS Code の拡張に同梱の client は `vscode.env.language` を送る。
`RegionServer` は受けた `initialize` を子のサーバーにもそのまま渡すので、範囲の診断も同じ言語になる。

次の文は言語を変えず、元のまま出す。

- 言語側の口が返した文（意味の診断、hover の説明、直し方の題）、文法の作者が書いた `@doc`・`ERROR('…')`、`--validator` の検査が返した文。
- パーサーが返す値（`expected` の `NAME`・`predicate …`・`maximum parse depth exceeded` など）。診断の `data.expected` は機械が読む値でもある。
- 起動の引数の誤り、JSON-RPC の形の誤り、標準エラーの記録。client や拡張を作る人に向けた文で、`initialize` の前にも出る。

生成パーサーの実行時が作る「未定義のシンボル: '…'」は、パーサーの API の値を変えず、LSP が形を見て書き直す。

**文を足す・直すとき**は [`crates/ubnfc-rust/templates/messages.txt`](../crates/ubnfc-rust/templates/messages.txt) だけを変える。
Java の生成器（jar に同じファイルを入れる）と Rust の生成器がこれを読み、`Messages.java` と `messages.rs` に同じ鍵で埋め込む。
[`scripts/test_lsp_messages.py`](../scripts/test_lsp_messages.py) が書式・引数の番号・ひな形への直書きを、`LocaleRustParityTest` が
両方の生成物の一覧の一致を、共通の fixture [`fixtures/lsp/locale.json`](../fixtures/lsp/locale.json) が両方のサーバーの応答を確かめる。

## 文法デバッガと VS Code の拡張の文（#297）

生成 DAP（Java と Rust）も、DAP の `initialize` の `locale` で文の言語を選ぶ。選び方は上の表と同じ。VS Code は DAP の
`initialize` に表示言語を入れて送る。

| 文 | 例 |
| --- | --- |
| 止まらない breakpoint の理由（`setBreakpoints` の `message`） | この行から始まる AST 節点がありません / No AST node starts on this line … |
| 未対応の要求の誤り。Debug Console の `EvaluatorBridge` の案内を含む | evaluate は文法デバッガでは未対応です … / evaluate is not supported by the grammar debugger … |
| 条件付き breakpoint・logpoint の評価の失敗（`output` の stderr） | logpoint の評価に失敗しました。 / Evaluating the logpoint failed. |
| launch の失敗と、解析に失敗した文書の診断（LSP と同じ文） | 入力を読めません: … / Cannot read the input: … |

今までも英語だった `Parsed …`・`Completed: …`・`Unsupported request …`・`Internal error.` と、変数の表示（`AST node`・
`Symbols`・`declared at`）は変えない。文は LSP と同じ一覧の鍵 `DAP_*` で、Java では DAP の package の `Messages` に入る
（LSP の `Messages` には入らないので、`--emit-dap` の有無で LSP の生成物は変わらない）。共通の fixture
[`fixtures/dap/locale.json`](../fixtures/dap/locale.json)（要求は [`scripts/make-dap-locale-fixture.py`](../scripts/make-dap-locale-fixture.py)）を
両方のサーバーに流す。

VS Code の拡張に同梱の client は、出力チャネル・通知・設定の誤りの文を `vscode.env.language` で選ぶ（`en` で始まれば英語、
ほかは日本語）。文の一覧は client の中の `MESSAGES` で、[`scripts/vscode-client/check.cjs`](../scripts/vscode-client/check.cjs) が
両方の言語を確かめる。`--emit-vsix` が生成する package.json は、説明・コマンドの題・設定とデバッグ設定の説明を `%鍵%` にし、
`package.nls.json`（日本語）と `package.nls.en.json`（英語）を VSIX に入れる。VS Code は表示言語の `package.nls.<言語>.json` が
無ければ `package.nls.json` を使うので、英語のほかの表示言語では日本語になる。手書きの package.json で `%鍵%` を使うときは、
`--add package.nls.json --add package.nls.en.json` で文を入れる（鍵の無い `%鍵%` は `--emit-vsix` が誤りにする）。

VS Code は、表示言語の language pack が入っていないと `vscode.env.language` を `en` にする。日本語で表示するには、
日本語の language pack（`MS-CEINTL.vscode-language-pack-ja`）が要る。実機での確認は
`UBNFC_CHECK_LOCALE=ja|en UBNFC_CHECK_TARGET=p4|ubnf bash scripts/vscode-check/run.sh … locale <tag>`（台本
[`locale.js`](../scripts/vscode-check/tester/locale.js)）。
