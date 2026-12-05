use serde_json::{json, Value};
use ubnfc_generated::{parse_entry_with_options, ParseOptions};

#[test]
fn mapped_value_positions() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("../positions.json")).unwrap();
    for case in cases {
        let entry = case["entry"].as_str();
        let input = case["input"].as_str().unwrap();
        for memo in [true, false] {
            let options = ParseOptions {
                memo,
                ..ParseOptions::default()
            };
            let off = parse_entry_with_options("ValueProbe", entry, input, options).unwrap();
            let mut on = parse_entry_with_options(
                "ValueProbe",
                entry,
                input,
                ParseOptions {
                    value_spans: true,
                    ..options
                },
            )
            .unwrap();
            assert_eq!(on.ok, case["ok"].as_bool().unwrap(), "{input}");
            let canonical = on.ast.as_ref().map(|node| node.canonical_value());
            assert_eq!(canonical.unwrap_or(Value::Null), case["ast"], "{input}");
            let positions = std::mem::take(&mut on.value_spans);
            let actual: Vec<_> = positions
                .into_iter()
                .map(|v| json!({"path": v.path, "span": v.span, "text": v.text}))
                .collect();
            assert_eq!(json!(actual), case["valueSpans"], "{input}");
            let enum_spans: Vec<_> = on
                .node_spans
                .iter()
                .filter(|node| node.node_type == "Mode")
                .map(|node| node.span)
                .collect();
            assert_eq!(json!(enum_spans), case["rustEnumSpans"], "{input}");
            assert_eq!(on, off, "{input}: toggling value spans");
        }
    }
}
