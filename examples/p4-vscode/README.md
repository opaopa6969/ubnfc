# examples/p4-vscode — TinyExpression P4 の VS Code 拡張（ubnfc 生成）

`ir/frozen/tinyexpression-p4-f86ce8a5.ir.json` から
**パーサと LSP サーバの両方を生成**し、VSIX に梱包する例。issue #28 の段階 2 と 3。
設計判断は D-060 / D-062、調査と実測は
[`docs/reports/2026-09-24-lsp-vsix-stage1.md`](../../docs/reports/2026-09-24-lsp-vsix-stage1.md) と
[`docs/reports/2026-09-24-lsp-vsix-stage3.md`](../../docs/reports/2026-09-24-lsp-vsix-stage3.md)。

## 組み方

```sh
scripts/build-vsix.sh p4         # リポジトリ root から。p4 / ubnf / all（既定 all）
```

6 段階を通す。

1. 生成器を組む（`mvn -Plsp package`。**LSP は opt-in なので profile 無しでは入らない**）
2. `ubnfc-java --ir … --package org.unlaxer.ubnfc.examples.p4.generated --no-emit-driver` でパーサ生成
3. `ubnfc-lsp --emit-lsp --ir … --package org.unlaxer.ubnfc.examples.p4.lsp --parser-package org.unlaxer.ubnfc.examples.p4.generated
   --emit-tmlanguage syntaxes/tinyexpression-p4.tmLanguage.json`
   で LSP サーバと TextMate 文法を生成（**別パッケージへ追加するだけ**。2 の出力は 1 byte も変わらない）
4. extern token scanner（`P4Scanners`）を `examples/p4-java` から複製（読むだけ）
5. `mvn package`（`server/pom.xml`。golden テストが走り、shade で fat jar）
6. `ubnfc-lsp --emit-vsix --package-json package.json …` で VSIX を組む（JDK だけ。Node.js・npm・vsce を使わない、#271）

環境変数: `MAVEN_FLAGS=`（依存が未取得のとき `-o` を外す）、`SKIP_VSIX=1`（5 まででやめる）。

出力:

- `examples/p4-vscode/server/target/ubnfc-p4-lsp-server.jar`（fat jar、`java -jar` で stdio LSP）
- `examples/p4-vscode/server-dist/ubnfc-p4-lsp-server.jar`（拡張に同梱するコピー）
- `examples/p4-vscode/syntaxes/tinyexpression-p4.tmLanguage.json`（**生成物**。毎ビルド上書き）
- `examples/p4-vscode/target/ubnfc-tinyexpression-p4-0.1.0.vsix`

**リポジトリに入れないもの**: `target/`（生成ソースを含む）、
`server-dist/`、`syntaxes/`、`*.vsix`。すべて `.gitignore` 済み。

## 入れ方

```sh
code --install-extension examples/p4-vscode/target/ubnfc-tinyexpression-p4-0.1.0.vsix
```

`.tiny` を開くと、構文エラー（Error）と未定義シンボル参照（Warning）が波線で出る。
定義へ移動・参照の一覧・アウトライン・hover・補完・semantic tokens も効く
（capability の一覧は報告書 §1）。構文エラーのある文書でも、
**エラーより前の範囲**については宣言・参照・scope 警告（`code: scope-prefix`）が出る（D-062）。

## 中身

| ファイル | 役目 |
|---|---|
| `package.json` | 言語 id `tinyexpression-p4`（`.tiny`）、設定（java パス / jar パス / JVM 引数 / サーバーの引数 / classpath / backend） |
| `package.nls.json` / `package.nls.en.json` | package.json の説明・コマンドの題・設定の説明の文（日本語 / 英語）。VS Code が表示言語で選び、英語のほかは日本語（#297） |
| （VSIX の `client/extension.js`） | 生成器に同梱の、言語によらない client（[`ubnfc-lsp/src/main/resources/vscode-client/`](../../ubnfc-lsp/src/main/resources/vscode-client/extension.js)）。VS Code の API と Node.js の標準の機能だけで `java -jar <server.jar>` を stdio 起動する。npm の package を使わない（#271） |
| `server/pom.xml` | **生成ソースだけ**をコンパイルする（`sourceDirectory` は `target/generated-sources/ubnfc`）。サーバ本体に第三者の依存は無い（lsp4j 0.23.1 は試験のクライアントだけが使う） |
| `server/src/test/**` | 台本 LSP クライアント（`ScriptedClient`）、診断 golden、capability golden（`probes/<fixture>.txt` の位置ごとに definition / references / hover / completion）、`Positions` の単体テスト |
| `server/src/test/java/**/dap/` | 台本 DAP クライアント（`ScriptedDebugClient`）と 1 セッション golden（`-Pdap` のときだけコンパイル・実行する） |
| `server/src/test/resources/dap/` | fixture ごとのブレークポイント行（1 起点） |
| `../../scripts/lsp-probe.py` | 新旧どちらのサーバにも同じ手順で話す台本クライアント（パリティ計測に使う） |
| `evidence/parity-{old,new}.json` | 16 fixture × 新旧サーバの診断（段階 1 §5・段階 3 §3.4 の元データ） |

## パリティの取り直し

```sh
python3 scripts/lsp-probe.py \
  --jar examples/p4-vscode/server-dist/ubnfc-p4-lsp-server.jar \
  --language-id tinyexpression-p4 \
  --fixtures examples/p4-java/src/test/resources/fixtures --out evidence/parity-new.json

# 旧スタックは既存のビルド成果物を scratch へ複製して使う（兄弟リポジトリには書かない）
cp ~/work/unlaxer-workspace/tinyexpression/tools/tinyexpression-p4-lsp-vscode/server-dist/tinyexpression-p4-lsp-server.jar "$scratch/legacy.jar"
python3 scripts/lsp-probe.py --jar "$scratch/legacy.jar" \
  --language-id tinyexpressionP4 --jvm-arg=--enable-preview --jvm-arg=-Xss16m \
  --fixtures examples/p4-java/src/test/resources/fixtures --out evidence/parity-old.json
```

## 文法デバッガ（DAP、opt-in）

```sh
scripts/build-vsix.sh --with-dap p4
```

`--with-dap` を付けて組んだ VSIX だけがデバッガを持つ（`DapMain` が jar に入る）。
付けずに組むと `contributes.debuggers` は残るがクラスが無いので、デバッグ開始で落ちる。

`launch.json`:

```json
{ "type": "tinyexpression-p4", "request": "launch", "name": "grammar debugger",
  "program": "${file}", "stopOnEntry": true }
```

入力を生成パーサに掛け、**型付き AST を前順（親 → 子）で歩く**。
`stepIn` が木を降り、`next` が部分木を飛ばし、`stepOut` が親へ戻り、
`continue` が「その行から始まる AST 節点」のブレークポイントまで走る。
`stackTrace` は根から現在の節点までの鎖、`variables` は節点の欄と（scope を持つ文法なら）可視の宣言。
**式の値は出ない**——値が要るなら生成される `EvaluatorBridge` を実装して `DebugAdapter` に渡す。
詳しくは [`docs/reports/2026-09-24-dap-stage4.md`](../../docs/reports/2026-09-24-dap-stage4.md)。

## Java のサーバーへの引数と差し込み部品

`ubnfcP4.server.lspArgs`・`ubnfcP4.server.dapArgs`（文字列の配列）が Java の LSP / DAP の起動行の末尾に入り、
`ubnfcP4.server.classpath` が差し込み部品の jar を足す（#277）。例と注意は
[Java のサーバーへの引数と差し込み部品](../../docs/vscode-java-server-args.md)。

## Rust 生成サーバの選択

既存のクライアントと TextMate を使い、設定で Java / Rust を選択できます。
[生成・起動設定・検査範囲](../../docs/vscode-rust-servers.md)を参照してください。
