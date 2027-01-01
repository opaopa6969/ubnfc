# parser 速度比較のドライバ

`docs/reports/2026-09-23-parser-speed-comparison.md` を作るための計測一式。
**文法をまたいだ比較はしない。** family ごとに同じ入力・同じ機械・同じセッションで交互に測る。

| family | 文法 | 実装 |
|---|---|---|
| A | tinyexpression P4（124 rule） | ubnfc Rust 生成 / ubnfc Java 生成 / tinyexpression-rs（unlaxer Rust codegen + Expr 解釈） / 旧 Java（tinyexpression 生成物 + unlaxer combinator） |
| B | Operators / Power | ubnfc Rust 生成 / ubnfc Java 生成 / 手書き Rust 目標形 / 手書き Java 目標形 |
| C | UBNF 自身 | ubnfc-front（手書き Rust） / ubnfc-selfhost（生成 Rust） / unlaxer-ubnf（手書き Rust） / unlaxer-dsl `UBNFParsers`（旧 Java combinator） |
| D | tinyexpression P4（同上） | ubnfc Rust 生成（scope あり / scope 無効化 IR） / ubnfc Java 生成 / **ANTLR 4**（`examples/p4-antlr`） / **tree-sitter**（`examples/p4-treesitter`） |

## 使い方

```sh
WORK=$(mktemp -d) M2_SEED=/tmp/unlaxer-predictive-203-m2 benchmarks/scripts/prepare.sh
WORK=$WORK benchmarks/scripts/run-family.sh a
WORK=$WORK benchmarks/scripts/run-family.sh b
WORK=$WORK benchmarks/scripts/run-family.sh c
```

`prepare.sh` は兄弟リポジトリ（`unlaxer-parser` / `tinyexpression`）のソース・pom・git 状態を変更しない。
private maven repository・tinyexpression のビルドコピー・生成コード・計測 crate は全て `$WORK` 配下に作る。
`M2_SEED` は依存 jar の再取得を避けるための既存 isolated repo（`org/unlaxer` は捨てて seed にする）。

family D だけは別スクリプト。外部ツール（ANTLR jar・tree-sitter CLI と runtime）は
`$WORK` 配下へ取ってくる。報告は `docs/reports/2026-09-24-p4-antlr-treesitter.md`。

```sh
WORK=$(mktemp -d) benchmarks/scripts/p4-external.sh prepare
WORK=$WORK benchmarks/scripts/p4-external.sh accept
WORK=$WORK benchmarks/scripts/p4-external.sh negatives
WORK=$WORK CORE=26 RUNS=7 benchmarks/scripts/p4-external.sh speed
WORK=$WORK benchmarks/scripts/p4-external.sh profile
```

同じ family D で、**ANTLR / tree-sitter の流儀に書き直した文法**（塔を 1 本の
`expression` に統合したもの、issue #39）を並べて測るのは `p4-antlr-idiomatic.sh`。
上の `prepare` が作った生成物を同じ `$WORK` から借りる。

```sh
WORK=$WORK benchmarks/scripts/p4-antlr-idiomatic.sh prepare
WORK=$WORK benchmarks/scripts/p4-antlr-idiomatic.sh accept
WORK=$WORK benchmarks/scripts/p4-antlr-idiomatic.sh superset
WORK=$WORK benchmarks/scripts/p4-antlr-idiomatic.sh profile
WORK=$WORK CORE=26 RUNS=7 benchmarks/scripts/p4-antlr-idiomatic.sh speed
```

JSON を **JSON 専用ライブラリ**（serde_json / simd-json / Jackson / Gson / fastjson2）と並べるのは
`run-json-libraries.sh`（issue #68）。`prepare-external.sh` が作った `$WORK`（ANTLR4 / tree-sitter / ubnfc / 入力）を借り、
入力ごとに 22 セルを交互に回す。jar は `scripts/fetch-json-libraries.sh` が sha256 固定で `benchmarks/external/` に取り、
Rust の 2 つは `jsonlib/Cargo.{toml,lock}` が版と sha256 を固定する。どちらも計測の中だけで使い、製品の依存にはならない。
報告は `docs/reports/2027-01-02-json-libraries-remeasure.md`（前回は `2026-09-24-json-libraries-comparison.md`）。

```sh
WORK=$WORK benchmarks/scripts/run-json-libraries.sh prepare
WORK=$WORK ROUNDS=3 benchmarks/scripts/run-json-libraries.sh bench  # INPUTS="10k 100k 1m"、ONLY=<セルの正規表現>
WORK=$WORK benchmarks/scripts/run-json-libraries.sh insn            # user 空間の命令数（権限も perf も要らない）
WORK=$WORK benchmarks/scripts/run-json-libraries.sh check           # JSONTestSuite の判定
WORK=$WORK benchmarks/scripts/run-json-libraries.sh check-features  # Jackson の寛容 feature 別の切り分け
benchmarks/scripts/summarize-json-libraries.py $WORK/results-jsonlib/json-libraries.csv $WORK/results-jsonlib/json-libraries-insn.csv
```

命令数は `c/insn_count.c` が `perf_event_open` で自分の子プロセスの分だけを数える（`perf_event_paranoid` が 2 以下で動く）。
反復数 n と 2n の差を n で割るので、起動と読み込みは消える。ホストの負荷の影響を受けにくいので、時間と並べて読む。

Rust typed AST の arena 化（issue #59、D-077）の A/B は `run-arena-ab.sh`。基準 revision（`BASE`）の生成器と
作業ツリーの生成器で P4 / JSON / Operators を生成し、1 つの bin（`src/family_arena.rs`）で 5 変種
（before / after の認識と所有 AST、after の木）を交互に測る。報告は `docs/reports/2026-09-24-rust-arena-ast.md`。

```sh
WORK=$(mktemp -d) BASE=618225a benchmarks/scripts/run-arena-ab.sh prepare
WORK=$WORK benchmarks/scripts/run-arena-ab.sh alloc   # 定常状態と cold の確保
WORK=$WORK benchmarks/scripts/run-arena-ab.sh tree    # 木の節点・slot・容量
WORK=$WORK CORE=30 RUNS=7 benchmarks/scripts/run-arena-ab.sh time
```

## 計測の作法

- CPU は `taskset -c $CORE`（既定 30）で 1 コアに固定、単一 thread。
- Rust: `std::time::Instant`、1 run は `UBNFC_CMP_RUN_SECONDS`（既定 0.5 秒）ぶんの反復、
  warmup は反復数の半分、`UBNFC_CMP_RUNS`（既定 7）run の中央値・最小・最大。
  確保回数と byte は GlobalAlloc を数える別 parse（計時には含めない）。
- Java: `System.nanoTime()`、JIT warmup を明示（family B は 20,000 回以上、反復数の半分）。
  割当は `ThreadMXBean.getThreadAllocatedBytes`。JVM は `-Xms512m -Xmx2g -Xss16m`。
- 認識のみと AST 付きは、分けられる実装では分けて測る。分けられない実装（CST を必ず作るもの）は
  その旨を出力のモード名に書く（`認識(CST)` 等）。

## ファイル

- `src/bench_util.rs` … Rust 側の共通計時・計数（各 family の bench から `include!`）
- `src/family_{a,b,c}.rs` … family ごとの Rust 計測本体
- `src/family_d.rs` … family D の ubnfc Rust 側（`accept` / `bench`）
- `src/family_arena.rs` / `scripts/run-arena-ab.sh` … arena AST（#59）の before / after A/B
- `scripts/p4-external.sh` … family D の一式（外部ツールの取得・生成・受理・速度・profile）
- `scripts/p4-antlr-idiomatic.sh` … family D の「流儀で書き直した文法」側（生成・受理・上位集合・profile・速度）
- `java/FamilyBJavaBench.java` … family B の Java 2 実装を 1 JVM で交互に測る（反射）
- `java/UbnfLegacyBench.java` … family C の旧 Java `UBNFParsers`（反射）
- family A の Java は既存の `examples/p4-java` の `Benchmark` / `LegacyBenchmark` をそのまま使う

Rust bulk scan 内の portable SWAR（issue #3）の A/B は `run-swar-ab.sh`。
旧 #48 後の基準 revision と変更後の生成器へ同一 IR を渡し、認識のみを同じ binary に入れる。
後から追加された `plan.ll1` は共通 IR から除き、bulk scan 内部の比較を保つ。
各 round は before/after の先後を交替し、全 round の生データと load average（1/5/15 分）を CSV に残す。
JSONTestSuite は `scripts/fetch-external-tools.sh` の固定 commit を使い、入力の sha256 を
`examples/json/evidence/inputs.sha256` と照合する。中央値・最小値は入力と variant ごとに集計する。

SWAR の生成は #31 以降 **opt-in**（生成器の `swar` feature）。既定は scalar の表引きで、
`options.scan` による領域走査自体は有効のまま。生成ライブラリに feature や依存は増えない。

```sh
export RUSTUP_TOOLCHAIN=stable
mkdir -p target
export WORK=$(mktemp -d "$PWD/target/swar-ab-XXXXXX")
BASE=66a18ff BASE_WORKTREE=/path/to/detached-before AFTER_FEATURES=ubnfc-rust/swar \
  JSON_TEST_SUITE=/path/to/JSONTestSuite benchmarks/scripts/run-swar-ab.sh prepare
CORE=30 RUNS=7 benchmarks/scripts/run-swar-ab.sh time "$WORK/session1"
CORE=30 RUNS=7 benchmarks/scripts/run-swar-ab.sh time "$WORK/session2"
```

`AFTER_WORKTREE` は比較する生成器の checkout（省略時は現在の checkout）。
scalar を比較する際は `AFTER_FEATURES` を指定しない。各 run の uptime は stderr に出る。
`BASE_WORKTREE` を省略すると従来どおり BASE の archive を WORK 内で build する。
`CARGO_BUILD_JOBS` の既定は 8。WORK と全 target は専用 worktree 内に置く。
基準 commit ごとに target を分け、別 worktree の古い生成器を再利用しない。
`build-options.txt` に compiler・入力・生成器 binary・parser の hash を記録する。

走査長・escape 別の補助計数と全体命令数は、同じ prepare 結果から別実行で採る。
前者の時間は子走査を引いた**計装中の壁時間**であり、timer・集計・preemption の影響を受ける。
通常の A/B や非計装の自己 CPU 時間へ読み替えない。bulk の 1 区間は ID 10000 以上で、
関数全体の成功長とは分ける。bucket 0 / 1 / 2 は 0 / 1..7 / 8 byte 以上、
escape は区間終了時の次の文字が `\\` か（通常関数では入口が `\\` か）を表す。

```sh
PROFILE_SIDE=before benchmarks/scripts/profile-scans.sh
PROFILE_SIDE=after benchmarks/scripts/profile-scans.sh
IMAGE=/name/of/own-image benchmarks/scripts/profile-scan-cost.sh
```

image は `docker build -t <自分専用名> benchmarks/attribution` で用意する。
計装は専用 WORK の生成物の複製にだけ追加し、通常 A/B の生成物を変更しない。
[判断と実測](../docs/reports/2026-11-01-swar-default.md) に制約・未達条件も記録する。

## 関数別の帰属（perf / callgrind / JFR）

P4 complex と JSON 100 KB の認識／所有 AST を、自己 CPU 時間・命令数・分岐ミス・cache miss に
分けて調べる道具と再現手順は [`attribution/README.md`](attribution/README.md)。Docker 内の
perf / valgrind と、暖機後の Java JFR / PrintInlining を使う。実機カウンタと模擬値は区別する。
初回の結果は [`2026-11-01-attribution.md`](../docs/reports/2026-11-01-attribution.md)。

## Java 直接 AST 構築の A/B

Java の規則完了 event からの直接 AST 構築（issue #4）の A/B は `run-java-direct-ast.sh`。
同じ JVM で `Session.directAst` を cell ごとに切り替え、旧 `Recipe` 経路と直接構築、
AST を作らない対照を交互に測る。Operators は同じ JVM の手書き Java も比較する。
各 run の load average、全 sample、中央値・最小・最大、割当 byte を保存し、
各セッションの Java P4 と Operators の間に同じ core の Rust P4 を挟む。

```sh
WORK=$(mktemp -d)
WORK=$WORK benchmarks/scripts/run-java-direct-ast.sh prepare
WORK=$WORK CORE=28 SESSIONS=3 benchmarks/scripts/run-java-direct-ast.sh time
```

JVM・warmup・反復数は既存の計測規約に合わせる（P4 1,000 warmup、Operators 20,000 warmup、
`-Xms512m -Xmx2g -Xss16m`、7 run）。結果は `$WORK/results/`。
`-Dubnfc.directAst=false` で通常の parser 呼出しも旧経路に戻せる。

現行 master と変更後の直接 AST 同士を測る場合は、比較元を別ディレクトリに展開する。
同名の生成クラスは別クラスローダーで読み込み、同一 JVM で base / change を AST・認識ごとに
交互実行する。Rust は Java だけを変更する A/B の共通対照として比較元からビルドする。

```sh
base_repo=$(mktemp -d)
base_work=$(mktemp -d)
change_work=$(mktemp -d)
git archive origin/master | tar -x -C "$base_repo"
WORK=$base_work "$base_repo/benchmarks/scripts/run-java-direct-ast.sh" prepare
WORK=$change_work BASE_WORK=$base_work benchmarks/scripts/run-java-direct-ast.sh prepare
WORK=$change_work BASE_WORK=$base_work BASE_REPO=$base_repo CORE=28 SESSIONS=3 \
  benchmarks/scripts/run-java-direct-ast.sh time
```
