# 字句・演算子・候補 snapshot 再開記録

- 2026-12-07、origin/master `7a0dce56bad680b44edf7af480cbc17978eae34b` から再開。
- #176、#177、#178、#190、#191、#189 は全件 OPEN。対象の open PR はなし。
- 前任の uc-l.Bkng/repo と uc-lc2.CKFj/repo は作業ツリーが clean。origin/banto/uc-l の先端は前提待機の文書のみ。
- #158 コメントの依存表を確認。#176 から実装し、順次両 backend の Classic 差分を検証する。
- #189 は #174、#190、#191、#192 の close を確認してから着手する。
- ビルドは環境設定済みの CARGO_TARGET_DIR のみを使い、merge ごとに削除する。

## #176 作業中

- Classic pin の token-stream/corpus.json・invalid.json・文書を同梱し、manifest の references に元の SHA-256 を登録。
- front に tokenStream profile の設定・版・token・trivia・rule 注釈の拒否を追加。12 件の元 invalid fixture の code と token-stream 診断の本文・位置の存在をテスト。
- `RUSTUP_TOOLCHAIN=stable cargo test -p ubnfc-front --lib --quiet`: 17 passed。
- `RUSTUP_TOOLCHAIN=stable cargo test -p ubnfc-front --test token_stream -- --nocapture`: 2 passed。
- 未完了: IR inventory、DIRECT/TRIVIA_CACHE/LAZY の生成 API と実行、両 backend の差分、通常 CI、D 表。現時点では #176 の完了条件を満たさない。

## #176 生成 parser の検証途中

- semantics.lexing と tokenStream RequiredFeature、trivia policy の profile を追加し、Rust/Java の reader・validator・生成器を更新。
- DIRECT/TRIVIA_CACHE/TOKENS_LAZY の選択、literal 優先・token 宣言順の最長一致、EOF/EMPTY、単一引用符 literal の AST 投影を追加。
- 元 corpus の18文法（lexicalContext 合成1文法は #178 の範囲）で、両 backend の受理・AST・失敗 farthest・明示カーソルが一致。
- Rust は memo-off/plain/ll1/scan を加えた比較と capture CP span も成功。Java の拡張比較は通常 Maven test で続けて確認する。
- selfhost の生成ソース再生成と固定点2テスト成功。P4 frozen IR から生成ソースを再生成済み。
- front 全体は ir_schema の省略既定値比較以外成功。新しい省略可能な lexing/tokenStream の canonical 化と新定義列挙を追加し再実行中。
- 残り: 通常 workspace/Maven test、profile の境界追加確認、D表・報告更新、最新master統合、PR/CI/merge。

## #176 空 literal と診断整合

- Rust の empty-literal token profile 差分7文法が成功。Java は empty IR transaction 検査の不整合を修正し再検証中。
- Java の token-stream 本体18文法も最適化5通り・字句mode3通りで成功。front ir_schema の省略既定値検査も成功。
- 全 workspace テストを実行中。途中で Java ソースを更新したため stale jar による fuzz 2件失敗があり、最終ソースで再実行が必要。
- 空 literal の #176 差分記録を除去し、D-137 を仮採番。merge直前に最新masterの番号を確認する。

- Java の空 literal 7文法も成功。profile の連接候補を bare terminal から作り、Classic Java の期待候補に整合。nullable whitespace の本文も固定版に一致。通常 Maven test 開始。

- LAZY は先頭から token/trivia/error 境界を順に確定し、途中位置を新たな token 始端としないよう補強。両backendのcacheを解析ごとに保持。Rustの18文法×3字句mode×5設定は再度成功。Java再検証中。
- 編集前の通常workspace/Maven試験を停止し、最終ソース固定後に再実行する。PR #217 作成済み、CIは待機中。

- 通常 Maven の11,918試験は ClassicParityTest（1,052秒）を含み、Empty.delegate の既存手書きIR拒否3件以外が成功。none/delegateを両backendで受理する互換修正を追加し、FeatureTest成功、ReviewRegressionTestを再確認中。
- token profile を持つライブラリの同梱が通常入口の診断を変えない回帰テストは両backend成功。

- CI run 47783215815 は wasm32成功、nativeはClassicParityTestの20分timeoutのみで失敗。手元の同じ比較は1,052秒で成功しており、初回build分を含む40分へ調整。空literal7文法の単独重複テストを削除したが、通常classic_parityで同じobserve比較を継続する。timeout時にも子のログを返す。

## 22:10 JST — #176 merge、#177 実装

- #176 は PR #217、merge SHA `13e5c793525afea2e15d5c9a3a800d2da62ab9cb`。native/wasm32 CI 成功と issue closed を確認し、指定 target を削除した。
- 最新 master から作り直した `banto/uc-lc3` で #177 を実装。EAGER、任意の lossless lexemes/text/source 公開、trivia 公開切替を両 backend に追加した。
- 標準 package の名前付き空白は token stream の rawSettings に名前を保持する。実行 policy と既存通常文法の正規化は維持する。
- Rust の18文法×4モード×trivia公開有無×6設定の比較、Java 公開 API（原文・CP span・孤立 surrogate）、IR schema、selfhost 固定点が成功。Java の拡張 fixture 比較と通常 Cargo/Maven 全体は実行中。
- D-141 は暫定番号。merge 直前に最新 master と衝突を確認する。残りは #177 → #178 → #190 → #191 → #189。

## 22:34 JST — #177 公開 API と比較試験の補強

- PR #219 を作成。18文法×4字句モード×trivia公開有無×6設定の固定 Classic 比較は Rust/Java とも成功した。同じ要求を文法ごとにまとめ、設定を跨ぐ session の独立性も検査する。
- Java の孤立 surrogate 診断全文を固定 Classic に合わせ、公開 API 試験と package が成功。
- 通常 workspace 試験で見つかった生成 Rust の別 crate 埋め込み時の可視性を修正し、fuzz scanner 8件が成功。profile がない生成コードの lint も修正した。
- 古い全体試験と CI は停止し、修正後の通常 Maven と生成コード試験を実行中。最新ソースで workspace と CI を通してから merge する。
