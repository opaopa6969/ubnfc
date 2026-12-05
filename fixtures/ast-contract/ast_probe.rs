use serde_json::{json, Value};
use ubnfc_generated::ast::tree::NodeRef;
use ubnfc_generated::{parse_entry_with_options, parse_with_scanner, ParseOptions, ParseResult};

#[path = "../../scanners.rs"]
mod scanners;

const P4_SCANNERS: &[(&str, &str)] = &[
    (
        "TinyExpressionP4::STRING",
        "org.unlaxer.tinyexpression.parser.StringLiteralParser",
    ),
    (
        "TinyExpressionP4::CODE_START",
        "org.unlaxer.tinyexpression.parser.javalang.CodeStartParser",
    ),
    (
        "TinyExpressionP4::CODE_END",
        "org.unlaxer.tinyexpression.parser.javalang.CodeEndParser",
    ),
];

fn parse(grammar: &str, entry: Option<&str>, input: &str, options: ParseOptions) -> ParseResult {
    if grammar == "TinyExpressionP4" {
        assert!(entry.is_none());
        parse_with_scanner(
            input,
            options,
            &mut scanners::Registry::new(P4_SCANNERS).unwrap(),
        )
    } else {
        parse_entry_with_options(grammar, entry, input, options).unwrap()
    }
}

fn steps(node: NodeRef<'_>, depth: usize, parent: i64, out: &mut Vec<Value>) {
    let index = out.len() as i64;
    assert_eq!(node.tree().node(node.id()), Some(node));
    out.push(json!([
        node.type_name(),
        node.span().unwrap(),
        depth,
        parent
    ]));
    node.for_each_child(|child| steps(child, depth + 1, index, out));
}

fn observe(grammar: &str, test: &Value) -> Value {
    let input = test["input"].as_str().unwrap();
    let entry = test["entry"].as_str();
    let options = ParseOptions {
        value_spans: true,
        occurrences: true,
        ..Default::default()
    };
    let owned = parse(grammar, entry, input, options);
    assert!(owned.tree.is_none());
    let arena = parse(
        grammar,
        entry,
        input,
        ParseOptions {
            build_ast: false,
            ast_tree: true,
            ..options
        },
    );
    assert!(arena.ast.is_none() && arena.node_spans.is_empty());
    assert_eq!(owned.ok, arena.ok);
    assert_eq!(owned.consumed_cp, arena.consumed_cp);
    assert_eq!(owned.matched_cp, arena.matched_cp);
    assert_eq!(owned.diagnostics, arena.diagnostics);
    assert_eq!(owned.recoveries, arena.recoveries);
    assert_eq!(owned.value_spans, arena.value_spans);
    let mut walk = Vec::new();
    let canonical = owned.ast.as_ref().map(|node| node.canonical_value());
    if let Some(tree) = arena.tree.as_ref() {
        assert_eq!(tree.source(), input);
        assert_eq!(tree.to_ast(), owned.ast);
        assert_eq!(tree.node_spans(), owned.node_spans);
        assert_eq!(tree.value_spans(), owned.value_spans);
        let root = tree.root().unwrap();
        assert_eq!(Some(root.canonical_value()), canonical);
        steps(root, 0, -1, &mut walk);
    } else {
        assert!(owned.ast.is_none() && owned.node_spans.is_empty());
    }
    let values: Vec<_> = owned
        .value_spans
        .into_iter()
        .map(|value| json!({"path": value.path, "span": value.span, "text": value.text}))
        .collect();
    let recoveries: Vec<_> = owned
        .recoveries
        .into_iter()
        .map(|r| {
            json!({
                "ruleId": r.rule_id, "mode": r.mode, "span": r.span, "syncSpan": r.sync_span,
                "captureOccurrences": r.capture_occurrence_ids
            })
        })
        .collect();
    json!({
        "ok": owned.ok, "consumed": owned.consumed_cp, "matched": owned.matched_cp,
        "ast": canonical, "steps": walk, "valueSpans": values, "recoveries": recoveries
    })
}

fn main() {
    let mut args = std::env::args().skip(1);
    let grammar = args.next().unwrap();
    let cases: Vec<Value> =
        serde_json::from_str(&std::fs::read_to_string(args.next().unwrap()).unwrap()).unwrap();
    let rows: Vec<_> = cases.iter().map(|test| observe(&grammar, test)).collect();
    println!("{}", json!(rows));
}
