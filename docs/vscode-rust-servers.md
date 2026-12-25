# 既存 VS Code 例から Rust サーバを起動する（#124）

P4・UBNF・stax の既存クライアントと TextMate 文法を再利用し、Java を既定のまま
設定で Rust の生成実行物を選ぶ。P4 / UBNF は LSP と DAP、stax は既存の LSP を対象にする。
Rust の実行物は利用 OS 向けに別途ビルドする。VSIX は JDK だけで組み、npm を使わない（#271）。

プロトコルの互換性は `fixtures/lsp` と `fixtures/dap` の共通 fixture を使い、
`RustParityTest` / `RustDapParityTest` と Rust の `lsp` / `dap` 統合テストで検証する。
実機の拡張起動・表示・操作の結果は [実機確認の報告](vscode-manual-check-2026-12.md) にある（#28）。

## 生成と設定

既存の Java VSIX は従来どおり `scripts/build-vsix.sh --with-dap all`、
stax は `examples/stax/scripts/build-lsp.sh --vsix` で組む。
TextMate もこれらの既存生成手段を使い、Rust 専用の文法データは作らない。
Rust の生成サーバを次のようにビルドする（Rust stable と既存 crate のみ）。

```sh
export RUSTUP_TOOLCHAIN=stable
scripts/build-rust-vscode-servers.sh p4 "$BANTO_WORK/rust-servers/p4"
scripts/build-rust-vscode-servers.sh ubnf "$BANTO_WORK/rust-servers/ubnf"
scripts/build-rust-vscode-servers.sh stax "$BANTO_WORK/rust-servers/stax"
```

`BANTO_WORK` がない環境では自分の作業ディレクトリの絶対パスを指定する。
stax は Java の VSIX と同じ宣言の補完種別（`examples/stax/lsp/declaration-contexts.txt`）を
`--declaration-context` で渡す（#276）。
生成器のビルド先は `CARGO_TARGET_DIR`、各生成サーバのビルド先は指定した出力先の
`target`。OS のネイティブ実行物を VSIX に追加する処理やクロスコンパイルは行わない。
npm パッケージ、Node.js の依存、Marketplace 公開手段は使わない。
backend の切り替えは、VSIX に同梱の言語によらない client（`ubnfc-lsp --emit-vsix` が入れる）が受け持つ。

利用者設定の例（パスは自分の生成物に置き換える）:

```json
{
  "ubnfcP4.server.backend": "rust",
  "ubnfcP4.rust.lspPath": "/work/rust-servers/p4/target/release/lsp",
  "ubnfcP4.rust.dapPath": "/work/rust-servers/p4/target/release/dap",
  "ubnfcUbnf.server.backend": "rust",
  "ubnfcUbnf.rust.lspPath": "/work/rust-servers/ubnf/target/release/lsp",
  "ubnfcUbnf.rust.dapPath": "/work/rust-servers/ubnf/target/release/dap",
  "ubnfcStax.server.backend": "rust",
  "ubnfcStax.rust.lspPath": "/work/rust-servers/stax/target/release/lsp"
}
```

設定後に `Developer: Reload Window` を実行する。P4 / UBNF の既存 launch 構成も
同じ backend を使う。引数は `rust.lspArgs` / `rust.dapArgs` の文字列配列で渡せる。
パスに引用符を含めず、shell のコマンド文字列を書かない。Rust 選択時の空・相対パスは
起動前にエラーにする。切り戻しは `server.backend` を `java` にして再読み込みする。
Java の jarPath・jvmArgs・java.path の挙動は維持する。Java のサーバーへの引数は `server.lspArgs` / `server.dapArgs`、
差し込み部品の jar は `server.classpath`（[Java のサーバーへの引数と差し込み部品](vscode-java-server-args.md)、#277）。

CI の対応 OS は既存ランナーの Linux x64。macOS / Windows は各 OS でビルドした
実行物を明示する（Windows のパスは `.exe`）。これらの OS の実機結果はまだ主張しない。
WSL / Remote 環境では拡張ホストが実行できる OS・パスを選ぶ。

## 検査範囲

- `node scripts/vscode-client/check.cjs [--vsix <VSIX>]`: 同梱 client に設定を渡し、Java / Rust のコマンド・引数、
  未設定エラー、DAP の起動、続けて頼まれた再起動・設定の変更・サーバーの異常終了を検証する。
  `--vsix` では VSIX の client を生成サーバー（stax）と往復させる。VS Code の API は代役（npm の package は使わない、#271）。
- `fixtures/lsp/vscode-{p4,ubnf,stax}.json`: 例と同じ IR と入力を生成 Java / Rust の
  実 stdio サーバに渡し、initialize、didOpen の診断、shutdown を共通期待値と照合。
  `RustParityTest.vscodeExamples` と `vscode_examples_match_shared_java_fixture`。
- `fixtures/dap/vscode-p4.json` と既存 `forward.json`: P4 / UBNF の実生成 DAP で
  initialize、launch、configurationDone、停止イベント、stackTrace、next、disconnect。
  `RustDapParityTest.vscodeP4` / `forward` と
  `vscode_p4_dap_matches_shared_java_fixture` / `generated_dap_forward_matches_java`。
- 構文エラー・診断詳細と追加 capability は既存 #110 / #119 以降の共通 fixture 群が検証する。
  initialize は既存 harness と同じ capability 投影で、サーバ固有の名前を比較対象から除く。
  今回、新しい言語固有のプロトコル差は導入しない（D-060、D-067、D-008 の既存契約を維持）。

P4 は D-008 の既存 scanner 登録方式を維持し、生成後に
`prepare-p4-rust-server.py` で既存 `scanners/rust/scanners.rs` を標準入口へ結線する。
Java の共通 fixture 検査も既存 P4Scanners を登録する。生成器の既定動作は変更しない。

画面上の表示・操作と、実機の拡張ホストからの起動は [Linux x64 で確認済み](vscode-manual-check-2026-12.md)。
macOS / Windows は未確認。stax の Rust 版に残る差は #276。
