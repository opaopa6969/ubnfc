# npm を使わない VSIX の実機確認（2026-12-25、#271）

`ubnfc-lsp --emit-vsix` で JDK だけで組んだ VSIX（P4・UBNF・stax）を実際の VS Code に入れ、
[#28 / #48 の確認](../vscode-manual-check-2026-12.md)と同じ台本（[`scripts/vscode-check/`](../../scripts/vscode-check/)）を動かした記録。
client は `vscode-languageclient` を使わない、生成器に同梱の言語によらないもの
（[`vscode-client/extension.js`](../../ubnfc-lsp/src/main/resources/vscode-client/extension.js)）。

**結果**: 16 本の台本（うち stax の Rust 版は同じ台本を 3 回）の全項目を見た。1 回目だけを数えると 141 項目のうち 137 項目が期待どおり。
残り 4 項目のうち 3 項目は Rust 版 stax の既知の差（#276、台本が INFO として扱う）。
この 3 項目は #276 で直し、2026-12-26 にこの VSIX の形（`build-lsp.sh --vsix`）で流し直して期待どおりになった
（[#276 の後の確認](../vscode-manual-check-2026-12.md#276-の後の確認2026-12-26)）。台本の INFO の扱いは外した。
1 項目（Rust 版 stax の「F12 の定義ジャンプ: 型 Count」）は 1 回目だけ失敗し、同じ台本の 2 回目と 3 回目では成功した。
同じ位置の definition を Rust のサーバーへ直接送ると、Java 版と同じ位置（2:15）を返したので、画面の操作の時間差と見ている。

## 環境

| 項目 | 値 |
|---|---|
| VS Code | 1.151.1（linux-x64、公式の tar.gz を一時ディレクトリに展開） |
| OS | Ubuntu 22.04.3 LTS（WSL2、カーネル 6.18.33.2）。画面は WSLg の X11 |
| Java | Oracle JDK 21.0.9、Maven 3.9.9 |
| Node.js / npm | VSIX の組み立てには使っていない |

## 手順

```sh
bash examples/stax/scripts/build-lsp.sh --vsix      # check-vsix.py で中身も検査する
bash scripts/build-vsix.sh --with-dap all
for t in p4 ubnf stax; do bash scripts/build-rust-vscode-servers.sh $t "$W/rust servers/$t"; done
"$APP/bin/code" --user-data-dir "$W/user" --extensions-dir "$W/ext" --install-extension <各 VSIX>   # 3 つとも入った
UBNFC_CHECK_EXT="$W/ext" bash scripts/vscode-check/run.sh "$APP" "$W/b/stax" "$W/out" stax stax-java
```

ほかの台本の変数は[前回の報告](../vscode-manual-check-2026-12.md#手順)と同じ。普段の VS Code の設定には触れていない（HOME・user-data・extensions を一時ディレクトリに差し替えた）。

## 結果

| 台本 | backend | 項目 | 期待どおり |
|---|---|---|---|
| `stax` | Java | 19 | 19 |
| `editor`（P4 / UBNF） | Java | 13 / 13 | 13 / 13 |
| `debug`（P4 / UBNF） | Java | 10 / 9 | 10 / 9 |
| `stage5`（signature help・整形・quick fix・inlay hint） | Java | 12 | 12 |
| `stage5dap`（watch・conditions・logpoints・reverse） | Java | 4 × 4 | 16 |
| `reload`（Java → Rust → パス未設定 → Java、Reload Window をはさむ） | 両方 | 4 | 4 |
| `stax` | Rust | 19（3 回） | 15・16・16（INFO 3 は #276） |
| `editor`（P4 / UBNF） | Rust | 13 / 13 | 13 / 13 |

観測値の全部は [`results.json`](evidence/2026-12-25-vsix-without-npm/results.json) にある。画像:
[stax の補完](evidence/2026-12-25-vsix-without-npm/stax-completion.png)、
[Stage5 の quick fix](evidence/2026-12-25-vsix-without-npm/stage5-quickfix.png)、
[Rust のパスが未設定のときの通知](evidence/2026-12-25-vsix-without-npm/reload-no-path.png)。

### レビューの指摘を直した後の再確認

別のモデル（codex）のレビューで client の 10 件の指摘（初期化に応えないサーバーで起動の列が詰まる、SIGTERM で終わらないサーバーが残る、
kill の失敗を終了と取り違える、dispose の後に設定の変更の timer が起動する、debuggers の宣言が無いと activate が落ちる、
古い版を指す編集を出す、CodeAction の command が動かない、languageId と `--add` から VSIX の外や同梱物を指せる、試験が PATH の java を前提にする）を直した後、
組み直した VSIX で `stax`（19）・`editor` P4（13）・`debug` P4（10）・`stage5`（12）・`reload`（4）をもう一度動かし、すべて期待どおりだった。

## 前の client（`vscode-languageclient`）との違い

- **Rust のパスが未設定のとき**: 前は activate が例外で失敗した。今は activate を失敗させず、通知と出力チャネルで
  「…rust.lspPath に絶対パスで設定してください」と出し、サーバーを起動しない。設定を直すと、ウィンドウを再読み込みしなくても起動し直す。
  `reload` 台本の判定を、この形に合わせた（起動しないことと、絶対パスを求める誤りが出ることを確かめる）。
- **設定を変えたとき**: `java.path`・`server.*`・`rust.*` が変わると、0.5 秒待ってから 1 回だけ起動し直す。続けて変わっても、
  前のサーバーが終わってから最後の 1 つだけを起動する。`<section>.restartServer` の command でも起動し直せる。
- **起動の引数**: JVM に `-Dfile.encoding=UTF-8 -Dstdout.encoding=UTF-8 -Dstderr.encoding=UTF-8` を付ける。`--stdio` は付けない
  （生成サーバーはどちらでも受け付ける）。
- **拡張の中の jar の場所**: `server-dist/` から `server/` に移った。
- **Stage5 の確認用拡張**（`scripts/vscode-check/stage5/`）も同じ client を使う。拡張のフォルダーの外にある client を読むので、
  `start(context, { vscode, … })` で自分の `vscode` を渡す（VS Code は `require('vscode')` を、読んだファイルのある拡張に結び付けるため）。
