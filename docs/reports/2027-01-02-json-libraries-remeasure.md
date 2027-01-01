# JSON: 手書きの最適化ライブラリ 5 個との測り直し

2027-01-02。issue #68 の続き。ubnfc は master の `f1b491fc`。
前回は [2026-09-24 の報告](2026-09-24-json-libraries-comparison.md)（ubnfc `2217625`）。

目標は、手書きで最適化したパーサーに遜色ない速さ。この報告は、いまの差を測り、差がどこから来ているかを調べ、詰め方を決める。

## 結論

1. **前回からは大きく速くなった。** JSON 1 MB の最小値で、Rust の typed AST は 2.5 倍、Java の認識は 3.3 倍（LL(1) 表を on にすると 4.7 倍）、Rust の認識は 1.3 倍。Rust の typed AST の割当は 523 MB から 15 MB に減った。
2. **それでも、手書きのライブラリとは 4〜28 倍の差がある。** いちばん大きいのは Java の typed AST で、Jackson `readTree` の 23 倍、fastjson2 の `JSON.parse` の 28 倍。
3. **差の主因は、認識も木も「回数」。** 1 命令あたりの時間は手書きと大きくは変わらず、命令数が多い。文法の性質ではなく、評価の仕方から来ている。
4. **詰める余地は大きい。** 生成物を機械的に書き換えた試作では、認識が 2.5〜4.9 倍、木の構築が 12〜23 倍速くなった。汎用の文法から生成する形のまま、Jackson や serde_json の木の構築と同じ桁に入る。

### 1 MB の主な倍率（p52、同じ周の最小値の比）

| ubnfc | 相手 | 作るもの（ubnfc / 相手） | 時間の比 | 命令数の比 |
|---|---|---|---:|---:|
| Rust 認識 | serde_json `IgnoredAny` | 何も作らない / 何も作らない | **10.4** | 8.8 |
| Rust 認識 | simd-json tape | 何も作らない / 平らな tape | 8.4 | 8.8 |
| Rust typed AST（arena） | serde_json `Value` | typed AST・span / 値の木 | **4.4** | 5.2 |
| Rust typed AST（所有） | serde_json `Value` | typed AST・span / 値の木 | **5.0** | 6.2 |
| Rust typed AST（所有） | simd-json `OwnedValue` | typed AST・span / 値の木 | 6.5 | 5.9 |
| Rust typed AST（所有） | simd-json `BorrowedValue` | typed AST・span / 借用の木 | 11.6 | 8.1 |
| Java 認識（既定） | Jackson streaming | 何も作らない / 何も作らない | **8.5** | 7.0 |
| Java 認識（LL(1) 表） | Jackson streaming | 何も作らない / 何も作らない | 5.3 | 5.4 |
| Java 認識（既定） | fastjson2 `skipValue` | 何も作らない / 何も作らない | 16.0 | 15.0 |
| Java typed AST | Jackson `readTree` | typed AST・span / 値の木 | **23.4** | 13.2 |
| Java typed AST | Gson `parseString` | typed AST・span / 値の木 | 19.9 | 11.7 |
| Java typed AST | fastjson2 `JSON.parse` | typed AST・span / Map | 27.8 | 19.3 |

ubnfc の木は、規則名・ノードの型・span を持ち、失敗したときは期待した終端つきの診断を返す。相手の木にはどれも無いので、比の全部が無駄というわけではない。

## 1. 速度

### 1.1 読み方

- **主に見るのは p52 の最小値。** 2 台で測った。silver-hawk（前回と同じ機械）は、ほかの仕事が重なって load average が 17〜97 あり、メモリを多く使うセルほど大きく崩れた。p52 は load が 2.7 以下で、中央値と最小値がほとんど同じ。**2 台の CPU は違うので、絶対値は比べない。**
- p52 は 3 周のうち 2 周を使う。3 周目は load が 6.7 まで上がり、1 MB では試作の計測が同じコアに重なったため、表に入れていない（CSV には残した）。silver-hawk は 3 周。
- 1 セルは 0.3 秒ぶんの反復を 7 run。入力ごとに 22 セルを 1 回ずつ回して 1 周とし、偶数の周は逆順にした。`taskset` で 1 コアに固定した。
- 命令数は user 空間の実測で、反復数 n と 2n の差から出した（silver-hawk）。ホストの負荷を受けにくい。Java の値は GC と残りの JIT を含むので参考値。ANTLR4 と tree-sitter は driver に入口が無いので採っていない。
- simd-json は入力の buffer を書き換えるので、毎回の写し（memcpy 1 回）を含む。
- 「位置つきの文だけ」は、失敗したときに位置と短い文は返すが、期待した終端の集合は返さないという意味。
- この入力は JSONTestSuite から作ったもので、`\u` の escape が 100 KB に 5,296 個ある。長い文字列の多い普通の JSON では、SIMD を使う相手がもっと有利になりうる。

### 1.2 1 MB（1,000,112 byte）、p52

| 実装 / モード | 作るもの | span | 診断 | µs/byte 最小 | MB/s | µs/byte 中央値 | 命令数/byte | 割当 B/parse |
|---|---|---|---|---:|---:|---:|---:|---:|
| fastjson2 / skipValue(何も作らない) | 何も作らない | なし | 位置つきの文だけ | 0.00121 | 828 | 0.00126 | 16.1 | 1,984,608 |
| serde_json / IgnoredAny(何も作らない) | 何も作らない | なし | 位置つきの文だけ | 0.00134 | 747 | 0.00137 | 19.6 | 8 |
| simd-json / tape(平らな列・span なし) | 平らな tape | なし | 位置つきの文だけ | 0.00166 | 601 | 0.00175 | 19.7 | 8,570,132 |
| Jackson / streaming(何も作らない) | 何も作らない | なし | 位置つきの文だけ | 0.00226 | 442 | 0.00229 | 34.5 | 760 |
| fastjson2 / JSON.parse(Map) | Map | なし | 位置つきの文だけ | 0.00442 | 226 | 0.00481 | 47.8 | 9,445,856 |
| Jackson / readValue(Map) | Map | なし | 位置つきの文だけ | 0.00490 | 204 | 0.00536 | 55.7 | 9,331,608 |
| simd-json / BorrowedValue(木・span なし) | 値の木（文字列は借用） | なし | 位置つきの文だけ | 0.00503 | 199 | 0.00511 | 56.7 | 12,047,140 |
| Jackson / readTree(JsonNode 木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00524 | 191 | 0.00605 | 69.9 | 9,289,400 |
| Gson / parseString(JsonElement 木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00617 | 162 | 0.00723 | 78.7 | 10,654,616 |
| Gson / fromJson(Map) | Map | なし | 位置つきの文だけ | 0.00635 | 158 | 0.00656 | 81.4 | 9,967,672 |
| simd-json / OwnedValue(木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00900 | 111 | 0.00967 | 77.3 | 12,382,712 |
| serde_json / serde_json::Value(木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.01155 | 87 | 0.01224 | 74.2 | 13,159,868 |
| **ubnfc-java(生成) / 認識のみ(LL1)** | 何も作らない | なし | 失敗時に作る | 0.01187 | 84 | 0.01339 | 186.6 | 1,991,024 |
| **ubnfc-rust(生成) / 認識のみ** | 何も作らない | なし | 失敗時に作る | 0.01393 | 72 | 0.01412 | 173.2 | 151,265 |
| ANTLR4 / 認識のみ | 何も作らない（token 列は作る） | なし | あり | 0.01694 | 59 | 0.01732 | — | 27,067,376 |
| **ubnfc-java(生成) / 認識のみ** | 何も作らない | なし | 失敗時に作る | 0.01933 | 52 | 0.02088 | 240.6 | 14,955,344 |
| ANTLR4 / parse tree+walk | 規則の木 | token の位置 | あり | 0.02578 | 39 | 0.02649 | — | 43,763,576 |
| **ubnfc-rust(生成) / typed AST(arena)** | typed AST（arena のまま） | あり | 失敗時に作る | 0.05055 | 20 | 0.05227 | 384.0 | 8,397,633 |
| **ubnfc-rust(生成) / typed AST** | typed AST | あり | 失敗時に作る | 0.05825 | 17 | 0.05909 | 457.2 | 15,205,090 |
| tree-sitter / CST構築 | CST | あり | 回復して ERROR 節点 | 0.06667 | 15 | 0.06815 | — | — |
| tree-sitter / CST+走査 | CST | あり | 回復して ERROR 節点 | 0.07770 | 13 | 0.08233 | — | — |
| **ubnfc-java(生成) / typed AST** | typed AST | あり | 失敗時に作る | 0.12293 | 8 | 0.14684 | 922.2 | 160,031,080 |

### 1.3 100 KB（100,039 byte）、p52

| 実装 / モード | 作るもの | span | 診断 | µs/byte 最小 | MB/s | µs/byte 中央値 | 命令数/byte | 割当 B/parse |
|---|---|---|---|---:|---:|---:|---:|---:|
| fastjson2 / skipValue(何も作らない) | 何も作らない | なし | 位置つきの文だけ | 0.00125 | 801 | 0.00126 | 16.6 | 198,728 |
| serde_json / IgnoredAny(何も作らない) | 何も作らない | なし | 位置つきの文だけ | 0.00134 | 747 | 0.00150 | 19.6 | 8 |
| simd-json / tape(平らな列・span なし) | 平らな tape | なし | 位置つきの文だけ | 0.00164 | 611 | 0.00179 | 19.7 | 894,450 |
| Jackson / streaming(何も作らない) | 何も作らない | なし | 位置つきの文だけ | 0.00235 | 425 | 0.00238 | 35.0 | 760 |
| fastjson2 / JSON.parse(Map) | Map | なし | 位置つきの文だけ | 0.00407 | 246 | 0.00436 | 50.7 | 938,872 |
| simd-json / BorrowedValue(木・span なし) | 値の木（文字列は借用） | なし | 位置つきの文だけ | 0.00466 | 215 | 0.00478 | 56.7 | 1,242,010 |
| Jackson / readValue(Map) | Map | なし | 位置つきの文だけ | 0.00496 | 202 | 0.00511 | 60.6 | 926,880 |
| Jackson / readTree(JsonNode 木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00525 | 191 | 0.00548 | 56.9 | 922,720 |
| Gson / parseString(JsonElement 木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00613 | 163 | 0.00638 | 79.1 | 1,060,888 |
| Gson / fromJson(Map) | Map | なし | 位置つきの文だけ | 0.00647 | 155 | 0.00663 | 80.4 | 992,224 |
| simd-json / OwnedValue(木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00826 | 121 | 0.00857 | 78.1 | 1,275,576 |
| serde_json / serde_json::Value(木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00989 | 101 | 0.01082 | 73.4 | 1,368,174 |
| **ubnfc-java(生成) / 認識のみ(LL1)** | 何も作らない | なし | 失敗時に作る | 0.01036 | 97 | 0.01189 | 139.2 | 205,144 |
| **ubnfc-rust(生成) / 認識のみ** | 何も作らない | なし | 失敗時に作る | 0.01362 | 73 | 0.01395 | 173.2 | 36,577 |
| ANTLR4 / 認識のみ | 何も作らない（token 列は作る） | なし | あり | 0.01603 | 62 | 0.01789 | — | 2,790,784 |
| **ubnfc-java(生成) / 認識のみ** | 何も作らない | なし | 失敗時に作る | 0.01904 | 53 | 0.02155 | 248.1 | 1,498,240 |
| ANTLR4 / parse tree+walk | 規則の木 | token の位置 | あり | 0.02399 | 42 | 0.02445 | — | 4,487,136 |
| **ubnfc-rust(生成) / typed AST(arena)** | typed AST（arena のまま） | あり | 失敗時に作る | 0.03557 | 28 | 0.03937 | 372.2 | 885,400 |
| **ubnfc-rust(生成) / typed AST** | typed AST | あり | 失敗時に作る | 0.04186 | 24 | 0.04815 | 445.2 | 1,565,931 |
| tree-sitter / CST構築 | CST | あり | 回復して ERROR 節点 | 0.06032 | 17 | 0.06125 | — | — |
| tree-sitter / CST+走査 | CST | あり | 回復して ERROR 節点 | 0.07028 | 14 | 0.07107 | — | — |
| **ubnfc-java(生成) / typed AST** | typed AST | あり | 失敗時に作る | 0.10530 | 9 | 0.10997 | 911.4 | 15,674,344 |

### 1.4 10 KB（10,066 byte）、p52

| 実装 / モード | 作るもの | span | 診断 | µs/byte 最小 | MB/s | µs/byte 中央値 | 命令数/byte | 割当 B/parse |
|---|---|---|---|---:|---:|---:|---:|---:|
| fastjson2 / skipValue(何も作らない) | 何も作らない | なし | 位置つきの文だけ | 0.00120 | 835 | 0.00137 | 17.8 | 20,208 |
| serde_json / IgnoredAny(何も作らない) | 何も作らない | なし | 位置つきの文だけ | 0.00135 | 743 | 0.00146 | 19.5 | 8 |
| simd-json / tape(平らな列・span なし) | 平らな tape | なし | 位置つきの文だけ | 0.00166 | 601 | 0.00169 | 20.1 | 110,372 |
| Jackson / streaming(何も作らない) | 何も作らない | なし | 位置つきの文だけ | 0.00236 | 424 | 0.00244 | 32.2 | 720 |
| fastjson2 / JSON.parse(Map) | Map | なし | 位置つきの文だけ | 0.00414 | 242 | 0.00415 | 44.4 | 94,616 |
| simd-json / BorrowedValue(木・span なし) | 値の木（文字列は借用） | なし | 位置つきの文だけ | 0.00450 | 222 | 0.00459 | 56.2 | 145,020 |
| Jackson / readValue(Map) | Map | なし | 位置つきの文だけ | 0.00468 | 214 | 0.00501 | 54.4 | 92,704 |
| Jackson / readTree(JsonNode 木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00510 | 196 | 0.00535 | 49.1 | 92,336 |
| simd-json / OwnedValue(木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00603 | 166 | 0.00614 | 77.3 | 148,445 |
| serde_json / serde_json::Value(木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00606 | 165 | 0.00664 | 74.6 | 143,769 |
| Gson / parseString(JsonElement 木・span なし) | 値の木 | なし | 位置つきの文だけ | 0.00615 | 163 | 0.00630 | 78.2 | 107,800 |
| Gson / fromJson(Map) | Map | なし | 位置つきの文だけ | 0.00680 | 147 | 0.00696 | 81.1 | 100,912 |
| **ubnfc-java(生成) / 認識のみ(LL1)** | 何も作らない | なし | 失敗時に作る | 0.01046 | 96 | 0.01062 | 149.9 | 26,464 |
| **ubnfc-rust(生成) / 認識のみ** | 何も作らない | なし | 失敗時に作る | 0.01381 | 72 | 0.01415 | 173.0 | 22,241 |
| ANTLR4 / 認識のみ | 何も作らない（token 列は作る） | なし | あり | 0.01710 | 58 | 0.04080 | — | 274,712 |
| **ubnfc-java(生成) / 認識のみ** | 何も作らない | なし | 失敗時に作る | 0.01933 | 52 | 0.01953 | 240.8 | 152,456 |
| ANTLR4 / parse tree+walk | 規則の木 | token の位置 | あり | 0.02447 | 41 | 0.02646 | — | 442,616 |
| **ubnfc-rust(生成) / typed AST(arena)** | typed AST（arena のまま） | あり | 失敗時に作る | 0.03387 | 30 | 0.03442 | 359.0 | 108,503 |
| **ubnfc-rust(生成) / typed AST** | typed AST | あり | 失敗時に作る | 0.04022 | 25 | 0.04110 | 430.7 | 176,467 |
| tree-sitter / CST構築 | CST | あり | 回復して ERROR 節点 | 0.05998 | 17 | 0.06054 | — | — |
| tree-sitter / CST+走査 | CST | あり | 回復して ERROR 節点 | 0.06996 | 14 | 0.07082 | — | — |
| **ubnfc-java(生成) / typed AST** | typed AST | あり | 失敗時に作る | 0.09185 | 11 | 0.09585 | 844.2 | 1,579,488 |

### 1.5 silver-hawk（前回と同じ機械、load 17〜97）

1 MB:

| 実装 / モード | µs/byte 最小 | µs/byte 中央値 | 命令数/byte | 割当 B/parse |
|---|---:|---:|---:|---:|
| fastjson2 / skipValue(何も作らない) | 0.00115 | 0.00191 | 16.1 | 1,984,608 |
| serde_json / IgnoredAny(何も作らない) | 0.00137 | 0.00186 | 19.6 | 8 |
| Jackson / streaming(何も作らない) | 0.00199 | 0.00274 | 34.5 | 760 |
| simd-json / tape(平らな列・span なし) | 0.00207 | 0.00262 | 19.7 | 8,570,132 |
| fastjson2 / JSON.parse(Map) | 0.00390 | 0.00560 | 47.8 | 9,509,264 |
| simd-json / BorrowedValue(木・span なし) | 0.00461 | 0.00748 | 56.7 | 12,047,140 |
| Jackson / readTree(JsonNode 木・span なし) | 0.00472 | 0.00671 | 69.9 | 9,289,400 |
| Jackson / readValue(Map) | 0.00484 | 0.00608 | 55.7 | 9,331,608 |
| Gson / parseString(JsonElement 木・span なし) | 0.00615 | 0.00919 | 78.7 | 10,654,616 |
| Gson / fromJson(Map) | 0.00647 | 0.00986 | 81.4 | 9,967,672 |
| simd-json / OwnedValue(木・span なし) | 0.00687 | 0.01090 | 77.3 | 12,382,712 |
| **ubnfc-rust(生成) / 認識のみ** | 0.01035 | 0.01792 | 173.2 | 151,265 |
| **ubnfc-java(生成) / 認識のみ(LL1)** | 0.01119 | 0.01613 | 186.6 | 1,991,024 |
| serde_json / serde_json::Value(木・span なし) | 0.01377 | 0.02007 | 74.2 | 13,159,868 |
| **ubnfc-java(生成) / 認識のみ** | 0.01609 | 0.02659 | 240.6 | 14,955,344 |
| ANTLR4 / 認識のみ | 0.01752 | 0.02000 | — | 26,908,856 |
| ANTLR4 / parse tree+walk | 0.04071 | 0.05354 | — | 43,763,576 |
| **ubnfc-rust(生成) / typed AST(arena)** | 0.06885 | 0.14861 | 384.0 | 8,397,633 |
| **ubnfc-rust(生成) / typed AST** | 0.07293 | 0.17076 | 457.2 | 15,205,090 |
| tree-sitter / CST構築 | 0.09347 | 0.15612 | — | — |
| tree-sitter / CST+走査 | 0.10609 | 0.17636 | — | — |
| **ubnfc-java(生成) / typed AST** | 0.24565 | 0.31752 | 922.2 | 160,031,080 |

100 KB:

| 実装 / モード | µs/byte 最小 | µs/byte 中央値 | 命令数/byte | 割当 B/parse |
|---|---:|---:|---:|---:|
| serde_json / IgnoredAny(何も作らない) | 0.00114 | 0.00140 | 19.6 | 8 |
| fastjson2 / skipValue(何も作らない) | 0.00125 | 0.00158 | 16.6 | 198,728 |
| simd-json / tape(平らな列・span なし) | 0.00126 | 0.00184 | 19.7 | 894,450 |
| Jackson / streaming(何も作らない) | 0.00202 | 0.00268 | 35.0 | 760 |
| fastjson2 / JSON.parse(Map) | 0.00327 | 0.00365 | 50.7 | 945,208 |
| Jackson / readValue(Map) | 0.00349 | 0.00416 | 60.6 | 926,880 |
| Jackson / readTree(JsonNode 木・span なし) | 0.00360 | 0.00466 | 56.9 | 922,720 |
| Gson / parseString(JsonElement 木・span なし) | 0.00456 | 0.00639 | 79.1 | 1,060,888 |
| simd-json / BorrowedValue(木・span なし) | 0.00465 | 0.00548 | 56.7 | 1,242,010 |
| simd-json / OwnedValue(木・span なし) | 0.00574 | 0.00738 | 78.1 | 1,275,576 |
| Gson / fromJson(Map) | 0.00676 | 0.00774 | 80.4 | 992,224 |
| **ubnfc-java(生成) / 認識のみ(LL1)** | 0.00854 | 0.01168 | 139.2 | 205,144 |
| serde_json / serde_json::Value(木・span なし) | 0.00899 | 0.01260 | 73.4 | 1,368,174 |
| **ubnfc-rust(生成) / 認識のみ** | 0.01047 | 0.01349 | 173.2 | 36,577 |
| ANTLR4 / 認識のみ | 0.01549 | 0.02206 | — | 2,790,784 |
| **ubnfc-java(生成) / 認識のみ** | 0.01550 | 0.02048 | 248.1 | 1,498,240 |
| tree-sitter / CST構築 | 0.03812 | 0.09878 | — | — |
| ANTLR4 / parse tree+walk | 0.04222 | 0.05483 | — | 4,487,136 |
| **ubnfc-rust(生成) / typed AST(arena)** | 0.04772 | 0.07349 | 372.2 | 885,400 |
| **ubnfc-rust(生成) / typed AST** | 0.06328 | 0.10435 | 445.2 | 1,565,931 |
| tree-sitter / CST+走査 | 0.07906 | 0.12515 | — | — |
| **ubnfc-java(生成) / typed AST** | 0.12846 | 0.19632 | 911.4 | 15,674,344 |

10 KB:

| 実装 / モード | µs/byte 最小 | µs/byte 中央値 | 命令数/byte | 割当 B/parse |
|---|---:|---:|---:|---:|
| serde_json / IgnoredAny(何も作らない) | 0.00099 | 0.00123 | 19.5 | 8 |
| fastjson2 / skipValue(何も作らない) | 0.00110 | 0.00140 | 17.8 | 20,208 |
| simd-json / tape(平らな列・span なし) | 0.00112 | 0.00175 | 20.1 | 110,372 |
| Jackson / streaming(何も作らない) | 0.00161 | 0.00240 | 32.2 | 720 |
| Jackson / readValue(Map) | 0.00282 | 0.00450 | 54.4 | 92,704 |
| Jackson / readTree(JsonNode 木・span なし) | 0.00293 | 0.00413 | 49.1 | 92,336 |
| simd-json / BorrowedValue(木・span なし) | 0.00305 | 0.00516 | 56.2 | 145,020 |
| fastjson2 / JSON.parse(Map) | 0.00311 | 0.00409 | 44.4 | 94,616 |
| simd-json / OwnedValue(木・span なし) | 0.00441 | 0.00670 | 77.3 | 148,445 |
| Gson / parseString(JsonElement 木・span なし) | 0.00451 | 0.00632 | 78.2 | 107,800 |
| serde_json / serde_json::Value(木・span なし) | 0.00466 | 0.00614 | 74.6 | 143,769 |
| Gson / fromJson(Map) | 0.00578 | 0.00675 | 81.1 | 100,912 |
| **ubnfc-rust(生成) / 認識のみ** | 0.00883 | 0.01337 | 173.0 | 22,241 |
| **ubnfc-java(生成) / 認識のみ(LL1)** | 0.00906 | 0.01006 | 149.9 | 26,480 |
| ANTLR4 / 認識のみ | 0.01310 | 0.02010 | — | 274,712 |
| **ubnfc-java(生成) / 認識のみ** | 0.01632 | 0.01912 | 240.8 | 152,544 |
| **ubnfc-rust(生成) / typed AST(arena)** | 0.02719 | 0.03828 | 359.0 | 108,503 |
| **ubnfc-rust(生成) / typed AST** | 0.02884 | 0.04357 | 430.7 | 176,467 |
| ANTLR4 / parse tree+walk | 0.03383 | 0.04432 | — | 441,056 |
| tree-sitter / CST構築 | 0.04227 | 0.06490 | — | — |
| tree-sitter / CST+走査 | 0.05167 | 0.08220 | — | — |
| **ubnfc-java(生成) / typed AST** | 0.08037 | 0.11026 | 844.2 | 1,579,536 |

## 2. 前回からの変化

どちらも silver-hawk の 1 MB の最小値。前回の load は 11〜21、今回は 17〜97 なので、**今回のほうが不利な条件**。Rust のコンパイラも 1.98 から 1.100 に変わっている。

| ubnfc | 前回 µs/byte | 今回 µs/byte | 倍率 | 割当（前回 → 今回） |
|---|---:|---:|---:|---|
| Rust 認識 | 0.0133 | 0.0104 | 1.3 | 76.6 MB → 0.15 MB |
| Rust typed AST（所有） | 0.1813 | 0.0729 | 2.5 | 523 MB → 15.2 MB |
| Java 認識（既定） | 0.0524 | 0.0161 | 3.3 | 163 MB → 15.0 MB |
| Java 認識（LL(1) 表） | — | 0.0112 | 前回の既定から 4.7 | 2.0 MB |
| Java typed AST | 0.2305 | 0.2457 | 0.9 | 351 MB → 160 MB |

- **Java の typed AST の 1 MB だけは、時間が縮んでいない。** 割当は半分以下になったのに、負荷の高い機械ではキャッシュとメモリの取り合いで崩れる。小さい入力では縮んでいる（100 KB: 0.2045 → 0.1285、10 KB: 0.2062 → 0.0804）。p52 では 1 MB が 0.1229 で、100 KB の 0.1053 と大きく変わらない。
- 相手も同じ影響を受けている。serde_json `Value` は、同じ版なのに 0.0055 → 0.0138 になった。この列の比は前回とつなげて読めない。

## 3. 差の内訳

### 3.1 回数か、単価か

前回は「差のほとんどは typed AST の構築」と書いた。依頼にあった見立て「単価は ubnfc が安く、差は回数」を、命令数と 1 命令あたりの時間で確かめた（1 MB、p52 の時間 ÷ silver-hawk の命令数）。

| 組 | 命令数/byte | 比 | 1 命令あたり ps | 比 |
|---|---|---:|---|---:|
| Rust 認識 / `IgnoredAny` | 173.2 / 19.6 | 8.8 | 80 / 68 | 1.2 |
| Rust typed AST / `Value` | 457.2 / 74.2 | 6.2 | 127 / 156 | 0.8 |
| Java 認識 / Jackson streaming | 240.6 / 34.5 | 7.0 | 80 / 65 | 1.2 |
| Java typed AST / `readTree` | 922.2 / 69.9 | 13.2 | 133 / 75 | 1.8 |

**「差は回数」は今も当たっている。「単価は ubnfc が安い」は、Rust の typed AST だけで当たる。** 認識は単価も 2 割高い。Java の typed AST は、命令が 13 倍あるうえに単価も 1.8 倍高い。短命な object を 160 MB 作るので、キャッシュに収まらない。

### 3.2 Rust

callgrind、100 KB、1 parse あたり（認識 1,724 万命令、arena の typed AST 3,744 万命令）。

| 部分 | 認識 | typed AST（arena） |
|---|---:|---:|
| 規則の評価（認識は LL(1) 表の解釈） | 49.6% | 31.1%（event の記録を含む） |
| 字句の走査と照合 | 43.3%（うち走査の振り分け `ll1_scan` 26.4%） | 13.6% |
| 入力の前処理（`Input::new`） | 7.0% | 3.2% |
| event の走査（`occurrences`） | — | 17.2% |
| 木の構築 | — | 30.3% |
| 確保・射影・その他 | 0.1% | 4.6% |

- **LL(1) 表の解釈は、命令数では得をしていない。** 表を使わない参照経路は 144.3 命令/byte で、表の 173.2 より少ない。時間は機械によって割れ、silver-hawk では表が 3〜25% 速く、p52 では 8〜10% 遅い。
- **木の 1 節点に event が 13 個ある**（100 KB で 156,223 個 / 11,886 節点、1 個 32 byte）。作って、たどり、捨てている。1 MB では約 50 MB になり、1 命令あたりの時間が 96 ps（100 KB）から 132 ps に悪くなる。
- 1 MB が遅いのは page fault のせいではない。malloc が OS にメモリを返さない設定にしても、page fault はもともとほぼ 0 で、user の時間も大きくは変わらなかった。

### 3.3 Java

JFR、100 KB。

- 認識（既定）: 割当の 82% が `Session.Mark`（巻戻しの印）。CPU の標本は `sequence` 17.7%、`rule` 14.3%、`choice` 9.4% と、規則の評価に集まる。
- 認識（LL(1) 表）: 標本の 66.6% が `Ll1Machine.run`。次が 16 進の桁を二分探索で判定する `Arrays.binarySearch0` の 11.1%。
- typed AST: 標本は `firstValue` 19.0%、`collect` 8.9%、`join` 8.8%、`IdentityHashMap.put` 8.6%。割当の 36.8% が `Session.Match`。利用者が受け取る record と文字列は数 % だけ。

## 4. 試作で確かめた、詰められる幅

生成済みの LL(1) 表を、状態ごとの関数へ機械的に開いた。JSON を見分ける処理は無い（Java の木だけは、写像の record を組む部分を手で書いた）。製品のコードには入れていない。

| 試作 | いま µs/byte | 試作 µs/byte | 倍率 | 確かめたこと |
|---|---:|---:|---:|---|
| Rust 認識を関数に開く | 0.01829 | 0.00479 | **3.8** | 318 件で受理と位置が一致 |
| 上に、入力の前処理の直しを足す | 0.01829 | 0.00437 | **4.2** | 同上 |
| Rust の木（arena）を直接積む | 0.06338 | 0.00506 | **12.5** | 318 件の受理と位置、節点の数 |
| Java 認識を関数に開く（表あり → 試作） | 0.01718 | 0.00691 | **2.5** | UTF-8 として正しい 293 件で一致 |
| Java の typed AST を直接組む | 0.19665 | 0.00866 | **22.7** | 100 KB と 1 MB で、今の AST と `equals` |

1 MB、p52。このときは p52 にも負荷（load 5〜8）がかかっていたので、**絶対値は 1.2 の表とつなげず、比だけを読む**。Rust は同じプロセスで交互に、Java は別の JVM で続けて測った。silver-hawk でも、Rust の認識は 4.9 倍、木は 36 倍だった。

同じ計測の serde_json は、`IgnoredAny` が 0.00175、`Value` が 0.00853。試作の認識は `IgnoredAny` の 2.5 倍、span つきの木は `Value` より速い。

**試作に入っていないもの**: Rust の木は code point への位置の変換と写像の検査、Java の木は `nodeSpans` の公開と写像の検査。製品ではこの分だけ遅くなるので、issue の見込みは Rust 5〜8 倍、Java 8〜15 倍と、低めに置いた。

## 5. 立てた issue（効く順）

| issue | 対象 | 見込み | 根拠 |
|---|---|---|---|
| [#306](https://github.com/opaopa6969/ubnfc/issues/306) typed AST を `Match` を経ずに組む | Java | 8〜15 倍 | 試作 22.7 倍 |
| [#305](https://github.com/opaopa6969/ubnfc/issues/305) typed AST の arena を event を経ずに組む | Rust | 5〜8 倍 | 試作 12.5 倍 |
| [#307](https://github.com/opaopa6969/ubnfc/issues/307) LL(1) 表を関数として生成する | 両方 | 2.5〜4.9 倍 | 試作 |
| [#308](https://github.com/opaopa6969/ubnfc/issues/308) event の経路の二度の走査・位置の探索・token の複製をなくす | Rust | 約 1.3 倍 | 命令の内訳（試作なし） |
| [#309](https://github.com/opaopa6969/ubnfc/issues/309) 入力の前処理と文字クラスの判定を ASCII で速くする | 両方 | 1.1〜1.2 倍 | Rust は試作、Java は標本 |

**着手は #307 から**がよい。#305 と #306 は、その生成物を土台にできる。#305〜#307 は LL(1) で選択が確定する文法に効く。P4 のように当てはまらない文法には #308 が要る。

## 6. 正しさ（JSONTestSuite 318 件）

前回と同じ commit（`1ef36fa`）、同じ判定の作法。

| 実装 / 設定 | `y_` 受理 / 95 | `n_` 拒否 / 188 | `i_` 受理 / 35 |
|---|---:|---:|---:|
| **ubnfc Rust・Java（生成）** | 95 | **188** | 21 |
| serde_json | 95 | **188** | 21 |
| simd-json | 95 | **188** | 3 |
| Jackson 既定・厳格 | 95 | **188** | 21 |
| Jackson 寛容（14 個を全部 on） | 95 | 141 | 21 |
| Gson 既定（LENIENT） | 95 | 102 | 21 |
| Gson STRICT | 95 | **188** | 21 |
| fastjson2 `skipValue` + `isEnd` | 95 | 160 | 22 |
| fastjson2 `JSON.parse` | 95 | 151 | 16 |
| ANTLR4 | 95 | **188** | 21 |
| tree-sitter | 95 | **188** | 22 |

- 前回からある実装の件数は、どれも前回と同じ。
- **fastjson2 は、既定では正しくない JSON を受理する。** 読み飛ばしで 28 件、`JSON.parse` で 37 件（先頭の 0、`+1`、単引用符、余分なカンマなど）。速い理由の一部は検査を省いていることなので、ubnfc との比は割り引いて読む。
- simd-json が `i_` の多くを拒否するのは、範囲を超えた数値と、対になっていないサロゲートを誤りにするため。

318 件の判定は [`jsontestsuite-verdicts.tsv`](2027-01-02-json-libraries-remeasure/jsontestsuite-verdicts.tsv)。

## 7. 条件と再現

| もの | 版 | 固定の仕方 |
|---|---|---|
| serde_json / serde | 1.0.151 / 1.0.230 | `benchmarks/jsonlib/Cargo.lock`。serde_json は前回と同じ。serde 1.0.229 は取り下げられたので 1 つ上げた |
| simd-json | 0.19.0（新規） | 同上。SIMD は既定の実行時判定（2 台とも AVX2 以上） |
| Jackson / Gson | 2.22.3 / 2.14.0 | `scripts/fetch-json-libraries.sh`（sha256）。前回と同じ |
| fastjson2 | 2.0.67（新規） | 同上 |
| ANTLR4 / tree-sitter | 4.13.2 / 0.25.10 | `scripts/fetch-external-tools.sh`。前回と同じ |

- 入力は前回と byte 単位で同じ（sha256 を [`inputs.sha256`](../../examples/json/evidence/inputs.sha256) と照合）。1 KB は今回の依頼に無いので測っていない。
- silver-hawk: Ryzen 9 7950X、WSL2、Oracle JDK 21.0.9、CPU 30。p52: Core i9-8950HK（6 コア 12 スレッド）、Linux 7.0、OpenJDK 21.0.13.1、CPU 5。Rust は `rustc 1.100.1` の同じバイナリを 2 台で使った。Java は `-Xms2g -Xmx2g`。
- 暖機は、Java の全実装で「500 反復以上かつ 5 秒以上、最長 30 秒」にそろえた。1 MB の ubnfc Java typed AST は 30 秒で打ち切られ、p52 で約 200 回、silver-hawk で 70〜134 回。10 KB と 100 KB は 500 回以上回っている。
- Rust の `UBNFC_ARENA_ENTRIES` は前回と同じ 200,000,000。

```sh
export WORK=$(mktemp -d)
scripts/fetch-external-tools.sh && scripts/fetch-json-libraries.sh
benchmarks/scripts/prepare-external.sh
benchmarks/scripts/run-json-libraries.sh prepare
RUN_SECONDS=0.3 ROUNDS=3 benchmarks/scripts/run-json-libraries.sh bench
benchmarks/scripts/run-json-libraries.sh insn
benchmarks/scripts/check-jsontestsuite.sh && benchmarks/scripts/run-json-libraries.sh check
```

生の値は [`2027-01-02-json-libraries-remeasure/`](2027-01-02-json-libraries-remeasure/) にある。`p52.csv`・`silver-hawk.csv`（全部の周と、各セルの直前の load）、`insn.csv`、`callgrind-*.tsv`（上位の関数）、`jfr-*.txt`、`prototype-*.txt`（試作の計測）、`prototype/`（試作を作る script と driver）。
