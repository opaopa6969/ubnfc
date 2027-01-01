#!/usr/bin/env python3
"""run-json-libraries.sh の CSV を、報告に載せる Markdown の表にまとめる（#68）。

  summarize-json-libraries.py <bench の csv> [<insn の csv> ...]

最小値は全周の最小、中央値は各周の中央値の中央値。比は最小値から取る。
"""
import collections
import csv
import statistics
import sys

# mode 列 → (insn のセル名, 何を作るか, span, 診断)
SPAN_DIAG = ("あり", "失敗時に作る")
CELLS = {
    ("serde_json", "IgnoredAny(何も作らない)"): ("rustlib:ignored", "何も作らない", "なし", "位置つきの文だけ"),
    ("serde_json", "serde_json::Value(木・span なし)"): ("rustlib:value", "値の木", "なし", "位置つきの文だけ"),
    ("simd-json", "tape(平らな列・span なし)"): ("rustlib:simd-tape", "平らな tape", "なし", "位置つきの文だけ"),
    ("simd-json", "BorrowedValue(木・span なし)"): ("rustlib:simd-borrowed", "値の木（文字列は借用）", "なし", "位置つきの文だけ"),
    ("simd-json", "OwnedValue(木・span なし)"): ("rustlib:simd-owned", "値の木", "なし", "位置つきの文だけ"),
    ("Jackson", "streaming(何も作らない)"): ("javalib:jackson-stream", "何も作らない", "なし", "位置つきの文だけ"),
    ("Jackson", "readTree(JsonNode 木・span なし)"): ("javalib:jackson-tree", "値の木", "なし", "位置つきの文だけ"),
    ("Jackson", "readValue(Map)"): ("javalib:jackson-map", "Map", "なし", "位置つきの文だけ"),
    ("Gson", "parseString(JsonElement 木・span なし)"): ("javalib:gson-element", "値の木", "なし", "位置つきの文だけ"),
    ("Gson", "fromJson(Map)"): ("javalib:gson-map", "Map", "なし", "位置つきの文だけ"),
    ("fastjson2", "skipValue(何も作らない)"): ("javalib:fastjson2-skip", "何も作らない", "なし", "位置つきの文だけ"),
    ("fastjson2", "JSON.parse(Map)"): ("javalib:fastjson2-map", "Map", "なし", "位置つきの文だけ"),
    ("ubnfc-rust(生成)", "認識のみ"): ("ubnfc-rust:認識", "何も作らない", "なし", "失敗時に作る"),
    ("ubnfc-rust(生成)", "typed AST"): ("ubnfc-rust:AST", "typed AST", *SPAN_DIAG),
    ("ubnfc-rust(生成)", "typed AST(arena)"): ("ubnfc-rust:木", "typed AST（arena のまま）", *SPAN_DIAG),
    ("ubnfc-java(生成)", "認識のみ"): ("ubnfc-java:認識", "何も作らない", "なし", "失敗時に作る"),
    ("ubnfc-java(生成)", "認識のみ(LL1)"): ("ubnfc-java:認識LL1", "何も作らない", "なし", "失敗時に作る"),
    ("ubnfc-java(生成)", "typed AST"): ("ubnfc-java:AST", "typed AST", *SPAN_DIAG),
}
def describe(impl, mode):
    if (impl, mode) in CELLS:
        return CELLS[impl, mode]
    if impl.startswith("ANTLR"):
        tree = "tree" in mode
        return None, "規則の木" if tree else "何も作らない（token 列は作る）", "token の位置" if tree else "なし", "あり"
    return None, "CST", "あり", "回復して ERROR 節点"


def main():
    bench = collections.defaultdict(list)
    with open(sys.argv[1], encoding="utf-8") as f:
        for row in csv.DictReader(f):
            bench[row["input"], row["impl"], row["mode"]].append(row)
    insn = {}
    for path in sys.argv[2:]:
        with open(path, encoding="utf-8") as f:
            for row in csv.DictReader(f):
                insn[row["cell"], row["input"]] = float(row["insn_per_byte"])
    size = {k[0]: int(v[0]["bytes"]) for k, v in bench.items()}
    for name in sorted(size, key=lambda n: -size[n]):
        bytes_ = size[name]
        table = []
        for (i, impl, mode), rows in bench.items():
            if i != name:
                continue
            low = min(float(r["min_ms"]) for r in rows) * 1e3 / bytes_
            mid = statistics.median(float(r["median_ms"]) for r in rows) * 1e3 / bytes_
            cell, builds, span, diag = describe(impl, mode)
            alloc = rows[-1]["alloc_bytes_per_parse"]
            table.append((low, mid, impl, mode, builds, span, diag, insn.get((cell, i)), alloc, len(rows)))
        table.sort()
        print(f"\n### {name}（{bytes_:,} byte、{table[0][9]} 周）\n")
        print("| 実装 / モード | 作るもの | span | 診断 | µs/byte 最小 | MB/s | µs/byte 中央値 | 命令数/byte | 割当 B/parse |")
        print("|---|---|---|---|---:|---:|---:|---:|---:|")
        for low, mid, impl, mode, builds, span, diag, count, alloc, _ in table:
            mark = "**" if impl.startswith("ubnfc") else ""
            n = f"{count:.1f}" if count is not None else "—"
            a = f"{int(alloc):,}" if alloc else "—"
            print(f"| {mark}{impl} / {mode}{mark} | {builds} | {span} | {diag} | {low:.5f} | {1 / low:,.0f} | {mid:.5f} | {n} | {a} |")


if __name__ == "__main__":
    main()
