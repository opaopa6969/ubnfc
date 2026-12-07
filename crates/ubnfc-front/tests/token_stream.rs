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
