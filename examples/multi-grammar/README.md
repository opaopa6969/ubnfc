# 1 つの文書を範囲ごとに別の文法で読む例（#275）

外枠の文法 1 つと子の文法 2 つを、1 つの生成 LSP サーバーで扱う例。どの区画をどの子の文法で読むかは、外枠の文法に書かず
（`@embedded` を使わず）、文法の外の表で決める。口の説明は [`docs/lsp-language-adapters.md`](../../docs/lsp-language-adapters.md#1-つの文書を範囲ごとに別の文法で読む275)。

| ファイル | 中身 |
| --- | --- |
| `sheet.ubnf` | 外枠。`section <名前> { … }` を並べる。区画の中身は `{}` 以外の字として読み飛ばす |
| `items.ubnf` | 子 1。`item <名前> = <数>;` |
| `calc.ubnf` | 子 2。`let <名前> = <数>;` と `print <名前>;` |
| `*.ir.json` | 上の IR（`ubnfc ir --grammar <ubnf> --out <ir>`） |
| `java/SheetRegions.java` | 外の表（`fruits` → items、`sum` → calc、`notes` → 登録の無い memo）で範囲を返す口と、子のサーバー |
| `java/ItemSections.java` | 区画の切り出し。Items を `item` で始まる行ごとに別々に読む |
| `rust/main.rs` | 同じ 2 つの口を Rust で書き、3 つの文法を 1 つの crate に入れたサーバー |

```
// 表で文法を選ぶ例
section fruits { // 🍎
  item apple = 120;
  item pear = x;
}
section sum {
  let a = 1;
  print a;
}
section notes {
  なんでも書ける
}
```

`fruits` の中身は Items、`sum` の中身は Calc で読み、診断・補完・hover・定義・参照・記号・折りたたみ・semantic tokens は
文書全体の位置で返る（試験の fixture の文書は、これに複数行のコメントなどを足したもの）。`notes` の文法 `memo` はサーバーに登録していないので、その区画に警告が 1 つ出る。

## 複数の文法のパーサーを 1 つのサーバーに入れる（#270 と組み合わせる）

3 つの文法のパーサーは、共通部分（Java は api・internal・rt、Rust は rt）を 1 組にして同じ出力先に生成する。

### Java

```sh
# パーサー（共通部分 example.multi.support を 1 組）
for g in sheet items calc; do
  java -cp ubnfc-java.jar org.unlaxer.ubnfc.java.Main --ir examples/multi-grammar/$g.ir.json --out out \
    --package example.multi.$g --no-emit-driver --support-package example.multi.support
  java -cp ubnfc-lsp.jar org.unlaxer.ubnfc.lsp.Main --emit-lsp --ir examples/multi-grammar/$g.ir.json --out out \
    --package example.multi.$g.lsp --parser-package example.multi.$g --support-package example.multi.support
done
cp examples/multi-grammar/java/*.java out/example/multi/
javac -d classes $(find out -name '*.java')
# 外枠のサーバーに範囲の口を渡す
java -cp classes example.multi.sheet.lsp.ServerMain --regions example.multi.SheetRegions
# 区画の切り出し
java -cp classes example.multi.items.lsp.ServerMain --regions example.multi.ItemSections
```

`SheetRegions.languages()` が子のサーバー（`new example.multi.items.lsp.LanguageServerImpl()::exchange` など）を返し、
外枠の `sheet` は `ServerMain` 自身のサーバーになる。

### Rust

```sh
# 共通部分（host/src/ubnfc_support）は 1 組。同じ bytes なら書き直さない
for g in sheet items calc; do
  ubnfc-rust --ir examples/multi-grammar/$g.ir.json --out host/src/$g --emit-lsp \
    --support-module crate::ubnfc_support --support-out host/src/ubnfc_support
done
cp examples/multi-grammar/rust/main.rs host/src/main.rs   # host/Cargo.toml の bin の path に指定する
```

`main.rs` は `sheet::lsp::RegionServer::new(sheet_regions)` に、`sheet`・`calc`・`items` の各モジュールの
`lsp::Server` を `exchange` で登録し、`sheet::lsp::serve_regions_stdio` で stdio を回す。

## 試験

- Java: `mvn -Plsp -pl ubnfc-lsp -am test -Dtest=RegionServerTest -Dsurefire.failIfNoSpecifiedTests=false`
- Rust: `cargo test -p ubnfc-rust --test lsp regions_match_shared_java_fixture`

どちらも上の手順どおりに生成・コンパイルし、[`fixtures/lsp/regions.json`](../../fixtures/lsp/regions.json) の要求を stdio で流して、
同じ応答になることを確かめる。
