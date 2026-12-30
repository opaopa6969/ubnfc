# Rust self-host 経路

## 経路

```text
ubnf.ubnf
  │ generated::parse_with_options(lexical = true)
  ▼
typed Ast + captures + structured lexical occurrences (code point span)
  │ ubnfc-selfhost::projection + ubnfc-front::selfhost::convert
  ▼
syntax::ast::UbnfFile (byte span)
  │ pipeline::compile_parsed（import も解析済み ParsedSource）
  ▼
Grammar IR v1 ── ubnfc-rust::emit ──▶ generated Rust parser
```

この経路は `syntax::parse_file` へフォールバックしない。既存の `pipeline::compile` は
手書き parser で `ParsedSource` を作った後、同じ `compile_parsed` 経路を使う。
resolve と lower は渡された main/import AST を使う。`ParsedSource` の AST と元 source が
同じ解析結果であることは呼び出し側の契約であり、source を再解析して検査しない。

## 変換規則

- typed AST は mapping 済みの record と文字列を供給する。未 capture の構文は、採用した
  rule/expression、親 occurrence、code point span、完了順を持つ structured occurrence から読む。
- `AnnotatedElement` は現在の occurrence の直接の子だけを見る。入れ子の group や separator の
  suffix を外側へ持ち出さない。postfix、bounded、separated が併存した場合も AST には全て保持し、
  lower が D-015 の `postfix → bounded → separated` で一つを採用する。
- `A+{n,m}` は外側の `quantifier` に bounded、`postfix_quantifier` に先行 postfix を保持する。
  bounded は採用した `Digits` occurrence から整数を読み、`{n}` / `{n,m}` / `{n,}` を区別する。
- STRING は capture の raw（引用符を含む）を保持する。値は手書き lexer と同じく
  `\n`, `\t`, `\r`, `\\`, `\'` を解決し、未知 escape は backslash と文字を残す。
- 生成 runtime の span は code point 半開区間である。source の全 `char_indices` と EOF から
  対応表を一度作り、全 node/capture/occurrence を UTF-8 byte 半開区間へ変換する。
  範囲外、逆順、親からはみ出す occurrence は丸めず変換エラーにする。
- `QuantifiedRef ::= { IDENTIFIER '.' } @namespace IDENTIFIER @name` の `@namespace` は
  反復 1 回ぶん（`IDENTIFIER '.'`）ごとの capture、すなわち `list<text>` である。
  各成分の先頭識別子を取り出して `.` で連結し、手書き frontend と同じ `namespace`
  （`a.b.Value` なら `a.b`）にする。0 個なら namespace 無し、1 個なら `a`。
  連結先の `String` は 1 本だけで、成分ごとの中間 `String` は作らない。
- 空 Sequence の span は occurrence が trivia を消費した後の位置を使う。非空 Sequence と
  Choice は子要素の先頭から末尾までとし、手書き AST の span 規則に合わせる。

## 固定点の検証

`crates/ubnfc-selfhost/tests/regenerate.rs` は次の二つを byte 単位で検査する。

1. 生成 parser で sibling `unlaxer-parser/unlaxer-dsl/grammar/ubnf.ubnf` を読み、
   `compile_parsed` で得た canonical IR が
   `ir/fixtures/unlaxer-dsl__grammar__ubnf.ubnf.ir.json` と一致する。
2. その self-host IR を `ubnfc_rust::emit` へ渡し、全生成ファイルの相対パスと内容が
   `crates/ubnfc-selfhost/src/generated` と一致する。

再現コマンド:

```sh
cargo test -p ubnfc-selfhost --offline --test parity --test regenerate
cargo test -p ubnfc-front --offline --test selfhost_conversion --test selfhost_pipeline
```

## 既知の差分

比較対象25件（24 fixture + P4）のうち、`ubnf.ubnf` が記述する構文だけを使う23件は
`UbnfFile` が全 field/span を含めて一致する。手書き frontend だけの互換拡張を使う次の2件は、
生成 parser が表の byte offset で拒否する。self-host を通すための grammar/IR 加工はしていない。

| source | byte | 手書き frontend の互換拡張 |
|---|---:|---|
| `unlaxer-dsl/examples/tinycalc.ubnf` | 276 | setting block 内の二重引用符 |
| `tinyexpression-p4.ubnf` | 921 | `@whitespace(layout.SPACES_AND_COMMENTS)` の修飾名（D-083） |

`positive/annotations.ubnf`（`@mapping` の dotted class、`@declares` の capture 名）と
`known/eval-default.ubnf`（`@eval` の `=`）は、unlaxer-parser #1069 で自己記述文法が直り、解消済み（#301）。
比較対象の fixture には出ない差がもう 1 つある。capture の無い要素の直後に `@typeof(x)` を書くと
（`'+' @typeof(x) Item @y`）、手書き frontend は次の要素の制約、生成 frontend は前の要素の capture 名
`typeof` と読む。自己記述文法の書き方による差で、以前からある。

`known/keyword-boundary.ubnf` の `@rooted` は v2 メタ文法更新で解消済み。
6 宣言的 token / 85 rule からの自己ホスト固定点と lexical AST の変換は
[`08-declarative-tokens.md`](08-declarative-tokens.md) を参照。

### 7 件目 — ブロックコメント: **解消済み**（#301、D-179）

かつて UBNF のコメントは `//` だけで、`@whitespace: javaStyle` を宣言する `ubnf.ubnf` から作った
生成 frontend だけが `/* ... */` を受理していた。そのため `ubnfc_selfhost::parse_file` が解析の外で
拒否していた（D-051）。Classic の仕様が `/* ... */` を受け付けるようになったので、手書き lexer に足し、
この門を外した。両 frontend の AST・位置と、閉じていない `/*` の失敗位置が一致する
（`crates/ubnfc-selfhost/tests/parity.rs` の `block_comments_match_in_both_frontends`、
`token_declaration_order.rs` の `shared_block_comment_cases_match`）。

独立した構文エラー3例は、Unicode を含む場合も手書き/生成変換後の byte span が一致する。
validation error golden 3件（`all-tokens.ubnf`・`namespace.ubnf`・`annotations.ubnf`）の AST も一致する。

`ubnfc-rust` に固定点を妨げる不足はない。将来の結合を単純化する改善として、公開
`Capture` に宣言元 `rule_id` を含めるか、capture site metadata を生成物で公開できる。
現在は unmodified golden IR から作った決定的な site→rule 表を selfhost crate に同梱し、
全 entry が golden と一致することをテストしている。

### 8 件目 — 3段以上の dotted ルール参照（`a.b.Value`）: **解消済み**（unlaxer-parser #285）

issue #12（`opaopa6969/ubnfc`）。`grammar G { R ::= a.b.Value; }` を手書き frontend（A）は
受理する一方、自己ホスト生成 frontend（B）だけが bytes 21..22 で拒否していた。根本原因は
`unlaxer-parser/unlaxer-dsl/grammar/ubnf.ubnf`（読み取り専用）の `QuantifiedRef` 生成規則が

```
QuantifiedRef ::= [ IDENTIFIER @namespace '.' ] IDENTIFIER @name ;
```

とドット1個だけの任意分割で、段数上限なしの chained dot を想定していなかったことにあり
（[`unlaxer-parser` issue #284](https://github.com/opaopa6969/unlaxer-parser/issues/284)、
詳細は PR #16）、`ubnfc` 側の投影・変換ロジックの欠陥ではなかった。

[`unlaxer-parser` PR #285](https://github.com/opaopa6969/unlaxer-parser/pull/285) が

```
QuantifiedRef ::= { IDENTIFIER '.' } @namespace IDENTIFIER @name ;
```

へ直したので、その `ubnf.ubnf` から IR fixture と `crates/ubnfc-selfhost/src/generated` を
再生成し、`@namespace` が `list<text>` になったぶんを上の「変換規則」の規則で投影した。
結果、**両 frontend の受理と `UbnfFile` が一致**し、上の表から `known/namespace.ubnf`
（byte 28）の行が消えた（受理 19 件 → 20 件、拒否 6 件 → 5 件）。残る乖離は上の表の
5 件と 7 件目の 1 件で、いずれも内容・位置とも変化していない。回帰は
`crates/ubnfc-selfhost/tests/parity.rs` の
`chained_dotted_rule_references_match_the_handwritten_frontend`（0〜3 成分と trivia 混じり）。
