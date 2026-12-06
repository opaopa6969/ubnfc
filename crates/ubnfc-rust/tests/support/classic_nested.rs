//! 固定 Classic の `spec-corpus/typed-nested-captures`（`@nestedCaptures`、#172）との照合。
//!
//! 受理例は生成した consumer を全モードで走らせ、AST・capture・境界の木（Classic の `boundary`）・
//! 境界の木から読んだ値の形（Classic の `structure`）を比べる。失敗例は i32 の範囲外・小数を
//! 葉の範囲の mapping 失敗、構文の失敗を位置で比べる。不正文法と深さの境界は front の拒否
//! （`E-NESTED-SHAPE`、規則全体の範囲、Classic の本文）を比べる。

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::observations::{Comparison, Differences};

pub struct Corpus {
    pub cases: Vec<Value>,
    pub failures: Value,
    pub invalid: Vec<Value>,
    pub depth: Vec<Value>,
}

pub struct Hooks<'a> {
    pub compile: &'a dyn Fn(&str) -> Result<ubnfc_front::ir::GrammarIr, Value>,
    pub generate: &'a dyn Fn(&str, &Path) -> Result<ubnfc_harness::runner::Executable, Value>,
    pub serialize: &'a dyn Fn(&ubnfc_front::ir::GrammarIr) -> String,
    pub java: bool,
}

const MODES: [&[(&str, bool)]; 5] = [
    &[],
    &[("memo", false)],
    &[("scan", false), ("ll1", false)],
    &[("scan", false), ("ll1", true)],
    &[("scan", true)],
];

/// 境界の木から読んだ値の形。Classic の `structure`（text は UTF-8 の 16 進、整数は 10 進）。
fn structure(boundary: &Value, integer: bool) -> String {
    let children: Vec<&Value> = boundary["children"].as_array().unwrap().iter().collect();
    match boundary["kind"].as_str().unwrap() {
        "optional" => match children.as_slice() {
            [] => "none".into(),
            [child] => format!("some({})", structure(child, integer)),
            _ => panic!("optional の子が複数: {boundary}"),
        },
        "list" => format!(
            "list[{}]",
            children
                .iter()
                .map(|c| structure(c, integer))
                .collect::<Vec<_>>()
                .join(",")
        ),
        "value" => {
            let text = boundary["text"].as_str().unwrap();
            if integer {
                format!("int({})", text.trim().parse::<i32>().unwrap())
            } else {
                let hex: String = text.bytes().map(|b| format!("{b:02x}")).collect();
                format!("text({hex})")
            }
        }
        other => panic!("未知の境界: {other}"),
    }
}

fn integer_leaf(ir: &ubnfc_front::ir::GrammarIr) -> bool {
    use ubnfc_front::ir::ValueType;
    ir.semantics.captures.iter().any(|c| {
        let mut ty = &c.value_type;
        loop {
            match ty {
                ValueType::Optional { element } | ValueType::List { element } => ty = element,
                ValueType::Number { .. } => return true,
                _ => return false,
            }
        }
    })
}

fn request(id: usize, grammar: &str, input: &str, flags: &[(&str, bool)]) -> Value {
    let mut options = json!({"lexical": true, "scope": false});
    for (name, value) in flags {
        options[*name] = json!(value);
    }
    json!({
        "id": id, "grammar": grammar, "entry": null, "input": input, "options": options,
        "observations": {"captureNames": ["value"]},
    })
}

/// 境界の木（公開の `name` を除く）。
fn boundary_tree(response: &Value) -> Value {
    fn strip(value: &Value) -> Value {
        json!({
            "kind": value["kind"],
            "span": value["span"],
            "text": value["text"],
            "children": value["children"].as_array().unwrap().iter().map(strip).collect::<Vec<_>>(),
        })
    }
    match response["captureBoundaries"].as_array().map(Vec::as_slice) {
        Some([only]) => {
            assert_eq!(only["name"], "value", "{response}");
            strip(only)
        }
        _ => response["captureBoundaries"].clone(),
    }
}

fn run(
    executable: &ubnfc_harness::runner::Executable,
    requests: &[Value],
    label: &str,
) -> BTreeMap<usize, Value> {
    let responses = ubnfc_harness::runner::exchange(&executable.program, &executable.args, requests)
        .unwrap_or_else(|error| panic!("{label}: 実行: {error}"));
    assert_eq!(responses.len(), requests.len(), "{label}: 応答数");
    for response in responses.values() {
        assert!(response.get("error").is_none(), "{label}: {response}");
    }
    responses.into_iter().map(|(k, v)| (k as usize, v)).collect()
}

/// 生成物の `Root.value` の型を Classic の field 型の綴りと比べる。Rust は生成した源、Java は
/// コンパイルした record を `javap` で読み、`java.util.` / `java.lang.` を外して比べる。
fn field_type(folder: &Path, java: bool, group: &Value, cmp: &mut Comparison) {
    let key = if java { "javaFieldTypes" } else { "rustFieldTypes" };
    let expected = &group[key]["Root"]["value"];
    let expected_text = expected.as_str().unwrap();
    let mut texts = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() {
                if java || name != "target" {
                    stack.push(path);
                }
            } else if !java && name.ends_with(".rs") {
                texts.push(fs::read_to_string(&path).unwrap());
            } else if java && name.ends_with("AST$Root.class") {
                let output = std::process::Command::new("javap")
                    .arg("-p")
                    .arg(&path)
                    .output()
                    .expect("javap");
                assert!(output.status.success(), "javap: {path:?}");
                texts.push(
                    String::from_utf8(output.stdout)
                        .unwrap()
                        .replace("java.util.", "")
                        .replace("java.lang.", ""),
                );
            }
        }
    }
    let pattern = if java {
        format!("{expected_text} value;")
    } else {
        format!("value: {expected_text}")
    };
    if !texts.iter().any(|text| text.contains(&pattern)) {
        cmp.check(key, expected, &json!("生成物に見つかりません"));
    }
}

pub fn observe(scratch: &Path, corpus: &Corpus, hooks: &Hooks) -> Differences {
    let mut differences = Differences::new();
    // 受理例。
    for (index, group) in corpus.cases.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        let label = format!("typed-nested-captures/{name}");
        let source = group["grammar"].as_str().unwrap();
        let ir = match (hooks.compile)(source) {
            Ok(ir) => ir,
            Err(actual) => {
                differences.insert(
                    label,
                    BTreeMap::from([(
                        "front".into(),
                        json!({"classic": {"stage": "generated"}, "ubnfc": actual}),
                    )]),
                );
                continue;
            }
        };
        let integer = integer_leaf(&ir);
        let folder = scratch.join(format!("case-{index}"));
        fs::create_dir(&folder).unwrap();
        let executable = match (hooks.generate)(&(hooks.serialize)(&ir), &folder) {
            Ok(executable) => executable,
            Err(actual) => {
                differences.insert(
                    label,
                    BTreeMap::from([(
                        "front".into(),
                        json!({"classic": {"stage": "generated"}, "ubnfc": actual}),
                    )]),
                );
                continue;
            }
        };
        let mut cmp = Comparison::default();
        field_type(&folder, hooks.java, group, &mut cmp);
        if !cmp.0.is_empty() {
            differences.insert(label.clone(), cmp.0);
        }
        let rows = group["cases"].as_array().unwrap();
        let grammar = source
            .split_whitespace()
            .nth(1)
            .unwrap()
            .to_owned();
        let mut requests = Vec::new();
        for row in rows {
            for flags in MODES {
                requests.push(request(
                    requests.len(),
                    &grammar,
                    row["input"].as_str().unwrap(),
                    flags,
                ));
            }
        }
        let responses = run(&executable, &requests, &label);
        for (r, row) in rows.iter().enumerate() {
            let id = row["id"].as_str().unwrap();
            let mut cmp = Comparison::default();
            let baseline = &responses[&(r * MODES.len())];
            cmp.check("allConsumed", &json!(true), &baseline["allConsumed"]);
            cmp.check("mappingError", &Value::Null, &baseline["mappingError"]);
            cmp.check("ast", &row["ast"], &baseline["ast"]);
            cmp.check("captures", &row["captures"], &baseline["captures"]);
            let tree = boundary_tree(baseline);
            cmp.check("boundary", &row["boundary"], &tree);
            if tree.get("kind").is_some() {
                cmp.check(
                    "structure",
                    &row["structure"],
                    &json!(structure(&tree, integer)),
                );
            }
            for mode in 1..MODES.len() {
                let other = &responses[&(r * MODES.len() + mode)];
                // capture の出現表は lexical の観測で、scan / LL(1) の指定では出ない（既存の比較と同じ）。
                for field in ["allConsumed", "ast", "captureBoundaries", "mappingError"] {
                    cmp.check(format!("mode{mode}/{field}"), &baseline[field], &other[field]);
                }
            }
            if !cmp.0.is_empty() {
                differences.insert(format!("{label}/{id}"), cmp.0);
            }
        }
    }
    // 失敗例（整数の葉の範囲外・小数と、構文の失敗）。
    {
        let group = &corpus.failures;
        let label = "typed-nested-captures/failures";
        let source = group["grammar"].as_str().unwrap();
        let ir = (hooks.compile)(source).unwrap_or_else(|e| panic!("{label}: {e}"));
        let folder = scratch.join("failures");
        fs::create_dir(&folder).unwrap();
        let executable = (hooks.generate)(&(hooks.serialize)(&ir), &folder)
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        let grammar = source.split_whitespace().nth(1).unwrap();
        let rows = group["cases"].as_array().unwrap();
        let mut inputs = vec![group["validInput"].as_str().unwrap()];
        inputs.extend(rows.iter().map(|row| row["input"].as_str().unwrap()));
        let mut requests = Vec::new();
        for input in &inputs {
            for flags in MODES {
                requests.push(request(requests.len(), grammar, input, flags));
            }
        }
        let responses = run(&executable, &requests, label);
        let mut cmp = Comparison::default();
        let valid = &responses[&0];
        cmp.check("valid/mappingError", &Value::Null, &valid["mappingError"]);
        cmp.check(
            "valid/structure",
            &group["validStructure"],
            &json!(structure(&boundary_tree(valid), true)),
        );
        if !cmp.0.is_empty() {
            differences.insert(format!("{label}/valid"), cmp.0);
        }
        for (r, row) in rows.iter().enumerate() {
            let id = row["id"].as_str().unwrap();
            let mut cmp = Comparison::default();
            let baseline = &responses[&((r + 1) * MODES.len())];
            if row["parse"] == true {
                // 構文は受理し、葉の範囲で mapping が失敗する（AST・境界の木は出さない）。
                cmp.check("allConsumed", &json!(true), &baseline["allConsumed"]);
                cmp.check("ast", &Value::Null, &baseline["ast"]);
                cmp.check(
                    "mappingFailure/span",
                    &row["errorSpan"],
                    &baseline["mappingFailure"]["span"],
                );
                cmp.check(
                    "captureBoundaries",
                    &Value::Null,
                    &baseline["captureBoundaries"],
                );
            } else {
                cmp.check("allConsumed", &json!(false), &baseline["allConsumed"]);
                cmp.check("accepted", &json!(false), &baseline["accepted"]);
                cmp.check("consumed", &row["consumed"], &baseline["consumed"]);
                cmp.check("matched", &row["matched"], &baseline["matched"]);
            }
            for mode in 1..MODES.len() {
                let other = &responses[&((r + 1) * MODES.len() + mode)];
                for field in ["accepted", "allConsumed", "consumed", "matched", "ast", "mappingError", "mappingFailure"] {
                    cmp.check(format!("mode{mode}/{field}"), &baseline[field], &other[field]);
                }
            }
            if !cmp.0.is_empty() {
                differences.insert(format!("{label}/{id}"), cmp.0);
            }
        }
    }
    // 不正文法と深さの境界（front の拒否）。
    let rejections = corpus
        .invalid
        .iter()
        .map(|row| (format!("invalid/{}", row["id"].as_str().unwrap()), row, false))
        .chain(corpus.depth.iter().map(|row| {
            (
                format!("depth/{}", row["depth"]),
                row,
                row["accepted"] == true,
            )
        }));
    for (id, row, accepted) in rejections {
        let label = format!("typed-nested-captures/{id}");
        let source = row["grammar"].as_str().unwrap();
        let actual = match (hooks.compile)(source) {
            Ok(_) => json!({"stage": "generated"}),
            Err(actual) => actual,
        };
        let expected = if accepted {
            json!({"stage": "generated"})
        } else {
            let mut diagnostic = json!({
                "code": "E-NESTED-SHAPE",
                "span": [row["startCP"], row["endCP"]],
            });
            if let Some(detail) = row["detail"].as_str() {
                diagnostic["message"] = json!(format!("rule Root: {detail}"));
            }
            json!({"stage": "resolve", "diagnostics": [diagnostic]})
        };
        let observed = match actual["diagnostics"].as_array() {
            Some(diagnostics) => json!({
                "stage": actual["stage"],
                "diagnostics": diagnostics.iter().map(|d| {
                    let mut kept = json!({"code": d["code"], "span": d["span"]});
                    if expected["diagnostics"][0].get("message").is_some() {
                        kept["message"] = d["message"].clone();
                    }
                    kept
                }).collect::<Vec<_>>(),
            }),
            None => actual,
        };
        if expected != observed {
            differences.insert(
                label,
                BTreeMap::from([(
                    "front".into(),
                    json!({"classic": expected, "ubnfc": observed}),
                )]),
            );
        }
    }
    differences
}
