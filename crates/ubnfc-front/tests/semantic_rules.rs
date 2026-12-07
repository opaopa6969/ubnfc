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

#[test]
fn schema_version_requires_integer_lexeme() {
    let grammar = syntax::parse_file(MODEL).unwrap().grammars.remove(0);
    for number in ["1.0", "1e0", "1E+0"] {
        let source = RULES.replace(
            "\"schemaVersion\": 1",
            &format!("\"schemaVersion\": {number}"),
        );
        assert_eq!(
            semantic_rules::load(&source, &grammar).unwrap_err().code,
            "SCHEMA_VERSION"
        );
    }
}

#[test]
fn full_program_matches_pinned_classic_loader() {
    use serde_json::json;
    let grammar = syntax::parse_file(MODEL).unwrap().grammars.remove(0);
    let p = semantic_rules::load(RULES, &grammar).unwrap();
    let rules:Vec<Value>=p.rules().iter().map(|r|{
        let selectors:serde_json::Map<String,Value>=r.selectors.iter().map(|(k,v)|(k.clone(),json!({"source":format!("{:?}",v.source).to_uppercase(),"name":v.name}))).collect();
        json!({"id":r.id,"node":r.node,"emit":format!("{:?}",r.emit).to_uppercase(),"dependsOn":r.depends_on,"selectors":selectors,"owner":r.owner,"visibility":r.visibility})
    }).collect();
    let actual =
        json!({"inventory":p.inventory(),"rules":rules,"unknownLiterals":p.unknown_literals()});
    let expected: Value = serde_json::from_str(include_str!(
        "../../../fixtures/classic/semantic-rules/program.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn inventory_depth_matches_classic_ast_wrappers() {
    use serde_json::json;
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../fixtures/classic/semantic-rules/inventory-cases.json"
    ))
    .unwrap();
    assert_eq!(cases.len(), 24);
    for case in cases {
        let grammar = syntax::parse_file(case["grammar"].as_str().unwrap())
            .unwrap()
            .grammars
            .remove(0);
        let actual = match semantic_rules::inventory(&grammar) {
            Ok(inventory) => json!({"captures":inventory.nodes["Root"].captures}),
            Err(error) => json!({"code":error.code,"path":error.path}),
        };
        assert_eq!(actual, case["expected"], "{}", case["id"]);
    }
}

#[test]
fn inventory_preserves_the_program_node_and_slot_limits() {
    let mut source = String::from("grammar Inventory {\n");
    for i in 0..4096 {
        source.push_str(&format!("R{i} ::= 'a' @a 'b' @b 'c' @c 'd' @d;\n"));
    }
    source.push_str("}\n");
    let grammar = syntax::parse_file(&source).unwrap().grammars.remove(0);
    let p=semantic_rules::load(r#"{"schemaVersion":1,"grammar":"Inventory","profile":"portableNominal/1","rules":[],"unknownLiterals":[]}"#,&grammar).unwrap();
    assert_eq!(p.inventory().nodes.len(), 4096);
    assert_eq!(
        p.inventory()
            .nodes
            .values()
            .map(|shape| shape.captures.len())
            .sum::<usize>(),
        16384
    );
}
