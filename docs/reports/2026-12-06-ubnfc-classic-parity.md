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

追加で、pin の `spec-corpus/`・`conformance/`・`unlaxer-dsl/src/test/resources/` のJSONから
文法らしい文字列を探索し、内容hashで重複を除いた2,689件を検査した。validate拒否1,714、
validate成功後IR成功896、IR拒否77、IR実行8秒の採取上限で未観測2件。
これは不正文法・文法断片・CLI fixtureの補助ファイルも含む探索であり、受理率やバグ件数ではない。
相対module/package fixtureはこの補助検査では展開しないため、import拒否を互換性差と断定しない。
未観測は `spec-corpus/cli-stderr.json` の cases/629 と631の `files/main.ubnf` で、合格には含めない。
[結果](evidence/2026-12-06-classic-parity/pin-inline-front.json)と
[再現スクリプト](evidence/2026-12-06-classic-parity/audit-inline.py)を保存した。
この探索から、成功用fixtureを元文書と照合してF1/F2/F3のIR拒否、拒否用fixtureからT4の検査段階差を確定した。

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
- `@ leftAssoc` 等のplain-formの無視はClassicと同じ。ただしClassicのSimple注釈には
  機能を持つ `nestedCaptures` / `autoCommit` がある。`@ nestedCaptures` をubnfcは警告だけで
  無視する。また引数なし `@namePredicate` をubnfcは受理するがClassicは構文拒否する。
  これらと未知Simpleの警告コード・本文・順序・autoCommit解析除外をT2/N1/C3で扱う。
  [ubnfcの最小probe](evidence/2026-12-06-classic-parity/simple-probes.json)とClassicの
  `docs/simple-annotations.md`・`rust/unlaxer-generator/src/simple_annotations.rs` が根拠。

## 機能差の表

`C/` は [Classic pin](https://github.com/opaopa6969/unlaxer-parser/tree/d3ea73e8cfa440df8bdbb70abb29e06259435ba2)、
`M/` は [Classic master](https://github.com/opaopa6969/unlaxer-parser/tree/721a4b1f0f6318429391645245398e53d265fb65)、
`U/` は本 repository の相対パス。表の Classic 欄は、明記した版間差を除き pin/master 共通。
S は実装・両 backend の試験込み 1〜2 人日、M は 3〜5 人日。
複数の作業記号がある行は、その記号ごとに 1 PR に分ける。見積りは調査時点の概算。
「共通部分あり」は全入力・全組合せの同値性を意味しない。

| 機能 | Classic | ubnfc | 根拠のファイル | 埋める案 | 規模 | Rust・Java の両 backend への影響 |
|---|---|---|---|---|---|---|
| 比較の網羅性 | 新機能ごとの spec-corpus と conformance。異常系の段階・位置も固定 | `fixtures/classic/parameterized-rules` は Rust だけ。従来 run-all は新機能の corpus 全体を読まない（棚卸し時点） | C/spec-corpus/parameterized-rules/cases.json、U/crates/ubnfc-rust/tests/classic_parameterized.rs、U/crates/ubnfc-harness/src/corpus/ | T0: 同じ入力・期待値を両生成 consumer に流す共通 runner。未対応と意図した差を ID 単位で明示 | M | AST 全 field/span、失敗段階・code・CP 範囲・順序を同じ投影で比較。未対応を成功に数えない |
| 引数付き規則・検査 | instance の正規化鍵、名前衝突、未使用実引数も含む要素/連鎖上限、`E-PARAM-*`、左再帰は `E-LEFT-RECURSION` | inlining。棚卸し時は 5 件の `not_rejected`、未定義参照は `E-RULE-UNDEFINED`、2 件は `E-LOWER-D016`。#160 で inlining 前の Classic 事前検査に揃えた | C/docs/parameterized-rules.md、C/spec-corpus/parameterized-rules/、U/crates/ubnfc-front/src/templates.rs、U/crates/ubnfc-rust/tests/classic_parameterized.rs | T1: Classic の事前検査を inlining 前に行う。生成に instance を使わなくても衝突・上限の意味を再現できる。拒否位置も合わせる | M | front 共通。受理後の両生成物を比較。D-043/084 の説明を更新 |
| plain-form / 未知 Simple 注釈 | 無視し `W-ANNOTATION-IGNORED`。autoCommit の解析を妨げる効果、提案文と安定順あり | 棚卸し時は通常plain-formは同じだが、空白付きnestedCapturesと引数なしnamePredicateに差。未知名は `W-ANNOTATION-UNKNOWN`、autoCommit 連携なし。#161 で分類・本文・位置・順序・strict を揃えた（`excludesAutoCommit` の本文は #170） | C/docs/simple-annotations.md、C/spec-corpus/simple-annotations/、U/crates/ubnfc-front/tests/classic_annotations.rs、U/crates/ubnfc-front/src/validate/general.rs | T2: plain/未知/機能を持つSimpleの分類、namePredicateの必須引数、本文・strict・順序を合わせる | S | 意味を持たない注釈で両 AST が変わらないことも確認 |
| IR の契約 metadata | 通常 `{0}` は子を実行しない。直接数値 capture は i32 | 実行は D-103 のゼロ回。棚卸し時の `repeatZeroMax=attemptChildBeforeCheckingMax`、`ValueTypeNumberJava=int32Exact` は D-103/074 の現在の契約を表せなかった | C/docs/zero-repetition.md、U/crates/ubnfc-front/src/ir/constants.rs、U/crates/ubnfc-front/tests/zero_repeat.rs、U/ir/schema/grammar-ir.v1.schema.json | T3: D-120 でゼロ上限の正準値と両言語の lexeme を schema・loader・golden に反映。数値の意図的差は D-074 | S | 両 loader の固定文字列検証と旧 IR の扱いに影響。実行 semantics を metadata に合わせて戻さない |
| 一般 owned capture | `CAPTURE` / `SAME_AS` / `CAPTURE_SCOPE`。束縛は choice で rollback、scope 出口で復元、未定義は通常失敗、空 replay は成功 | #165（D-126）で IR の `ownedCapture` / `replay` / `captureScope` と両 runtime の束縛に実装。入力由来の 21 文法を両生成 consumer で照合。値渡し引数（O3）と adapter 由来の値（O2）は拒否のまま | C/docs/general-owned-capture-syntax.md、C/spec-corpus/owned-capture/cases.json、U/crates/ubnfc-front/src/resolve/mod.rs、U/crates/ubnfc-front/src/ir/types.rs | O1: 入力由来の束縛/undo log/replay を式 IR と両 runtime に追加。状態依存の memo/predict/LL1/scan は保守的に除外 | M | 両 cursor・rollback・空 replay・Unicode・scope lifetime。`@sameText` への置換は禁止 |
| owned capture の source 由来 | Input / Projected / Generated の値を保持。AST field は入力由来だけ。master は collector と規則参照の返却 source をさらに整備 | 棚卸し時は extern が入力 span 中心で、投影/生成 text の source union がない。#164 で返却 source と field の入力要求、#166（D-138）で owned capture の束縛に子の結果の source text を持たせ、record の端を source token の論理範囲にした。pin の owned-capture/cases.json の adapter 24 文法を両生成 consumer で照合（`@nestedCaptures` の 6 文法は D-085 の拒否のまま）。master の追加表は pin と混ぜず使っていない | C/docs/owned-capture-replay.md、M/conformance/owned-capture-virtual/、M/conformance/collector-source/、U/crates/ubnfc-front/src/ir/types.rs（TokenSpec::Extern） | O2: A2 の source 型を owned 値へ接続。pin と master の期待値を混ぜない | M | 原文と生成 text の区別、anchor、field capture 拒否、後続 parse 後の所有値保持 |
| 値渡し引数 | `F(=p)` 定義を scope/capture/replay へ脱糖。未使用でも値を消費し、値 scope 内のユーザー capture を静的検査 | #167（D-130）で Classic と同じ値渡し固有の検査（`E-PARAM-SHADOW` / `E-PARAM-CAPTURE` / `E-PARAM-UNDEFINED`）と雛形での計数を足し、展開を一般 owned capture の IR に落とした。受理 8 文法と拒否 33 件を両生成 consumer で照合 | C/docs/call-by-value-arguments.md、C/spec-corpus/call-by-value/、U/crates/ubnfc-front/src/templates.rs、U/crates/ubnfc-front/tests/classic_spelling.rs | O3: O1/T1 の後で到達可能な capture/shadow/合成名を検査し、値渡しの拒否を解除 | S | runtime は O1 を再利用。入れ子・複数値引数・未使用引数を両 AST/診断で比較 |
| COMMIT / LABEL | 通常失敗だけを committed/labeled に変換。choice・反復・先読みも伝播。最遠失敗とは別の raised 位置 | #168（D-127）で IR の `commit` / `label` と両 runtime の raised failure に実装。17 文法と拒否 9 件を両生成 consumer で照合。`CATCH` は C2 まで拒否のまま | C/docs/cut-and-labeled-failures.md、C/spec-corpus/cut-labeled-failure/、C/rust/unlaxer-generator/src/raising.rs、U/crates/ubnfc-front/tests/classic_spelling.rs | C1: raised outcome と式を追加。committed のみ recovery で捕捉。resource abort は別の fatal のまま | M | memo replay、全 combinator、再診断、公開 kind/message/位置を同時に変更 |
| CATCH | 指定 label だけ捕捉して開始位置から alternative。通常失敗/commit/別 label は通す | #169（D-128）で IR の `catch` と両 runtime の捕捉に実装。CATCH の 10 文法と拒否 6 件を両生成 consumer で照合 | 同上 | C2: C1 の outcome 上に label 集合・alternative を追加。成功枝の state だけ残す | S | 両 runtime の checkpoint 復元、重複/空 label 検査、内側優先 |
| autoCommit | FIRST に基づく限定挿入、失敗は `commit`。対象外 lint、trivia と Simple 注釈も考慮 | #170 で Classic と同じ解析を展開後に行い、`COMMIT` を挿入する。lint・`W-AUTO-COMMIT-SKIPPED` も同じ（D-131） | C/docs/auto-commit.md、C/spec-corpus/auto-commit/、U/crates/ubnfc-front/tests/classic_auto_commit.rs | C3: 展開後に Classic と同じ保守的挿入を行い、lint/位置も固定 | M | C1 の生成経路を使う。診断は変わる。成功 AST 不変の検証が必要 |
| unique-longest | 2〜64 候補、唯一の非空最長だけ採用。同率/空/上限を診断 | #171（D-129）で IR の `uniqueLongest` 選択と両 runtime の同率・空一致の診断に実装。13 文法と拒否 11 件を両生成 consumer で照合。既存 longest の宣言順は不変 | C/docs/explicit-ambiguity-profiles.md、C/unlaxer-dsl/src/test/resources/unique-longest/、U/crates/ubnfc-front/src/ir/types.rs（ChoiceSelection） | U1: 独立 selection と tie/empty 診断。既存 longest を変更しない | M | 全候補の rollback、後続候補の raised failure、memo と診断なし経路 |
| nested capture の container | `@nestedCaptures` で Optional/List を再帰的に保持。Some(None) と None、空 list を区別 | 棚卸し時は `E-ANNOTATION-UNSUPPORTED`。#172（D-135）で text/i32 の葉と optional/list/group/反復を実装した | C/docs/typed-nested-captures.md、C/docs/nested-capture-boundaries.md、C/spec-corpus/typed-nested-captures/、U/crates/ubnfc-front/src/ir/types.rs（Capture/RecipeField） | N1: capture boundary tree と recursive shape。まず text/i32 と optional/list/group/反復 | M | Rust Option/Vec、Java Optional/List、typed consumer で検証。JSON null だけで比較しない |
| nested の mapped/enum/mixed/separated/alias | node/enum/text/i32 の葉、tagged sum、separator は item に混入させない | 棚卸し時は同じ注釈拒否。#173（D-136）で mapped node / enum / mixed（`NestedValue`）の葉、区切り付き反復、透過 alias を両 backend に実装した | C/docs/nested-mapped-leaves.md、C/docs/nested-mixed-values.md、C/docs/nested-separated-captures.md、C/spec-corpus/nested-alias-captures/ | N2: N1 の shape に leaf union と nominal 型を追加、alias と separator の境界を保存 | M | 両型生成器・mapper・source span。flat API は維持 |
| nested shared/commonField/typeof | 共有 shape の完全一致、typeof は外側の意味型を浅く比較。private capture も対象 | 棚卸し時は flat 版だけ実装。#174（D-145）で共有 mapping の形の一致と、外側の意味型を浅く比べる nested の `@typeof`（private capture を含む）を両 backend に実装した | C/docs/nested-shared-fields.md、C/docs/nested-typeof.md、C/spec-corpus/nested-shared-fields/、C/spec-corpus/nested-typeof/、U/crates/ubnfc-front/src/lower/schema.rs | N3: shape の合流検査と比較用 capture を追加 | M | Java の nominal 型と Rust の enum 表現の差を吸収。mapping 失敗は構文再試行にしない |
| nested evaluator | manual には集約値全体、auto は対応 shape/strategy を検証 | 棚卸し時は flat evaluator のみ。#175（D-146）で manual callback が nested の値全体を受けることと、auto との合成を両 backend の typed evaluator で照合した（生成器は変更なし） | C/spec-corpus/nested-auto-eval/、C/rust/unlaxer-generator/src/evaluation.rs、U/crates/ubnfc-rust/src/evaluator.rs | N4: 対応 strategy の再帰型を生成し、非対応合成を Classic と同じく拒否 | S | 両公開 evaluator の型・引数・結果、auto/manual の境界 |
| ADAPTER / tokenContract / feature | `(id,version)`、両 host binding、accepts/failure/consumes/context、未知/重複 feature を検査 | 棚卸し時は ADAPTER を拒否し、`feature` は既知キー扱いだけ。#163（D-133）で registry・IR の token 契約・両 runtime の組込み/custom 呼出しと、登録・参照・contract・feature の診断を実装。固定 fixture の診断 103 文法と runtime 26 文法を両生成 consumer で照合。context の `bindings` は #164 | C/docs/token-adapters.md、C/docs/ubnf-format-2.md、C/spec-corpus/token-adapters/、C/spec-corpus/feature-diagnostics/、U/crates/ubnfc-front/src/validate/general.rs | A1: registry と token 契約を明示 IR 化。組込み 4 adapter と独自 adapter を既存 scanner へ明示接続 | M | 登録不在/版不一致、失敗 cursor/進捗契約、診断順を両 backend で一致 |
| adapter の context・parse bindings | read-only source/remaining/position/matchedPosition/bindings、所有 snapshot、custom が virtual source を返すことも可能 | 棚卸し時は extern scanner API だけで Classic accessor/immutable binding/source 契約ではない。#164（D-134）で不変の bindings snapshot と `bindings` accessor、Projected/Generated の返却 source と field の入力 source 要求を両 runtime に実装。固定 parse-bindings 4 文法 18 例と owned-capture の非入力 field 6 文法を両生成 consumer で照合。owned capture での値は #166 | C/docs/parse-composition.md、C/spec-corpus/parse-bindings/runtime.json、C/docs/portable-token-metadata.md、U/crates/ubnfc-rust/templates/api.rs、U/ubnfc-java/src/main/resources/templates/api/TokenScanner.java | A2: immutable bindings と source result union、登録 API を追加 | M | code point accessor、戻り値・failure・rollback・再診断時の snapshot 同一性 |
| token stream | `@tokenStream: enabled`、DIRECT/TRIVIA_CACHE/LAZY/EAGER。literal 優先・token 宣言順の最長一致で受理言語も変わる | D-139（#176）: profile 検査と DIRECT/TRIVIA_CACHE/LAZY の原文 inventory を両 backend に実装。EAGER/lexemes は D-141（#177）で実装 | C/docs/token-stream.md、C/spec-corpus/token-stream/、C/rust/unlaxer-generator/src/token_stream.rs、U/crates/ubnfc-front/src/validate/general.rs | L1: D-139。L2: D-141。EAGER と lossless lexemes 公開・lazy 同値 | M + S | raw CP 境界、trivia/error entry、literal capture、EOF/EMPTY、空 literal の別契約。最適化スイッチではない |
| lexical context | rule の間だけ terminal goal を切替、最長完全一致、復帰時に goal を戻す | 棚卸し時は `E-ANNOTATION-UNSUPPORTED`。#178（D-147）で生成前検査と、両 backend の goal の切替・復元・最長一致を実装した。固定 corpus 8 文法 42 入力を scannerless と全 token mode で照合 | C/docs/contextual-lexing.md、C/spec-corpus/contextual-lexing/、C/rust/unlaxer-generator/src/lexical_contexts.rs | L3: rule→goal ID と goal-aware lexing/cache、import alias 解決 | M | scannerless と token mode の双方、nested rollback・named trivia・独立 entry |
| 汎用 predicate | `@predicate(name)` は成功候補の text/span を純粋 callback へ渡す。false は通常失敗、未登録/例外/source 不適合は sticky entry failure | 棚卸し時は `E-ANNOTATION-UNSUPPORTED`（引数は括弧の釣合いしか見ない）。#179（D-142）で生成前検査、両 runtime の immutable registry・入口の requirement 検査・候補の callback と専用 failure を実装。固定 invalid 24 文法・corpus 8 文法 38 入力・full.tsv の UBNF 2 行を両生成 consumer で照合 | C/docs/semantic-predicates.md、C/unlaxer-dsl/src/test/resources/semantic-predicate/、M/conformance/semantic-predicate-source/ | P1: predicate と entry requirement、専用 failure、immutable registry | M | 両 callback API、false と異常の区別、再試行、source provenance。callback 自体の副作用は巻戻せない |
| name predicate | exact version snapshot の TYPE/VALUE/resolved。UNKNOWN 等は entry を失敗させ、recovery でも消えない | 棚卸し時は `E-ANNOTATION-UNSUPPORTED`。scope lookup は snapshot 判定の代替ではない。#180（D-137）で `@namePredicate` の生成前検査、parse bindings の snapshot の入口検査、名前の照会と名前失敗の診断を両 runtime に実装。固定 invalid 12 文法・corpus 4 文法 24 入力・runtime.json 15 行を両生成 consumer で照合 | C/docs/versioned-name-snapshots.md、C/spec-corpus/name-snapshots/runtime.json、C/unlaxer-dsl/src/test/resources/name-predicate/ | P2: entry requirements と typed snapshot/制限・専用診断 | M | 両 root API、memo/FIRST 無効化、CP span、欠落/衝突/version 境界 |
| packages | lock/cache 検証・推移依存・named trivia・std/layout に加え builtin lang/java/typescript/rust | D-103 で相対 import・推移依存・一般 lexical trivia は実装済み。棚卸し時の builtin は std/layout だけで、#181 で lang/java・typescript・rust を同梱した。棚卸し時は全拒否診断・文書上限の一致は未保証。#182（D-125）で読み込みの検査順・拒否・上限・path を揃えた | C/docs/ubnf-packages.md、C/rust/unlaxer-generator/src/packages.rs、C/spec-corpus/package-json-acceptance.json、U/crates/ubnfc-front/src/packages.rs、U/crates/ubnfc-front/tests/packages.rs | K1: builtin 3 package の固定 artifact 追加。K2: read-only loader の検証順・拒否・上限・path を Classic fixture で揃える | S + M | front 共通の解決済み文法を両 backend へ。取得 CLI の新設は下の意図的な範囲外 |
| 埋め込み文法 | `@embedded` の直接 body capture を bounded child に渡す。`@embedding: enabled` は provider API 生成。原文範囲・language identity を保持 | 棚卸し時は設定の綴りは読めるが provider/region の意味を生成しない。#183（D-143）で宣言の `E-EMBEDDING` 検査、両 runtime の provider（`embedded_grammar()` / `embeddedGrammar()`）・領域の木・COPY の source map・上限を実装。固定 invalid 9 文法・cases 5 行を両生成 consumer で照合。editor の部分領域は範囲外 | C/docs/embedded-grammar-declarations.md、C/docs/fixtures/embedded-grammars/、C/rust/unlaxer-generator/src/embedded.rs | E1: 宣言検査・provider entry・body 全消費・region/source map | M | 両生成 API、未登録/版不一致/回復、Unicode と子の診断位置変換 |
| shared-input language call | ADAPTER 経由で同じ原文/現在位置から子 entry を prefix 解析し親へ戻る。raised failure は境界で通常失敗データになる | 棚卸し時は Classic adapter/registry がない。#184（D-144）で生成 `embedded` の `Registry`（登録の検査・prefix 呼出し・型付き失敗・上限）と ADAPTER の口（`Trimmed`）を両 runtime に実装。固定 cases 15 行・controls 10 行・lexical-sessions 8 行を両生成 consumer で照合。呼出しの metadata の保持・照会は範囲外 | C/docs/shared-language-calls.md、C/docs/fixtures/shared-language-calls/ | E2: E1 の registry を再利用し、prefix 呼出しと独立 lexical session 境界を追加 | M | 両 cursor、caller scope/goal、成功 state と失敗 rollback、親 suffix |
| semantic rules の loader | UBNF 文法に結び付ける別 JSON（schema v1 / portableNominal/1）。node/capture/field/依存を検証 | D-140: 別 JSON の loader と最適化前の inventory を両言語に追加。固定 schema 38 件の code/path を照合 | C/docs/declarative-semantics.md、C/spec-corpus/semantic-rules/、C/rust/unlaxer-generator/src/semantic_rules.rs | S1: #185 で検証済み semantic program と inventory を追加。UBNF の新構文にはしない | M | front の ID を両 runtime が同じ順で読む。実装中機能を黙って無視しない |
| semantic rules の実行・照会 | EditorCst から scope/type/field/symbol/signature/call/expression/reference、型関係・診断・期待型・補完 | 棚卸し時は capture/scope のエディタ索引だけで、同じ意味モデル/問い合わせ契約はない。S2a（D-151、#186）で生成 parser の editor CST と scope/type/field のモデル・nominal 型関係を両言語に追加。S2b（D-152、#187）で symbol/signature/call/expression/reference と意味診断を追加。S3（D-153、#188）で URI/version/CP/prefix の照会、照会の cache、複数文書の索引を追加 | C/docs/declarative-semantics.md、C/spec-corpus/semantic-rules/、C/spec-corpus/type-relations/、U/crates/ubnfc-rust/templates/editor.rs | S2a: scope/type/field。S2b: symbol/signature/call/reference と診断。S3: URI/version/CP に結び付く期待型・補完・edit | M + M + M | 両言語の同じ JSON/入力で診断・候補順・失敗時空モデル。LSP transport の作り直しは含めない |
| preferred AST snapshot | source call-site 由来の候補を順位付けし所有、再選択可能。全候補 forest ではない | #189 / D-150: `--preferred-snapshots` で生成したときだけ、専用の入口（Rust `parse_mapped_tree`、Java `parseMappedTree`）が候補の順・深さ・CP 範囲・AST を所有する snapshot を返す。Classic の 5 つの表（66 文法）で比べる | C/docs/preferred-ast-snapshots.md、C/spec-corpus/preferred-ast/cases.json、C/rust/unlaxer-generator/src/preferred.rs、U/crates/ubnfc-front/src/preferred.rs、U/crates/ubnfc-rust/src/mapped.rs、U/ubnfc-java/src/main/java/org/unlaxer/ubnfc/java/emit/Mapped.java | 対応済み（#189、D-150） | - | 両 mapper の候補順・span・型・保持期間・上限。Java object identity と Rust address 同一性は共通条件にしない |
| 非捕捉literalを挟む結合演算子 | prefix/suffix/op-right間のdelimiterを実行に残し、意味列だけを検査。空literalも生成する | 棚卸し時は validate成功後 `E-LOWER-OPERATOR-SHAPE`。#190（D-148）で形の検査だけから区切りを除き、実行する式と AST の範囲に残した。7文法27入力と空literalの2文法を両生成 consumer で照合 | C/docs/associative-projection.md、C/spec-corpus/associative-delimiters/cases.json、C/spec-corpus/empty-literal/corpus.json、U/crates/ubnfc-front/src/lower/annotations.rs | F1: shape検査用の列と実行IRを分離。7文法と空literalの2文法の拒否を解消 | M | 両operator emitter/recipe、元CP spanとdelimiterの失敗診断。token profileはL1に依存 |
| Optional/Repeatの非捕捉delimiter | 1段のnullable delimiterを前後・内部に置ける | 棚卸し時は6文法ともIRで同じshape拒否。#191（D-149）で literal だけの列を1段の Optional / 0回以上の反復で包んだ区切りも形の検査から除いた。6文法27入力を両生成 consumer で照合 | C/spec-corpus/associative-nullable-delimiters/cases.json、C/docs/associative-projection.md | F2: op/rightを持つ意味上の反復を特定し、delimiterを捨てずにlower | M | 両backendのrollback、primary/farthest、空/複数delimiter。一般helper/choiceへの拡大はしない |
| 写像と混ざるliteral operand | 単独の右結合は、写像されない規則1つを通るoperandが自分と別の写像へ届くときだけliteralを合成leafで包む | #230（D-154）。左右の到達先を合わせて判定し、`MixedRightOperands` の literal も包んでいたので、operandごとの判定に揃えた。associative-projection の21文法を両生成 consumer で照合 | C/docs/associative-projection.md、C/spec-corpus/associative-projection/cases.json、U/crates/ubnfc-front/src/lower/schema.rs | 対応済み（#230、D-154） | - | 両 backend の AST 全 field と span |
| 再帰する helper を通る capture | 再帰した規則の値の種類と個数を有限固定点で求め、列・型・mapping を決める | 棚卸し時は再帰した参照を文字列とみなし、列が単独の値になって mapping に失敗した。#233（D-155）で front と両 backend の意味形を固定点にした。corpus の 14 文法と、Classic の出力を写した補助の表を両生成 consumer で照合。残る 3 件は意図した差（再帰の上限の既定値・enum の JSON・数値の原文字列） | C/docs/recursive-helpers.md、C/spec-corpus/recursive-helpers/、U/crates/ubnfc-front/src/recursive_shapes.rs | T0 で記録した `recursive-helpers` の差を #158 の監査から切り出した（#233） | S | 両 backend の意味形（Rust `rule_shapes`、Java `SemanticShape`）を規則ごとの固定点にした |
| flat commonFieldの入れ子family・mixed共有 | Nested / SharedMixedFieldsは共通fieldを型付きで生成する | 棚卸し時は validate成功後 `E-LOWER-COMMON-FIELD`。`@nestedCaptures`とは別の欠落。#192（D-126）で入れ子 family と mixed の合流を実装した | C/spec-corpus/common-fields/generated-cases.json の5/9、C/docs/family-projection.md、U/crates/ubnfc-front/src/lower/schema.rs | F3: familyを再帰解決し、field型/cardinality/unionを合流 | M | 両typed accessor・mapper・evaluator、AST型/span。N3の共有schema基盤として先行 |
| 不正文法の検査段階と内部エラー | invalid bounds/range/enum/typeofを位置付きで拒否 | 棚卸し時は一部がvalidate成功後、IRで `InvalidSemantics` や内部エラー、別codeになった。#193 で対象例をfrontの拒否に揃えた | C/conformance/zero-repeat/invalid-bounds.json の2/3、C/spec-corpus/codepoint-escapes/invalid.json の8、C/spec-corpus/enums/invalid-cases.json の8/26、C/spec-corpus/typeof/invalid-cases.json の2、U/crates/ubnfc-front/src/validate/ | T4: Classicの検査順・code/CP位置をfrontへ追加。schema検査を緩めない | M | 共通frontで拒否し、正常対照は両backendで実行。D-085の拒否ではない |

### 実装済みの共通部分と適用範囲

| 機能 | Classic / ubnfc の状況 | 根拠 | 今回の扱い / 両 backend への影響 |
|---|---|---|---|
| 通常の rule/sequence/choice/group/optional/repeat/bounded/separated、token の宣言的式 | 両方に実装。UBNF 内 lexical `CAPTURE/SAME_AS/SCOPE` と一般 owned capture は別 | C/docs/declarative-tokens.md、U/crates/ubnfc-front/src/declarative.rs、U/docs/design/08-declarative-tokens.md | T0 の共通回帰に含む。一般 capture を「既に対応済み」とはしない |
| literal、CHAR_RANGE/NEGATION の Unicode、EOF/EMPTY、LOOKAHEAD/NEGATIVE_LOOKAHEAD、ERROR | 両方に実装。Classic の通常空 literal は常時失敗、lexical 空 literal は空一致。T0 の実測で ubnfc の Rust 生成 parser だけ通常空 literal が空一致していた差は、#190 で常時失敗に揃えた。token profile の空 literal は L1 の追加対象 | C/docs/empty-literal.md、C/docs/error-elements.md、C/spec-corpus/codepoint-escapes/、U/crates/ubnfc-front/tests/classic_annotations.rs、U/crates/ubnfc-rust/tests/runtime.rs | syntax/CP/空白/blank ERROR/native hint は T0 で比較。低水準 pure PEG assertion を Classic MatchOnly の別名にしない |
| flat mapping/enum/commonField/typeof/skip、結合演算子、eval/catalog/doc | 両方に実装。flat と nested を区別。数値型には D-074 の意図的差 | C/docs/ubnf-guide.md、C/docs/common-fields.md、C/docs/typeof-constraints.md、U/crates/ubnfc-front/src/lower/、U/crates/ubnfc-rust/src/evaluator.rs | 新しい Classic spec-corpus 全体の証明ではない。T0 は flat の再帰 helper・alias・family・mixed enum も漏らさず分類する |
| root/rule recovery、scope/declares/backref | 両方に実装。ubnfc は D-018 の回復 AST 投影、D-112/113 の観測契約を持つ | C/docs/error-recovery.md、C/docs/generated-scope-effects.md、C/spec-corpus/capture-equality/、U/docs/design/04-cursor-and-diagnostics-contract.md | 回復の有無と AST policy の相違を分ける。cut との合成は C1/C2、名前 snapshot は P2 |
| global `@comment` と規則単位の trivia、先読みの後の診断 | T0 では、設定を書かない規則がほかの規則の空白設定を受け継ぐ差（共通 3 件）と、正の先読みの後に失敗した規則の主位置が Rust だけ違う差（24 件）があった。#235（D-157）で両方を Classic に揃え、差の表から外した | C/docs/rule-trivia.md、C/docs/prior-matched-diagnostics.md、C/spec-corpus/global-comment/、U/crates/ubnfc-front/src/lower/trivia.rs、U/crates/ubnfc-rust/templates/runtime.rs | 33 文法を両生成 consumer で照合。規則でない式の Rust の主位置は D-011 のまま |
| import、lexical module、named trivia | D-103 で一般 token 空白・推移依存まで対応 | C/spec-corpus/lexical-modules/、U/crates/ubnfc-front/tests/packages.rs、U/docs/reports/2026-11-01-new-pin-corpus.md | 古い D-083 の「std/layout だけ」「package 内 import は範囲外」は D-103 によって更新済み |
| memo/predict/LL1/scan と診断なし解析 | 実装方式・既定値は同じでなくてよいが、対応する意味は不変である必要 | C/docs/classic-memo.md、U/docs/reports/2026-12-05-java-rust-parity.md、U/fixtures/driver-parity/ | 各子 issue で on/off・再診断・rollback を比較。速度目標や新しい memo engine は今回の範囲外 |

## 意図して残す差

この表は機能未実装の免除表ではない。既に D 表で選ばれた仕様と、Classic にもない低水準機能の
混同を避けるための区分である。#158 の同値判定は、この明示差分を fixture ID ごとに分離して行う。
新機能の受理・AST・診断差を既存の Known に一括で追加して隠してはならない。

| 差 | Classic | ubnfc / 理由・D 表 | 両 backend と IR / 対応 |
|---|---|---|---|
| REGEX | `E-REGEX-RETIRED` | D-092。既存利用者を壊さず受理継続 | D-114 の可搬 DFA 範囲は両方。Java fallback のみの範囲は明示差。今回削除しない |
| 空の選択肢、`E ::= ;` | 非空 sequence を要求 | 手書き front は互換維持、self-host は拒否。`06-ubnf-v2.md` §9、今回の D-118 | IR では既存 empty。新たな runtime 機能は不要。selfhost/parity の差分を残す |
| `<...>` 雛形・数値 `@ubnf: 2` の暗黙 word boundary | Classic の正本にはない拡張 | D-043/084、D-040/103。既存文法互換。Classic 綴り `@ubnf: v2` には暗黙境界を課さない | 両 backend は IR の flag を読む。Classic fixture に数値版へ書換える前処理をしない |
| 左再帰の自動脱糖 | 生成時 `E-LEFT-RECURSION`。一般左再帰 runtime は非対応 | D-016/039 の明示範囲を受理する ubnfc 拡張 | 両 backend は非左再帰 IR を実行。Classic が拒否する文法の新規受理を parity の不足にしない。共に拒否する T1 の code 差は解消 |
| 直接数値 capture | flat/nested とも有効な整数 field は Java int / Rust i32、overflow/小数は mapping 失敗 | D-074。両 backend とも原文の文字列を返し、既存の式言語の小数/指数を壊さない | 数値型へ戻さない。N1 の新しい opt-in nested 型は Classic の i32 契約を別に持つ。旧 IR の Number metadata は T3 で整理 |
| 回復後の typed AST | 現 Classic は recovered syntax を通常 mapper が拒否 | D-018 の recovery-projection。回復 node を省略し、list/optional/必須 field の policy に従って正常部分を残す | 両 backend 共通の既決契約。C1 の commit 回復でも勝手に変えない。Classic 互換へ変更するなら D-018 の置換と移行を別途判断 |
| 診断の内部情報・主位置の既存差 | Java/Rust 自身にも native hint・内部 rule stack・主位置の経路差がある | D-011/014/019/020/027/112。公開 kind/CP と最遠到達を内部 class 名から分離 | 共通投影と backend 別の明示 oracle を使う。新しい cut/predicate 診断はこれを理由に比較除外しない |
| package の取得 CLI | `unlaxer deps resolve` に local/HTTPS/credentials/TLS の実装あり | D-083 と `06-ubnf-v2.md` §8。ubnfc は既存 Classic CLI で作った lock/cache を検証して読む | K1/K2 は grammar を利用する機能。ネットワーク取得 CLI を増設しない。読み込み中の暗黙 I/O も追加しない |
| 増分 cache、parser constructor、任意 TokenKind/反転/collector/手書き nonordered API | UBNF が生成する経路のほかに低水準 runtime API を提供 | ubnfc のパーサ実装方式は別。UBNF の構文/生成 API から届く部分だけ比較 | adapter 経由の source/owned/predicate は A2/O2/P1 の対象。UBNF に入口のない constructor の完全複製、IDE UI、MCP、market、全文法版の Java/TS/Rust/C++ は対象外。増分実装の既決延期は D-093 |

## IR 拡張の案と互換性

以下は後続 PR の形の案であり、この PR は schema/実行コードを変更しない。
`semantics` と `plan` を分け、意味を変える機能を最適化 hint として格納しない。

| 作業 | 提案する IR の形 | 検証・既存契約との整合 |
|---|---|---|
| O1/O2/O3 | `ExprNode::{OwnedCapture{name,child}, Replay{name}, CaptureScope{child}}`、runtime 値 `Input{span}/Projected{text,logicalSpan}/Generated{text,anchor}` | AST field の `Capture.siteId`、lexical CAPTURE の名前領域とは別。状態を含む memo を設計するまでは依存 rule を memo/scan/LL1 対象外。D-084/085 の該当拒否を機能単位で外す |
| C1/C2/C3 | `Commit{child,message?}`、`Label{child,label}`、`Catch{child,alternative,labels[]}`。outcome は success/ordinary/labeled/committed/resource | D-007 の cursor transaction は維持。raised failure は boolean や最遠診断へ潰さない。analysis の nullable/FIRST・raising proof・recovery 境界を拡張。autoCommit は front の脱糖で同じ式を使う |
| U1 | `Choice.selection=uniqueLongest`、tie=`reject`、nonempty、candidateLimit=64 | 既存 `longest` の `declarationOrder` 定数を一括変更しない。D-004/037 と独立の意味 |
| N1〜N4 | `CaptureShape = Leaf(kind) \| Optional(shape) \| List(shape)`、kind は text/i32/node(typeId)/enum(typeId)/taggedUnion。capture/recipe に任意 `shapeId` と boundary ID | flat の Cardinality は維持。公開 field と private typeof capture を区別。shape depth/work/nominal 型を両 validator が確認。D-032/074/078 を opt-in の新形へ勝手に一般化しない |
| A1/A2 | `TokenSpec::Adapter{id,version,bindingId,contractId}`、`semantics.adapterContracts[]` に accepts/failure/consumes/context、grammar feature requirements | Extern class 名だけから adapter を推測しない。D-008/041/070 の cursor/資源契約を保ち、source union は任意結果として追加。未登録/未知版は生成または entry 前に明示失敗 |
| L1/L2/L3 | `semantics.lexing{inventory[],defaultGoalId,goals[]}`、`Rule.lexicalGoalId?`、grammar の `tokenStream` profile | `plan.lexical`（DFA 等の高速化）とは分離。terminal ID 順、literal 初出順、token 宣言順を保持。cache key は goal/policy/raw offset、親復帰・独立 child の境界を明示 |
| P1/P2 | `Rule.predicate?`、`Rule.namePredicate?{snapshotId,version,captureId,kind}`、`semantics.entryRequirements[]` | callback/snapshot 自体は IR に入れず呼出側が登録。sticky failure と ordinary false を分離。生成時に capture 単一性・競合・上限を検証 |
| K1/K2/T1/T2/T4 | 原則 IR 拡張不要。解決済み symbols/importEdges/sources と既存式を使用 | package の raw SHA と source 本文 SHA を混同しない。T1 は合成 instance の検査用名前と生成 symbol ID を区別 |
| E1/E2 | `semantics.embeddings[]{ruleId,captureSiteId,language:{id,package,version,grammar,entry}}` と公開 entry 表 | bounded/full と shared/prefix を別 API にする。registry/実行結果は IR の外。子 region は原文 CP へ写像、trivia/goal/scope を暗黙継承しない |
| S1/S2a/S2b/S3 | 文法 IR と別の `SemanticProgram`。D-140 の inventory（文法名・規則別 capture/field 集合）に selector の名前を照合し、宣言順の rules と unknownLiterals を保持 | 実行順は dependsOn の安定トポロジカル順、出現は原文順。同名 ID、循環、selector 多重束縛を検証。既存 scope 効果は別契約のまま。実行の入力は生成 parser の editor CST（D-151） |
| F1/F2/F3 | 原則既存 sequence/repeat/recipe/commonFields を使用。必要なら operator plan に意味captureとdelimiterのexpr ID列を明示 | 実行列のdelimiterを削除せず、検査・AST投影だけで区別する。flat mixedの正規化済みunionは両schema/型生成で一致させる |
| R1 | 任意 `sourceProjection{schemaFingerprint,callSites[],candidateRules[]}`、専用生成入口 | 最適化後の expr 順で候補順位を作らない。元文法の call-site と span を保持。通常解析の AST や arena 表現は維持 |

各 PR は `RequiredFeature`、`ir/schema/grammar-ir.v1.schema.json`、Rust の
`ir/types.rs`・`references.rs`・JSON、Java の IR reader/Validation と両 emitter を同時に更新する。
新機能を必要とする IR は旧 backend が明示拒否し、未知 field を無視して別言語を受理しないようにする。
任意 field の省略時に旧 semantics を維持できる追加を優先し、必須 field/固定 const/意味の変更では
IR version または analysisVersion と旧版読み込み方針を明記する。**version を変えず既存 const の意味だけを
すり替える案は採らない**。T3 はこの判断を小さく独立させる。

`ir/fixtures/` は現在の外部 pin から再生成し、`sources[].sha256` と差分をレビューする。
`ir/frozen/tinyexpression-p4-f86ce8a5.ir.json` は新 pin の P4 で上書きしない。
形式変更が必要なら `ir/frozen/README.md` に従い元の `f86ce8a5ab0ab7d23fdba2cd477187df8aa7607c`
文法から再生成し、examples の生成物と利用側を同時に検証する。追加機能を使わない旧 golden は
可能な限り byte 不変にする。self-host 固定点、schema/IR golden と両 loader の不正 IR 拒否も含める。
D 表は既存行の状態を更新し、新番号は各 PR の merge 直前の master の最大より大きい番号にする。

## pin と master の差の扱い

指定された 5 領域の `git diff pin..master` は 38 ファイル。
`spec/` に変更はなく、generator の変更は `src/playground.rs` の `rule_names.rs` 同梱追加だけだった。
`.ubnf` 全 194 個は内容 hash も front 観測も同一であり、新しい UBNF 構文差は見つからなかった。
これは runtime の意味も不変という意味ではない。

- `M/docs/owned-capture-replay.md` と `M/docs/semantic-predicates.md` は collector の返却 source、
  choice と rule-reference の差、投影/生成/入力の判定を更新している。
  `M/conformance/collector-source/`、`owned-capture-virtual/`、`input-capture-virtual/` は
  O2/A2/P1 の追加 oracle 候補。master 自身の台帳に残る Java/Rust 差を両者同値と捏造しない。
- `M/docs/rust-shared-grammar.md`、`M/conformance/parser-construction/` は主に低水準の
  grammar 構築・共有 graph。生成 UBNF から届く範囲を除き API 複製の要求にはしない。
- authoring LSP の JSON-RPC/syntax status、CLI locale/stderr、parity ledger の更新は
  UBNF parser runtime 機能と分離する。今回 LSP 製品の全面移植 issue は作らない。
- 子 issue の基準はまず現 pin。master の表を使う場合はその完全 SHA と fixture hash を
  別 manifest に固定する。既存 pin を無断で上げて従来の golden と混ぜない。

## 今回の実行検証

corpus は現 pin の既存 oracle と生成した ubnfc parser を比較した。Classic runtime 自体を
今回あらためてビルドして全件実行した結果ではない。master はソース・fixture の差分調査と
front 検査で確認しており、master の全 runtime 経路の同値性を証明していない。
従来の run-all が読む 127 corpus、307 文法 variant、261 種の生成物、1,279 source case を対象とする。
variant を含む実行数は各 backend 1,492。新機能の corpus 全体への接続は T0 と各子 issue の範囲である。

| backend | 一致 | 期待した拒否 | 既知の差 | 失敗 | 未観測 |
|---|---:|---:|---:|---:|---:|
| Java | 1,377 | 27 | 29 | 0 | 59 |
| Rust | 1,375 | 29 | 29 | 0 | 59 |

未観測は成功に含めない。両 backend の59件には evaluationError、enumValue/enumError、操作列、
rollback、parseError/diagnosticError の未取得項目がある。同じcaseに複数項目があるため項目数は重複する。
Javaの期待した拒否27件も「未対応機能の解消」ではない。Classicも拒否するprecedence順などを含む。
Rustの期待した拒否が2件多いのは、既存のJava限定REGEXフォールバックによる（D-092/114）。
[Javaの集計とcase一覧](evidence/2026-12-06-classic-parity/corpus-java.json)と
[Rustの集計とcase一覧](evidence/2026-12-06-classic-parity/corpus-rust.json)に既知の差と未取得項目を残した。
既知の差 `oracle/predictive.json` の `predictive/5` は両方で最遠候補が一致する一方、
主診断の `expected` はJava/Rustで異なる。既存の診断差を全field一致と報告せず、T0の対照に残す。
全文レポートから観測の要点だけを抽出し、元のJSONのSHA-256も記録している。

再現時は `scripts/fetch-external-fixtures.sh` で固定版を取得し、`UNLAXER_PARSER_DIR` と
`UNLAXER_PARSER_ROOT` をClassicのcheckout、`TINYEXPRESSION_DIR` をtinyexpressionのcheckoutに設定する。
`RUSTUP_TOOLCHAIN=stable`、作業場所内の `CARGO_TARGET_DIR` を使い、次を実行する。

```sh
mvn -q -DskipTests package
mvn -q test
cargo test --workspace --no-fail-fast
export UBNFC_BIN="$CARGO_TARGET_DIR/debug/ubnfc"
export UBNFC_RUST_GENERATOR="$CARGO_TARGET_DIR/debug/ubnfc-rust"
"$CARGO_TARGET_DIR/debug/ubnfc-harness" run-all --backend java --jobs 2 --report "$BANTO_WORK/logs/corpus-java.md" --json "$BANTO_WORK/logs/corpus-java.json"
"$CARGO_TARGET_DIR/debug/ubnfc-harness" run-all --backend rust --jobs 2 --report "$BANTO_WORK/logs/corpus-rust.md" --json "$BANTO_WORK/logs/corpus-rust.json"
python3 docs/reports/evidence/2026-12-06-classic-parity/summarize-corpus.py
```

調査環境は stable rustc 1.100.1、OpenJDK 21.0.13.1。
Maven package と通常testは成功（20 suite、11,916 test、failure/error/skip 0）。
workspaceの全検証結果とPRのCI結果はPRにも記録し、CI greenをmerge条件にする。

## 子 issue の共通受け入れ条件

1. **Classic と同じ入力（Classic の fixture・spec-corpus から pin した版）に同じ受理・AST・診断を返すことを差分テストで確かめる。** 文法の構文受理、意味検査、IR 化、生成、実行、mapping の失敗段階を分ける。fixture の元 SHA・path・raw hash を manifest に残す。
2. **Rust と Java の両 backend で動く。** 同じ fixture/期待値を、生成して compile した両 consumer で検証する。Cargo `cargo test --workspace` と Maven の通常テストから実行し、外部 fixture 不在や片側未実行を合格にしない。
3. **該当する D-085 の拒否コードを外す。** 同じコードを使う別の未実装機能の拒否は残す。該当なしの場合はコードを削除せず、その理由を本文と D 表に記す。D-084 の owned/cut 拒否も同じ粒度で更新する。
4. 通常/失敗/空入力/CRLF/補助面文字/rollback、必要に応じ memo・最適化 on/off・診断なしからの再解析を比較する。typed nested の欠損は専用 consumer で区別する。意味順を持つ配列の順序を固定し HashMap / Map.of の反復順に依存しない。
5. IR 拡張は上記 schema/loader/golden/frozen/固定点の手順を守る。新規依存を極力増やさず、対象に対応する D 行を更新する。意図的差は名前付き例外として比較し、新たな差を自動許容しない。
6. 各 issue は 1 PR。実装 PR は `Closes #子番号`、判断理由、指定 footer を含める。先行 PR を merge 後に最新 master から開始する。#158/#93 は子の PR で閉じない。

T0 の時点でまだ存在しない機能の差分テストは「未対応」として列挙する。その後、各子 issue は担当する
fixture を厳密一致の集合へ移す。全機能の test を skip したまま T0 の成功を #158 完了の根拠にはしない。
同じ fixture でも上の意図した差に属する場合は、D 番号と期待される差を併記した対照を置く。

### T0 の通常 CI

[#159](https://github.com/opaopa6969/ubnfc/issues/159) で、固定 Classic の引数付き規則、空リテラル、ERROR、
common field、family、再帰 helper、capture 照合、skip mapping、trivia、回復を通常の Cargo / Maven テストへ接続した。
引数付き規則の共通 24 入力を両生成 consumer で照合する。D-074 の数値 capture と
D-011 / D-112 の診断表示の対照、D-085 の機能未対応、残る受理・AST・診断差を
[case ID と実測値](../../fixtures/classic/differences.json) に記録した。
通常空リテラル、再帰 helper の mapping、trivia 継承、scope rollback の差を case ID で追跡する。
このうち trivia 継承と先読みの後の公開診断の 27 件は、[#235](https://github.com/opaopa6969/ubnfc/issues/235)（D-157）で解消した。
再帰 helper の mapping は #233（D-155）で Classic に揃え、残る 3 件は D 番号付きの意図した差にした。回復同期の差は #236（D-158）で解消した。
補助面文字の enum variant は Java IR reader が拒否するため、失敗段階と本文を記録した。
観測項目と比較手順は [差分テストの説明](../../fixtures/classic/README.md) を参照。

### T3 の IR 契約

[#162](https://github.com/opaopa6969/ubnfc/issues/162) で、IR v1 の通常ゼロ反復を
`emptySuccessWithoutChildOrTerminator` と記録する。旧値は両 reader が同じ契約に正準化する。
数値 capture の生成型は D-074 に従う。手書き IR の `Number` に両言語が原文を返す
`lexeme` を追加し、明示的な旧 Java 整数型は引き続き読み込める。IR version と analysisVersion は継続する。
固定 Classic の `pure-success-memo/Zero` の 4 入力と、`numeric-captures/IntScalar`・`IntDigit` の
24 入力を両生成 consumer で照合する。数値の範囲外・小数・指数・CRLF の対照にも D-074 の文字列を期待する。
frozen P4 IR は元の `f86ce8a5ab0ab7d23fdba2cd477187df8aa7607c` の文法から再生成した。

### T1 の引数付き規則の検査

[#160](https://github.com/opaopa6969/ubnfc/issues/160) で、Classic の綴りの引数付き規則に
Classic `rust/unlaxer-ubnf/src/params.rs` と同じ順の事前検査を inlining の前に加えた
（`crates/ubnfc-front/src/templates/classic.rs`）。予約名・注釈・重複・shadow・未定義・arity・capture・
循環を規則の宣言順に調べ、正規化した instance 鍵（FNV-1a）で名前衝突を、引数と展開の入れ子 128・
要素 65536 の計数で上限を判定する。生成には従来の inlining を使い、instance 名は検査にだけ使う。
引数付き規則の呼び出しを含む規則に残る直接左再帰は、validate 段階の `E-LEFT-RECURSION` にした
（`ce002-self-argument`・`nullable-prefix-after-expansion`）。独自の `<...>` 雛形と、値渡し引数を含む文法の
展開計数（#167）は従来どおり。固定 fixture の拒否 25 文法は段階・code・本文・CP 位置・行列が一致し、
補助面文字と CRLF を前置しても位置が同じだけずれることを確かめた。IR は変えていない。

### T2 の Simple 注釈

[#161](https://github.com/opaopa6969/ubnfc/issues/161) で、Simple 注釈の警告を Classic
（`rust/unlaxer-generator/src/simple_annotations.rs`）と同じ `W-ANNOTATION-IGNORED` にした。
本文の 3 種類、OSA 距離の提案、`@` から名前の終わりまでの CP 位置、規則の宣言順・出現順、
`--strict` での失敗を固定 fixture（`spec-corpus/simple-annotations/` の受理 16・拒否 5 文法）で照合し、
注釈を除いた文法と両生成物の受理・AST・診断が同じことも確かめる。`@ nestedCaptures` は
D-085 の位置付き拒否を保ち、空白なしで `(` の無い `@namePredicate` / `@predicate` は構文エラーにした。
`@autoCommit` が解析する文法での本文（`excludesAutoCommit`）は #170 の解析を待つ差として記録した（#170 で解消）。IR は変えていない。

### T4 の不正文法

[#193](https://github.com/opaopa6969/ubnfc/issues/193) で、validate を通って IR の内部エラーや lower の
別 code になっていた固定 Classic の拒否例を front で拒否する。量指定子と `@typeof` 付き group の内側の
範囲・`@typeof` 検査（`zero-repeat` の 2/3、`typeof` の 2）、surrogate を含む `CHAR_RANGE` の位置付き構文段階の
拒否（`codepoint-escapes` の 8）、`@enum` を持つ文法の型名衝突・共有 mapping の params 不一致の `E-ENUM`
（`enums` の 8/26）を加えた。直した正常対照は両生成 consumer で実行する。codepoint-escapes の
ほかの行（escape の code 名や宣言的 token の中の範囲）と、`typeof` の `E-TYPEOF-MAPPING`（3/4）は
内部エラーではないので T4 の範囲外として残す。IR は変えていない。

### K1 の builtin 言語 package

[#181](https://github.com/opaopa6969/ubnfc/issues/181) で、Classic pin の `lang/java@0.1.0`・`lang/typescript@0.1.0`・
`lang/rust@0.1.0` の artifact を byte 同一で同梱し、`builtin:` source として lock の SHA-256 で照合して読む。
`pkg:ID` を root にして entry 文法を選び、同梱 `corpus.tsv` の 3 言語の全入力で、公開 entry ごとの受理と CP 長を
両生成 consumer で確かめる。言語全体への対応、取得 CLI、`@embedding` の API は追加しない（E1）。IR は変えていない。

### K2 の package 読み込み

[#182](https://github.com/opaopa6969/ubnfc/issues/182) で、`pkg:` の読み込みを Classic の read-only loader
（`rust/unlaxer-generator/src/packages.rs` の `Resolver` と Gson 互換の JSON 木）の写しにした（D-125）。
固定 fixture の `package-json-acceptance.json` から、Classic が生成（読み込み）を比べる 413 件の受理と
`E-PACKAGE` の本文・`@import` の CP 位置（CRLF・補助面文字の前置）、受理 157 件の両生成 parser の結果
（package を使わない同じ文法と比較）、`packages/invalid.json` の読み込み 9 件、`document-limits.tsv` 18 件、
`retry.json`、`package-grammar-paths.json` 14 件を照合する。`builtin:` も cache から読むようにした。
`deps resolve` 専用の 68 件と resolve 側の 9 件、HTTPS・credentials・LSP 専用の観測は範囲外。IR は変えていない。

### O1 の一般 owned capture

[#165](https://github.com/opaopa6969/ubnfc/issues/165) で、規則の中の `CAPTURE` / `SAME_AS` /
`CAPTURE_SCOPE` を IR の `ownedCapture` / `replay` / `captureScope` と `requiredFeatures` の
`ownedCaptures` に落とした。束縛は AST field・lexical capture と別の store に置き、cursor の
rollback・choice の候補・lookahead・scope 出口で戻す。これらに依存する式と規則は front が memo・
予測・LL(1) の対象から外し、両 reader も memo の禁止を検査する。固定 Classic の
`spec-corpus/owned-capture` のうち入力由来の 21 文法と、Classic の文書から書き起こした CRLF・
補助面文字の補足 2 文法を、既定・memo 無効・最適化無効・LL(1)・scan の各モードで照合する。
Classic の `success` は prefix の成功なので、全入力の AST は消費が入力長に届いた行だけを比べる（D-024）。
adapter の Projected / Generated 値を使う 24 文法は #166 で扱う。値渡し引数は #167 で加えた。

### C1 の COMMIT / LABEL

[#168](https://github.com/opaopa6969/ubnfc/issues/168) で、規則の中の `COMMIT` / `LABEL` を IR の
`commit` / `label` と `requiredFeatures` の `raisedFailures` に落とした。子の通常失敗だけを raised failure に
変え、choice・反復・先読みは代わりの候補を試さずに伝える。recovery は commit だけを捕捉し、最終の診断は
kind `commit` / `label` と raised の位置・文言を返す。front は Classic の `raising.rs` と同じ
`E-COMMIT-EMPTY-MESSAGE` / `E-RAISING-REPETITION` を雛形の展開後に検査する。固定 Classic の
`spec-corpus/cut-labeled-failure` のうち `CATCH` と値渡し引数を使わない 17 文法と拒否 9 件を、
既定・memo 無効・最適化無効・LL(1)・scan の各モードで照合する。引数を通した反復の拒否範囲は
D-043 で呼出し位置に移る（意図的差）。`CATCH` を使う文法は #169 で扱う。

### C2 の CATCH

[#169](https://github.com/opaopa6969/ubnfc/issues/169) で、規則の中の `CATCH` を IR の `catch` に落とした。
本体が列挙した label の raised failure で終わったときだけ開始状態へ戻して代わりを試し、通常失敗・
committed error・他の label は通す。状態の扱いは 2 候補の choice と同じで、capture と AST の形も
2 被演算子の選択として数える。front は `E-CATCH-EMPTY` / `E-CATCH-DUPLICATE-LABEL` /
`E-CATCH-UNKNOWN-LABEL` を Classic と同じ位置で拒否し、`E-RAISING-REPETITION` は本体の中の label
だけを捕捉済みとみなす。これで D-085 の `E-CUT-UNSUPPORTED` は不要になり削除した。固定 Classic の
`spec-corpus/cut-labeled-failure` の CATCH を使う 10 文法と拒否 6 件を各モードで照合する
（値渡し引数の 1 文法は #167 で加えた）。

### U1 の unique-longest choice

[#171](https://github.com/opaopa6969/ubnfc/issues/171) で、`@uniqueLongestChoice` を IR の choice の
`selection: uniqueLongest` と plan の `strategy: uniqueLongest` に落とした。全候補を同じ位置から試し、
最大消費の成功候補が 1 つだけで非空のときだけその状態を残す。同率は `unique longest alternative`、
空一致は `nonempty unique longest alternative` を期待値として残し、最遠位置に残れば全入力の診断の
kind を `ambiguity` / `empty_choice` にする。front は Classic と同じ `E-UNIQUE-LONGEST-*` を出す。
候補数の上限は生成前に拒否するので、runtime の `choice_limit` は作らない。固定 Classic の
`unique-longest` と `ambiguity-boundaries` の 13 文法と拒否 11 件を各モードで照合する。

### O3 の値渡し引数

[#167](https://github.com/opaopa6969/ubnfc/issues/167) で、Classic の値渡しの引数（`F(=p)`）を一般 owned capture
（#165）に接続した。front の事前検査に Classic `params.rs` と同じ値渡し固有の検査を足した。本体の
同名 `SAME_AS` は `E-PARAM-SHADOW`、値渡しの規則の scope の中で照合されるユーザーの `CAPTURE` は
引数の残り方と囲む scope を呼び出し先・呼び出し元の順に求めて `E-PARAM-CAPTURE`、展開名への参照は
`E-PARAM-UNDEFINED` にする。instance の鍵と上限は `CAPTURE_SCOPE(CAPTURE(F(=p), …) …)` の雛形で数える。
固定 Classic の `spec-corpus/call-by-value` の受理 8 文法 36 入力（補助面文字・空の値・使わない値・
選択肢での再試行・入れ子 128 段の境界を含む）と拒否 33 件、`cut-labeled-failure` の
`value-parameter-inside-commit` を、既定・memo 無効・最適化無効・LL(1)・scan の各モードで照合する。
D-085 の `E-OWNED-CAPTURE-UNSUPPORTED` はこれで出す箇所が無くなった。IR は変えていない。

### C3 の autoCommit

[#170](https://github.com/opaopa6969/ubnfc/issues/170) で、Classic の `@autoCommit` の解析（`auto_commit.rs`）を
front に写した（D-131）。引数付き規則の展開の後、FIRST 集合の最小不動点と、通常失敗の後の再開位置の
状態探索（上限 100000）で後ろを確定できる選択肢を探し、注釈を付けた規則の後ろの参照を `COMMIT` で包む。
雛形は呼出し位置に展開するので、Classic の instance 名の表で呼出し位置を instance 規則の参照として扱う。
解析を当てられない注釈は `W-AUTO-COMMIT-SKIPPED`、解析する文法の Simple 注釈は Classic の
`excludesAutoCommit` の本文にした。固定 Classic の `spec-corpus/auto-commit` の lint 42 文法 48 件と
警告 25 文法を front のテストで、`cases.json` の 19 文法を注釈の文法と手書きの `manual` の両方で、
既定・memo 無効・最適化無効・LL(1)・scan の各モードで照合する。IR は変えていない。

### F3 の flat commonField

[#192](https://github.com/opaopa6969/ubnfc/issues/192) で、`@commonField` の対象を interface から透明な union を
宣言順に辿った具体 record（各 1 回）にし、共通 field の型を合流した（D-132）。cardinality と名前は全 record で
一致を求め、mixed は各 record の mixed members の和集合にする（Java の `Object` と Rust の `Ast` 参照の表現を保つため、
単一型と mixed の合流、null の有無の違いは従来どおり `E-LOWER-COMMON-FIELD`）。Java の enum 定数は Java の識別子に
使えない文字（`😀` など）だけを `U<16進>_` に置き換え、JSON の値は `@SourceName` で IR の名前に戻す。固定 fixture の
`common-fields` の 5（Nested）・9（SharedMixedFields）で、受理・AST の span・共通 field の投影・enum の出現区間を
既定と各最適化モードで照合し、両生成 consumer の typed evaluator（共通 field の accessor）の結果と、空入力・途中で
切れた入力・末尾 CRLF・別の文字の入力の拒否を比べる。Java で `😀` の enum 名が loader で拒否されていた
MixedFields・DottedMixedFields の既知差も消えた。schema の形は変えず、`CommonField` の説明に契約を書き足した。
既存の IR golden・frozen IR の commonField は直接の record だけなので変わらない。

### N1 の nested capture

[#172](https://github.com/opaopa6969/ubnfc/issues/172) で `@nestedCaptures` の拒否（D-085）を外し、text / i32 の葉と
optional / list の container を両 backend に実装した（D-135）。capture の `valueType` に container 全体を持ち、
境界の式が成功したときに境界を記録して、mapper はその木から `Option<Vec<String>>` / `Optional<List<String>>` などを作る。
公開の結果に境界の木を足し、driver は Classic の `boundary` と同じ形で出す。固定 fixture の `typed-nested-captures` を
同梱し（manifest に sha256）、`typed_nested_captures_match_classic` で受理 14 文法の AST・capture・境界の木・値の形・
field の型を既定と各最適化モードで、失敗例（i32 の範囲外・小数・構文の失敗）の mapping 失敗の範囲と位置を、
不正文法 20 件と深さの境界 15 件の拒否（`E-NESTED-SHAPE`、規則全体の範囲、Classic の本文）を照合する。
値の形と cardinality・境界が食い違う IR は両 backend の IR 検証が拒否する。node / enum / mixed の葉、helper 越し、
区切り付き反復は #173、shared mapping と `@typeof` は #174 として、同じ code で位置付きに拒否する
（`parameterized-rules/nested-captures-through-instances` は helper 越しなので #173 の差として記録した）。

### N2 の nested capture の葉・区切り付き反復・alias

[#173](https://github.com/opaopa6969/ubnfc/issues/173) で、nested の葉に mapped node・enum・mixed（text・i32・node の和、
`NestedValue`）を足し、区切り付き反復と透過 alias（写像も注釈も無い 1 要素の helper）を通る境界を実装した（D-136）。
区切り付き反復は並び全体を list の境界、共有した item の式を item の境界にし、区切りは値に入れない。alias は
nested の経路上で展開し、展開した要素は参照の位置の group に包む（式 ID が helper の式と重ならない）。mixed の葉は、
選択の候補の成功を種類つきの印（Rust は `Event::Nest`、Java は `Session.nest` の局所出現）で記録して葉の種類を決める。
固定 fixture の `nested-mapped-leaves`・`nested-mixed-values`・`nested-separated-captures`・`nested-alias-captures` を同梱し
（manifest に sha256）、`nested_leaves_match_classic` で受理例の AST・capture・leaves・値の形・field の型、mixed の値の組と
根の範囲、失敗例、不正文法と深さの境界を両生成 consumer で照合する。残る差は見出しと理由を表（`NESTED_LEAVES_DEFERRED`）に
固定した。D-132（enum の JSON の値）、D-074（mapped node の数値 field）、D-136（scalar は flat と同じ field、dotted な
mapping 名の type、Classic の text 上限）である（#174 の shared mapping・`@typeof` の 3 件は N3 で解消）。生成された区切り（custom `ADAPTER`）は Classic と同じ
provider を test から足して照合する。helper 越しの nested（`parameterized-rules/nested-captures-through-instances`）は Classic と同じになったので、
`differences.json` から外した。

### N3 の nested の共有 mapping・`@typeof`

[#174](https://github.com/opaopa6969/ubnfc/issues/174) で、同じ mapping を共有する nested の寄与規則の形の一致と、
nested の `@typeof` を実装した（D-145）。共有は各 field の出現の数・値の形・葉の写像名を Classic と同じ本文で比べる。
`@typeof` は IR の `comparisonKind: nestedOuterType` で、外側の意味型（`Optional` / `List`、葉の型）を浅く比べ、空の
container も比べる。mapping params に無い private capture も比べ、公開 field の後に束縛して境界の木を公開する。
固定 fixture の `nested-shared-fields`・`nested-typeof` を同梱し（manifest に sha256）、`nested_shared_and_typeof_match_classic`
で受理例の AST・leaves・mapping 失敗の本文と範囲、不正文法の拒否を両生成 consumer で照合する。残る差は見出しと理由を表
（`NESTED_SHARED_DEFERRED`）に固定した。D-132（enum の JSON の値）、D-074（mapped node の数値 field）、D-136（scalar は flat と
同じ field、mixed の JSON、dotted な mapping 名の type）である。family の共通 nested field の型が不一致のときは、Classic が portability で
`P-COMMONFIELD` として報告する lower 診断 `E-COMMONFIELD-MISMATCH` の本文と規則の CP 範囲を照合する。
`nested_leaves_match_classic` に残っていた #174 の 3 件（`AliasTypeof`・`nested-mixed-values/shared`・`SeparatedShared`）は
Classic と同じになったので、表から外した。

### N4 の nested capture と evaluator

[#175](https://github.com/opaopa6969/ubnfc/issues/175) で、nested の capture と既存の evaluator の合成を照合した（D-146）。
manual callback（`@eval` の無い写像）は nested の field を再帰型のまま受け、nested の所有規則でない規則の auto の種別は
flat の契約のまま生成する。nested の所有規則への `@eval` は Classic と同じく拒否する（#172 から）。生成器は変えていない。
固定 fixture の `nested-auto-eval`（README と Classic の probe を含む）を同梱し（manifest に sha256）、
`nested_auto_eval_matches_classic` で `LiteralLeaf`・`PassthroughLeaf` の値・callback の順・CP 範囲・失敗の範囲を、
memo off/on × 診断 3 構成と、保持した AST の再評価で両生成 consumer の typed evaluator により比べる。ubnfc の evaluator は
Classic の `convertValue` の hook と preferred の選択を持たない（D-146 の意図的な差）ので、probe が同じ観測を作る。

### G2 の `@skip` と空 capture の照合

[#234](https://github.com/opaopa6969/ubnfc/issues/234) で、T0 が記録した `skip-mapping` と `capture-equality` の差を
両生成器で揃えた（D-156）。`@skip` の規則が担う候補は一致範囲の字句を値にし、その規則の宣言・照合は残し、写像を
`@skip` に隠された入口は mapping 失敗になる。同一規則の値の照合は空の capture も比べる。共通 8 件と Rust だけの 1 件を
差の表から外した。写像の無い文法の AST なしの成功（`capture-equality/NoAst`）だけは、D-028・D-115 の契約として残す意図的な差。
### G4 の回復の同期と Rust / Java の観測の残差

[#236](https://github.com/opaopa6969/ubnfc/issues/236)（D-158）で、`@recovery(sync=…)` を Classic と同じカンマ区切りの一覧として
読み、同じ位置で複数一致したら最長の文字列で同期する。`recovery/LongestSyncToken` の 2 件と `recovery/EmptySyncDefault` の
2 件（rust・java）は Classic と同じ結果になり、`differences.json` から外した。空の同期文字列は front が `;` にするので、
Java の IR reader が拒否する形（#93 の残り）は生成されない。

差分 fuzz（`crates/ubnfc-fuzz/tests/campaign.rs`）の `KNOWN` に残っていた 2 件も直して、登録の仕組みごと外した。
A-7 は、全入力解析に失敗した Rust が prefix の出現を `captures` に返していた差で、Java に揃えて空にする。
A-6 の残りは、引用符の builtin token が先頭で失敗したときに Java だけが内部名 `SingleQuoted` を最遠候補に足していた差で、
両 backend を Classic の表示 `'''` に揃えた。`EMPTY` が入力の終わりで Java だけに足していた `ANY` も、Classic の
`WildCardCharacterParser` に揃えた。

## 子 issue と推奨順

全35件を #158 の子 issue として作成した。段階1ではこれらを閉じず、実装段階で1件ずつ完了させる。

| 記号 | 子 issue（1 PR） | 先に merge | 規模 |
|---|---|---|---|
| T0 | [#159 Classic差分テストを両backendの通常CIへ接続する](https://github.com/opaopa6969/ubnfc/issues/159) | なし | M |
| T1 | [#160 引数付き規則の衝突・上限・拒否診断をClassicに揃える](https://github.com/opaopa6969/ubnfc/issues/160) | #159（T0） | M |
| T2 | [#161 Simple注釈の警告・plain-form・strict診断をClassicに揃える](https://github.com/opaopa6969/ubnfc/issues/161) | #159（T0） | S |
| T3 | [#162 IRのゼロ反復・数値capture契約metadataを現実装へ合わせる](https://github.com/opaopa6969/ubnfc/issues/162) | #159（T0） | S |
| A1 | [#163 版付きADAPTERとtoken契約・feature検査を実装する](https://github.com/opaopa6969/ubnfc/issues/163) | #159（T0）、#162（T3） | M |
| A2 | [#164 ADAPTERのimmutable bindingsと返却source契約を揃える](https://github.com/opaopa6969/ubnfc/issues/164) | #163（A1） | M |
| O1 | [#165 一般owned captureとscope・replayを両backendに実装する](https://github.com/opaopa6969/ubnfc/issues/165) | #159（T0）、#162（T3） | M |
| O2 | [#166 owned captureの投影・生成sourceとfield境界を揃える](https://github.com/opaopa6969/ubnfc/issues/166) | #165（O1）、#164（A2） | M |
| O3 | [#167 値渡し引数の静的検査とowned captureへの脱糖を完成する](https://github.com/opaopa6969/ubnfc/issues/167) | #165（O1）、#160（T1） | S |
| C1 | [#168 COMMIT・LABELのraised failureを両backendへ通す](https://github.com/opaopa6969/ubnfc/issues/168) | #159（T0）、#162（T3） | M |
| C2 | [#169 CATCHのlabel選択とrollbackを実装する](https://github.com/opaopa6969/ubnfc/issues/169) | #168（C1） | S |
| C3 | [#170 autoCommitの挿入とlint・診断をClassicに揃える](https://github.com/opaopa6969/ubnfc/issues/170) | #169（C2）、#160（T1）、#161（T2） | M |
| U1 | [#171 unique-longest choiceと曖昧性診断を実装する](https://github.com/opaopa6969/ubnfc/issues/171) | #168（C1） | M |
| N1 | [#172 nested captureの再帰container型と境界を実装する](https://github.com/opaopa6969/ubnfc/issues/172) | #159（T0）、#162（T3）、#161（T2） | M |
| N2 | [#173 nested captureのnode・enum・mixed・separated・aliasを実装する](https://github.com/opaopa6969/ubnfc/issues/173) | #172（N1） | M |
| N3 | [#174 nested shared mapping・commonField・typeofを実装する](https://github.com/opaopa6969/ubnfc/issues/174) | #173（N2）、#192（F3） | M |
| N4 | [#175 nested captureのauto・manual evaluator型を揃える](https://github.com/opaopa6969/ubnfc/issues/175) | #174（N3） | S |
| L1 | [#176 token streamのprofileとDIRECT・TRIVIA_CACHE・LAZYを実装する](https://github.com/opaopa6969/ubnfc/issues/176) | #159（T0）、#162（T3） | M |
| L2 | [#177 token streamのEAGERとlossless lexemes公開を実装する](https://github.com/opaopa6969/ubnfc/issues/177) | #176（L1） | S |
| L3 | [#178 lexicalContextのgoal切替と復元を実装する](https://github.com/opaopa6969/ubnfc/issues/178) | #177（L2） | M |
| P1 | [#179 汎用predicateのcallbackとentry診断を実装する](https://github.com/opaopa6969/ubnfc/issues/179) | #164（A2）、#166（O2） | M |
| P2 | [#180 namePredicateと版付き名前snapshotを実装する](https://github.com/opaopa6969/ubnfc/issues/180) | #164（A2） | M |
| K1 | [#181 Classicのbuiltin言語packageを固定artifactとして読めるようにする](https://github.com/opaopa6969/ubnfc/issues/181) | #159（T0） | S |
| K2 | [#182 package読取りの検証・診断・上限をClassicに揃える](https://github.com/opaopa6969/ubnfc/issues/182) | #159（T0） | M |
| E1 | [#183 embedded宣言とbounded子文法providerを実装する](https://github.com/opaopa6969/ubnfc/issues/183) | #164（A2）、#181（K1） | M |
| E2 | [#184 ADAPTER経由のshared-input子文法呼出しを実装する](https://github.com/opaopa6969/ubnfc/issues/184) | #183（E1）、#169（C2） | M |
| S1 | [#185 semantic rules JSONのloaderと文法inventoryを追加する](https://github.com/opaopa6969/ubnfc/issues/185) | #159（T0） | M |
| S2a | [#186 semantic rulesのscope・type・fieldモデルを実装する](https://github.com/opaopa6969/ubnfc/issues/186) | #185（S1） | M |
| S2b | [#187 semantic rulesのsymbol・signature・callと意味診断を実装する](https://github.com/opaopa6969/ubnfc/issues/187) | #186（S2a） | M |
| S3 | [#188 semantic rulesの期待型・補完・edit照会を実装する](https://github.com/opaopa6969/ubnfc/issues/188) | #187（S2b） | M |
| R1 | [#189 preferred ASTの候補snapshotと再選択APIを追加する](https://github.com/opaopa6969/ubnfc/issues/189) | #159（T0）、#174（N3）、#190（F1）、#191（F2）、#192（F3） | M |
| F1 | [#190 結合演算子の非捕捉literal区切りをIRへ落とす](https://github.com/opaopa6969/ubnfc/issues/190) | #159（T0）、#162（T3）、#176（L1） | M |
| F2 | [#191 結合演算子のOptional・Repeat区切りをIRへ落とす](https://github.com/opaopa6969/ubnfc/issues/191) | #190（F1） | M |
| F3 | [#192 flat commonFieldの入れ子family・mixed共有型を揃える](https://github.com/opaopa6969/ubnfc/issues/192) | #159（T0）、#162（T3） | M |
| T4 | [#193 不正文法の診断をIR内部エラーからClassicの位置付き拒否へ揃える](https://github.com/opaopa6969/ubnfc/issues/193) | #159（T0） | M |

推奨は **T0 → T3 → T1/T2/T4** で比較とIR契約を固め、次に **O1 → O3、C1 → C2 → C3、A1 → A2** を優先する。
これで既知の拒否と診断差を先に減らせる。残りは次の列として設計・レビューを並行できる。
実装PRのmergeは1本ずつ行い、次の実装ブランチは最新masterから切る。

| 並行検討できる列 | 順序 | 合流点・注意 |
|---|---|---|
| 文法検査 | T1、T2、T4、K1、K2 | front/schemaを触るPRの統合順は調整。K1とK2は独立 |
| 状態・失敗 | O1 → O3、C1 → C2 → C3、C1 → U1 | O3はT1、C3はT1/T2にも依存。memoの安全性を共同レビュー |
| adapter・述語 | A1 → A2 → O2 → P1、A2 → P2 | O2はO1にも依存。sourceの返却契約を二重実装しない |
| AST | N1 → N2 → N3 → N4、F3 → N3 | 再帰shapeとflat commonFieldを区別。N3はF3の合流後 |
| 字句・演算子 | L1 → L2 → L3、L1 → F1 → F2 | F1のtoken profile fixtureにはL1が必要 |
| 候補snapshot | N3/F1/F2/F3 → R1 | 元のcall-site/型/区切りを揃えた後に候補順位を固定 |
| 言語合成 | A2/K1 → E1 → E2 | E2はC2にも依存し、raised boundaryを固定 |
| 意味規則 | S1 → S2a → S2b → S3 | JSON loader・意味モデル・queryの3層。S2の実装量を2 PRに分けた |

この依存グラフは上表の `先に merge` を正本とする。共通前提T0/T3は列の説明で省略している。
作成時の範囲・元fixture・拒否解除対象は [子issue一覧の機械可読版](evidence/2026-12-06-classic-parity/children.json) にも保存した。
