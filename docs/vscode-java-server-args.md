# VS Code の設定から Java のサーバーへ引数と差し込み部品を渡す（#277）

VSIX に同梱の client（[`vscode-client/extension.js`](../ubnfc-lsp/src/main/resources/vscode-client/extension.js)）は、
Java の LSP / DAP サーバーを起動するときに、次の設定を起動行へ入れる。P4・UBNF（手書きの package.json）と、
`ubnfc-lsp --emit-vsix` が生成する package.json（stax など）の両方にある。

| 設定（`<section>.` の後ろ） | 型（既定） | 入る場所 |
|---|---|---|
| `server.jvmArgs` | 文字列の配列（`[]`） | JVM への引数。`-jar` / `-cp` より前（今までどおり） |
| `server.lspArgs` | 文字列の配列（`[]`） | LSP の起動行の末尾（`ServerMain` の引数） |
| `server.dapArgs` | 文字列の配列（`[]`） | DAP の起動行の末尾（`DapMain` の引数）。DAP を持つ拡張だけにある |
| `server.classpath` | 文字列の配列（`[]`）、scope は `machine` | サーバーの jar の後ろに足す classpath（差し込み部品の jar） |

名前は Rust 版の `rust.lspArgs` / `rust.dapArgs` に揃えた。`server.backend` が `rust` のときは、
これらは使わず、今までどおり `rust.*Path` と `rust.*Args` を使う。

## 起動行

`server.lspArgs`・`server.dapArgs`・`server.classpath` がどれも空なら、起動行は今までと同じ。

```text
LSP: java <UTF-8 の指定> <jvmArgs…> -jar <jar> <lspArgs…>
DAP: java <UTF-8 の指定> <jvmArgs…> -cp <jar> <dapMainClass> <dapArgs…>
```

`server.classpath` が空でないと、`-jar` では `-cp` が無視されるので、LSP も `-cp` で起動する。
LSP の main class は、VSIX を組むときに jar の `Main-Class` を `client/ubnfc-client.json` の `lspMainClass` に書いたもの。
差し込み部品は `Class.forName` で読むので、サーバーと同じ classpath に要る。

```text
LSP: java <UTF-8 の指定> <jvmArgs…> -cp <jar><区切り><classpath…> <lspMainClass> <lspArgs…>
DAP: java <UTF-8 の指定> <jvmArgs…> -cp <jar><区切り><classpath…> <dapMainClass> <dapArgs…>
```

- 区切りは OS のもの（Linux・macOS は `:`、Windows は `;`）。client が足す。1 つの要素に区切りを書くと、起動の前に誤りにする。
  jar ごとに配列の要素を分ける。Windows のドライブの `C:` は区切りではないので、そのまま書ける。
- `server.classpath` の要素は絶対パスにする（相対パスは起動の前に誤りにする。Java は相対パスを起動したときの作業ディレクトリから読むため）。空の要素は捨てる。
- 引数は配列の 1 要素を 1 つの引数として、shell を通さずに渡す。空白・日本語・引用符・`$` を含んでも、分かれたり展開されたりしない。
  shell のコマンド文字列（`"--validator /path"` を 1 要素にする書き方など）を書かない。
- `server.classpath` は他人のフォルダーの設定（workspace の `.vscode/settings.json`）から差し込まれないよう、`rust.lspPath` と同じく scope を `machine` にした。利用者の設定に書く。
- `server.jarPath` で別の jar を指して `server.classpath` も使うときは、`lspMainClass` は VSIX に同梱の jar の `Main-Class` のまま。
  別の jar の main class が違うなら、その jar で VSIX を組み直す。
- 設定を変えると、サーバーを起動し直す（`server.*` の変更を見ている）。

## 例

UBNF の意味検査（front の `ubnfc validate`）を、設定だけで有効にする。`--validator` には `ubnfc` の実行ファイルの絶対パスを渡す。

```json
{
  "ubnfcUbnf.server.lspArgs": ["--validator", "/opt/ubnfc/bin/ubnfc"]
}
```

差し込み部品（[生成 Java LSP の言語アダプター](lsp-language-adapters.md)）の jar を足して指定する。

```json
{
  "ubnfcP4.server.classpath": ["/home/me/tiny plugins/tiny-lsp-adapters.jar"],
  "ubnfcP4.server.lspArgs": ["--signature-help", "com.example.TinySignatures",
                             "--formatter", "com.example.TinyFormatter",
                             "--syntax-quick-fix", "com.example.TinyQuickFix"],
  "ubnfcP4.server.dapArgs": ["--evaluator", "com.example.TinyEvaluator"]
}
```

Windows では `"C:\\Users\\me\\plugins\\tiny-lsp-adapters.jar"` のように書く（JSON の `\` は `\\`）。

DAP の評価器は、今までどおり `server.jvmArgs` に `-Dubnfc.dap.evaluator=<クラス名>` を書いても渡せる。`--evaluator` を書くと、そちらが優先される。

## 検査

- `node scripts/vscode-client/check.cjs`: 起動行を組む部品（空・複数・空白と日本語と記号と空文字を含む引数、
  Linux と Windows の区切りとパス、誤りの知らせ）、設定から起動行を作る流れ、起動したプロセスが受け取る引数（Linux・macOS）。
- `node scripts/vscode-client/check.cjs --vsix <stax の VSIX>`: VSIX の client の設定に `lspMainClass` があり、
  空白と日本語を含むパスの jar の `HoverProvider` を `server.classpath` と `server.lspArgs` で生成サーバーに読ませ、
  hover に出ること。空に戻すと `-jar` の起動行に戻ること。
- `VsixEmitterTest`・`examples/stax/scripts/check-vsix.py`: 生成する package.json の設定と `lspMainClass`。

## 実機の確認（2026-12-26）

VS Code 1.151.1（linux-x64、公式の tar.gz を一時ディレクトリに展開）、WSLg、Oracle JDK 21.0.9。
[`scripts/vscode-check/`](../scripts/vscode-check/) の台本を、専用の `--user-data-dir`・`--extensions-dir`・`--password-store=basic` で動かした。
`scripts/build-vsix.sh --with-dap ubnf` で組んだ UBNF の VSIX を使った。結果は
[`results.json`](reports/evidence/2026-12-26-vscode-server-args/results.json)（作業ディレクトリは `$W` に置き換えた）。

| 台本 | 設定 | 結果 |
|---|---|---|
| `editor`（UBNF） | なし | 13 / 13。起動行は `-jar <jar>` のまま（今までと同じ） |
| `editor`（UBNF、`UBNFC_CHECK_VALIDATOR=1`） | `server.lspArgs` に `--validator` と、空白と日本語を含むパスの `ubnfc`。`server.classpath` に、空白と日本語を含むパスの jar | 13 / 13。`-cp <jar>:<jar> …ServerMain --validator …` で起動し、未定義の規則に `E-RULE-UNDEFINED` が出た（[画像](reports/evidence/2026-12-26-vscode-server-args/ubnf-validator.png)） |
| `debug`（UBNF） | 上と同じ設定に加え `server.dapArgs` に `--evaluator demo.plugin.Eval`（classpath の jar の中の `EvaluatorBridge`） | 9 / 9。`-cp <jar>:<jar> …DapMain --evaluator demo.plugin.Eval` で起動し、根の節点に止まった（[画像](reports/evidence/2026-12-26-vscode-server-args/ubnf-dap-evaluator.png)） |

`--validator` の診断は、今までどおり文書の先頭（1:1）に出る。macOS と Windows の実機では確かめていない（Windows の区切りとパスは `check.cjs` で確かめた）。
