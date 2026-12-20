# Changelog

利用者に見える変更を版ごとに書く。形式は [Keep a Changelog](https://keepachangelog.com/ja/1.1.0/) に従う。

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
