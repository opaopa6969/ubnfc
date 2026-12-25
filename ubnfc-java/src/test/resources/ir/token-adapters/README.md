# token adapter の文法の IR（#287）

`TokenAdapterRelease17Test` が、token adapter（`ADAPTER`）を使う文法の生成物を `--release 17 -Xlint:all -Werror`
でコンパイルし（生成物の最低 Java は 17、D-081）、解析の結果を確かめるために使う。

| IR | 元の文法 |
| --- | --- |
| `builtins.ir.json` | `fixtures/classic/token-adapters/builtins.ubnf`（組み込みの adapter） |
| `custom.ir.json` | `fixtures/classic/token-adapters/custom.ubnf`（custom の adapter。provider は試験の中で書く） |

再採取の手順（repo root）:

```sh
for name in builtins custom; do
  cargo run -q --release --bin ubnfc -- ir --grammar "fixtures/classic/token-adapters/$name.ubnf" \
    --out "ubnfc-java/src/test/resources/ir/token-adapters/$name.ir.json"
done
```
