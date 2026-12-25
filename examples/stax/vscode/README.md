# stax の生成 LSP と VSIX（段階4）

`.stax` の構文・未定義参照の診断、定義ジャンプ、補完、hover を使う拡張。
サーバは既存の `--emit-lsp` だけで生成する。Rust の型検査器との統合は含まない。
名前が未定義なら警告を出すが、スタック効果・型の誤りは `stax --check` で検査する。

## 生成・build・起動

repository ルートから、stable Rust、SDKMAN の JDK 21 / Maven を使う。
VSIX も JDK だけで組む。Node.js と npm は要らない（#271）。ここでは JDK 21.0.9、Maven 3.9.9 で検証した。

```sh
# 初回の Maven 依存取得を許す。取得済みなら MAVEN_FLAGS を省略して offline build。
MAVEN_FLAGS= bash examples/stax/scripts/build-lsp.sh

# stdio LSP。stdout は JSON-RPC 用なので、通常の端末から入力して使うものではない。
java -jar examples/stax/vscode/server-dist/ubnfc-stax-lsp-server.jar

# protocol・TextMate・回復配置の golden を照合する通常 CI の入口。
RUSTUP_TOOLCHAIN=stable cargo test --offline -p ubnfc-harness --test stax_lsp

# ubnfc-lsp --emit-vsix でローカル VSIX（package.json も生成する）→ check-vsix.py で中身を検査。publish は行わない。
MAVEN_FLAGS= bash examples/stax/scripts/build-lsp.sh --vsix

# VSIX の client と生成サーバーの往復（Node.js の標準の機能だけ。npm の package は使わない）。
node scripts/vscode-client/check.cjs --vsix examples/stax/vscode/target/ubnfc-stax-0.1.0.vsix
```

VSIX は `target/ubnfc-stax-0.1.0.vsix`、サーバは
`server-dist/ubnfc-stax-lsp-server.jar`。いずれもこのディレクトリ以下。
CI の `cargo test --workspace` は VS Code と npm を使わず、生成した fat jar に
Content-Length 付き JSON-RPC を送って検証する。

## 生成元と生成物

| 入力・処理 | 出力（このディレクトリからの相対パス） |
|---|---|
| `../stax.ubnf` → `ubnfc ir` | 一時ディレクトリの `stax.ir.json` |
| 同じ IR → `ubnfc-java --no-emit-driver` | `server/target/generated-sources/ubnfc/org/example/stax/` の parser・typed AST・runtime |
| 同じ IR → `ubnfc-lsp --emit-lsp` | 上記の `lsp/` 以下の12クラス。パーサの既存ファイルは変更しない |
| `--emit-tmlanguage` | `syntaxes/stax.tmLanguage.json`（`../lsp/golden/` と照合） |
| Maven shade | `server-dist/ubnfc-stax-lsp-server.jar` |
| `ubnfc-lsp --emit-vsix`（package.json・同梱 client・生成サーバ・文法・README など） | `target/ubnfc-stax-0.1.0.vsix` |

`server-dist/generation.json` は文法・IR・各生成 Java ファイル・TextMate の SHA-256 と
パッケージの対応を持つ。絶対パスと時刻を入れない。build は作業ディレクトリを root に揃え、
LSP 生成の前後でパーサの全ファイルが byte 一致することも検証する。
生成ソースは手編集・commit しない。追跡するのは文法、build 手順、言語の設定・README などの同梱物、
pom、観測結果の golden。拡張の package.json と client は `--emit-vsix` が生成・同梱する（手書きの client はない）。jar / VSIX の zip 時刻を含む byte 再現性までは要求しない。

## 自動検証の実測

`../scripts/lsp-protocol.py` は `../lsp/fixtures/` を開き、全応答を
`../lsp/golden/protocol.json` と照合する。絶対 URI の接頭辞だけを `fixture:///` に置換し、
候補・range・メッセージは加工しない。型宣言と局所宣言の同じ行の前に `😀` を置き、
code point から UTF-16 への変換も期待位置と照合する。

| 検証 | 結果 |
|---|---|
| 語・型・局所束縛・明示 import・フィールドの definition | 一意の名前では各1か所。URI と宣言開始位置も照合 |
| 未定義の `missing` | Warning 1件。位置と綴りを照合 |
| 語の宣言・primitive・語の参照の hover | 各規則の `@doc` を表示。利用者の語ごとの説明生成ではない |
| 型位置 / 本体位置の completion | 型位置に `Int` があり `dup` は無い。本体位置はその逆 |
| `.` の直後の不完全入力 | 候補は空。フィールド専用候補を文法注釈だけで保証しない |
| 壊れた文書 → 修正した全文の didChange | Error 診断を返し、修正後は診断ゼロ・definition 復帰 |
| didClose | 診断を空にし、索引を破棄。古い定義を返さない |

現行生成器の限界もテストで固定する:

- `use "library.stax" ( imported ) ;` の参照は、**同じ文書の ImportName** へ跳ぶ。
  実際の library を開いても別ファイルの定義へは跳ばない。ファイルの実在・明示名の
  実在・循環は段階3の checker が検査する。
- definition / hover / completion は scope event の順序と宣言規則の完了位置に従う。
  他の語の局所名・登録前の自己名・前方名は候補に出さない。同じ語の let 更新は後勝ち。
  引用は独立 scope ではなく、入れ子内の let もその語の束縛を更新する。
- 2つの struct に同名 `x` があると `.x` の definition は2候補。
  文法だけではスタック上の型から1候補を決められない。重複名でもこの例の scope 診断は空。
- 補完位置は期待規則の `@catalog(context=…)` で分類し、可視宣言の種別を照合する。
  catalog は宣言の型を記録していないため、build-lsp.sh（Java）と
  `scripts/build-rust-vscode-servers.sh stax`（Rust、#276）が
  [`lsp/declaration-contexts.txt`](../lsp/declaration-contexts.txt) の
  `--declaration-context Rule=context[,context]` を反復指定する。
  型は TypeDef / StructDef、語は WordDef / MacroDef / LetBind / ImportName / Variant / StructDef、
  フィールドは FieldDecl。未指定の文法では従来の無分類候補を維持する。
  設定は LSP 生成器だけが解釈し、parser / IR / 本番文法は変わらない。
- references / rename は既存の文書内の綴り単位。型によるフィールドの一意解決は提供しない。
- `: before ( -- ) ;\n: broken ( ` の不完全入力でも、単独で成功する正常前半を再解析し、
  before の定義・その前半の参照・補完・folding を保持する。全文診断のメッセージと
  `data.analysis=prefix` / `data.indexedThroughCp`、scope 診断の `code=scope-prefix`、
  補完の detail で部分索引と区別する。壊れた定義の内部や後半は推測で索引化しない。
  修正・空文書への置換・close・同じ URI の再 open で古い宣言を残さない。
- 前半探索は最遠失敗位置以下から code point ごとに切断位置を後退し、
  requireFullInput=true で単独成功した最長の前半だけを採用する。
  全文成功時の追加解析は無い。失敗時は最悪で入力長に比例する回数の再解析が必要。
  増分解析や途中の parser 状態の持ち出しは行わない（#18 の設計判断は維持）。

[#49](https://github.com/opaopa6969/ubnfc/issues/49) の語を跨ぐ束縛・入れ子引用・同名更新・
宣言順・型/語/フィールド補完は protocol golden で検証する。
実ファイルへの横断解決や型によるフィールド解決は範囲外。

## 回復配置の評価

`../scripts/lsp-recovery.py` は `mktemp -d` に評価用文法を作り、原文・WordDef 回復・
TopLevel 回復を生成する。本番 `stax.ubnf` は変更しない。結果は `../lsp/golden/recovery.json`。

| 配置 | 正常な struct と main | 壊れた引用の後の after | strict |
|---|---|---|---|
| 回復無し（原文） | 宣言 x / Point / main を保持 | 全文失敗、宣言は rollback | 0 |
| `@recovery(sync=';') WordDef` | 回復が後続候補を横取り。宣言が全て消える | after は保持 | 5、W-RECOVERY-IN-CHOICE |
| `@recovery(sync=';') TopLevel` | 原文と同じ観測を保持、回復ゼロ | after を保持し回復領域を返す | 0 |

壊れた入力は `: broken ( -- ) [ ;\n: after ( -- ) ;\n`。
TopLevel 案では API が ok=true、回復 span=[0,19] / skippedSpan=[0,18] を返す。
#50 で生成 LSP は primary が成功した場合も、採用済みの recoveries を全件 Error 診断へ写す。
`code=recovery`、`data.origin=recovery`、ruleId / mode / expected / skippedRange を付け、
診断 range と関連情報の URI は既存の Positions で code point から UTF-16 へ変換する。
expected は parser の回復領域が持つ集合そのもの。修正・空文書・close 後に診断を残さない。
`recovery.json` は最小例・実際の after 参照・同一行の BMP 外文字を含む複数回復を API と
stdio protocol で照合し、primary 成功・全領域の Error・after のジャンプ・復帰を検証する。

**分離の判断**: TopLevel 回復はエディタの評価用コピーに限定し、既定 VSIX も本番の
strict 文法を使い続ける。回復 marker を型検査器の通常入力へ混ぜず、正常前半の索引だけでも
strict 文法の編集を支援できるため。回復付き IR の LSP を生成する機能自体は利用できる。
本番 stax.ubnf・通常の strict 検証・構文拒否ケース・型検査器の受理範囲は変えない。
既存の ParseResult.recoveries / scope event / lexical だけを使い、front 拡張や新しい parser
公開契約は不要。rollback / memo / canonical AST の契約を維持する。
[#50](https://github.com/opaopa6969/ubnfc/issues/50) の回復診断と正常前半保持は通常 CI で検証する。

## 実機での確認結果（2026-12-25）

VS Code 1.151.1（linux-x64）、Ubuntu 22.04.3 LTS（WSL2 + WSLg）、Oracle JDK 21.0.9 で確かめた。
生成 commit は `7e3aa8bd61eacea2dc0aa5109cce2f3a26fc1f8d`。VSIX は 213 ファイル。
専用の user-data / extensions に導入し、[`scripts/vscode-check`](../../../scripts/vscode-check/) の台本で画面を操作した。
[画像](../../../docs/reports/evidence/2026-12-25-vscode/stax.png)と
[観測値](../../../docs/reports/evidence/2026-12-25-vscode/results.json)（`stax-java`）を残してある。

```sh
bash examples/stax/scripts/build-lsp.sh --vsix
"$APP/bin/code" --user-data-dir "$W/user" --extensions-dir "$W/ext" \
  --install-extension "$PWD/examples/stax/vscode/target/ubnfc-stax-0.1.0.vsix"
UBNFC_CHECK_EXT="$W/ext" bash scripts/vscode-check/run.sh "$APP" "$W/b/stax" "$W/out" stax stax-java
```

| 項目 | 結果 |
|---|---|
| LSP の起動 | `.stax` を開くと同梱の jar が 1 プロセス動く |
| 未定義語 | `missing`（11:3-11:10）に Warning の波線。問題パネルにも出る |
| 定義ジャンプ（F12） | 語 `square`→5:3、型 `Count`→2:15、`Point`→3:8、局所束縛 `local`→7:19、`.x`→3:16 |
| `use` の `imported` | 同じ文書の 4:22 へ跳ぶ。`library.stax` を開いていても別ファイルへは跳ばない |
| 同名フィールド | `fields.stax` の `.x` は 2 候補で、一覧が開く。診断は空 |
| 同名の局所束縛 | 同じ語の中の宣言へ跳ぶ |
| `@doc` の hover | 語の宣言・`dup`・語の参照の 3 つで表示 |
| 補完 | 型位置は型だけ（`Int`・`Count` など）、本体位置は語だけ（`dup` など） |
| 不完全な入力 | `: broken ( ` で Error の波線。前半の `before` の定義は保つ。続きを打つと診断が消え、定義も戻る |
| references / rename | 文書内の綴り単位（`square` は 2 か所） |
| 閉じる | 診断が消える |

上の制約の記述と実機の動きは一致した。

**問題**: 直す前は `--stdio` を拒否してサーバーが起動しなかった。`$/setTrace` の例外と、終了後に JVM が残る問題も
含めて直した（[報告書](../../../docs/vscode-manual-check-2026-12.md)）。直した後の Java 版に残る問題はない。
Rust 版で Java 版と違った同名フィールドの候補と補完の種別分けは、[#276](https://github.com/opaopa6969/ubnfc/issues/276) で
Rust の生成器に宣言の種別を足して直した。2026-12-26 に同じ台本を Rust 版（`UBNFC_CHECK_BACKEND=rust`）と Java 版で流し、
どちらも 19 項目すべて期待どおりだった（[観測値](../../../docs/reports/evidence/2026-12-26-vscode-276/results.json)、
[同名フィールドの候補一覧](../../../docs/reports/evidence/2026-12-26-vscode-276/stax-rust-field-candidates.png)）。

macOS と Windows は未確認。公開・配布の範囲は変えていない。

## 実機で試す手順

```sh
stax_code_work=$(mktemp -d)
code --password-store=basic --user-data-dir "$stax_code_work/user" \
  --extensions-dir "$stax_code_work/extensions" --install-extension \
  examples/stax/vscode/target/ubnfc-stax-0.1.0.vsix
code --password-store=basic --user-data-dir "$stax_code_work/user" \
  --extensions-dir "$stax_code_work/extensions" examples/stax/lsp/fixtures/navigation.stax
```

問題パネルで missing の警告、F12 で語・型・局所名の移動、hover、型/本体位置の補完、
壊した文書を修正後の復帰を確認する。Java は JDK 21 以上。
必要なら `ubnfcStax.java.path` / `ubnfcStax.server.jarPath` / `ubnfcStax.server.jvmArgs` を設定する。
LSP の引数は `ubnfcStax.server.lspArgs`、差し込み部品の jar は `ubnfcStax.server.classpath`
（[Java のサーバーへの引数と差し込み部品](../../../docs/vscode-java-server-args.md)、#277）。
終了後に専用ディレクトリを削除する。
Marketplace 等への公開は含めない。
