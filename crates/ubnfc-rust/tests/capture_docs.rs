//! #269: capture の説明（`@doc('@名前 説明')`）は、書いていない文法の IR と生成物を変えない。
use std::collections::BTreeSet;
use ubnfc_front::ir::{from_json, to_canonical_json, GrammarIr, JsonValue};
use ubnfc_front::pipeline::compile;
use ubnfc_rust::{emit, EmitOptions};

fn text(value: Option<&JsonValue>) -> Option<&str> {
    match value {
        Some(JsonValue::String(text)) => Some(text),
        _ => None,
    }
}

const BASIC: &str = "../../fixtures/cursor-context/basic.ubnf";

/// capture の説明の注釈（引数 `capture` を持つ `doc`）だけを除いた IR。
fn without_capture_docs(ir: &GrammarIr) -> GrammarIr {
    let mut ir = ir.clone();
    for rule in &mut ir.semantics.rules {
        rule.annotations
            .retain(|a| !(a.name == "doc" && a.arguments.contains_key("capture")));
    }
    ir
}

#[test]
fn capture_docs_only_add_doc_arguments() {
    let ir = compile(BASIC, &|p| std::fs::read_to_string(p)).unwrap().ir;
    let docs: Vec<_> = ir
        .semantics
        .rules
        .iter()
        .flat_map(|r| &r.annotations)
        .filter(|a| a.name == "doc")
        .map(|a| {
            (
                text(a.arguments.get("capture")),
                text(a.arguments.get("text")).unwrap(),
            )
        })
        .collect();
    assert_eq!(
        docs,
        [
            (None, "項目を and でつなぎ、; で終える文書"),
            (Some("items"), "項目。「名前 is 値」の形"),
            (None, "名前と値の組"),
            (Some("name"), "項目の名前"),
            (
                Some("value"),
                "ここには missing・true・false のどれかを書く"
            ),
        ]
    );
    // 説明を書いていない文法（`@doc('…')` だけの文法を含む）の IR は 1 byte も変わらない。
    let source = std::fs::read_to_string(BASIC).unwrap();
    let plain: String = source
        .lines()
        .filter(|l| !l.trim_start().starts_with("@doc('@"))
        .map(|l| format!("{l}\n"))
        .collect();
    let dir = std::env::temp_dir().join(format!("ubnfc-capture-docs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("basic.ubnf");
    std::fs::write(&path, &plain).unwrap();
    let plain_ir = compile(&path, &|p| std::fs::read_to_string(p)).unwrap().ir;
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(!to_canonical_json(&plain_ir).contains("\"capture\":"));
    assert!(plain_ir
        .semantics
        .rules
        .iter()
        .flat_map(|r| &r.annotations)
        .all(|a| !a.arguments.contains_key("capture")));
}

#[test]
fn capture_docs_do_not_change_generated_parser_bytes() {
    let ir =
        from_json(&std::fs::read_to_string("../../fixtures/cursor-context/basic.ir.json").unwrap())
            .unwrap();
    let plain = without_capture_docs(&ir);
    assert_ne!(to_canonical_json(&ir), to_canonical_json(&plain));
    // 生成パーサー（LSP なし）は全く同じ。
    assert_eq!(
        emit(&ir, &EmitOptions::default()).unwrap().files,
        emit(&plain, &EmitOptions::default()).unwrap().files
    );
    // LSP 付きでは、説明の表（editor_support.rs）だけが違う。
    let options = EmitOptions {
        emit_lsp: true,
        ..Default::default()
    };
    let (with, without) = (
        emit(&ir, &options).unwrap().files,
        emit(&plain, &options).unwrap().files,
    );
    let differing: BTreeSet<_> = with
        .keys()
        .filter(|name| with[*name] != without[*name])
        .cloned()
        .collect();
    assert_eq!(differing, BTreeSet::from(["editor_support.rs".to_owned()]));
    assert!(without["editor_support.rs"].contains("pub const HAS_CAPTURE_DOCS: bool = false;"));
    assert!(with["editor_support.rs"].contains("pub const HAS_CAPTURE_DOCS: bool = true;"));
}

/// `@名前` の後が空白か終わりで、名前がその規則の capture のときだけ capture の説明になる。ほかは規則の説明のまま。
#[test]
fn only_capture_names_of_the_rule_become_capture_docs() {
    let grammar = "grammar G {\n  token NAME = org.unlaxer.parser.clang.IdentifierParser\n  @root\n  @mapping(R, params=[value])\n  \
        @doc('@nosuch 規則の説明のまま')\n  @doc('@value: 規則の説明のまま')\n  @doc('@value')\n  @doc('@value\tタブの後')\n  \
        R ::= NAME @value ;\n}\n";
    let dir = std::env::temp_dir().join(format!("ubnfc-capture-docs-names-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("g.ubnf");
    std::fs::write(&path, grammar).unwrap();
    let ir = compile(&path, &|p| std::fs::read_to_string(p)).unwrap().ir;
    std::fs::remove_dir_all(&dir).unwrap();
    let docs: Vec<_> = ir.semantics.rules[0]
        .annotations
        .iter()
        .filter(|a| a.name == "doc")
        .map(|a| {
            (
                text(a.arguments.get("capture")),
                text(a.arguments.get("text")).unwrap(),
            )
        })
        .collect();
    assert_eq!(
        docs,
        [
            (None, "@nosuch 規則の説明のまま"),
            (None, "@value: 規則の説明のまま"),
            (Some("value"), ""),
            (Some("value"), "タブの後"),
        ]
    );
}
