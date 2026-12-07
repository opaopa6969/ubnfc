use serde_json::Value;
use ubnfc_front::{semantic_rules, syntax};
const MODEL: &str = include_str!("../../../fixtures/classic/semantic-rules/model.ubnf");
const RULES: &str = include_str!("../../../fixtures/classic/semantic-rules/rules.json");
#[test]
fn classic_schema_cases() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../fixtures/classic/semantic-rules/schema-cases.json"
    ))
    .unwrap();
    assert_eq!(cases.len(), 38);
    for case in cases {
        let source = match case["grammarChange"].as_str().unwrap() {
            "removeField" => MODEL.replace(
                "@mapping(Field, params=[name, type])",
                "@mapping(Field, params=[type])",
            ),
            "addField" => MODEL.replace(
                "@mapping(Field, params=[name, type])",
                "@mapping(Field, params=[name, type, ghost])",
            ),
            "" => MODEL.to_owned(),
            other => panic!("unknown change {other}"),
        };
        let grammar = syntax::parse_file(&source).unwrap().grammars.remove(0);
        let error = semantic_rules::load(case["json"].as_str().unwrap(), &grammar).unwrap_err();
        assert_eq!(error.code, case["code"], "{}", case["id"]);
        assert_eq!(error.path, case["path"], "{}", case["id"]);
    }
}
#[test]
fn inventory_and_valid_program() {
    for source in [MODEL.to_string(), MODEL.replace('\n', "\r\n")] {
        let grammar = syntax::parse_file(&source).unwrap().grammars.remove(0);
        let program = semantic_rules::load(RULES, &grammar).unwrap();
        assert_eq!(program.rules().len(), 9);
        assert_eq!(program.inventory().grammar, "TypedModel");
        assert_eq!(
            program.inventory().nodes["TypeDecl"]
                .captures
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["fields", "kind", "name", "parents"]
        );
        assert_eq!(
            program.inventory().nodes["Field"]
                .fields
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["name", "type"]
        );
        assert!(program.unknown_literals().contains("?"));
    }
}
