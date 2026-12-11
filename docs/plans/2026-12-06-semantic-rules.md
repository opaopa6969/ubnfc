# 意味規則の実装準備（#185〜#188）

## 前提と順序

#158 の依存表を正本とする。共通前提 #159・#162 が閉じてから最新 origin/master を取り込み、#185、#186、#187、#188 を一件ずつ実装・merge する。本書は前提待機中の設計メモであり、実装完了や受け入れ条件の達成を示さない。

## 固定する仕様

Classic は scripts/external-pins.env の d3ea73e8cfa440df8bdbb70abb29e06259435ba2。scripts/fetch-external-fixtures.sh で取得し、spec-corpus/semantic-rules/{model.ubnf,rules.json,schema-cases.json,cases.json} と docs/declarative-semantics.md を参照する。比較基盤は #159 merge 後に確認し、元 path・完全 SHA・raw hash を記録する。

- schema v1、profile portableNominal/1。文法とは別の JSON 入力とする。
- inventory は文法名と規則別 capture/field 集合。Classic の契約はその完全一致であり、文法本文の hash と同義ではない。生成クラス名の変更で selector を失効させない。
- field selector は mapping field と同名 capture の両方を要求する。
- loader は code/path、実行診断は code/URI/version/CP span/rule id を比較する。未知キー、重複キー、BOM、不正 scalar、末尾入力、数値 overflow、深さ・個数・文字列上限を守る。
- selector の検査順と依存順は Classic に合わせる。特に ordered-errors は types.kind を先に返す。
- 実行層は scope → type/field → symbol/signature/expression/reference → call。dependsOn で逆転できない。
- FAILED では model/call site を返さない。照会は URI/version、CP cursor、引数境界、prefix と原文の一致を検証する。

## 実装の境界

#185 は検証済み SemanticProgram と inventory、loader 診断の比較、および固定文法の両生成 parser 実行まで。既存文法 IR を変更せず実装できるかをまず検証する。Rust は既存 serde/serde_json、Java は既存 JSON reader を利用する場合でも意味規則固有の上限・数値・scalar 契約を別途確認する。文法 inventory は最適化によって消える元の capture を失わない段階で抽出する。

#186 は原文 CP span と capture を持つ共通 occurrence 入力を定義し、両生成 parser の occurrence/capture 情報から接続する。scope/type/field と nominal 型関係を実装し、残る emit は明示拒否する。既存 scope/catalog は別契約として維持する。

#186 の結果（D-151）: 共通の入力は生成 parser の editor CST（Classic の EditorCst と同じ正準 JSON）にし、engine は生成物ではなく `ubnfc_front::semantic_rules` と Java の `org.unlaxer.ubnfc.java.semantic` に置いた。文法 IR は変更していない。#187 の結果（D-152）: 全 emit を実行し、未実装の emit の拒否（`UNSUPPORTED_EMIT`）を外した。#188 の結果（D-153）: 照会と、照会の cache・複数文書の索引を両言語に置いた。

#187 は symbol/signature/call/expression/reference と意味診断、after/scopeStart の可視性、依存順を追加する。#188 は期待型・候補順・prefix 置換 edit を追加する。LSP transport と IDE UI は対象に含めない。

## 検証と統合

Cargo workspace と Maven 通常テストから同じ固定 fixture を実行する。loader の拒否と parser の構文・AST・診断を区別し、未実装を成功や skip に数えない。空入力、CRLF、補助面文字、失敗、回復、最適化切替を対象の契約に応じて比較する。

この列は新しい別入力/API のため D-085 の構文拒否解除は該当なし。他機能の拒否を外さない。D 表と棚卸しの該当行を各 PR で更新する。新 D 番号は merge 直前の master の最大値より大きい番号にする。IR を変更する必要が生じた場合は両 loader/schema/RequiredFeature と golden/frozen を同時に整合させる。
