# 既存 VS Code 例から Rust サーバを起動する（#124）

P4・UBNF・stax の既存クライアントと TextMate 文法を再利用し、Java を既定のまま
設定で Rust の生成実行物を選ぶ。P4 / UBNF は LSP と DAP、stax は既存の LSP を対象にする。
Rust の実行物は利用 OS 向けに別途ビルドする。既存 VSIX の npm 依存と配布方法は維持する。

プロトコルの互換性は `fixtures/lsp` と `fixtures/dap` の共通 fixture を使い、
`RustParityTest` / `RustDapParityTest` と Rust の `lsp` / `dap` 統合テストで検証する。
実機の拡張起動・表示・操作は #28 で確認する。
