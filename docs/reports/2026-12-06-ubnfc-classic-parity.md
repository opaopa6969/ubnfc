# ubnfc と Classic の UBNF 機能差（#158 段階 1）

対象は [#158](https://github.com/opaopa6969/ubnfc/issues/158)。両 backend の対称性は
[#93](https://github.com/opaopa6969/ubnfc/issues/93) と
[前回の報告](2026-12-05-java-rust-parity.md)を引き継ぐ。本報告は実装完了の宣言ではない。

## 調査対象と再現性

| 対象 | 固定した commit |
|---|---|
| ubnfc（調査開始時） | `63851c50f7618707a4ed2a76692882540f96b309` |
| Classic（`scripts/external-pins.env`） | `d3ea73e8cfa440df8bdbb70abb29e06259435ba2` |
| Classic（2026-12-06 に取得した master） | `721a4b1f0f6318429391645245398e53d265fb65` |
| tinyexpression（外部テスト用 pin） | `c736c2c66e4569ebc5e22f1f0c5125a045679d35` |

外部 fixture は `scripts/fetch-external-fixtures.sh` で取得した。Classic master は同じ
外部 repository に fetch し、`git archive` で別ディレクトリへ展開した。pin の checkout は変更していない。
`spec/SPEC.md` は 3.0.2 で凍結した旧仕様で、現仕様として使わない旨が書かれている。
`docs/`、`unlaxer-dsl/specs/`、`spec-corpus/`、`conformance/` と
`rust/unlaxer-generator/src/`・`tests/` を照合した。

両版に含まれる `.ubnf` 全 194 ファイルを `ubnfc validate --format json` と `ubnfc ir` に通した。
結果、ソース hash、診断は版間で同一だった。各版とも validate 成功 121、IR 成功 112、
validate 拒否 73。validate 成功・IR 拒否の 9 件は token 専用ライブラリ 8 件と
`portability/left-recursion.ubnf` 1 件である。token 専用ライブラリを単体 entry として生成できないことを、
import の機能欠落には数えない。不正文法を意図した fixture も含むので、73 件を互換性バグ数にはしない。

証跡: [pin](evidence/2026-12-06-classic-parity/pin-front.json)、
[master](evidence/2026-12-06-classic-parity/master-front.json)、
[採取スクリプト](evidence/2026-12-06-classic-parity/audit-front.py)。
スクリプトは `BANTO_WORK/external/{unlaxer-parser,classic-master}` と
`CARGO_TARGET_DIR/debug/ubnfc` を使う。出力の絶対パスは `CLASSIC` に置換した。
これは front の検査と IR 生成の観測であり、全 Classic runtime の同値性試験ではない。

## 既知一覧の訂正

- `F(=x)` は**定義側**の綴り。呼出しは `F(arg)`。`F(=arg)` は Classic も構文エラー。
- 「上限 4 件」は展開回数を 4 回に制限する意味ではない。Classic だけが拒否する
  `limit-unused-argument-growth` / `limit-chain-flat` / `limit-chain-nested` /
  `limit-argument-nesting` の 4 fixture を指す。名前衝突は別の 1 件。
- `ce002-self-argument` / `nullable-prefix-after-expansion` は両者が拒否するが、
  ubnfc のコードは `E-LOWER-D016`。これを左再帰受理の新機能と混同しない。
- `classic_parameterized.rs` は受理 10 文法・26 入力を読み込むが、nested capture の
  1 文法・2 入力を除外するため、実際の Rust 受理・AST 比較は 9 文法・24 入力。
  診断の同値性と Java backend の同じ fixture による確認はこのテストにはない。
- `@autoCommit` の無視は受理・AST の同値性だけなら許容できても、Classic の
  `commit` 診断・位置が消える。#158 の診断同値条件では解消対象とする。
- plain-form の無視自体は Classic と同じ。未知 Simple 注釈の警告コード、本文、順序と
  autoCommit 解析から除外する効果は別に比較する。
