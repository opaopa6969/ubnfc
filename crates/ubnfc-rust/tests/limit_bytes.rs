//! @limit 導入前（bbef8bbe）の JSON 文法の IR と生成ファイルを固定する。
use ubnfc_front::{ir, packages::sha256, pipeline::compile};
use ubnfc_rust::{emit, EmitOptions};

#[test]
fn unchanged_bytes_without_limit() {
    let path = "../../examples/json/json.ubnf";
    assert!(!std::fs::read_to_string(path).unwrap().contains("@limit"));
    let compiled = compile(path, &|p| std::fs::read_to_string(p)).unwrap();
    assert!(
        ir::to_canonical_json(&compiled.ir).as_bytes()
            == include_bytes!("../../../ir/examples/json-v2.ir.json")
    );
    let generated = emit(&compiled.ir, &EmitOptions::default()).unwrap();
    // 基準は #284 で実行時の API（ParseResult::farthest_cp）を足した後の値（その前は #269 の cursor_contexts の後の
    // 0d2debae…）。@limit と capture の説明（`@doc('@名前 説明')`）の導入では変わっていない（tests/capture_docs.rs）。
    // ファイル名順に名前と内容を長さ付きで連結する。
    let mut bytes = Vec::new();
    for (name, source) in generated.files {
        for part in [name, source] {
            bytes.extend((part.len() as u64).to_le_bytes());
            bytes.extend(part.as_bytes());
        }
    }
    assert_eq!(
        sha256(&bytes),
        "bbc7bd05e2bc0c33805ed5fa428c477c1e88a6fbc596c15215896f3919e0f017"
    );
}
