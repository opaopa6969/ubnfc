# uc-a 調査メモ（2026-12-06）

実装開始条件は #159 と #162 の close。両方 OPEN を確認したため実装ブランチは未作成。
親 #158 コメントの依存表と children.json は対象列について一致。

## #163 の接続点と方針

- syntax は ADAPTER の id と version 原文を既に保持。resolve/mod.rs が全件拒否し、resolve/tokens.rs が仮の Extern へ分類している。専用の解決済み Adapter 型を設け、Extern の意味を変えない。
- Classic の rust/unlaxer-generator/src/adapters.rs が宣言・参照・contract・feature 検査の根拠。adapter 診断は code、UTF-16 subject の順、contract は code の安定順、feature は宣言順。生成時優先順位と位置付き表示順は別に検証する。
- registry は (id, version) で引く。4 組込みは tinyexpression.string/code-start/code-end/long-code-block の版 1。custom の java/rust は検証済みの host binding として保持する。
- lower/tokens.rs と IR TokenSpec に専用 Adapter 契約を追加する方向。RequiredFeature、schema、Rust references/validator、Java reader/validator、両 emitter を同時に変える。
- custom adapter を純粋と推定しない。memo/LL1/predict/scan の適用条件を確認する。context は CP 単位の source/remaining/position/matchedPosition。bindings と非入力 source は #164 で拡張する。
- builtins は tiny-string-token/tiny-code-fence の固定 oracle、custom は token-adapters/runtime.json の prefix/rollback/optional/alias trivia/repeat を両生成 consumer で照合する。
- diagnostics.json は46文法、generate-order.json は5文法。feature-diagnostics/cases.json の未知/重複/版/診断順を合わせる。未対応複合 case を成功と数えない。
- 追加機能を使わない golden は可能な限り不変。#162 の merge 後の version/const を正本とする。

## 後続

#164 → #180 → #166（#165 待ち）→ #179 → #183（#181 待ち）→ #184（#169 待ち）。
待機中は依存のない対象を先に扱えるが、各実装 PR を merge してから次のブランチを作る。

## 環境

scripts/fetch-external-fixtures.sh で $BANTO_WORK/external に取得済み。
Classic d3ea73e8cfa440df8bdbb70abb29e06259435ba2、TinyExpression c736c2c66e4569ebc5e22f1f0c5125a045679d35。
RUSTUP_TOOLCHAIN=stable と、作業場所の CARGO_TARGET_DIR を検証時に使用する。

## 待機中の追加確認

- 現行コードの `mvn -q -DskipTests package` は成功。
- `mvn -q test` は20 suite、11,916 test、failure/error/skip 0。
- `RUSTUP_TOOLCHAIN=stable cargo test --workspace --no-fail-fast` は実行中。両 backend の driver 診断・回復、scope/capture/context、mapping 失敗、LL(1) fallback、左再帰、text group capture は成功を確認。全体の成功は終了コード確認後に記録する。
- #164 の bindings は string → ordered list<string> の所有 snapshot。順序・重複・空文字を保持し、retry でも同じ snapshot を使う。
- choice が返す source と親の sequence が収集した source は異なり得る。入力 span だけでは owned capture/predicate の契約を表せない。
- #180 の UNKNOWN、欠落、版不一致等は候補 rollback で消えない entry 失敗。別種の既知名だけを通常失敗にする。
- #183 は bounded 本文の全消費、#184 は同じ原文の現在 CP から prefix 呼出し。identity registry を共有しても呼出し API と状態境界は分ける。

## #159 の接続予定（PR #195 の読取り）

PR #195 は fixtures/classic/manifest.json に原本パスと SHA-256 を記録し、
crates/ubnfc-rust/tests/classic_parameterized.rs と support/classic_observations.rs を
Java の ClassicParityTest からも実行する構成。生成・コンパイルした両 consumer に
同じ観測要求を送る。#163 の fixture と専用 host consumer もこの共通検証方式へ接続する。
PR 公開時点の差分を読んだ設計メモであり、merge 後の最終コードを必ず再確認する。
09:10 の待機ループでも前提は未完了。実装は未着手。

## 基準検証の完了

`RUSTUP_TOOLCHAIN=stable cargo test --workspace --no-fail-fast` は終了コード0。
115 suite（doc-test を含む）の集計は659 passed、0 failed、0 ignored。
Maven package と通常 test の成功と合わせ、実装前の基準を確認できた。
09:24 時点で PR #195 の wasm32/native CI はともに SUCCESS、PR は OPEN。
この基準検証は対象7 issueの受け入れ条件を満たした証拠ではない。

## 前提の進捗（09:40 確認）

#159 は CLOSED。PR #195 の merge SHA は 2d841525a15d6dc7def5e29eabe7f52147f0b47b。
#162 は OPEN、PR #196 の CI・merge 待ち。PR の設計は IR v1 継続、
ゼロ反復の正準値を emptySuccessWithoutChildOrTerminator とし、旧値を reader で正準化する。
#163 はこの正準値と golden を維持し、専用 RequiredFeature で adapter の能力を表す方針。
