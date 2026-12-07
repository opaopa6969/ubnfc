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
