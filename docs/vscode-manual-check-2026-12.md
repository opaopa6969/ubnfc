# 実機の VS Code での確認（2026-12-25、#28 / #48）

生成した P4・UBNF・stax の拡張を実際の VS Code に入れ、LSP と DAP を画面で確かめた記録。
JSON-RPC の自動試験の結果は、この報告の合否に使っていない。

**結果**: 17 本の台本・173 項目のうち 170 項目が期待どおり。残り 3 項目は Rust 版 stax の既知の差（#276）。
#276 で Rust の生成器に宣言の種別を足し、2026-12-26 に stax の台本を流し直して、その 3 項目も期待どおりになった
（下の「[#276 の後の確認](#276-の後の確認2026-12-26)」）。いまは 173 項目とも期待どおり。
途中で不具合を 3 件見つけて直した。特に 1 件目は、**直す前は 3 つの拡張とも LSP サーバーが起動しなかった**。

## 環境

| 項目 | 値 |
|---|---|
| VS Code | 1.151.1（`5333c1dd678257d8b3d71cbd683e0923ad2d3d0d`、linux-x64、公式の tar.gz） |
| OS | Ubuntu 22.04.3 LTS（WSL2、カーネル 6.18.33.2）。画面は WSLg の X11 |
| Java | Oracle JDK 21.0.9、Maven 3.9.9 |
| Rust | rustc 1.100.1 / cargo 1.100.1（stable） |
| Node.js / npm | 20.20.0 / 10.8.2（VSIX の梱包だけに使用） |
| 生成 commit | `7e3aa8bd61eacea2dc0aa5109cce2f3a26fc1f8d`（master の `c313ea99` と、下の修正 3 件を含む） |

## 手順

```sh
# 1. VSIX と Rust サーバー
bash examples/stax/scripts/build-lsp.sh --vsix
bash scripts/build-vsix.sh --with-dap all
for t in p4 ubnf stax; do bash scripts/build-rust-vscode-servers.sh $t "$W/rust servers/$t"; done

# 2. 専用のディレクトリへ導入（$W は mktemp -d、$APP は VS Code の展開先）
"$APP/bin/code" --user-data-dir "$W/user" --extensions-dir "$W/ext" --install-extension <各 VSIX>

# 3. 台本を 1 本ずつ動かす
UBNFC_CHECK_EXT="$W/ext" UBNFC_CHECK_TARGET=p4 \
  bash scripts/vscode-check/run.sh "$APP" "$W/b/p4" "$W/out" editor p4-editor-java
```

[`scripts/vscode-check/`](../scripts/vscode-check/) の拡張が、VS Code の API と Chrome DevTools Protocol で操作する。
F12・F2・F5・F10・F11 と文字の入力、列 breakpoint の候補や逆実行のボタンのクリックは、画面へキーとマウスの入力として送った。
波線・hover・候補・変数・Watch は、画面の DOM と画像の両方で確かめた。人の手で操作したものではない。

`run.sh` は HOME・user-data・extensions を差し替え、`--password-store=basic` を付ける。普段の VS Code の設定には触れない。

| 台本 | 変数 | 対象 |
|---|---|---|
| `stax` | `UBNFC_CHECK_BACKEND` | stax の LSP |
| `editor` / `debug` | `UBNFC_CHECK_TARGET=p4\|ubnf`、`UBNFC_CHECK_BACKEND`、`UBNFC_CHECK_VALIDATOR` | P4 / UBNF の LSP / DAP |
| `stage5` / `stage5dap` | `UBNFC_CHECK_STAGE5`（`stage5/build.sh` の出力）、`UBNFC_CHECK_PART=watch\|conditions\|logpoints\|reverse` | 差し込み部品と bridge |
| `reload`（最後の引数も `reload`） | `UBNFC_CHECK_RUST` | backend の切り替え |

入力と観測値の全部は [`results.json`](reports/evidence/2026-12-25-vscode/results.json) にある。

## 見つけて直した不具合

| 症状 | 原因と修正 |
|---|---|
| 3 つの拡張とも、LSP サーバーが起動直後に落ち、5 回で再起動をやめる（Java・Rust とも） | `vscode-languageclient` は `TransportKind.stdio` のとき `--stdio` を足す。生成サーバーがこれを不明な引数として拒否していた。受け付けるように直し、`vscode-*` の共通 fixture を `--stdio` 付きで流す |
| Java 版で、出力チャネルに `UnsupportedOperationException` の stack trace が出る | VS Code が送る `$/setTrace` を lsp4j の既定実装が例外にする。受け流すようにした |
| Reload Window の後も、前の Java サーバーが残る（入力が閉じてから約 60 秒。閉じなければ残り続ける） | `exit` 通知で終了していなかった。shutdown の後なら 0、それ以外は 1 で終わる。共通 fixture の試験は強制終了に頼らないようにした |

## P4 / UBNF の LSP（Java / Rust とも）

画像: [P4](reports/evidence/2026-12-25-vscode/p4-lsp.png)、[UBNF](reports/evidence/2026-12-25-vscode/ubnf-lsp.png)、[Rust](reports/evidence/2026-12-25-vscode/rust.png)

| 項目 | P4 | UBNF |
|---|---|---|
| 構文の診断 | `invalid-syntax.tiny` の 2:1 に Error と波線 | `invalid-syntax.ubnf` の 3:1 に Error と波線 |
| scope の診断 | `undefined-ref.tiny` の `bonus` に Warning | 既定では出ない（README のとおり）。`--validator` を渡すと `E-RULE-UNDEFINED` が出る |
| definition（F12） | `price` 3:3→1:6、`count` 3:12→2:6 | `Name` 5:13→6:3、`Item` 4:14→5:3 |
| 絵文字の後ろの definition | `non-bmp-nav.tiny` の `b`→1:35 | `non-bmp.ubnf` の `Word`→3:30 |
| references（Shift+F12） | 一覧に 3 件 | 一覧に 3 件 |
| rename（F2） | `price`→`cost`、3 か所 | `Item`→`Label`、3 か所 |
| folding | 1-6、4-6。画面の行が 7→2 | 複数行のコメント 1-4。13→10 |
| semantic tokens / TextMate | 42 token。色分けあり | 50 token。色分けあり |
| completion | `$pri` で `price` だけ | 書ける終端と、前で宣言した `Item`・`Start` |
| hover | 宣言と参照の両方で表示 | 同左 |
| inlay hint（#25） | `varName:` `name:` が token の直前。`'😀😀'` の後ろの 1:35 でもずれない。無効にすると消える | `name:` `parts:` が token の直前。`/* 😀😀 */` の後ろの 3:30 でもずれない。無効にすると消える |

気づいた点:

- P4 の `call double(…)` は、宣言が後ろにあるので未定義の警告が出て、F12 でも跳ばない。golden に固定してある現行の動作。
- `--validator` の診断は、どれも文書の先頭（1:1）に出る。front の診断が位置を持たないため。
- Java 版の拡張には `--validator` などの引数を渡す設定がない。確認では `java.path` に引数を足すスクリプトを指定した。設定の追加は #277。
  → #277 で `server.lspArgs`・`server.dapArgs`・`server.classpath` を足し、設定だけで `E-RULE-UNDEFINED` が出ることを実機で確かめた（[記録](vscode-java-server-args.md#実機の確認2026-12-26)）。

## P4 / UBNF の DAP（Java / Rust とも）

画像: [DAP](reports/evidence/2026-12-25-vscode/dap.png)

| 項目 | 結果 |
|---|---|
| launch | `stopOnEntry` で根の節点 1:1 に止まる |
| stepIn / next / stepOut | stepIn で深く、next で同じか浅く、stepOut で必ず浅くなる |
| 行 breakpoint | 続行で P4 は 3 行、UBNF は 4 行に止まる |
| stack / scopes / variables | 根からの鎖と、`#type`・`#text`・`#range`・各欄が画面に出る。P4 は `Symbols` も出る |
| NOOP の evaluate | Debug Console に `EvaluatorBridge` を実装するよう促すエラーが赤字で出る |
| NOOP の Watch（#27） | 値の代わりに未対応の理由が出る。逆実行のボタンはない |
| 列 breakpoint（#27） | 候補の印が 3〜4 個出て、押した列で止まる |
| 絵文字のコメントの後ろの列 | P4 `/* 😀😀 */ 1 + 2 * 3` は 1:20、UBNF は 3:39 で止まる |
| `non-bmp-nav.tiny` | 文字列は 1:22-1:28、次の宣言は 1:30 から |
| disconnect（Shift+F5） | `disconnect` を送り、DAP のプロセスが終わる |

## 差し込み部品と bridge（Stage5）

`examples/stage5-debug` の文法に試験用の部品を組み込んで確かめた（Java）。
画像: [LSP](reports/evidence/2026-12-25-vscode/stage5-lsp.png)、[DAP 1](reports/evidence/2026-12-25-vscode/stage5-dap-1.png)、[DAP 2](reports/evidence/2026-12-25-vscode/stage5-dap-2.png)

| 元の issue | 結果 |
|---|---|
| #27 Watch | `let a = 2; let b = 3;` で `total = 5`、`let single = 7;` の再 launch で 7 |
| #60 signature help | `sum(1, ` で `right`、`sum(1, inc(` で `inc` の `value`、`/* 😀 */ sum(1,` で `right` が強調される |
| #61 整形 | `let  total=5;`→`let total = 5;`。再実行で編集なし。ブロック・絵文字のコメント・`"😀 // keep"` を保つ。`let total =` は編集なし |
| #62 quick fix | 「末尾に ; を挿入」を選ぶと診断が消える。前に `note "😀";` があっても位置は合う。`let n =` は候補なし |
| #76 条件 | `n > 0` は `n = 0` を通過し、別スコープの `n = 3`（4:3）で止まる。例外と未知の式は Debug Console に通知して通過 |
| #76 NOOP | 保存済みの条件は未検証の印になり、理由が hover に出る。続行しても止まらない |
| #77 ヒット回数 | `3` で `let b`（1:12）に止まる。再 launch で数え直す。`>= 3` は未検証で、理由が出る |
| #78 logpoint | `total=5 / {5}` が出て止まらない。同じ節点の通常 breakpoint があればログの後に止まる。`{unknown}` はエラーの後に通過。NOOP は式付きを拒否し、文字列だけなら出す |
| #79 setExpression | Watch の右クリックに「値の設定」がない。直接送ると理由付きで失敗し、値と位置は変わらない。NOOP も同じ |
| #80 ステップバック | B の 5→A の 2。C の 9 から逆方向の続行で B の 5。先頭・復元の失敗・再 launch 後は通知が出て状態を保つ。NOOP ではボタンが出ない |

**期待と違った点（#76）**: 「NOOP では条件の入力欄が出ない」という想定は成り立たなかった。
サーバーは `supportsConditionalBreakpoints=false` を返しているが、VS Code 1.151.1 は入力欄をいつも出す。
登録すると未検証になり理由が出るので、サーバー側の変更は要らないと判断した。

## Rust サーバーへの切り替え（#124）

同じウィンドウで設定を変え、`Developer: Reload Window` のたびにプロセスを確かめた。

| 段階 | 結果 |
|---|---|
| 既定 | 3 つとも `java -jar … --stdio`、DAP は `java -cp … DapMain` |
| `rust` ＋ 絶対パス | 3 つとも Rust の実行物が動き、Java は残らない。パスは空白入り（`rust servers/…`） |
| `rust` ＋ パスなし | サーバーは起動せず、「rust.lspPath に絶対パスで設定してください」の通知が出る |
| `java` に戻す | Java の LSP / DAP に戻る |

LSP と DAP の各項目は、上の表の台本を Rust でも流して確かめた。出力チャネルに例外はない。

## stax（#48）

結果は [`examples/stax/vscode/README.md`](../examples/stax/vscode/README.md#実機での確認結果2026-12-25) に書いた。
2026-12-25 の時点では、Rust 版は宣言の種別を持たないため、同名フィールドの候補と補完の 3 項目が Java 版と違った（#276）。
#276 で直した（次の節）。

### #276 の後の確認（2026-12-26）

Rust の生成器（`ubnfc-rust --emit-lsp`）が Java と同じ `--declaration-context` を受け取るようにし、
`scripts/build-rust-vscode-servers.sh stax` が Java の VSIX と同じ種別（`examples/stax/lsp/declaration-contexts.txt`）を渡す。
台本 `stax` からは、Rust 版だけを「既知の差」（`ok: null`）として扱う分岐を外した。

環境は上の表と同じ（VS Code 1.151.1 の公式 tar.gz を一時ディレクトリに展開、WSLg の `DISPLAY=:0`、専用の
user-data / extensions、`--password-store=basic`）。生成 commit は `229502a46161`（#276 の作業ブランチ）。

```sh
bash examples/stax/scripts/build-lsp.sh --vsix
bash scripts/build-rust-vscode-servers.sh stax "$W/rust servers/stax"
UBNFC_CHECK_EXT="$W/ext" UBNFC_CHECK_BACKEND=rust bash scripts/vscode-check/run.sh "$APP" "$W/b/stax-rust" "$W/out" stax stax-rust \
  '{"ubnfcStax.server.backend":"rust","ubnfcStax.rust.lspPath":"'"$W"'/rust servers/stax/target/release/lsp"}'
UBNFC_CHECK_EXT="$W/ext" bash scripts/vscode-check/run.sh "$APP" "$W/b/stax-java" "$W/out" stax stax-java
```

| 項目 | 2026-12-25 の Rust 版 | 2026-12-26 の Rust 版（Java 版と同じ） |
|---|---|---|
| `fields.stax` の `.x` の定義（F12） | 後の 1 候補（2:12）へ直接跳ぶ | 2 候補（1:12、2:12）。候補の一覧（Definitions (2)）が開く |
| `navigation.stax` の型位置の補完 | `imported` と `x` も混ざる | 型だけ（`--` `[` `Bool` `Count` `Float` `Int` `Point` `Str`） |
| 同じ文書の本体位置の補完 | 型の `Count` も混ざる | 語だけ（`Count` と `x` は出ない。型と語の両方の `Point` は出る） |

Rust 版・Java 版とも 19 項目すべて期待どおりで、出力チャネルに例外はない。
観測値は [`results.json`](reports/evidence/2026-12-26-vscode-276/results.json)（作業ディレクトリは `<作業>` と `<入力>` に置き換えた）、
画面は [同名フィールドの候補一覧](reports/evidence/2026-12-26-vscode-276/stax-rust-field-candidates.png)と
[型位置の補完](reports/evidence/2026-12-26-vscode-276/stax-rust-completion-type.png)（どちらも Rust 版）。
同じ入力は共通 fixture `fixtures/lsp/declaration-context.json` に入れ、`RustParityTest` と `crates/ubnfc-rust/tests/lsp.rs` で照合する。

## 表示言語（#297、2026-12-26）

拡張の題・設定の説明（`package.nls*.json`）、同梱の client の文、DAP の文が VS Code の表示言語で変わることを、
UBNF の拡張（Java の LSP と DAP）で確かめた。環境は上の表と同じ（VS Code 1.151.1 の公式 tar.gz を一時ディレクトリに展開、
WSLg の `DISPLAY=:0`、専用の user-data / extensions、`--password-store=basic`）。日本語には
`MS-CEINTL.vscode-language-pack-ja`（1.148.2026121910）を専用の extensions に入れた。生成 commit は #297 の作業ブランチ。

```sh
bash scripts/build-vsix.sh --with-dap ubnf
"$APP/bin/code" --user-data-dir "$W/user0" --extensions-dir "$W/ext" --install-extension MS-CEINTL.vscode-language-pack-ja
"$APP/bin/code" --user-data-dir "$W/user0" --extensions-dir "$W/ext" --install-extension examples/ubnf-vscode/target/ubnfc-ubnf-0.1.0.vsix
# 一度起動して書かれた languagepacks.json を渡す（run.sh は毎回新しい user-data を作るため）
for l in en ja; do UBNFC_CHECK_EXT="$W/ext" UBNFC_CHECK_LANGUAGE_PACKS="$W/languagepacks.json" UBNFC_CHECK_TARGET=ubnf \
  UBNFC_CHECK_LOCALE=$l bash scripts/vscode-check/run.sh "$APP" "$W/b-$l" "$W/out" locale ubnf-locale-$l; done
```

| 項目 | `--locale en` | `--locale ja` |
|---|---|---|
| `vscode.env.language` | `en` | `ja` |
| コマンドパレットの題 | UBNF (ubnfc): Restart the server | UBNF (ubnfc): サーバーを再起動 |
| 説明・デバッグ設定・設定の説明（`packageJSON`） | 英語（`%鍵%` は残らない） | 日本語 |
| 出力チャネル（client） | `Starting: java …` | `起動: java …` |
| DAP の `initialize` の `locale` と、Debug Console の evaluate の誤り | `en`、evaluate is not supported by the grammar debugger … | `ja`、evaluate は文法デバッガでは未対応です … |
| 止まらない breakpoint の理由（breakpoint の一覧） | No AST node starts on this line … | この行から始まる AST 節点がありません … |
| 設定の誤りの通知（`server.classpath` に相対パス） | Make ubnfcUbnf.server.classpath an absolute path: lib/a.jar | ubnfcUbnf.server.classpath は絶対パスにしてください: lib/a.jar |

両方の言語とも 7 項目すべて期待どおり。観測値は [`results-en.json`](reports/evidence/2026-12-26-vscode-297/results-en.json)・
[`results-ja.json`](reports/evidence/2026-12-26-vscode-297/results-ja.json)（作業ディレクトリは `<作業>` に置き換えた）、画面は
Debug Console（[英語](reports/evidence/2026-12-26-vscode-297/evaluate-en.png)・[日本語](reports/evidence/2026-12-26-vscode-297/evaluate-ja.png)）と
コマンドパレット（[英語](reports/evidence/2026-12-26-vscode-297/palette-en.png)・[日本語](reports/evidence/2026-12-26-vscode-297/palette-ja.png)）。
`languagepacks.json` を渡さずに `--locale ja` で起動した 1 回目は、language pack があっても `vscode.env.language` が `en` で、
拡張の文もすべて英語だった（VS Code は、使える language pack の無い表示言語を `en` として扱う）。Rust の backend の DAP は、
同じ文を共通 fixture `fixtures/dap/locale.json` で Java と照合し、実機では試していない。

## 未確認

- **macOS・Windows**: 実機がないので未実施。Rust の実行物も Linux x64 だけを確かめた。
- **WSL / Remote の拡張ホスト**: Linux 版を WSL の中で直接動かした。Windows 版からの Remote-WSL 接続は試していない。
- **Rust 版の差し込み部品と bridge**: Stage5 の項目は Java だけで確かめた。
- **#77 の再登録**: 停止中に登録し直したときの数え直しは試していない（再 launch は確認済み）。
