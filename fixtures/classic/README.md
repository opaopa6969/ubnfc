# Classic 差分テスト

`manifest.json` に元リポジトリ、完全 SHA、取得したファイルのパス、原本の SHA-256 を記録する。テストは常に同梱ファイルをハッシュで検証し、`UNLAXER_PARSER_DIR` を指定したときは指定コミットの Git blob とも比較する。同梱ファイルのライセンスは [LICENSE](LICENSE) にある。

```sh
cargo test -p ubnfc-rust --test classic_parameterized
mvn -q -pl ubnfc-java test -Dtest=ClassicParityTest
```

Cargo の通常の workspace テストと Maven の通常のテストに含まれる。Maven 側は Cargo で共通の front と比較処理を起動し、Maven がコンパイルした Java generator を使う。いずれも対象文法を IR 化し、生成した consumer をコンパイルして JSON Lines driver から実行する。既定、memo 無効、最適化無効、LL(1)、scan の各モードで、受理・カーソル・AST・mapping・scope・回復の観測値を比べる。

`differences.json` のキーは fixture 系統・文法・入力 ID。元の行に ID が無い場合は 0 始まりの添字を使う。文法全体の差は入力 ID を持たない。Classic の期待値は原本が持つ。対照は既決差（`intentional`）、未対応（`unsupported`）、未解決差（`unresolved`）を記録し、理由と ubnfc の観測値を固定する。新しい差、差の内容の変更、解消した差の記録の残存を CI が検出する。token stream や autoCommit を要求する文法の `partialCoverage` は、通常 parser でも一致する対照を機能の一致件数から外す。

AST を持つ fixture は型、全 field、CP span を再帰比較する。入力によって Classic が提供する範囲は異なる。引数付き規則と再帰 helper の構文失敗には主位置だけを持つ行がある。common-field の表は accessor の値と span を提供する。family-projection は通常 parse の先頭候補を使い、候補の再選択は #189 で検証する。CST、Classic 固有の反転・MatchOnly、評価器、候補列はこの比較に含めない。

## 差の項目の根拠（#241）

`unresolved`・`unsupported` の項目は `reason` にこの repository の issue 番号（`#N`）を持ち、その issue は open でなければならない。差を解消したら項目を消し、issue を閉じる。`intentional` の項目は `reason` に [D 表](../../docs/design/03-design-v1.md) にある D 番号（`D-NNN`）を持つ。`owner/repo#N` は別の repository の issue なので、照合の対象にしない。

```sh
python3 scripts/check-differences-ledger.py                        # 通信しない検査（status・番号の有無・D 番号の実在）
GITHUB_TOKEN=$(gh auth token) python3 scripts/check-differences-ledger.py --check-open-issues
python3 -m unittest discover -s scripts -p 'test_*.py'
```

CI は通信しない検査を `native` job で、issue の照合を `differences-issues` job で行う。後者は `GITHUB_TOKEN` の `issues: read` だけを使い、fork の PR では動かない。表を変えなくても issue が閉じれば次の push で落ちるので、閉じる前に項目を片付ける。

## ゼロ反復と数値 capture

#162 の対象は `zero-repeat/Zero/{first,retry,failure,eof}`、`numeric-captures/IntScalar/0〜18`、
`numeric-captures/IntDigit/0〜4`。原本の表から対象文法を選ぶ条件は manifest に記録する。
ゼロ反復は [Classic の契約](zero-repeat/zero-repetition.md) に従い、消費・照合位置、AST 全 field/CP span、
失敗時の診断を照合する。旧 `repeatZeroMax` を含む IR から生成した consumer でも同じ結果を要求する。

数値の `ok` は Classic の整数値と字句の対応を、`map` は範囲外・小数・指数の変換差を D-074 の対照として扱う。
ubnfc の AST は元の字句を保持し、構文失敗時は診断の kind と CP 位置を照合する。
`IntScalar` では通常の `Text` と、IR に明記した `Number(java=lexeme, rust=lexeme)` をそれぞれ生成して比べる。

## Simple 注釈

#161 の対象は `simple-annotations/corpus.json` の受理 16 文法と `rejected.json` の拒否 5 文法。
[Classic の契約](simple-annotations/simple-annotations.md) に従い、`W-ANNOTATION-IGNORED` の rule・code・
CP span・本文と順序、`--strict` の失敗を比べる。受理する文法は注釈を除いた `baseline` からも consumer を生成し、
同じ入力に対する受理・AST・診断が既定と各モードで同じことを確かめる。拒否する文法は構文段階の失敗を比べる。

## 不正文法

#193 の対象は `zero-repeat/invalid-bounds.json` の 4 文法、`codepoint-escapes/invalid.json` の `range-surrogate`、
`enums/invalid-cases.json` の `type-collision`・`third-shared-mapping`、`typeof/invalid-cases.json` の
`unknown`・`missing-own`・`nested-unknown`。位置を持つ行は frontend の拒否として code・CP span・行・列を、
位置の無い行は validate の拒否として code を比べる。code の無い系統は、その fixture を読む Classic のテストが
要求する code（`E-BOUNDED-INVALID`、`E-ENUM`）を使う。直した正常対照は両生成 consumer で実行する。

## builtin 言語 package

#181 の対象は manifest の `packages` に記録した `lang-java-0.1.0.json`・`lang-rust-0.1.0.json`・
`lang-typescript-0.1.0.json`（`crates/ubnfc-front/packages/` に同梱）。pin の SHA-256 で書いた lock から
entry 文法を root として読み、artifact 同梱の `corpus.tsv` の公開 entry ごとの受理と CP 長を、両生成 consumer の
既定と各モードで比べる。lock の SHA-256 を変えると読まないことも確かめる。

## package の読み込み

#182 の対象は `packages/` の 5 本（`references` に記録）。`package-json-acceptance.json` は Classic の
`scripts/ubnf_package_json.py` の `setup()` を `crates/ubnfc-rust/tests/support/package_json.rs` に写して
ファイルを作り、`generate` が `false` でない 413 件の読み込みを比べる。期待値は Rust 版 Classic のもの
（`rustLoadError` / `rustLoadPrefix` があればそれ、無ければ `loadError` / `loadPrefix`）。失敗は `E-IMPORT-UNRESOLVED` の
hint が `<prefix><error>` と一致し、位置が利用者の文法の `@import` 宣言であることを、受理は IR を作り、
同じ IR ごとに生成 parser の結果が package を使わない同じ文法と一致することを確かめる。
`invalid.json` は `operation: load` の 9 件（`PackageResolverConformanceTest` と同じ mutation、本文は部分一致）、
`document-limits.tsv` は manifest・lock の 8 MiB の境界、`retry.json` は推移依存の失敗後の再試行、
`package-grammar-paths.json` は字句的な grammar の位置（symlink をたどらない）を比べる。
`deps resolve`（`generate: false` の 68 件と `operation: resolve`）、HTTPS・credentials・LSP 専用の観測は範囲外。

## 一般 owned capture

#165 の対象は `owned-capture/cases.json` のうち manifest の `groups` に並べた入力由来の 21 文法。
adapter の Projected / Generated 値を使う 24 文法は `crates/ubnfc-rust/tests/support/classic_adapters.rs` の
`owned_capture_sources_match_classic` が、Classic の `OwnedProjectedTokenParser` / `OwnedGeneratedTokenParser` と同じ値を
返す provider を生成物に足して比べる（#164 の field 境界 6 文法 + #166 の 18 文法。`@nestedCaptures` の 6 文法は
ubnfc に無い注釈なので front の `E-ANNOTATION-UNSUPPORTED` を確かめる）。束縛の由来（INPUT / PROJECTED / GENERATED と
anchor）は公開 API に無いので、`SAME_AS` の照合・AST・失敗位置として観測する。Classic の `success` は root の
prefix 成功なので、受理と両カーソルを比べ、全入力の受理と AST は消費が入力長に届いた行だけを比べる
（ubnfc の driver は AST を全入力解析でだけ返す。D-024）。束縛の text と由来は公開 API に無いので、
`SAME_AS` の照合結果として観測する。

`supplements` は Classic の corpus に無い入力を、pin した Classic の文書（`references`）の契約から
書き起こした ubnfc 側の表で、Classic の実行結果ではない。原本の hash 検証の対象外とし、出典を
`basis` に書く。`owned-capture/ubnfc-supplement.json` は CRLF・補助面文字の再試行・空入力を持つ。

## 再帰する helper

#233（D-155）の対象は `recursive-helpers/generated-cases.json` の 14 文法と、corpus に無い形の
`recursive-helpers/ubnfc-supplement.json`。補助の表は文法が ubnfc 側で、期待値は pin した Classic の
Rust 生成器で作った parser と mapper の canonical JSON。構文失敗の位置は両言語の契約でないので持たない。
既決差は再帰の上限の既定値（`direct-node/4`）・enum の JSON（`enum-node-recursion/0`）・
数値の直接 capture（`integer-node-list/0`）の 3 件。

## 名前付き空白と固定 package（tinyexpression #249）

D-170 の対象は Classic の `rule-trivia/corpus.json`（`unlaxer-dsl/src/test/resources/` の原本、38 文法）と、
補足の `rule-trivia/tinyexpression-p4-layout.json`（tinyexpression の `src/test/resources/p4-layout/corpus.json`、
3 文法 29 入力）。どちらも全体の受理と AST の期待値を持ち、package を使う文法は `manifest`・`modules`
から `ubnf.json`・lock・cache を作業場所に作ってファイルから compile する（取得はこの準備だけで、
compile・parse・生成は lock と cache だけを読む）。既決差は補足の `string` 入力の 3 件だけで、Classic の
mapper が単一引用符を剥がす（`stripQuotes`）値と、ubnfc の原文の字句（D-074）の違い。空白とは無関係で、
旧 javaStyle の文法にも同じく出る。実 P4 文法は `tinyexpression_p4_layout_matches_classic` が
`TINYEXPRESSION_DIR` から読み、`p4-layout/actual-p4.json` の 14 入力と、旧 javaStyle の綴りに戻した文法との
応答全体の一致を両 backend で確かめる。

## COMMIT / LABEL

#168 の対象は `cut-labeled-failure/cases.json` の `CATCH` と値渡し引数を使わない 17 文法と、
`invalid.json` の拒否 9 件。受理の行は全入力の受理と AST、失敗の行は結果の種類（success / commit /
label / recovery / syntax）・位置・文言を比べる。値渡し引数を使う 1 文法は #167 で加えた。
#169 で `CATCH` を使う 10 文法と拒否 6 件（`E-CATCH-*` と、CATCH が捕捉しない反復の `E-RAISING-REPETITION`）を加えた。

## unique-longest

#171 の対象は `unique-longest/` と `ambiguity-boundaries/` の `corpus.json`（13 文法）と `invalid.json`
（拒否 11 件）。受理の行は prefix・全入力の受理・AST、失敗の行は主診断の kind・位置と、Classic の表が
1 つの文字列で持つ expected が ubnfc の expected に含まれることを比べる。拒否の表は位置を持たないので、
Classic の試験と同じく、その code が front の診断に含まれることを比べる。

## 値渡し引数

#167 の対象は `call-by-value/cases.json` の全 41 文法（受理 8 文法 36 入力、拒否 33 件）と、
`cut-labeled-failure/cases.json` の `value-parameter-inside-commit`。受理の行は全入力の受理と AST、
拒否は `E-PARAM-*` の段階・code・本文・CP 位置・行列を比べる。`instances` / `spans` / `expanded` は
Classic の展開後の構文木の観測で、ubnfc は instance 名を検査にだけ使い従来の inlining で生成するので
比べない（受理と AST で等価性を見る）。

## autoCommit

#170 の対象は `auto-commit/` の 3 表。`cases.json`（19 文法）は manifest の files に入れ、注釈の文法と、
同じ行の `manual`（COMMIT を手で書いた文法、`<name>#manual`）の両方を classic_parity で走らせ、結果の
種類・位置・文言を比べる。`lint.json`（42 文法 48 件）と `warnings.json`（25 文法）は references に入れ、
`crates/ubnfc-front/tests/classic_auto_commit.rs` が規則・選択肢・先頭要素の原文・包む名前・挿入の有無と、
警告の規則・reason・本文・位置を比べる。原文の位置は byte で、Classic の CP の範囲と同じ文字列を切り出す。

## 版付き ADAPTER・tokenContract・feature

#163 の対象は manifest の `tokenAdapters` に記録した `token-adapters/`（Classic の `spec-corpus/token-adapters/` 全体と
`docs/token-adapters.md`）、`feature-diagnostics/cases.json`、`tiny-string-token/corpus.json`、`tiny-code-fence/corpus.json`。
`crates/ubnfc-rust/tests/support/classic_adapters.rs` が次を比べる。

- `cases.tsv` の 26 文法と `diagnostics.json` の 46 文法を LF と CRLF で front に通し、`P-ADAPTER-*`・`P-TOKEN-CONTRACT-*` の
  code・subject（本文）・順序・CP 範囲（登録 setting または参照 token の宣言全体）を比べる。`generate-order.json` の 5 文法は
  先頭のエラー、`feature-diagnostics/cases.json` の 31 文法は `E-FEATURE-*` の列と、adapter・contract・feature の系統の先頭エラーを比べる
  （宣言的 token の `E-LEXICAL` は ubnfc の既存の検査の対象で、先頭の比較から外す）。
- `runtime.json` の 5 文法 16 入力（custom）、`tiny-string-token` の 7 文法 39 入力と `tiny-code-fence` の 14 文法 86 入力
  （組込み adapter を `ADAPTER(...)` で指定）を、Classic の試験と同じ置換で文法にし、両生成 consumer の既定と各モードで
  prefix の受理・両カーソル、全入力の受理、AST の全 field と CP span を比べる。custom の provider は Classic の独立実装と同じく
  `😀` → `x` の順に読む Rust 関数・Java class を生成物に足す。Java の実行では同じ IR から Rust の consumer も作り、
  受理・カーソル・AST と診断の共有契約（kind・farthestOffset・farthestExpected）を比べる。

意図した差は D-133 に記録する。ubnfc は token ごとに Java class を生成しないので、生成 class 名の衝突
（`adapter-name-collision`・`adapter-short-name-collision`・`adapter-short-name-reversed` の `P-STRUCTURE`）は起きない。
custom adapter の `@memoSafeToken`（`custom-memo`）は既存の `E-MEMO-SAFE-TOKEN-KIND` で拒否する。context の `bindings`
（`bindings.ubnf`）は #164 で受理する。legacy の FQN（`StringLiteralParser` など）は ubnfc では extern scanner（D-041）なので比べない。

### parse bindings と返却 source（#164）

`parse-bindings/runtime.json`（Classic `spec-corpus/parse-bindings/runtime.json`）と文法 `parse-bindings/dictionary.ubnf`
（Classic `examples/parse-composition/dictionary.ubnf`）、契約文書 `parse-bindings/parse-composition.md`（references）を pin する。
`crates/ubnfc-rust/tests/support/classic_adapters.rs` の `parse_bindings_runtime_matches_classic` が Classic の
`ParseBindingsConformanceTest` と同じ置換で 4 文法 18 例を作り、Classic の辞書 provider と同じ手順の Rust 関数・Java class
を生成物に足して、driver の `options.bindings` で snapshot を渡す。各モードで prefix の受理・両カーソル、AST の全 field と
CP span、値（AST の値 span の原文と、同じ snapshot の `normalized.*` / `tags.*`）を比べる。`ahead`（入口での
NOT(adapter)）は UBNF の規則に否定先読みが無いので、adapter だけの規則 `Probe` の受理の否定として観測する。
fixture に無い CRLF は ubnfc の補足 1 例（Classic の実行結果ではない）で足す。

`noninput_field_sources_match_classic` は `owned-capture/cases.json` の `*-without-owned` 6 文法で、AST field が投影・生成
source を拾うと論理開始で `original input source` の構文失敗になることを比べる（provider は Classic の
`OwnedProjectedTokenParser` / `OwnedGeneratedTokenParser` と同じ値を返す）。CAPTURE / SAME_AS を伴う残りの行は #166。
Java の実行では同じ IR の Rust consumer にも同じ要求を送り、共有契約を比べる。

## token stream profile

#176 は `token-stream/corpus.json` の18文法を DIRECT・TRIVIA_CACHE・TOKENS_LAZY で比較する。
`literal-capture-context`（`@lexicalContext` との合成）も #178 から比べる。設定は各解析に渡し、通常入口の既定は DIRECT。
`tokens` の行がある入力は token mode 専用の期待値を使う。受理、AST 全 field/span、capture の CP span、
表が持つ consumed/matched/farthest を、通常・memo 無効・scan/LL(1) 切替で比較する。
`invalid.json` の12件は front の拒否 code と token-stream 診断本文・位置を確認する。
`empty-literal/corpus.json` の TokenStream 系統は公開診断の候補列も比較する。
#177（D-141）は EAGER と lexemes/text/source の公開を足し、同じ18文法を4モード・trivia公開有無で比べる。
固定表の kind/name/span/text 全体、連結による原文復元、失敗後の末尾、DIRECT/TRIVIA_CACHE と LAZY/EAGER の応答全体を照合する。
通常・memo 無効・scan/LL(1) 切替に加えて診断なし入口からの再解析も実行する。
Rust は `ParseOptions { collect_lexemes: true, preserve_trivia: true, ..Default::default() }`、
Java は `ParseOptions.DEFAULT.withLexemes(true)` で要求し、結果の `lexing` / `lexing()` から一覧を得る。
`parse_with_lexing` / `parseWithLexing` も公開を有効にする。既定入口は公開用の原文を保持しない。
Rust の公開 session は ParseResult の所有型を保つため原文を所有する。Java の孤立 surrogate 拒否は `LexingSessionTest` でも検証する。

## 版付き名前 snapshot と `@namePredicate`（#180）

manifest の `namePredicates` に、Classic の `unlaxer-dsl/src/test/resources/name-predicate/{invalid,corpus}.json`、
`spec-corpus/name-snapshots/runtime.json`（`name-predicate/runtime.json` として置く）、契約文書
`docs/versioned-name-snapshots.md` を pin する。`crates/ubnfc-rust/tests/support/classic_names.rs` が比べる。

- `name_predicate_invalid_grammars_match_classic`: 12 文法の最初の code を LF と CRLF で比べる。
- `tampered_name_predicate_ir_is_rejected_by_both_backends`: IR の `namePredicate` の kind・id・version・capture 名を
  書き換えると、両 backend の IR 検証が拒否する。
- `name_predicate_corpus_matches_classic`: 4 文法 24 入力を、snapshot を driver の `options.bindings`
  （`ubnf.name.cxx23.version` / `.type` / `.value`）で渡して各モードで解析し、全入力の受理・prefix・AST の全 field と span・
  主診断の種類・位置・expected・名前の範囲（`offset` と `length`）を比べる。回復した解析は Classic の diagnose と同じく
  `recovery` の失敗に畳み、回復の expected は比べない（ubnfc は回復位置の候補を返す既存の差）。
- `name_snapshot_runtime_matches_classic`: runtime.json の 17 行のうち、UBNF で書けない 2 行（子 entry、同じ候補の
  複数 capture）を除く 15 行を、同じ言語の文法（名前の字句に前後の空白を含む）で比べる。`recovery` の行は root に構文回復を付ける。

Java の実行では同じ IR の Rust consumer にも同じ要求を送り、共有契約を比べる。

## host 登録の純粋な述語と `@predicate`（#179）

manifest の `semanticPredicates` に、Classic の `unlaxer-dsl/src/test/resources/semantic-predicate/{invalid,corpus}.json`、
`conformance/semantic-predicate-source/full.tsv`、契約文書 `docs/semantic-predicates.md` を pin する。
`crates/ubnfc-rust/tests/support/classic_predicates.rs` が比べる。

- `semantic_predicate_invalid_grammars_match_classic`: 24 文法の最初の code を LF と CRLF で比べ、`E-PREDICATE-*` は本文も
  比べる。ubnfc に無い字句 profile（`@lexicalContext`・`@tokenStream`・`@comment`）の検査が Classic で先に立つ 6 文法は、
  ubnfc の拒否 code を表（`PROFILE_FIRST`）で固定する。
- `tampered_predicate_ir_is_rejected_by_both_backends`: IR の `predicate` の名前を書き換えると、両 backend の IR 検証が拒否する。
- `semantic_predicate_corpus_matches_classic`: 8 文法 38 入力を、述語を driver の `options.predicates`（名前 → spec）で渡して
  各モードで解析し、全入力の受理・prefix・AST・callback が見た候補（重複を除き開始・終わり・text の順）・主診断の種類・位置・
  expected を比べる。spec は Classic の `SemanticPredicateConformanceTest` と同じ host の callback（Rust `driver_predicate`、
  Java `DriverPredicate.test`）が解釈する。
- `semantic_predicate_full_input_ubnf_rows_match_classic`: `full.tsv` の `UBNF:` の 2 行（choice が返す先読み token と 1 要素の
  連接）の候補と成否。`classic.tsv` と残りの行・`virtual-input.tsv` は UBNF から届かない低水準の combinator の表なので比べない。

Java の実行では同じ IR の Rust consumer にも同じ要求を送り、共有契約を比べる。

## 埋め込み文法 `@embedded` / `@embedding`（#183）

manifest の `embeddedGrammars` に、Classic の `docs/fixtures/embedded-grammars/` の 3 文法（FormulaInfo・TinyExpression・Java）、
`cases.tsv`・`invalid.tsv` と契約文書 `docs/embedded-grammar-declarations.md` を pin する。
`crates/ubnfc-rust/tests/support/classic_embedded.rs` が比べる。

- `embedded_invalid_grammars_match_classic`: 9 文法を LF と CRLF で `E-EMBEDDING` に拒否し、本文を Classic
  `rust/unlaxer-generator/src/embedded.rs` の文言と比べる。固定の 3 文法は受理して `embeddedGrammars` を持つ。
- `tampered_embedding_ir_is_rejected_by_both_backends`: IR の `embedded` の規則・body・version を書き換えると、両 backend の
  IR 検証が拒否する。
- `embedded_regions_match_classic`: 3 文法を 1 つの consumer（Rust は module、Java は別 package）にまとめ、`cases.tsv` の 5 行の
  領域（文法・状態・full・body の CP 範囲、深さ優先）を比べる。Classic の probe と同じく、各領域の本文の仮想 snapshot が原文の
  切片と一致し COPY の source map で本文へ戻ること、`complete` の位置の照会（2・4・5・36・38・40）、深さと領域数の上限、
  入口の状態（`RecoverableUnit` の回復は PARTIAL、未知の入口は UNSUPPORTED）を確かめる。CRLF・空の本文・空の入力・補助面文字の
  本文・子の無い入力は Classic の表に無いので、独立に書いた期待値で比べる。Java の実行では Rust と同じ出力を要求する。
- `editor.tsv`・`ownership.tsv`（opt-in の editor の部分領域と EOF 修復）と Playground の WASM は #183 の範囲外（strict API だけ）。

## shared-input の子文法呼出し（#184）

manifest の `sharedLanguageCalls` に、Classic の `docs/fixtures/shared-language-calls/` の 4 文法（Parent・ChildA・ChildB・
Boundary）、`cases.tsv`・`controls.tsv`・`lexical-sessions.tsv` と契約文書 `docs/shared-language-calls.md` を pin する。
`crates/ubnfc-rust/tests/support/classic_shared_calls.rs` の `shared_language_calls_match_classic` が比べる。

- 4 文法を 1 つの consumer にまとめる（Rust は文法ごとの rlib、Java は別 package）。`@tokenAdapter` の provider は Classic の
  `probe.rs` / `java/*.java` と同じ働きの host（`call_a`・`call_b`・`call_missing`・`ahead_a`・`not_a`・`recur_call`・
  `state_token`）を試験が書く。
- `cases.tsv` の 15 行: 受理・消費した CP・失敗の CP・確定した呼出しの文法と範囲・親の値・子の AST の終わり（と子の AST の型・値）。
  memo と最適化（predict・factor・scan・LL(1)・字句 cache）の on/off で同じ結果を要求する。
- `controls.tsv` のうち `direct-failure`・`local-failure`（1 列目）・`input-limit`・`nullable`・`empty-host`・`recovered`・
  `missing-entry`・`depth-32`・`depth-33`・`retained-tree`。登録の上限と identity の検査は Classic の文書の値で補足する。
- `lexical-sessions.tsv`: 子の消費と呼出し側の続きの位置（評価回数の列は比べない）。
- 比べない行（保持の会計・遅延診断・否定先読みの診断方針・照会）と理由は D-144。Java の実行では Rust と同じ出力を要求する。

## 文脈付きの字句 goal（#178）

manifest の `contextualLexing` に、Classic の `spec-corpus/contextual-lexing/` の `corpus.json`（8 文法 42 入力）・
`invalid.json`（8 宣言）・import の 2 文法と契約文書 `docs/contextual-lexing.md` を pin する。
`crates/ubnfc-rust/tests/support/classic_lexical_contexts.rs` が比べる。

- `lexical_context_corpus_matches_classic`: 受理・AST・capture・消費・最遠の失敗位置・静的 inventory を、全 token mode、
  trivia の保持、memo・最適化・診断なしの解析の on/off で比べる。`@tokenStream` を外した scannerless の文法でも
  同じ結果を要求する。
- `lexical_context_invalid_declarations_match_classic`: code・対象・CP 範囲（LF と CRLF）。
- `independent_entries_do_not_inherit_lexical_goals`: 規則を entry にした解析は、呼出し元や先の解析の goal を引き継がない。
- `runtime.json`（runtime の combinator を直接組む 6 行）は UBNF で書けないので比べない（構文の先読みが無く、goal のある
  文法には子を呼ぶ adapter token を置けない。どちらも Classic と同じ）。

## 結合演算子の区切り（#190・#191）

manifest の `associativeDelimiters` に、Classic の `spec-corpus/associative-delimiters/` の `cases.json`（7 文法 27 入力）・
`invalid-cases.json`、`spec-corpus/associative-nullable-delimiters/` の `cases.json`（6 文法 27 入力）・`invalid-cases.json` と
契約文書 `docs/associative-projection.md` を pin する。
`crates/ubnfc-rust/tests/support/classic_associative.rs` が比べる。

- 表の `candidates`（写像した節点の型・CP 範囲・評価値）と同じ列を、AST の全 field から組み立てて比べる。候補の深さと
  再選択は次の節（#189）で比べる。数値の capture は D-074 の原文字列で、評価値の綴りは同じ。
- `parseCp` は Classic の harness の定義（主位置と記録済みの失敗の大きいほう）、`primaryCp` は主位置。
- memo・最適化・診断なしの解析の on/off、token stream の文法は全 token mode で同じ結果を要求する。空入力は Classic の
  表に無いので、先頭の失敗を足して見る。
- 空 literal の区切り（`empty-literal/AssociativePrefix`・`AssociativeTail`）は `classic_parity` が比べる。

## 候補 snapshot（#189）

manifest の `preferredSnapshots` に `spec-corpus/preferred-ast/cases.json`（23 文法）、`spec-corpus/associative-projection/cases.json`
（21 文法）、契約文書 `docs/preferred-ast-snapshots.md` を pin する。`crates/ubnfc-rust/tests/support/classic_preferred.rs` が、
`candidates` を持つ 5 つの表（この 2 つと associative-delimiters・associative-nullable-delimiters・family-projection）を比べる。

- 候補の順・単純名・深さ・CP 範囲・評価値、`select("Item")` と名前を指定しない選択（null・空白・無い名前）、失敗の段
  （parse / recovery / map）、次の解析のあとも前の snapshot が変わらないこと。memo・走査の on/off と全 token mode。
- `preferred-ast/NumericFailure` の `😀2147483648` は、Classic では int への変換で写像に失敗する。ubnfc は D-074 で原文字列に
  するので候補を 1 つ作る。この 1 入力だけ期待値を別に固定している。
- 上限・規則を入口にした snapshot・CRLF・空と不完全な入力・通常の応答が変わらないこと・書き換えた IR の拒否は、Classic の表に
  無いので同じファイルで見る。

## 意味規則 loader

#185 は `semantic-rules/model.ubnf`・`rules.json`・`schema-cases.json` を原本のまま固定する。
Rust front と Java の通常テストで 38 件の拒否 code/path（検証順を含む）と正常 program の全 field を比較する。
正常 program と inventory 深さ境界 24 件は `scripts/semantic-rules-oracle.py` が固定 Classic の実 loader から採取する。
`python3 scripts/semantic-rules-oracle.py "$UNLAXER_PARSER_DIR" [--inventory-cases]` で再採取できる（`BANTO_WORK` と共通の `CARGO_TARGET_DIR` を指定）。
`semantic_rules_inventory_grammar_runs` は同じ文法から両 backend の consumer を生成し、空入力・
CRLF・補助面文字・正常宣言・不完全な宣言を実行する。memo / scan / LL(1) の切替で受理・AST・診断が不変であることも確認する。

`ubnfc semantic-inventory <文法ファイル>` は最適化前の構文木から文法名と規則別の capture / mapping field 集合を
JSON に出力する。Java は `SemanticRulesLoader.inventory(json)`、Rust は `semantic_rules::inventory(grammar)` で受け、
同じ rules.json を各 loader に渡す。inventory は文法本文 hash ではなく、mapping クラス名は含まない。

Java の inventory 受け渡し JSON は、最大 4096 node / 16384 slot の正常な program を狭めないよう、
規則 JSON とは別の入力上限を使う（8 MiB、32768 値）。規則 JSON の 1 MiB / 16384 値と、
Program の text budget / node / slot 上限は維持する。両言語の通常テストで最大 inventory を照合する。

## 意味モデル

#186・#187・#188 は、意味規則を実行した結果と照会の結果を `semantic-rules/model-cases.json` で比べる。

- 各 case は原文・補完の断片・使う規則（`programs`）と、固定 Classic が返した editor CST と、規則ごとの意味モデル・診断・
  呼出しの実引数の位置・照会の結果を持つ。原文は `spec-corpus/semantic-rules/cases.json` の 35 件（`types` は scope・type・field だけの規則、
  ほかは全規則と、その表の variant）に、空入力・CRLF・補助面文字・入れ子の scope と型・overload・可視性・回復・文末の補完と
  上限・モデルの検査の失敗を足した。`evolved`（capture 名を変えた文法）と `recovered`（回復した呼出しの名前）は Classic の
  SemanticRulesConformanceTest の文法。`nested-calls` は、複数の実引数に当たる位置を作る文法（ubnfc 側の補足）。
- `queries` は `[URI, version, cursor, prefix, 結果]` の並び。case の `query` と実引数の端・途中に加え、違う URI・違う version・
  範囲外・違う prefix も聞く。結果は、答えなしが null、拒否がコード、それ以外は候補ごとの制約・期待型・補完・置き換える範囲。
- `cases.json` は原本のまま固定し、状態・診断の code と位置・型・宣言・実引数・期待型・補完・置き換える範囲を、
  実行結果とは独立の期待値として比べる。3 件にある `region` は、埋込みの本文を言語サーバーへつなぐ Classic の provider の
  契約なので比べない（D-153）。
- `diagnostic-events.jsonl` は `spec-corpus/semantic-diagnostics/events.jsonl` の原本。16 件の流れのうち、開いている文書の本文と
  診断を持つ 9 件を、埋込みの本文の診断を元の文書の行・UTF-16 の列へ写して比べる。版の順序・保存・閉じる操作と、registry の
  不一致の警告は言語サーバーの仕事で、意味規則の契約ではないので比べない。
- `python3 scripts/semantic-model-oracle.py "$UNLAXER_PARSER_DIR"` で expected を採り直す（`BANTO_WORK` と共通の `CARGO_TARGET_DIR` を
  指定）。固定 pin の checkout でなければ止まる。
- `semantic_models_match_classic`（`cargo test`。Maven の ClassicParityTest は Java の consumer で同じ検査をする）は、生成 consumer の
  editor CST を、memo の on/off と診断の有無の 4 通りで Classic と比べ、その CST で Rust の engine を実行して比べる。
  Java の engine は JUnit の `SemanticModelTest` が同じ case で比べる。
- `type-relations.json` は `spec-corpus/type-relations/corpus.json` の原本で、51 件を両言語の `TypeSystem` で比べる。
- 次の 3 つも原本のまま固定し、両言語で比べる（Rust の `crates/ubnfc-front/tests/semantic_queries.rs` と JUnit の `SemanticQueriesTest`）。
  - `query-steps.json`: `spec-corpus/semantic-queries/corpus.json`。照会の cache の 29 手順（結果と、使い回し・評価の回数）
  - `query-edits.json`: `spec-corpus/semantic-queries/semantic-edits.json`。編集の 12 状態（cache の結果が作り直しと同じこと）
  - `project-symbols.json`: `spec-corpus/project-symbols/corpus.json`。複数文書の索引の 23 case
