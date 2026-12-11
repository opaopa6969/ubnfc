//! #186: 意味規則の型関係と、engine の入力の検査。モデルの比較は ubnfc-rust の semantic_models_match_classic が行う。
use serde_json::{json, Value};
use std::collections::BTreeMap;
use ubnfc_front::semantic_rules::{
    analyze, editor_cst, editor_cst::EditorCst, inventory, load, type_system::*, Span,
};

fn types(value: &Value) -> Vec<TypeRef> {
    value.as_array().unwrap().iter().map(type_ref).collect()
}
fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}
fn strings(value: &Value) -> Vec<String> {
    value.as_array().unwrap().iter().map(text).collect()
}
fn type_ref(value: &Value) -> TypeRef {
    let new = |kind, name: &str, arguments| TypeRef::new(kind, name.into(), arguments).unwrap();
    if let Some(name) = value.as_str() {
        return match name {
            "?" => TypeRef::unknown(),
            "null" => new(Kind::Null, "", vec![]),
            _ => TypeRef::named(name.into(), vec![]).unwrap(),
        };
    }
    let (key, body) = value
        .as_object()
        .unwrap()
        .iter()
        .find(|(key, _)| *key != "args")
        .unwrap();
    match key.as_str() {
        "var" => TypeRef::variable(text(body)).unwrap(),
        "named" => TypeRef::named(text(body), types(&value["args"])).unwrap(),
        "alias" => new(Kind::Alias, body.as_str().unwrap(), types(&value["args"])),
        "nullable" => new(Kind::Nullable, "", vec![type_ref(body)]),
        "union" => new(Kind::Union, "", types(body)),
        "intersection" => new(Kind::Intersection, "", types(body)),
        "function" => new(Kind::Function, "", types(body)),
        other => panic!("{other}"),
    }
}
fn bindings(value: &Value) -> BTreeMap<String, TypeRef> {
    value
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, value)| (name.clone(), type_ref(value)))
        .collect()
}
fn render(t: &TypeRef) -> String {
    let arguments: String = t
        .arguments()
        .iter()
        .map(|a| format!(",{}", render(a)))
        .collect();
    let arguments = arguments.trim_start_matches(',');
    let comma = if arguments.is_empty() { "" } else { "," };
    format!(
        "{}({}{comma}{arguments})",
        format!("{:?}", t.kind()).to_uppercase(),
        t.name()
    )
}
fn decision(d: &Decision) -> Value {
    fn leaves(d: &Decision, result: &mut Vec<String>) {
        if d.evidence.is_empty() {
            result.push(d.rule.clone());
        }
        d.evidence.iter().for_each(|child| leaves(child, result));
    }
    let mut result = vec![];
    leaves(d, &mut result);
    json!({"status": d.status.name(), "rule": d.rule, "leaves": result})
}
fn system(corpus: &Value, query: &Value, limit: usize) -> TypeSystem<DeclaredProvider> {
    let definitions = corpus["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| Definition {
            name: text(&d["name"]),
            parameters: strings(&d["parameters"]),
            variance: strings(&d["variance"])
                .iter()
                .map(|name| match name.as_str() {
                    "INVARIANT" => Variance::Invariant,
                    "COVARIANT" => Variance::Covariant,
                    "CONTRAVARIANT" => Variance::Contravariant,
                    other => panic!("{other}"),
                })
                .collect(),
            parents: types(&d["parents"]),
            fields: bindings(&d["fields"]),
            structural: d["structural"].as_bool().unwrap(),
        })
        .collect();
    let aliases = corpus["aliases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| Alias {
            name: text(&a["name"]),
            parameters: strings(&a["parameters"]),
            body: type_ref(&a["body"]),
        })
        .collect();
    let policy = match query["policy"].as_str() {
        None | Some("NOMINAL") => Policy::Nominal,
        Some("STRUCTURAL") => Policy::Structural,
        Some("TRAIT") => Policy::Trait,
        Some(other) => panic!("{other}"),
    };
    let omitted = if query["omit"].is_array() {
        strings(&query["omit"])
    } else {
        vec![]
    };
    let capabilities = [
        Capability::Named,
        Capability::Generics,
        Capability::Union,
        Capability::Intersection,
        Capability::Nullable,
        Capability::Function,
        Capability::Alias,
        Capability::Structural,
        Capability::Trait,
    ];
    let capabilities = capabilities
        .into_iter()
        .filter(|c| !omitted.iter().any(|name| name == c.name()))
        .collect();
    TypeSystem::new(
        DeclaredProvider::new(policy, definitions, capabilities).unwrap(),
        aliases,
        limit,
    )
    .unwrap()
}
#[test]
fn type_relations_match_classic() {
    let corpus: Value = serde_json::from_str(include_str!(
        "../../../fixtures/classic/semantic-rules/type-relations.json"
    ))
    .unwrap();
    let cases = corpus["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 51);
    for query in cases {
        let limit = query["limit"].as_u64().unwrap_or(256) as usize;
        let actual = if query["op"] == "substitute" {
            match substitute(
                &type_ref(&query["type"]),
                &bindings(&query["bindings"]),
                limit,
            ) {
                Ok(result) => json!(render(&result)),
                Err(error) => decision(&error.decision()),
            }
        } else {
            decision(&system(&corpus, query, limit).compare(
                &type_ref(&query["actual"]),
                &type_ref(&query["expectedType"]),
            ))
        };
        assert_eq!(actual, query["expected"], "{}", query["name"]);
    }
}
#[test]
fn unsupported_emits_are_rejected_explicitly() {
    let source = include_str!("../../../fixtures/classic/semantic-rules/model.ubnf");
    let grammar = ubnfc_front::syntax::parse_file(source)
        .unwrap()
        .grammars
        .remove(0);
    let program = load(
        include_str!("../../../fixtures/classic/semantic-rules/rules.json"),
        &grammar,
    )
    .unwrap();
    let cst = EditorCst::new(
        "😀".into(),
        editor_cst::Status::Complete,
        editor_cst::Reason::None,
        vec![],
        vec![],
    )
    .unwrap();
    let result = analyze(&program, program.inventory(), "memory:rules", 7, &cst).unwrap();
    assert_eq!(result.status(), editor_cst::Status::Failed);
    assert!(result.model().is_none());
    let [only] = result.diagnostics() else {
        panic!("{:?}", result.diagnostics())
    };
    assert_eq!(
        (only.code.as_str(), only.span, only.rule.as_str()),
        ("UNSUPPORTED_EMIT", Span { start: 0, end: 1 }, "values")
    );
}
#[test]
fn invalid_snapshots_and_csts_are_rejected() {
    let grammar = ubnfc_front::syntax::parse_file("grammar G { @root R ::= 'a' @a; }")
        .unwrap()
        .grammars
        .remove(0);
    let inventory = inventory(&grammar).unwrap();
    let program = load(r#"{"schemaVersion":1,"grammar":"G","profile":"portableNominal/1","rules":[],"unknownLiterals":[]}"#, &grammar).unwrap();
    let empty = EditorCst::new(
        "a".into(),
        editor_cst::Status::Complete,
        editor_cst::Reason::None,
        vec![],
        vec![],
    )
    .unwrap();
    assert!(analyze(&program, &inventory, "", 0, &empty).is_err());
    assert!(analyze(&program, &inventory, "memory:rules", -1, &empty).is_err());
    let span = |start, end| Span { start, end };
    for (rule, node, name, captured, text, code) in [
        ("Missing", span(0, 1), "a", span(0, 1), "a", "CST_INVENTORY"),
        ("R", span(0, 2), "a", span(0, 1), "a", "CST_INVENTORY"),
        ("R", span(0, 1), "b", span(0, 1), "a", "CST_CAPTURE"),
        ("R", span(0, 1), "a", span(0, 2), "a", "CST_CAPTURE"),
        ("R", span(0, 1), "a", span(0, 1), "x", "CST_CAPTURE"),
    ] {
        let capture = editor_cst::Capture {
            name: name.into(),
            span: captured,
            synthetic: false,
            text: text.into(),
        };
        let nodes = vec![editor_cst::Node {
            rule: rule.into(),
            span: node,
            synthetic: false,
            captures: vec![capture],
        }];
        let cst = EditorCst::new(
            "a".into(),
            editor_cst::Status::Complete,
            editor_cst::Reason::None,
            nodes,
            vec![],
        )
        .unwrap();
        let result = analyze(&program, &inventory, "memory:rules", 0, &cst).unwrap();
        let [only] = result.diagnostics() else {
            panic!("{:?}", result.diagnostics())
        };
        assert_eq!(
            (only.code.as_str(), only.span, only.rule.as_str()),
            (code, node, rule)
        );
    }
    let json = r#"{"status":"COMPLETE","reason":"NONE","sourceLength":1,"nodes":[],"defects":[]}"#;
    assert!(EditorCst::from_json("😀", json).is_ok());
    for bad in [
        "{}".into(),
        json.replace("COMPLETE", "OTHER"),
        json.replace(":1,", ":2,"),
        json.replace("[],\"defects", "[{}],\"defects"),
        "[]".into(),
        "x".into(),
    ] {
        assert!(EditorCst::from_json("😀", &bad).is_err(), "{bad}");
    }
}
