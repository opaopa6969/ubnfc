# Rust エディタ API と wasm C ABI（#92）

`ubnfc-rust --ir ir/examples/stax.ir.json --out /path/to/generated --emit-editor --no-emit-driver` で生成する。
`--emit-editor` の既定は false。parser / runtime / AST / metadata の内容は変わらない。
有効時だけ `editor.rs` と wasm の入口を追加し、`mod.rs` の公開 module と Cargo の lib 入口を足す。
`--emit-lsp` とは独立して指定でき、併用もできる。第三者の runtime 依存は追加しない。

## Rust からの利用

```rust
use ubnfc_generated::editor;
let diagnostics = editor::diagnostics("/* 😀 */ : main ( -- ) 😀 ;");
let completions = editor::completions("ma", 2);
let tokens = editor::semantic_tokens(": main ( -- ) 12 drop ;");
let hover = editor::hover(": main ( -- ) ;", 0);
```

戻り値は既存の std の JSON 実装 `editor_json::Json`。`Json::write` で文字列にできる。
すべての入力は UTF-8 の Rust `str`、カーソルは **code point**。
文書外の補完カーソルは末尾に丸め、終端の外の hover は null を返す。
診断と hover の `rangeCp: [start, end]` は半開区間、`range` は LSP と同じ 0 始まりの UTF-16 行・桁。
CR、LF、CRLF とサロゲートペアは Java LSP の Positions と同じ規則で変換する。
終端が CRLF の途中で終わる場合、CR 直後の座標は前の行に属し、その終端の長さに CR の1桁を含む。
この Java の境界規則も `line-endings.json` を両 backend と wasm に流して固定する。

| 関数 | JSON の形 |
|---|---|
| `diagnostics(text)` | 配列。`kind`, `message`, `severity`（1〜4）, `rangeCp`, `range`。構文診断には `expected`（書ける終端。D-171）、回復には `recoveryId`, `mode`, `skippedRangeCp`, `skippedRange`、同期終端があれば `syncRangeCp`, `syncRange` |
| `completions(text, cursor_cp)` | `label`, `kind`, `detail` の配列。最遠位置で書ける終端（`expected_terminals`）から綴りを選び、識別子の前半で絞る。kind は keyword=14、operator=24、variable=6。終端の候補は、カーソル下の語の始まりに書いて構文の誤りにならないもの（`editor::fits`）だけで、前半の解析がそこまで届かなければ出さない（#284）。重複を除いて UTF-16 のラベル順 |
| `semantic_tokens(text)` | `tokenTypes: ["keyword","operator","string","number","variable"]` と `data`。data は LSP の deltaLine / deltaStart / UTF-16 length / type index / modifiers=0 の5つ組。複数行の終端は改行を除いて分割 |
| `hover(text, cursor_cp)` | `contents: {kind:"markdown", value:...}`, `rangeCp`, `range`、または null。終端の綴り、規則名、規則の `@doc` |

診断は構文・資源等、採用済み回復、scope、注入した意味診断の順。
回復 ID と範囲は #99 の D-112 の採用済み結果を再利用する。
trailing_input の表示位置には Java LSP と同じ farthest を使う。
syntax の主位置はパーサ結果をそのまま使い、エディタ側で書き換えない。
D-165 から、正の先読みの後の失敗も両 backend とも max(consumed, matched) に置く
（既存の `lookahead-failure` の `a` は両方 CP 1。以前の Rust は CP 0 だった）。
共通 Stax・回復 fixture の位置は一致する。

semantic tokens と hover は、全文が失敗したら最遠位置以下で単独に解析成功する最長の前半を使う。
これは Java Analysis の既存契約で、後退探索の費用も同様に掛かる。
補完は推測した全キーワード一覧を足さず、解析器が公開した `expected_terminals`（D-171）を使う。
候補はその位置に書けるが、1 語足しただけで全文の解析が成功するとは限らない。
`diagnostics_from_parse` に自分の解析結果を渡すときは、`ParseOptions { expected_terminals: true, .. }` で解析する。
頼まない結果では期待値が空になり、「ここでは解析できません」とだけ出る。

## 意味側の差し込み口

`Editor` に参照を渡す。グローバル登録や新しい依存は要らない。

```rust
use ubnfc_generated::editor::{Editor, CompletionProvider};
struct Schema;
impl CompletionProvider for Schema {
    fn identifiers(&self, _text: &str, _cursor_cp: usize) -> Vec<String> {
        vec!["customer".into(), "count".into()]
    }
}
let schema = Schema;
let editor = Editor { completion_provider: Some(&schema), ..Default::default() };
let candidates = editor.completions("cu", 2); // customer
```

- `Validator::validate(text, parsed)` は `Vec<SemanticDiagnostic>` を返す。注入時には AST を含む解析結果を渡す。範囲は文書内へ丸め、severity は1〜4へ丸める。
- `CompletionProvider::identifiers(text, cursor_cp)` は識別子名を返す。重複除去・前半一致・ソートは共通層が行う。
- `HoverProvider::documentation(text, cursor_cp)` は説明文を返し、既定の説明に追加する。終端が無ければカーソルの空範囲を使う。
- 口を注入した Editor の JSON 境界は `editor.request(input)`（#268）。既定の `editor::request` と wasm の
  `ubnfc_editor_request` には口が無い。wasm で口を使うときは、生成 crate に依存する自分の crate から `Editor { … }.request` を呼ぶ。
- 同じ 3 つの trait は生成 LSP にも渡せる（`lsp::Server::with_semantic_validator` など、#268）。
  LSP は言語側の補完の候補を `editor::fits` で確かめ、その場に書いて構文の誤りになる名前を出さない。
  Editor の `completions` は、終端の候補だけをこれで確かめ、言語側の候補は確かめない。詳しくは [生成 LSP の言語アダプター](lsp-language-adapters.md) の
  「意味の診断・補完の候補・hover・意味の直し方」。

#100 の scope/capture/context 契約のうち既存の公開 scope 診断は利用する。
宣言の可視性・catalog/context を使う自動識別子補完や記号の hover は #112、
正常前半の scope 診断と publishDiagnostics の詳細な統合は #111、LSP semantic tokens の dispatch は #114 が担当する。
この API の識別子候補は言語側が trait から渡せる。

## wasm の呼び出し規約

```sh
cargo build --manifest-path /path/to/generated/Cargo.toml --release --target wasm32-unknown-unknown --lib
node scripts/check-editor-wasm.mjs /path/to/generated/target/wasm32-unknown-unknown/release/ubnfc_generated.wasm fixtures/editor/stax.json
```

JSON 要求は `{"method":"hover","text":": main ( -- ) ;","cursor":0}`。
method は上記4関数名、`text` は必須、hover/completions の `cursor` は非負整数。
任意の `"locale":"en-US"` を足すと、診断・補完・hover の説明の文が英語になる（無い・知らない言語なら日本語、#272）。
応答は上表の JSON。不正 JSON・UTF-8・要求は `{"error":"..."}`。
標準の wasm 入口は既定の Editor を使う。言語側で trait を注入する場合は Rust 側の呼び出し口を組み立てる。

C ABI の export は次の3つと `memory`。wasm-bindgen は使わない。

1. `ubnfc_editor_alloc(length: u32) -> u32` で入力を確保する。0 byte または16 MiB超は0。確保した領域へ UTF-8 JSON を書く。
2. `ubnfc_editor_request(pointer: u32, length: u32) -> u64`。戻り値の下位32bitが応答ポインター、上位32bitが応答byte長。JavaScript では BigInt で取り出す。呼び出し後は memory が拡張され得るのでビューを作り直す。
3. 応答を読み終えたら入力と応答をそれぞれ `ubnfc_editor_free(pointer, length)` で解放する。

request は入力の所有権を取らない。free は alloc/request が返した未解放領域と**正確な長さ**に対して1回だけ呼ぶ。
任意のポインター、領域外の長さ、解放後のアクセスは C ABI の契約違反。
`free(0,0)` は何もしない。Rust パーサの `forbid(unsafe_code)` は維持し、ポインター操作は wasm 専用の `editor_abi.rs` に限定する。

## 自動検証

- `cargo test --workspace` に `crates/ubnfc-rust/tests/editor.rs` が入り、既定生成物の byte 不変、Stax の4関数、3種の回復、意味側3 trait、エラー要求を検証する。
- Maven の既存 LSP テスト対象に `EditorParityTest` が入り、同じ `fixtures/editor/*.json` を Java LSP へ流す。診断は位置と回復時の skippedRange、その他は全結果を比較する（hover の Rust 固有 rangeCp だけ除く）。
- wasm CI は Stax を opt-in 生成して cdylib をビルドし、同じ golden を実 wasm C ABI へ流す。入力不正と解放も検証する。
