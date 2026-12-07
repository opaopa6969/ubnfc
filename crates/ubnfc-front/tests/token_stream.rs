//! #176: pin した Classic の token stream profile 拒否表。
use serde_json::Value;
use ubnfc_front::pipeline::validate_file;

#[test]
fn classic_token_stream_profile_diagnostics() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../fixtures/classic/token-stream/invalid.json"
    ))
    .unwrap();
    for case in cases {
        let source = case["grammar"].as_str().unwrap();
        let issues = validate_file("/virtual/main.ubnf", &|_| Ok(source.to_owned())).unwrap();
        let code = case["code"].as_str().unwrap();
        assert!(
            issues.iter().any(|i| i.code == code),
            "{}: {issues:?}",
            case["name"]
        );
        if code.starts_with("E-TOKEN-STREAM-") {
            let issue = issues.iter().find(|i| i.code == code).unwrap();
            assert_eq!(issue.message, case["subject"].as_str().unwrap());
            assert!(issue.span.is_some());
        }
        if code == "E-WHITESPACE-GLOBAL-STYLE" {
            let issue = issues.iter().find(|i| i.code == code).unwrap();
            assert_eq!(issue.message, format!("global @whitespace style must be javaStyle, none, or a non-nullable declarative token: {}", case["subject"].as_str().unwrap()));
        }
        assert!(!issues.iter().any(|i| i.code == "W-ANNOTATION-UNKNOWN"));
    }
}

#[test]
fn nullable_fragments_are_not_independent_terminals() {
    let source = "grammar G { @ubnf: v2 @tokenStream: enabled token GUARD ::= NEGATIVE_LOOKAHEAD('!'); token ID ::= GUARD 'a'; @root R ::= ID; }";
    let issues = validate_file("/virtual/main.ubnf", &|_| Ok(source.to_owned())).unwrap();
    assert!(
        !issues.iter().any(|i| i.severity() == "ERROR"),
        "{issues:?}"
    );
}

#[test]
fn inventory_retains_source_priority_and_excludes_fragments() {
    use ubnfc_front::ir::{LexingTerminal, RequiredFeature};
    let source = "grammar G { @ubnf: v2 @tokenStream: enabled token FRAGMENT ::= 'a'; token FIRST ::= FRAGMENT; token SECOND ::= 'a'; @root R ::= SECOND 'z' FIRST 'a' 'z'; }";
    let compiled =
        ubnfc_front::pipeline::compile("/virtual/main.ubnf", &|_| Ok(source.to_owned())).unwrap();
    let ir = compiled.ir;
    assert!(ir.required_features.contains(&RequiredFeature::TokenStream));
    let inventory = &ir.semantics.lexing[0].inventory;
    assert_eq!(inventory.len(), 4);
    assert_eq!(inventory[0], LexingTerminal::Literal { value: "z".into() });
    assert_eq!(inventory[1], LexingTerminal::Literal { value: "a".into() });
    for (terminal, name) in inventory[2..].iter().zip(["FIRST", "SECOND"]) {
        let LexingTerminal::Token { symbol_id } = terminal else {
            panic!()
        };
        assert_eq!(
            ir.semantics
                .symbols
                .iter()
                .find(|s| s.id == *symbol_id)
                .unwrap()
                .name,
            name
        );
    }
    assert!(ubnfc_front::ir::validate_references(&ir).is_empty());
}
