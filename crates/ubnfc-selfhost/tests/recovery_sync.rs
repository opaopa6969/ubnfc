//! Classic の回復の共通コーパス（`fixtures/spec-corpus/README.md`）の文法を、手書きと自己ホストの
//! 両 frontend で読む（#302）。同期文字列の読み取りと検査は、同じ AST の上で動く。
use serde_json::Value;

#[test]
fn both_frontends_read_the_same_recovery_annotations() {
    let mut checked = 0;
    for text in [
        include_str!("../../../fixtures/spec-corpus/recovery/corpus.json"),
        include_str!("../../../fixtures/spec-corpus/recovery/partial.json"),
        include_str!("../../../fixtures/spec-corpus/recovery/invalid.json"),
    ] {
        for case in serde_json::from_str::<Vec<Value>>(text).unwrap() {
            let source = case["grammar"].as_str().unwrap();
            let manual =
                ubnfc_front::syntax::parse_file(source).unwrap_or_else(|e| panic!("{source}: {e}"));
            let generated =
                ubnfc_selfhost::parse_file(source).unwrap_or_else(|e| panic!("{source}: {e}"));
            assert_eq!(generated, manual, "{source}");
            checked += 1;
        }
    }
    assert_eq!(checked, 20 + 6 + 4);
}
