# 字句・演算子・候補 snapshot 再開記録

- 2026-12-07、origin/master `7a0dce56bad680b44edf7af480cbc17978eae34b` から再開。
- #176、#177、#178、#190、#191、#189 は全件 OPEN。対象の open PR はなし。
- 前任の uc-l.Bkng/repo と uc-lc2.CKFj/repo は作業ツリーが clean。origin/banto/uc-l の先端は前提待機の文書のみ。
- #158 コメントの依存表を確認。#176 から実装し、順次両 backend の Classic 差分を検証する。
- #189 は #174、#190、#191、#192 の close を確認してから着手する。
- ビルドは環境設定済みの CARGO_TARGET_DIR のみを使い、merge ごとに削除する。
