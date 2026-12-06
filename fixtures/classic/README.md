# Classic 差分テスト

`manifest.json` に元リポジトリ、完全 SHA、取得したファイルのパス、原本の SHA-256 を記録する。テストは常に同梱ファイルをハッシュで検証し、`UNLAXER_PARSER_DIR` を指定したときは指定コミットの Git blob とも比較する。同梱ファイルのライセンスは [LICENSE](LICENSE) にある。

```sh
cargo test -p ubnfc-rust --test classic_parameterized
mvn -q -pl ubnfc-java test -Dtest=ClassicParityTest
```

Cargo の通常の workspace テストと Maven の通常のテストに含まれる。Maven 側は Cargo で共通の front と比較処理を起動し、Maven がコンパイルした Java generator を使う。いずれも対象文法を IR 化し、生成した consumer をコンパイルして JSON Lines driver から実行する。既定、memo 無効、最適化無効、LL(1)、scan の各モードで、受理・カーソル・AST・mapping・scope・回復の観測値を比べる。

`differences.json` のキーは fixture 系統・文法・入力 ID。元の行に ID が無い場合は 0 始まりの添字を使う。文法全体の差は入力 ID を持たない。Classic の期待値は原本が持つ。対照は既決差（`intentional`）、未対応（`unsupported`）、未解決差（`unresolved`）を記録し、理由と ubnfc の観測値を固定する。新しい差、差の内容の変更、解消した差の記録の残存を CI が検出する。token stream や autoCommit を要求する文法の `partialCoverage` は、通常 parser でも一致する対照を機能の一致件数から外す。

AST を持つ fixture は型、全 field、CP span を再帰比較する。入力によって Classic が提供する範囲は異なる。引数付き規則と再帰 helper の構文失敗には主位置だけを持つ行がある。common-field の表は accessor の値と span を提供する。family-projection は通常 parse の先頭候補を使い、候補の再選択は #189 で検証する。CST、Classic 固有の反転・MatchOnly、評価器、候補列はこの比較に含めない。
