# 最適化の意味同値と計数範囲（#107）

`fixtures/driver-parity/optimization.{ubnf,ir.json,json}` を Java の
`OptimizationParityTest` と Rust の `optimization_parity` が共有する。
受理、consumed / matched（code point）、最遠診断の位置と候補、scope の宣言・参照・
診断、canonical AST は全組合せで同じ期待値を満たす。主診断の言語別 oracle は
D-112 のまま保ち、各言語内では主位置・候補・経路も含む診断全体を比較する。

fixture は共有接頭辞の採用候補への付け替え、失敗候補の scope 効果の rollback、
未定義参照、補助面文字、AST 用と未使用の capture を含む。AST と出現表の有無、
診断を初回から要求する場合と失敗時に再解析する場合をそれぞれ実行する。
Rust はすべての結果フィールドから Statistics だけを除いて比較し、Java は scope の
全イベントと capture の採用順・規則完了順の投影も比較する。

## 言語固有のスイッチ

| Java の内部スイッチ | Rust の入口 | 判断 |
|---|---|---|
| `Session.predict` / `ubnfc.predict` | `ParseOptions.predict` | 保守的な候補除外。参照経路との意味同値を要求する |
| `Session.exclusive` / `ubnfc.exclusive` | 独立した公開スイッチなし | 排他性の証明を利用する内部の分岐。Java 固有の切替を維持する |
| `Session.factoring` / `ubnfc.factor` | `ParseOptions.factor` | Java は診断なし・lexical trace なしで適用する。Rust の診断あり経路も含め、意味は共通 |
| `Session.plainMatch` / `ubnfc.plainmatch` | 独立した公開スイッチなし | scope 効果のない認識専用経路で成功値を共有する。既存 `PlainMatchEquivalenceTest` も CI で実行する |
| `Session.astBypass` / `ubnfc.astwrap` | 独立した公開スイッチなし | AST / scope が読まない capture の包みを省く。出現を要求した場合は省略しない |
| 対応する公開オプションなし | 独立した公開スイッチなし（`ParseOptions.occurrences` を求めると全 event を記録する） | AST / scope が読まない event を省く（D-181）。Java の `astBypass` に当たる。`event_demand` の試験が両方の結果を比べる |
| `ParseOptions.memo` | `ParseOptions.memo` | IR の安全性と省略証明に従う。オンでもすべての式をキャッシュする意味ではない |
| 対応する公開オプションなし | `lexical_cache` | 既定オフの、入力位置ごとの終端照合キャッシュ。オン／オフで意味は変わらない |
| 対応する公開オプションなし | `reuse_buffers` | 同一 thread の容量付き buffer を再利用する。前の入力・効果・memo・計数を次の解析へ持ち越さない |

Java の内部スイッチを両 backend の共通 API にはしない。最適化を無効にする入口は
比較・計測のために保持する。bulk scan / LL(1) と direct AST の契約はそれぞれ
A11 / A10 / A12 の対象であり、この fixture の測定では bulk scan と LL(1) を切る。

Java の `Capture.ruleCompletionOrder` は規則完了を結ぶ内部 ID であり、失敗候補の
評価や memo によって数値に隙間が生じる。公開される capture の規則完了順への投影は
同じでなければならない。テストは memo オン／オフで生の ID が異なることと、
その ID で並べた capture の投影が同じであることを明示的に検証する。

## Rust Statistics

Statistics は Rust 固有の実装計測 API として維持し、Java の ParseResult に対応する
計数を追加しない。最適化の組合せで値が変わることを許容し、言語間の同値判定から外す。
値は返却した解析 attempt の範囲であり、診断用の再解析や stack 再試行の前の attempt
を合算しない。buffer pool の寿命とも独立する。

| フィールド | 計数範囲 |
|---|---|
| `rule_evaluations` | 深さ上限の検査を通過した規則入口の実行。投機的な候補も含む |
| `memo_hits` | memo の結果を再生した回数 |
| `memo_entries` | 返却 attempt の終了時に memo 表が保持する entry 数 |
| `memo_max_probe` | memo 表と trivia cache の probe 長の最大値。entry 数や hit 数とは別 |
| `recipes` | 終了時の event arena の長さから sentinel 1 件を除いた値。採用された AST node 数ではない。出現表を求めない解析は読む側のいない event を記録しないので、`occurrences` の有無で変わる（D-181） |
| `ast_nodes` | mapping が作った typed AST node 数。所有 AST と arena の表現で二重計数しない |
| `lexical_runs` | combined DFA を実行した回数（位置キャッシュの miss） |
| `lexical_probes` | 位置キャッシュによる終端照合要求数（hit と miss） |
| `trivia_skip_hits` / `trivia_skip_misses` | 診断なしの trivia スキップ表を参照した hit / miss |

fixture では memo オフの hit / entry が 0、lexical cache オフの run / probe が 0、
オンでは実際に memo hit と lexical run が発生することを検証する。factor により
規則評価回数が減っても意味は変わらない。同じ thread で別の入力を挟んだ再解析でも
計数を累積せず、診断なしで失敗した場合の計数は診断ありで直接解析した場合と一致する。
資源上限の予算消費は実行量に依存するため、最適化別の上限到達回数を共通定数にはしない。
