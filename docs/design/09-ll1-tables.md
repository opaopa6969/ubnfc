# LL(1) で選択を確定できる領域の認識

issue [#2](https://github.com/opaopa6969/ubnfc/issues/2)、D-091。
[#307](https://github.com/opaopa6969/ubnfc/issues/307) で、表を実行時に解釈するのをやめ、
生成器が状態ごとの関数を出すようにした。IR の表（`plan.ll1`）と判定の条件は変わらない。
D-023 の診断用再解析、D-058 / D-064 の memo 判定、D-072 の一括走査を前提とする。
実測と適用率は [計測報告](../reports/2026-11-01-ll1-tables.md) に記録する。

## 判定する領域

`analysis/ll1.rs` が、通過する全節点を同じ認識機械で実行できる閉領域を求める。
まず局所条件を判定し、未対応の依存先を持つ式を落とす最大不動点を計算する。
右再帰は許す。左再帰の検査は既存の解析で済ませ、左再帰を正規化した規則と
operator 計画を持つ規則は除く。候補順・式 ID・意味論の本体は変更しない。

| 構造 | 条件と実行 |
|---|---|
| Seq / Group | 全要素が領域内。要素の関数を順に呼ぶ |
| Choice | longest 以外。全候補が非 nullable、EOF を開始条件に持たず、FIRST の必要条件の上界が互いに素 |
| Optional | 子が領域内。子が途中で失敗しても入口位置へ巻き戻して成功する |
| Repeat | 終端子なし、本体が非 nullable かつ最小消費量 > 0、max ≠ 0。min/max と各試行の入口位置を保持する |
| RuleRef | 参照先も領域内。規則本体の関数を呼ぶ。段数に上限がある |
| Literal | case-sensitive。語境界は従来と同じ `identifier_byte_at` で判定する |
| 単一 code point token / Any | CharRange / Negation / 列挙した builtin。既存 Facts の正確な集合を使う |
| EOF | byte 位置が入力長と一致することを検査する |

trivia 挿入境界、scope 効果、recovery の所有規則・適用位置、Extern、regex、UNTIL、
code fence、lookahead、反転、MatchOnly / CalleeDefault の子 mode、Empty は含めない。
Empty は「消費しないが matched を進める」ため、通常の空文字列と同一視しない。

mapping と capture の構造は認識表に入れられる。ただし今回の Rust 実行は、
**文法全体に scope / recovery がなく、AST・arena AST・出現表・lexical を要求しない場合**に限る。
これらの条件では元の `event()` も事象を記録しない。scope のある P4 は静的解析の結果を載せるが、
実行しない。効果を持つ親が子孫の事象を読む可能性まで局所的に証明する変更は今回に含めない。

判定する LL(1) 性は Choice の候補決定に関するものである。Optional / Repeat の
FIRST/FOLLOW 排他を新しい意味論として要求せず、PEG の局所巻戻しを維持する。
例えば JSON の `{ Ws ',' Ws Member }` は末尾空白を読んでから comma 不在で戻り得る。
この巻戻しまで消すと末尾空白の受理が変わるため、Optional / Repeat の関数が入口の位置を持って再現する。

## IR の表

任意キー `plan.ll1` を追加する。空なら省略する。既存キー、semantics、analysis、
requiredFeatures はそのまま保持する。各行は `exprId`、`root`、`operation` を持ち、
参照は同じ配列の 0 起点 index。配列順は既存の式配列順で決定的に生成する。

Choice は **状態 × code point の区間クラス → 次状態**の疎な表を持つ。
各行の区間集合はソート済みで、候補間で交わらない。例えば JSON の Value は
`{` / `[` / `"` / `-` と数字 / `t` / `f` / `n` でそれぞれ 1 候補へ遷移する。
Literal、Class、EOF は葉の命令、Sequence は続行列、Call は規則本体の状態を指す。
Optional と Repeat は局所失敗を受け止め、入口の位置から続ける。
再帰を含むため機械全体は有限状態 DFA ではなく、関数の呼出しを stack とする認識機械となる。

`root` は規則本体、または領域外の親に接する式を示す。Rust はその閉包に memo 対象が
1 つでもあれば使わない。D-058 の計画と memo 容量制限の発火位置を変えないためである。
単発の葉を関数にしても得は無いので、3 状態以上で Choice / Repeat を含む根だけを実行する。
backend は表を使う前に semantics から証明を再生成し、式 ID で命令と参照先を照合する。
保守的な部分表や状態配列の並べ替えも許し、既存の左再帰診断を優先する。破損した参照、クラス、
不適切な証明があれば関数を生成せず参照経路を使う。意味論を加工して古い計画が残った
既存の IR も受け付けるためであり、意味論そのものの検証と診断は従来どおりである。
旧 IR はこの再検証を必要としない。

## 生成する関数

| 状態 | 関数の中身 |
|---|---|
| Sequence | 要素の関数を順に呼ぶ。位置以外が返ったら、そのまま返す |
| Choice | 先頭の文字の `match`（Rust）か `if`（Java）。候補の先頭が ASCII だけなら 1 byte / 1 char で分かれる |
| Optional / Repeat | 子が不一致なら入口の位置から続ける。Repeat はループ |
| Call | 残りの段数を 1 減らし、規則本体の関数を呼ぶ |
| Literal / Class / EOF | 入力を直接比べる |
| 一括走査（D-072 / D-080）の根 | 既存の走査関数を呼ぶ。その先の状態には関数を作らない |

関数の番号は `semantics.expressions` の添字で、Rust は `l{i}(p[, d])`、Java は `ll{i}(t, p[, d])`。
式の順に出すので、表の並びが変わっても生成物は変わらない。`d` は残りの規則の段数で、
規則の呼出しに届かない状態は受け取らない。**規則の入口は、規則本体の式の関数 1 つ**（生成物に規則名の注釈を付ける）、
出口はその戻り値。木を組む処理（#305・#306）は、ここに足せる。

関数は Session を読むだけで、書き込まない。戻り値は次の 3 通り。

| 意味 | Rust | Java |
|---|---|---|
| 成功。終わりの位置 | `LL1_BAIL` 未満 | 0 以上 |
| 不一致 | `LL1_FAIL` | -1 |
| 位置 p では決められない（段数の上限など） | `LL1_BAIL \| p` | `-2 - p` |

段数の上限は 32。1 つの規則の中で関数が深く重なる文法では、重なりの合計が約 256 に収まるように、
生成時に上限を下げる。`max_depth` の残りが少なければ、それに従う。native / JVM stack の使用量はこれで抑える。

## 上限で止まったときの再開

止まった位置 p を Session の `ll1_resume`（Java は `ll1Resume`）に残し、参照経路が p へ進むまで関数を試さない。
以前は、内側の規則が入るたびに同じ範囲を試し直し、96 段の入れ子で参照経路の十数倍かかっていた。
いまは次の試行が必ず前の停止位置以後から始まるので、関数が読む量は入力の長さに比例する。

## Rust の実行と切替

`ParseOptions::ll1` は既定 true。false は既存の式評価へ戻す。
scan A/B の driver は LL(1) を外して比較する。関数は `options.scan = false` でも一括走査の関数を呼ぶので、
`scan: false` で `ll1` を切り替えると、走査も LL(1) も使わない参照経路との比較になる。

実行は `Session::<false>` の認識専用経路だけに置く。さらに invert がなく、
入口の consumed と matched が等しく、既存の資源失敗がないことを要求する。
成功した場合だけ Step を作り、consumed / matched をまとめて更新する。
Seq の entry flag と、Group / RuleRef が委譲する出口 flag も再現する。
同じ byte 位置に到達するだけでなく、後続の dual cursor の動作まで維持する。

入力不一致と上限到達では、入口から通常の式評価を実行する。Optional / Repeat の子の通常の失敗は関数の中で巻き戻す。
上限到達そのものを成功や資源エラーには変換しない。資源診断は既存経路が確定する。
通常経路の解析結果が失敗・部分消費・診断を要する場合は、D-023 の診断 session で再解析する。

## 観測同値の根拠

1. 葉は既存と同じ文字集合・UTF-8 幅・語境界・EOF 判定を使う。Empty など dual cursor を
   別々に動かす葉は除くため、領域内の成功状態は consumed = matched を維持する。
2. Choice の FIRST は必要条件の上界である。現在文字を含む候補が 1 つなら他候補は
   成功できず、0 個なら全候補が失敗する。nullable / EOF 候補を除くので隠れた空成功もない。
3. 列は順序を保つ。Optional / Repeat は失敗した試行の開始位置を復元する。
   Repeat は greedy な周回数と min/max を保つ。Call は同じ本体に入り、深さ上限は省略しない。
4. この実行条件で事象・scope・recovery・診断は記録されない。memo に作用する領域は除外する。
   途中失敗・資源上限では、再開の位置だけを残して参照経路へ戻す。
5. AST と出現表を要求した解析、診断 session は常に従来経路である。
   canonical JSON、AST、診断、corpus の観測はこの参照経路に一致する。
   操作計数 `statistics` は最適化により変わるため、同値比較では除外する。

同値の実行検証は生成 Rust のテストと差分 fuzz campaign の LL(1) on/off 比較が担う。

## Java の実行と切替

issue [#39](https://github.com/opaopa6969/ubnfc/issues/39)、D-105。Java の意味論から命令と参照を照合し、
FIRST の必要条件を計算し直す。Java の既存予測が候補を除外する場合も、対象が受理範囲を変えないことを確認する。
旧 IR や任意計画が未対応の IR は従来の式評価で扱う。

`ParseOptions.ll1` は、#307 から既定 true。`withLl1(false)` が比較用の参照経路。入口は consumed mode で、
反転なし、C=M、AST・lexical・出現表・診断の要求なしに限る。
Java の `char[]` 上で UTF-16 位置を持ち、文字クラスと語境界は code point 単位で判定する。
孤立 surrogate がクラス判定や選択に来た場合は Java の式評価へ戻る。
判定から外した候補が先頭文字で失敗するまでに入り得る規則数も数え、残りの段数が足りないときは
省略を行わない。このため関数の不一致は参照経路の失敗と一致し、読み直さずに失敗を返す（一括走査と同じ扱い）。
参照経路へ戻るのは、位置 p で決められないときだけ。rollback 解析は診断用の再解析を行わないため、関数を使わず到達位置を記録する。

表を解釈していたときの計測は [Java の計測報告](../reports/2026-11-20-java-ll1.md)、
関数にした後の計測は [#307 の報告](../reports/2027-01-02-ll1-functions.md) を参照。

## #104 の既定値と共通検証

**この節は #104 の時点の記録。** 既定値は #307 で改め、Java・Rust とも on にした。下の 96 段の遅さも解消した。

Java の API は既定 off、Rust の API は既定 on を維持する。生成 driver でキーが無い
通常要求は観測ありで表を起動しない。明示的な `options.ll1: true/false` は
観測を抑えた認識 A/B に入り、`options.scan: false` と併用して表だけを比較できる。
full の canonical AST は引き続き生成する。表が局所的な Optional / Repeat を巻き戻す
成功、不一致の再解析、明示 `maxDepth` と表の Call 上限をまたぐ入力、AST・診断・出現表を要求する
API を [共通 fixture](../../fixtures/driver-parity/ll1.json) で検証する。
最遠候補は共有する。主候補と Rust の規則経路は D-011 / D-014、深さ診断の表示は
D-070 に沿って言語別の期待値を固定する。

2026-12-05 に `c1555ae` の生成器から `ir/examples/json-v2.ir.json` の parser を生成し、
一括走査を有効にした認識専用 API で同一入力の on/off を計測した。最初の入力は
`{"x":[1,true,"😀"],"y":null}`、幅広はそれを 35,000 個含む配列、深い入力は
`0` を 96 個の配列で囲んだ UTF-8 JSON。改行を加えずに入力を作った。
Java は [JavaLl1Bench](../../benchmarks/java/JavaLl1Bench.java) を使い JDK 21.0.9、CPU 28、SerialGC、512 MiB heap、16 MiB stack で
各モードを別 JVM にし交互に 5 周。Rust は [family_ll1](../../benchmarks/src/family_ll1.rs) を stable 1.100.1 の release、
CPU 26 で交互に 7 周測った。AMD Ryzen 9 7950X の共有環境での中央値を示す。

| JSON 入力 | バイト数 | Java off → on（ms） | Rust off → on（ms） |
| --- | ---: | ---: | ---: |
| 小さいオブジェクト | 30 | 0.0174 → 0.00594 | 0.00214 → 0.00195 |
| 幅広の配列 | 1,085,001 | 27.88 → 19.51 | 30.99 → 28.25 |
| 96 段の入れ子 | 193 | 0.0267 → 0.1477 | 0.0123 → 0.1546 |

96 段では表の Call 上限を越え、参照経路へ戻る試行が重なる。Java のスレッド割当は
この入力で約 4.5 kB から約 513 kB に増えた。浅い入力では双方に改善があるため、
既存利用者の API 既定を変更せず、表を使うかどうかを切り替えられる契約を維持する。
