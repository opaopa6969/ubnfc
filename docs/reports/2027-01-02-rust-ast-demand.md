# Rust の typed AST: 読む側のいる event だけを記録する（#308）

2027-01-02。A は master の `f1b491fc`、B はこの変更。決定は [D-181](../design/03-design-v1.md)。

## 何を変えたか

| 重複していた仕事 | 変更 |
|---|---|
| 全 event をもう一度たどり、直下の capture の表を作る（`occurrences`） | record を組む規則が、自分の範囲だけを 1 回たどって集める（`rule_captures`）。公開の出現表を求めた解析だけが全体を走査する |
| 誰も読まない event の記録 | 生成時に IR から「値の event を読む側がいる式」を求め（`crates/ubnfc-rust/src/demand.rs`）、いない式では記録しない |
| 節点の両端を毎回二分探索で code point へ直す（`byte_to_cp`） | 前の位置から数個だけ進むか戻って探し、離れていれば二分探索する |
| 規則の名前を付け直すための token の複製（`relabel_token_copy`） | token の event は呼出しのたびに作られ、ほかから参照されないので、その場で書く |
| field ごとに作業用の `Vec` を借りて返す | 値の stack を 1 本にする |
| 候補ごとの巻戻し（`restore`）、memo への保存の検査 | 戻す変更が無いときは比較だけで済ませる。上限で保証済みの範囲検査を省く |

issue の案は capture の表を「規則が完了する時に、評価の中で」作るものだった。規則の完了は、後で捨てる候補でも起きる。
採用された木で record を組むときに集めれば、捨てる候補の分を払わず、別の走査も要らないので、こちらにした。

JSON を見分ける分岐は無い。どの式の event を省くかは、IR の capture・recipe・token の種類だけから決まる。

## 命令数（1 parse あたり、user 空間の実測）

入力は [JSON の測り直し](2027-01-02-json-libraries-remeasure.md)と同じ JSONTestSuite 由来の 3 つと、P4 の同梱 fixture。
`ll1: false` を指定した。数え方も同じで（`insn_count`）、反復数 n と 2n の差から出した。

| 文法 / 作るもの | 入力 | A | B | 差 |
|---|---|---:|---:|---:|
| JSON typed AST（arena） | 10 KB | 3,559,946 | 2,420,788 | −32.0% |
| JSON typed AST（arena） | 100 KB | 36,716,616 | 24,123,280 | **−34.3%** |
| JSON typed AST（arena） | 1 MB | 378,905,217 | 241,334,209 | −36.3% |
| JSON typed AST（所有） | 100 KB | 44,124,460 | 31,787,975 | −28.0% |
| JSON 認識 | 100 KB | 14,433,838 | 13,347,144 | −7.5% |
| JSON 認識（LL(1) 表） | 100 KB | 17,326,177 | 17,342,399 | +0.09% |
| P4 typed AST（arena） | complex | 1,178,741 | 1,009,159 | **−14.4%** |
| P4 typed AST（arena） | complex-x64 | 74,891,307 | 65,093,484 | **−13.1%** |
| P4 typed AST（所有） | complex | 1,282,384 | 1,112,355 | −13.3% |
| P4 typed AST（所有） | complex-x64 | 81,822,188 | 71,968,213 | −12.0% |
| P4 認識 | complex-x64 | 66,010,836 | 58,803,177 | −10.9% |
| UBNF typed AST（所有） | `ubnf.ubnf` | 16,936,508 | 15,013,033 | −11.4% |
| Operators typed AST（所有） | 300 項の式 | 9,284,107 | 7,856,140 | −15.4% |
| stax typed AST（所有） | `12-while.stax` | 226,770 | 196,261 | −13.5% |

UBNF・Operators・stax の認識は、それぞれ −6.5%・−4.2%・−0.8%。

P4 の減りのうち、event の省略・capture の表・その場のラベルだけの版では、arena で −4.7%（complex）/ −4.5%（x64）だった。残りは、
位置の変換、認識も通る巻戻しと memo の保存、木の組み立ての stack の見直しによる。P4 は scope 効果があるので、認識だけの解析も
event を記録しており、同じ変更が効く。

## event の数

| 入力 | A | B | 比 |
|---|---:|---:|---:|
| JSON 10 KB | 15,578 | 4,435 | 28% |
| JSON 100 KB | 156,223 | 44,501 | 28% |
| JSON 1 MB | 1,562,810 | 445,194 | **28%** |
| P4 complex | 1,333 | 675 | 51% |
| P4 complex-x64 | 81,342 | 40,806 | 50% |

## 時間（参考、p52）

同じ周で A と B を交互に 5 周測り、最小値どうしを比べた。1 コアに固定、load は 2〜4。

| 文法 / 作るもの | 入力 | A µs | B µs | 倍率 |
|---|---|---:|---:|---:|
| JSON typed AST（arena） | 10 KB | 334.7 | 219.7 | 1.52 |
| JSON typed AST（arena） | 100 KB | 3,525.1 | 2,178.4 | **1.62** |
| JSON typed AST（arena） | 1 MB | 49,579.8 | 23,875.0 | **2.08** |
| JSON typed AST（所有） | 100 KB | 4,206.6 | 2,796.7 | 1.50 |
| JSON typed AST（所有） | 1 MB | 56,047.1 | 30,063.9 | 1.86 |
| JSON 認識 | 100 KB | 1,236.2 | 1,191.9 | 1.04 |
| JSON 認識（LL(1) 表） | 100 KB | 1,364.5 | 1,382.5 | 0.99 |
| P4 typed AST（arena） | complex | 143.5 | 121.9 | 1.18 |
| P4 typed AST（arena） | complex-x64 | 7,945.4 | 7,183.8 | 1.11 |
| P4 typed AST（所有） | complex-x64 | 8,550.9 | 7,621.4 | 1.12 |
| P4 認識 | complex-x64 | 7,109.8 | 6,351.0 | 1.12 |

JSON 1 MB の倍率が命令数の比より大きいのは、event の arena が約 50 MB から 14 MB に縮み、キャッシュに乗りやすくなったため。

## 結果が変わらないことの確かめ

- A と B の `ParseResult` 全体（AST・木・範囲・出現表・診断・scope・event の数を除く計数）を、12 通りの設定で比べ、
  752 入力（JSONTestSuite 318 件のうち UTF-8 のもの、P4 の同梱入力、それらを壊した入力）× 12 = 9,024 行がすべて一致した。
  設定は、認識（LL(1) 表の有無）・arena・所有・出現表・lexical・診断・書ける終端・scan なし・予測と因数分解なし・
  `require_eof: false`・字句 cache。
- `crates/ubnfc-rust/tests/event_demand.rs` は、値の読み方の違う規則を集めた文法と JSON で、省いた解析と全 event を記録する
  解析（`occurrences: true`）の結果を比べ、JSON の event が半分未満であることも確かめる。
- driver の本解析を、毎回 `occurrences: true` の解析とも比べるように一時的に書き換え、差分 fuzzing（v1 と v2 の seed、各 60、
  3,328 入力）を流した。食い違いは 0 件で、実際に event が減った受理は 1,793 回あった（書き換えは製品に入れていない）。
  fuzz が報告した Java との差 5 件は登録済みのもので、変更前の生成器でも Rust の結果は同じ。
- 全 corpus の run-all は `lexical` を求めるので、全 event を記録する経路の確かめになる。Fail 97 件（`rule-trivia` の token の反復 95 件と
  `lexical` 2 件）は認識の差で、この変更の前からある。`rule-trivia` は落ちた 95 入力の結果が A と B で同一、`lexical` は A の生成器でも
  同じ 2 件が落ちることを確かめた。

## 残るもの

- 明示した `limits.arena_entries` に当たる入力の大きさは変わる（同じ上限で、より大きい入力まで解析できる）。上限に当たったときの
  失敗の形は同じ。
- LL(1) の閉領域では、event を経ずに木を組む [#305](https://github.com/opaopa6969/ubnfc/issues/305) がさらに速い。この変更は、
  当てはまらない文法に残る経路を速くする。
