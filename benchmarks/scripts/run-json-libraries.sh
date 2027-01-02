#!/usr/bin/env bash
# JSON 専用ライブラリ（serde_json / simd-json / Jackson / Gson / fastjson2）と ubnfc・ANTLR4・tree-sitter を
# 同一入力・同一ホスト・同一セッションで交互に測る（issue #68）。
#
#   WORK=$(mktemp -d) benchmarks/scripts/prepare-external.sh          # ANTLR / tree-sitter / ubnfc
#   WORK=$WORK benchmarks/scripts/run-json-libraries.sh prepare       # 専用ライブラリの driver
#   WORK=$WORK benchmarks/scripts/run-json-libraries.sh bench [出力ディレクトリ]
#   WORK=$WORK benchmarks/scripts/run-json-libraries.sh insn  [出力ディレクトリ]
#   WORK=$WORK benchmarks/scripts/run-json-libraries.sh check [出力ディレクトリ]
#   WORK=$WORK benchmarks/scripts/run-json-libraries.sh check-features [出力ディレクトリ]
#   benchmarks/scripts/summarize-json-libraries.py <bench の csv> [<insn の csv>]
#
# 環境変数: CORE（30）/ RUNS（7）/ RUN_SECONDS（0.5）/ ROUNDS（2）/ INPUTS（"10k 100k 1m"。1k もある）/
#           ONLY（セル名の正規表現。例 ONLY='^ubnfc'）
#
# 作法（#26 の run-external.sh と同じ）:
#   - CPU は taskset -c $CORE（既定 30）で 1 コアに固定、単一 thread。
#   - **入力ごとに全セルを 1 回ずつ回し**、それを ROUNDS 周する（実装ごとに全入力ではない）。
#     ホスト負荷の傾きを 1 つの実装へ押しつけないため。偶数周は逆順に回す。
#   - 1 run は RUN_SECONDS ぶんの反復、RUNS run の中央値・最小・最大。各セルの直前の load average も書く。
#   - JVM は -Xms2g -Xmx2g（全 Java 実装で共通、JDK 21）。暖機は全 Java 実装で「500 反復以上かつ 5 秒以上、
#     最長 30 秒」。実際の回数は warmup 列に出る（JMH は使っていない。理由は JsonLibRunner.java の冒頭）。
#   - insn は user 空間の命令数。反復数 n と 2n の 2 回を数え、差を n で割る。起動・JIT の大半・読み込みが
#     消えるので、共有マシンの負荷の影響を受けにくい。Java は GC と残りの JIT の命令も含む参考値。
#   - 「何を作るか」は mode 列にそのまま書いてある:
#       Jackson     … streaming(何も作らない) / readTree(JsonNode 木・span なし) / readValue(Map)
#       Gson        … parseString(JsonElement 木・span なし) / fromJson(Map)
#       fastjson2   … skipValue(何も作らない) / JSON.parse(Map)
#       serde_json  … IgnoredAny(何も作らない) / serde_json::Value(木・span なし)
#       simd-json   … tape(平らな列) / BorrowedValue・OwnedValue(木・span なし)。入力の写し 1 回を含む
#       ANTLR4      … 認識のみ(setBuildParseTree(false)) / parse tree+walk
#       tree-sitter … CST 構築（必ず作られる） / CST+走査
#       ubnfc       … 認識のみ / typed AST（span つき。失敗時だけ診断を作る） /
#                     Rust の arena のままの typed AST / Java の LL(1) の関数による認識（既定。D-105）
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
ubnfc=$(cd "$here/../.." && pwd)
work=${WORK:?WORK を指定する}
core=${CORE:-30}
runs=${RUNS:-7}
run_seconds=${RUN_SECONDS:-0.5}
rounds=${ROUNDS:-2}
read -r -a inputs <<< "${INPUTS:-10k 100k 1m}"
only=${ONLY:-.}
warm=(-Dbench.warmupIterations="${JAVA_WARMUP:-500}" -Dbench.warmupMinSeconds=5 -Dbench.warmupSeconds=30)
pin=(taskset -c "$core")
jvm=(-Xms2g -Xmx2g)

prepare() {
  eval "$("$ubnfc/scripts/fetch-json-libraries.sh")"
  { echo "JACKSON_CP=$JACKSON_CP"; echo "GSON_CP=$GSON_CP"; echo "JSONLIB_CP=$JSONLIB_CP"
    echo "JACKSON_VERSION=$JACKSON_VERSION"
    echo "JACKSON_ANNOTATIONS_VERSION=$JACKSON_ANNOTATIONS_VERSION"
    echo "GSON_VERSION=$GSON_VERSION"; echo "FASTJSON2_VERSION=$FASTJSON2_VERSION"; } > "$work/json-libraries.env"
  # 1. Jackson / Gson / fastjson2 の driver。
  rm -rf "$work/jsonlib/classes"; mkdir -p "$work/jsonlib/classes"
  javac -nowarn -cp "$JSONLIB_CP" -d "$work/jsonlib/classes" "$ubnfc/benchmarks/java/JsonLibRunner.java"
  # 2. serde_json / simd-json の driver（ubnfc の cargo workspace には入れない）。版と sha256 は Cargo.lock。
  rm -rf "$work/bench-jsonlib"; mkdir -p "$work/bench-jsonlib/src"
  cp "$ubnfc/benchmarks/jsonlib/Cargo.toml" "$ubnfc/benchmarks/jsonlib/Cargo.lock" "$work/bench-jsonlib/"
  cp "$ubnfc/benchmarks/src/bench_util.rs" "$work/bench-jsonlib/src/"
  cp "$ubnfc/benchmarks/src/family_jsonlib.rs" "$work/bench-jsonlib/src/main.rs"
  (cd "$work/bench-jsonlib" && cargo build --locked --release --target-dir "$work/bench-jsonlib/target")
  # 3. 命令数の道具。
  cc -O2 -Wall -Wextra -o "$work/insn_count" "$ubnfc/benchmarks/c/insn_count.c"
  echo "# prepare: 完了 ($work)" >&2
}

# セルの一覧。`<driver>:<mode>`。
cells=(
  rustlib:ignored rustlib:value rustlib:simd-tape rustlib:simd-borrowed rustlib:simd-owned
  ubnfc-rust:認識 ubnfc-rust:AST ubnfc-rust:木
  javalib:jackson-stream javalib:jackson-tree javalib:jackson-map
  javalib:gson-element javalib:gson-map
  javalib:fastjson2-skip javalib:fastjson2-map
  ubnfc-java:認識 ubnfc-java:認識LL1 ubnfc-java:AST
  antlr:recognize antlr:tree tree-sitter:recognize tree-sitter:walk
)

load_env() {
  eval "$(cat "$work/json-libraries.env")"
  eval "$("$ubnfc/scripts/fetch-external-tools.sh" --check)"
  export UBNFC_CMP_RUN_SECONDS=$run_seconds UBNFC_CMP_RUNS=$runs
  export UBNFC_ARENA_ENTRIES=${UBNFC_ARENA_ENTRIES:-200000000}
}

# 1 セルを測り、共通の列の 1 行を出す:
#   impl,input,bytes,mode,iterations,warmup,runs,median_ms,min_ms,max_ms,alloc_bytes_per_parse
bench_cell() { # <driver> <mode> <file>
  # bench_util.rs の形: family,impl,input,bytes,mode,iterations,runs,median,min,max,us_per_byte,allocs,alloc_bytes
  local from_rust='NR>1{print $2,$3,$4,$5,$6,"",$7,$8,$9,$10,$13}'
  local from_java='!/^impl,/ && !/^#/{print $1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$13}'
  case $1 in
    rustlib)    "${pin[@]}" "$work/bench-jsonlib/target/release/jsonlib-bench" bench "$2" "$3" | awk -F, -v OFS=, "$from_rust" ;;
    ubnfc-rust) "${pin[@]}" "$work/bench-ext/target/release/ubnfc-cmp-ext" bench json "$2" "$3" | awk -F, -v OFS=, "$from_rust" ;;
    javalib)    "${pin[@]}" java "${jvm[@]}" "${warm[@]}" -cp "$JSONLIB_CP:$work/jsonlib/classes" \
                  JsonLibRunner bench "$2" "$runs" "$run_seconds" "$3" | awk -F, -v OFS=, "$from_java" ;;
    ubnfc-java) "${pin[@]}" java "${jvm[@]}" "${warm[@]}" -cp "$work/ubnfc/java/classes" \
                  UbnfcRunner bench json "$2" "$runs" "$run_seconds" "$3" | awk -F, -v OFS=, "$from_java" ;;
    antlr)      "${pin[@]}" java "${jvm[@]}" "${warm[@]}" -cp "$ANTLR_JAR:$work/antlr/classes" \
                  AntlrRunner bench json "$2" "$runs" "$run_seconds" "$3" | awk -F, -v OFS=, "$from_java" ;;
    tree-sitter) "${pin[@]}" "$work/ts/json/runner" bench "$2" "$runs" "$run_seconds" "$3" \
                  | awk -F, -v OFS=, 'NR>1{print $1,$2,$3,$4,$5,"",$6,$7,$8,$9,""}' ;;
  esac
}

bench() {
  local out=${1:-$work/results-jsonlib} round input cell order i row
  mkdir -p "$out"
  load_env
  local csv=$out/json-libraries.csv
  echo "# host: $(uname -srm), core=$core, runs=$runs, run_seconds=$run_seconds, rounds=$rounds" >&2
  echo "round,load1,load5,load15,impl,input,bytes,mode,iterations,warmup,runs,median_ms,min_ms,max_ms,alloc_bytes_per_parse" > "$csv"
  for ((round = 1; round <= rounds; round++)); do
    for input in "${inputs[@]}"; do
      order=("${cells[@]}")
      if ((round % 2 == 0)); then
        order=(); for ((i = ${#cells[@]} - 1; i >= 0; i--)); do order+=("${cells[i]}"); done
      fi
      echo "# $(date +%T) $round 周目 $input load $(cut -d' ' -f1-3 /proc/loadavg)" >&2
      for cell in "${order[@]}"; do
        [[ $cell =~ $only ]] || continue
        local load; load=$(cut -d' ' -f1-3 --output-delimiter=, /proc/loadavg)
        row=$(bench_cell "${cell%%:*}" "${cell#*:}" "$work/inputs/json-$input.json")
        [ -n "$row" ] || { echo "測れない: $cell $input" >&2; exit 1; }
        echo "$round,$load,$row" >> "$csv"
      done
    done
  done
  echo "# $(date +%T) 終了 load $(cut -d' ' -f1-3 /proc/loadavg)" >&2
}

# user 空間の命令数。反復数 n と 2n の差を n で割る（n は入力の大きさから決める）。
insn_cell() { # <driver> <mode> <n> <file>
  local cmd
  case $1 in
    rustlib)    cmd=("$work/bench-jsonlib/target/release/jsonlib-bench" loop "$2" "$3" "$4") ;;
    ubnfc-rust) cmd=("$work/bench-ext/target/release/ubnfc-cmp-ext" loop json "$2" "$3" "$4") ;;
    javalib)    cmd=(java "${jvm[@]}" -cp "$JSONLIB_CP:$work/jsonlib/classes" JsonLibRunner loop "$2" "$3" "$4") ;;
    ubnfc-java) cmd=(java "${jvm[@]}" -cp "$work/ubnfc/java/classes" UbnfcRunner loop json "$2" "$3" "$4") ;;
  esac
  "${pin[@]}" "$work/insn_count" "${cmd[@]}" 2>&1 >/dev/null | awk '$1=="insn"{print $2}'
}

insn() {
  local out=${1:-$work/results-jsonlib} input cell file bytes n a b
  mkdir -p "$out"
  load_env
  local csv=$out/json-libraries-insn.csv
  echo "cell,input,bytes,n,insn_n,insn_2n,insn_per_parse,insn_per_byte" > "$csv"
  for input in "${inputs[@]}"; do
    file=$work/inputs/json-$input.json
    bytes=$(stat -c %s "$file")
    for cell in "${cells[@]}"; do
      [[ $cell =~ $only ]] || continue
      case $cell in
        rustlib:* | ubnfc-rust:*) n=$((10000000 / bytes + 1)) ;;
        javalib:* | ubnfc-java:*) n=$((200000000 / bytes + 1)) ;;
        *) continue ;; # ANTLR4 / tree-sitter の driver には計時なしの入口が無い
      esac
      a=$(insn_cell "${cell%%:*}" "${cell#*:}" "$n" "$file")
      b=$(insn_cell "${cell%%:*}" "${cell#*:}" $((2 * n)) "$file")
      [ -n "$a" ] && [ -n "$b" ] || { echo "数えられない: $cell $input" >&2; exit 1; }
      awk -v OFS=, -v c="$cell" -v i="json-$input.json" -v z="$bytes" -v n="$n" -v a="$a" -v b="$b" \
        'BEGIN{printf "%s,%s,%d,%d,%s,%s,%.0f,%.3f\n", c, i, z, n, a, b, (b-a)/n, (b-a)/n/z}' >> "$csv"
    done
  done
}

# JSONTestSuite 318 件を Jackson 3 変種 / Gson 2 変種 / fastjson2 2 変種 / serde_json / simd-json へ流す。
# ubnfc / ANTLR / tree-sitter の判定は benchmarks/scripts/check-jsontestsuite.sh が出す
# （同じ $WORK / 同じ suite commit を使うので、そのまま横に並べられる）。
check() {
  local out=${1:-$work/check-jsonlib}
  mkdir -p "$out"
  eval "$(cat "$work/json-libraries.env")"
  eval "$("$ubnfc/scripts/fetch-external-tools.sh" --check)"
  local suite=$JSON_TEST_SUITE/test_parsing
  local files=("$suite"/*.json)
  echo "# 対象 ${#files[@]} 件" >&2
  for variant in jackson-default jackson-strict jackson-lenient gson-default gson-strict fastjson2 fastjson2-tree; do
    java -Xss16m -cp "$JSONLIB_CP:$work/jsonlib/classes" \
      JsonLibRunner check "$variant" "${files[@]}" > "$out/$variant.tsv"
  done
  "$work/bench-jsonlib/target/release/jsonlib-bench" check "${files[@]}" > "$out/serde_json.tsv"
  "$work/bench-jsonlib/target/release/jsonlib-bench" check-simd "${files[@]}" > "$out/simd-json.tsv"
  echo "# 書き出し: $out" >&2
}

# Jackson の寛容 feature を 1 つずつ既定へ足し、受理される n_ を feature 別に出す（帰属の切り分け）。
check_features() {
  local out=${1:-$work/check-jsonlib}
  mkdir -p "$out"
  eval "$(cat "$work/json-libraries.env")"
  eval "$("$ubnfc/scripts/fetch-external-tools.sh" --check)"
  local suite=$JSON_TEST_SUITE/test_parsing f
  for f in ALLOW_JAVA_COMMENTS ALLOW_YAML_COMMENTS ALLOW_BACKSLASH_ESCAPING_ANY_CHARACTER \
           ALLOW_SINGLE_QUOTES ALLOW_UNESCAPED_CONTROL_CHARS ALLOW_UNQUOTED_FIELD_NAMES \
           ALLOW_RS_CONTROL_CHAR ALLOW_LEADING_DECIMAL_POINT_FOR_NUMBERS \
           ALLOW_LEADING_PLUS_SIGN_FOR_NUMBERS ALLOW_LEADING_ZEROS_FOR_NUMBERS \
           ALLOW_NON_NUMERIC_NUMBERS ALLOW_TRAILING_DECIMAL_POINT_FOR_NUMBERS \
           ALLOW_MISSING_VALUES ALLOW_TRAILING_COMMA; do
    java -cp "$JSONLIB_CP:$work/jsonlib/classes" JsonLibRunner check "jackson+$f" "$suite"/n_*.json \
      | awk -F'\t' -v f="$f" '$2=="accept"{n=$1; sub(/.*\//,"",n); print f"\t"n}'
  done > "$out/jackson-features.tsv"
  echo "# 書き出し: $out/jackson-features.tsv" >&2
}

case "${1:?prepare|bench|insn|check|check-features}" in
  prepare) prepare ;;
  bench)   bench "${2:-}" ;;
  insn)    insn "${2:-}" ;;
  check)   check "${2:-}" ;;
  check-features) check_features "${2:-}" ;;
  *) echo "prepare|bench|insn|check|check-features" >&2; exit 2 ;;
esac
