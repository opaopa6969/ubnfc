# Classic の引数付き規則の corpus

`cases.json` は Classic の `spec-corpus/parameterized-rules/cases.json` の原本。元コミットと SHA-256 は [manifest](../manifest.json) に記録している。

受理、AST、拒否段階と診断は [共通の差分テスト](../README.md) が検証する。共通の 24 入力を Rust と Java の生成 consumer に渡す。拒否する 25 文法は Classic と同じ段階・code・本文・CP 位置で拒否する（#160）。入れ子 capture の既存差は、担当 issue と観測値を併記する。
