//! 固定 Classic の `spec-corpus/typed-nested-captures`（`@nestedCaptures`、#172）との照合。
//!
//! 受理例は生成した consumer を全モードで走らせ、AST・capture・境界の木（Classic の `boundary`）・
//! 境界の木から読んだ値の形（Classic の `structure`）を比べる。失敗例は i32 の範囲外・小数を
//! 葉の範囲の mapping 失敗、構文の失敗を位置で比べる。不正文法と深さの境界は front の拒否
//! （`E-NESTED-SHAPE`、規則全体の範囲、Classic の本文）を比べる。

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::observations::{Comparison, Differences};

pub struct Corpus {
    /// 差の見出しの接頭辞（Classic の spec-corpus の名前）。
    pub family: &'static str,
    pub cases: Vec<Value>,
    pub failures: Option<Value>,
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

fn request(id: usize, grammar: &str, input: &str, flags: &[(&str, bool)], names: &Value) -> Value {
    let mut options = json!({"lexical": true, "scope": false});
    for (name, value) in flags {
        options[*name] = json!(value);
    }
    json!({
        "id": id, "grammar": grammar, "entry": null, "input": input, "options": options,
        "observations": {"captureNames": names},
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
    let responses =
        ubnfc_harness::runner::exchange(&executable.program, &executable.args, requests)
            .unwrap_or_else(|error| panic!("{label}: 実行: {error}"));
    assert_eq!(responses.len(), requests.len(), "{label}: 応答数");
    for response in responses.values() {
        assert!(response.get("error").is_none(), "{label}: {response}");
    }
    responses
        .into_iter()
        .map(|(k, v)| (k as usize, v))
        .collect()
}

/// 生成物の `Root.value` の型を Classic の field 型の綴りと比べる。Rust は生成した源、Java は
/// コンパイルした record を `javap` で読み、`java.util.` / `java.lang.` を外して比べる。
fn field_type(folder: &Path, java: bool, group: &Value, cmp: &mut Comparison) {
    let key = if java {
        "javaFieldTypes"
    } else {
        "rustFieldTypes"
    };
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
                texts.push(rust_type_names(&fs::read_to_string(&path).unwrap()));
            } else if java && name.ends_with("AST$Root.class") {
                let output = std::process::Command::new("javap")
                    .arg("-p")
                    .arg(&path)
                    .output()
                    .expect("javap");
                assert!(output.status.success(), "javap: {path:?}");
                texts.push(java_type_names(&String::from_utf8(output.stdout).unwrap()));
            }
        }
    }
    // Root の nested の field（capture 名の順）。Rust は生成した源、Java は record の field。
    for (field, expected) in group[key]["Root"].as_object().unwrap() {
        let normalized = if java {
            java_type_names(expected.as_str().unwrap())
        } else {
            expected.as_str().unwrap().to_owned()
        };
        let expected_text = normalized.as_str();
        let ident = field;
        let pattern = if java {
            format!("{expected_text} {ident};")
        } else {
            format!("{ident}: {expected_text},")
        };
        if !texts.iter().any(|text| text.contains(&pattern)) {
            cmp.check(
                format!("{key}/{field}"),
                expected,
                &json!("生成物に見つかりません"),
            );
        }
    }
}

/// 生成 Rust の型の識別子（`g_<文法>AST_2e_Mode` のような ubnfc の綴り）を、型の単純名に戻す。
fn rust_type_names(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("g_") {
        let boundary = at == 0 || !rest[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let end = rest[at..]
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(rest.len(), |n| at + n);
        let word = &rest[at..end];
        out.push_str(&rest[..at]);
        match word.rfind("_2e_") {
            Some(dot) if boundary => out.push_str(&word[dot + 4..]),
            _ => out.push_str(word),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Java の型の綴りを単純名にする（パッケージ・`XxxAST.` / `XxxAST$` の外側の型を外す）。javap の
/// 出力と Classic の表（`NestedMixedAST.Leaf` と `Leaf` が混在）の両方に使う。
fn java_type_names(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        let segments: Vec<&str> = word.split(['.', '$']).collect();
        let mut kept: Vec<&str> = segments
            .iter()
            .copied()
            .skip_while(|s| s.starts_with(|c: char| c.is_ascii_lowercase()) && segments.len() > 1)
            .collect();
        while kept.len() > 1 && kept[0].ends_with("AST") {
            kept.remove(0);
        }
        out.push_str(&kept.join("."));
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() || matches!(c, '_' | '.' | '$') {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// 全 nested capture の value 境界（前順）の範囲と原文。Classic の `leaves`。
fn leaves(response: &Value) -> Value {
    fn walk(value: &Value, out: &mut Vec<Value>) {
        if value["kind"] == "value" {
            out.push(json!({"span": value["span"], "text": value["text"]}));
        }
        for child in value["children"].as_array().unwrap() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    for root in response["captureBoundaries"]
        .as_array()
        .into_iter()
        .flatten()
    {
        walk(root, &mut out);
    }
    Value::Array(out)
}

/// 葉が text か i32 だけか（`structure` を境界の木から読める）。
fn plain_leaves(ir: &ubnfc_front::ir::GrammarIr) -> bool {
    use ubnfc_front::ir::ValueType;
    ir.semantics.captures.iter().all(|c| {
        !c.value_type.is_nested()
            || matches!(
                c.value_type.leaf(),
                ValueType::Text {} | ValueType::Number { .. }
            )
    })
}

pub fn observe(scratch: &Path, corpus: &Corpus, hooks: &Hooks) -> Differences {
    let mut differences = Differences::new();
    // 受理例。
    for (index, group) in corpus.cases.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        let label = format!("{}/{name}", corpus.family);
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
        let grammar = source.split_whitespace().nth(1).unwrap().to_owned();
        let mut requests = Vec::new();
        for row in rows {
            for flags in MODES {
                requests.push(request(
                    requests.len(),
                    &grammar,
                    row["input"].as_str().unwrap(),
                    flags,
                    group.get("captureNames").unwrap_or(&json!(["value"])),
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
            // Classic の captures は根の規則の capture（captureNames）だけ。
            let names = group
                .get("captureNames")
                .cloned()
                .unwrap_or(json!(["value"]));
            let captures: Vec<Value> = baseline["captures"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| names.as_array().unwrap().contains(&c["name"]))
                .cloned()
                .collect();
            cmp.check("captures", &row["captures"], &json!(captures));
            let tree = boundary_tree(baseline);
            if row.get("leaves").is_some() {
                // #173 の形式: 値の境界は leaves（全 capture の value 境界）で比べる。
                cmp.check("leaves", &row["leaves"], &leaves(baseline));
            } else {
                cmp.check("boundary", &row["boundary"], &tree);
            }
            if tree.get("kind").is_some() && plain_leaves(&ir) {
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
                    cmp.check(
                        format!("mode{mode}/{field}"),
                        &baseline[field],
                        &other[field],
                    );
                }
            }
            if !cmp.0.is_empty() {
                differences.insert(format!("{label}/{id}"), cmp.0);
            }
        }
    }
    // 失敗例（整数の葉の範囲外・小数と、構文の失敗）。
    if let Some(group) = &corpus.failures {
        let label = &format!("{}/failures", corpus.family);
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
                requests.push(request(
                    requests.len(),
                    grammar,
                    input,
                    flags,
                    &json!(["value"]),
                ));
            }
        }
        let responses = run(&executable, &requests, label);
        let mut cmp = Comparison::default();
        let valid = &responses[&0];
        cmp.check("valid/mappingError", &Value::Null, &valid["mappingError"]);
        if plain_leaves(&ir) {
            cmp.check(
                "valid/structure",
                &group["validStructure"],
                &json!(structure(&boundary_tree(valid), true)),
            );
        }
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
                if row.get("errorSpan").is_some() {
                    cmp.check(
                        "mappingFailure/span",
                        &row["errorSpan"],
                        &baseline["mappingFailure"]["span"],
                    );
                } else {
                    cmp.check(
                        "mappingFailure",
                        &json!(true),
                        &json!(baseline["mappingFailure"].is_object()),
                    );
                }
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
                for field in [
                    "accepted",
                    "allConsumed",
                    "consumed",
                    "matched",
                    "ast",
                    "mappingError",
                    "mappingFailure",
                ] {
                    cmp.check(
                        format!("mode{mode}/{field}"),
                        &baseline[field],
                        &other[field],
                    );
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
        .map(|row| {
            let id = row
                .get("id")
                .or_else(|| row.get("name"))
                .and_then(Value::as_str)
                .unwrap();
            (format!("invalid/{id}"), row, false)
        })
        .chain(corpus.depth.iter().map(|row| {
            (
                format!("depth/{}", row["depth"]),
                row,
                row["accepted"] == true,
            )
        }));
    for (id, row, accepted) in rejections {
        let label = format!("{}/{id}", corpus.family);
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
                let rule = row.get("rule").and_then(Value::as_str).unwrap_or("Root");
                diagnostic["message"] = json!(format!("rule {rule}: {detail}"));
            }
            json!({"stage": "resolve", "diagnostics": [diagnostic]})
        };
        let observed = match actual["diagnostics"].as_array() {
            Some(diagnostics) => json!({
                "stage": actual["stage"],
                "diagnostics": diagnostics.iter().map(|d| {
                    let mut kept = json!({"code": d["code"], "span": d["span"]});
                    // Classic の detail は本文の先頭（`multi-element container` など）。
                    if let Some(prefix) = expected["diagnostics"][0]["message"].as_str() {
                        let message = d["message"].as_str().unwrap_or_default();
                        kept["message"] = if message.starts_with(prefix) { json!(prefix) } else { d["message"].clone() };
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

/// `nested-mixed-values` の値の組（Classic の README の独立表現）。境界の木と canonical AST を
/// 並べて読む。text は原文、i32 は数、enum は IR の enum の variant（canonical の綴りと原文の
/// literal が一致するもの）、node は型と `text` field と節点の範囲。
fn mixed_tuple(ir: &ubnfc_front::ir::GrammarIr, boundary: Option<&Value>, value: &Value) -> Value {
    use ubnfc_front::ir::AstType;
    let leaf = |span: &Value, text: Option<&str>| -> Value {
        if let Some(fields) = value.get("fields") {
            return json!([
                "node",
                value["type"],
                fields["text"],
                value["span"][0],
                value["span"][1]
            ]);
        }
        if let Some(number) = value.as_i64() {
            return json!(["integer", number, span[0], span[1]]);
        }
        let string = value.as_str().unwrap_or_default();
        let text = text.unwrap_or(string);
        for ty in &ir.semantics.ast_types {
            if let AstType::Enum { name, variants, .. } = ty {
                if variants
                    .iter()
                    .any(|v| v.variant == string && v.literal == text)
                {
                    return json!(["enum", name, text, span[0], span[1]]);
                }
            }
        }
        json!(["text", string, span[0], span[1]])
    };
    let Some(boundary) = boundary else {
        // scalar（container の無い値）は flat と同じ field。範囲は node の範囲。
        return leaf(&value["span"], None);
    };
    let children = boundary["children"].as_array().unwrap();
    match boundary["kind"].as_str().unwrap() {
        "optional" => match children.first() {
            None => json!(["none"]),
            Some(child) => json!(["some", mixed_tuple(ir, Some(child), value)]),
        },
        "list" => json!([
            "list",
            children
                .iter()
                .enumerate()
                .map(|(i, child)| mixed_tuple(ir, Some(child), &value[i]))
                .collect::<Vec<_>>()
        ]),
        _ => leaf(&boundary["span"], boundary["text"].as_str()),
    }
}

/// `nested-mixed-values` の受理例・失敗例。値の組と根の範囲を比べ、失敗は段階（構文 / mapping）を比べる。
pub fn observe_mixed(scratch: &Path, groups: &[Value], hooks: &Hooks) -> Differences {
    let mut differences = Differences::new();
    for (index, group) in groups.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        let label = format!("nested-mixed-values/{name}");
        let source = group["grammar"].as_str().unwrap();
        let generated = (hooks.compile)(source).and_then(|ir| {
            let folder = scratch.join(format!("mixed-{index}"));
            fs::create_dir(&folder).unwrap();
            (hooks.generate)(&(hooks.serialize)(&ir), &folder).map(|e| (ir, e, folder))
        });
        let (ir, executable, folder) = match generated {
            Ok(generated) => generated,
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
        let key = if hooks.java { "javaType" } else { "rustType" };
        let typed = json!({
            "rustFieldTypes": {"Root": {"values": group["rustType"]}},
            "javaFieldTypes": {"Root": {"values": group["javaType"].as_str().unwrap()
                .replace("java.util.", "").replace("java.lang.", "")}},
        });
        // 共有の写像（`shared` / `common-field`）の型の名前は Root でないので、型は Root だけ比べる。
        if source.contains("@mapping(Root,params=[values]) Root ::=") {
            field_type(&folder, hooks.java, &typed, &mut cmp);
        }
        if !cmp.0.is_empty() {
            differences.insert(format!("{label}/{key}"), cmp.0);
        }
        let grammar = source.split_whitespace().nth(1).unwrap().to_owned();
        let rows = group["cases"].as_array().unwrap();
        let input_of = |row: &Value| -> String {
            match row.get("repeat").and_then(Value::as_u64) {
                Some(n) => format!("[{}]", "x".repeat(n as usize)),
                None => row["input"].as_str().unwrap().to_owned(),
            }
        };
        let mut requests = Vec::new();
        for row in rows {
            for flags in MODES {
                requests.push(request(
                    requests.len(),
                    &grammar,
                    &input_of(row),
                    flags,
                    &json!(["values"]),
                ));
            }
        }
        let responses = run(&executable, &requests, &label);
        for (r, row) in rows.iter().enumerate() {
            let id = row.get("input").and_then(Value::as_str).map_or_else(
                || "repeat".to_owned(),
                |i| i.bytes().map(|b| format!("{b:02x}")).collect::<String>(),
            );
            let mut cmp = Comparison::default();
            let baseline = &responses[&(r * MODES.len())];
            let expected = &row["expected"];
            match expected.get("stage").and_then(Value::as_str) {
                Some("parse") => {
                    cmp.check("allConsumed", &json!(false), &baseline["allConsumed"]);
                }
                Some("map") => {
                    cmp.check("allConsumed", &json!(true), &baseline["allConsumed"]);
                    cmp.check("ast", &Value::Null, &baseline["ast"]);
                    cmp.check(
                        "mappingFailure",
                        &json!(true),
                        &json!(baseline["mappingFailure"].is_object()),
                    );
                }
                _ => {
                    cmp.check("allConsumed", &json!(true), &baseline["allConsumed"]);
                    cmp.check("mappingError", &Value::Null, &baseline["mappingError"]);
                    let ast = &baseline["ast"];
                    cmp.check("rootSpan", &expected["rootSpan"], &ast["span"]);
                    let boundary = baseline["captureBoundaries"]
                        .as_array()
                        .and_then(|b| b.first());
                    let value = &ast["fields"]["values"];
                    cmp.check(
                        "value",
                        &expected["value"],
                        &mixed_tuple(&ir, boundary, value),
                    );
                }
            }
            for mode in 1..MODES.len() {
                let other = &responses[&(r * MODES.len() + mode)];
                for field in ["allConsumed", "ast", "captureBoundaries", "mappingError"] {
                    cmp.check(
                        format!("mode{mode}/{field}"),
                        &baseline[field],
                        &other[field],
                    );
                }
            }
            if !cmp.0.is_empty() {
                differences.insert(format!("{label}/{id}"), cmp.0);
            }
        }
    }
    differences
}

/// 生成して実行する文法 1 つ。front・生成の失敗は差として記録して `None`。
fn prepare(
    scratch: &Path,
    folder: &str,
    label: &str,
    source: &str,
    hooks: &Hooks,
    differences: &mut Differences,
) -> Option<(
    ubnfc_front::ir::GrammarIr,
    ubnfc_harness::runner::Executable,
)> {
    let generated = (hooks.compile)(source).and_then(|ir| {
        let folder = scratch.join(folder);
        fs::create_dir(&folder).unwrap();
        (hooks.generate)(&(hooks.serialize)(&ir), &folder).map(|e| (ir, e))
    });
    match generated {
        Ok(generated) => Some(generated),
        Err(actual) => {
            differences.insert(
                label.to_owned(),
                BTreeMap::from([(
                    "front".into(),
                    json!({"classic": {"stage": "generated"}, "ubnfc": actual}),
                )]),
            );
            None
        }
    }
}

/// 全モードの結果が既定と同じか。
fn same_modes(responses: &BTreeMap<usize, Value>, r: usize, cmp: &mut Comparison) {
    let baseline = &responses[&(r * MODES.len())];
    for mode in 1..MODES.len() {
        let other = &responses[&(r * MODES.len() + mode)];
        for field in [
            "allConsumed",
            "ast",
            "captureBoundaries",
            "mappingError",
            "mappingFailure",
        ] {
            cmp.check(
                format!("mode{mode}/{field}"),
                &baseline[field],
                &other[field],
            );
        }
    }
}

/// `nested-typeof`（#174）の受理例・失敗例。受理は canonical AST、mapping 失敗は本文（Classic の
/// 末尾の ` at CP a:b` を除く）と範囲（`a:b`）、構文の失敗は AST の無いことを比べる。
/// manual evaluator の値（`eval`）は #175 で比べる。
pub fn observe_typeof(
    scratch: &Path,
    groups: &[Value],
    invalid: &[Value],
    hooks: &Hooks,
) -> Differences {
    let mut differences = Differences::new();
    for (index, group) in groups.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        let label = format!("nested-typeof/{name}");
        let source = group["grammar"].as_str().unwrap();
        let Some((_, executable)) = prepare(
            scratch,
            &format!("typeof-{index}"),
            &label,
            source,
            hooks,
            &mut differences,
        ) else {
            continue;
        };
        let grammar = source.split_whitespace().nth(1).unwrap().to_owned();
        let rows = group["cases"].as_array().unwrap();
        let mut requests = Vec::new();
        for row in rows {
            for flags in MODES {
                requests.push(request(
                    requests.len(),
                    &grammar,
                    row["input"].as_str().unwrap(),
                    flags,
                    &json!(["left", "right"]),
                ));
            }
        }
        let responses = run(&executable, &requests, &label);
        for (r, row) in rows.iter().enumerate() {
            let id: String = row["input"]
                .as_str()
                .unwrap()
                .bytes()
                .map(|b| format!("{b:02x}"))
                .collect();
            let mut cmp = Comparison::default();
            let baseline = &responses[&(r * MODES.len())];
            let expected = &row["expected"];
            match expected["status"].as_str().unwrap() {
                "ok" => {
                    cmp.check("allConsumed", &json!(true), &baseline["allConsumed"]);
                    cmp.check("mappingError", &Value::Null, &baseline["mappingError"]);
                    cmp.check("ast", &expected["value"], &baseline["ast"]);
                }
                "map_error" => {
                    cmp.check("allConsumed", &json!(true), &baseline["allConsumed"]);
                    cmp.check("ast", &Value::Null, &baseline["ast"]);
                    let message = expected["message"].as_str().unwrap();
                    let (text, range) = message.rsplit_once(" at CP ").unwrap();
                    let (start, end) = range.split_once(':').unwrap();
                    let span = json!([start.parse::<u64>().unwrap(), end.parse::<u64>().unwrap()]);
                    cmp.check(
                        "mappingFailure/message",
                        &json!(text),
                        &baseline["mappingFailure"]["message"],
                    );
                    cmp.check(
                        "mappingFailure/span",
                        &span,
                        &baseline["mappingFailure"]["span"],
                    );
                }
                "syntax" => {
                    cmp.check("ast", &Value::Null, &baseline["ast"]);
                    cmp.check("mappingFailure", &Value::Null, &baseline["mappingFailure"]);
                    let rejected =
                        baseline["accepted"] == false || baseline["allConsumed"] == false;
                    cmp.check("syntaxFailure", &json!(true), &json!(rejected));
                }
                other => panic!("{label}: 未知の status {other}"),
            }
            same_modes(&responses, r, &mut cmp);
            if !cmp.0.is_empty() {
                differences.insert(format!("{label}/{id}"), cmp.0);
            }
        }
    }
    for row in invalid {
        let label = format!("nested-typeof/invalid/{}", row["name"].as_str().unwrap());
        let actual = match (hooks.compile)(row["grammar"].as_str().unwrap()) {
            Ok(_) => json!("generated"),
            Err(actual) => actual["diagnostics"][0]["code"].clone(),
        };
        if actual != row["code"] {
            differences.insert(
                label,
                BTreeMap::from([(
                    "code".into(),
                    json!({"classic": row["code"], "ubnfc": actual}),
                )]),
            );
        }
    }
    differences
}

/// family の共通 field の値を、Classic の consumer の式と同じ綴りにする（text は `,` で連結、
/// node は `text` field、空の optional の要素は `-`、enum は canonical の値）。
fn family_text(value: &Value) -> String {
    let item = |v: &Value| match v {
        Value::Null => "-".to_owned(),
        Value::String(s) => s.clone(),
        Value::Object(_) => v["fields"]["text"].as_str().unwrap_or_default().to_owned(),
        other => other.to_string(),
    };
    match value {
        Value::Array(items) => items.iter().map(item).collect::<Vec<_>>().join(","),
        other => item(other),
    }
}

/// `nested-shared-fields` の family（`@commonField` が nested の field を読む）。生成した consumer で
/// 共通 field の値と根の範囲を比べ、family の不正文法は front の拒否（code・範囲）を比べる。
pub fn observe_family(
    scratch: &Path,
    groups: &[Value],
    invalid: &[Value],
    hooks: &Hooks,
) -> Differences {
    let mut differences = Differences::new();
    for (index, group) in groups.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        let label = format!("nested-shared-fields/family/{name}");
        let source = group["grammar"].as_str().unwrap();
        let Some((_, executable)) = prepare(
            scratch,
            &format!("family-{index}"),
            &label,
            source,
            hooks,
            &mut differences,
        ) else {
            continue;
        };
        let grammar = source.split_whitespace().nth(1).unwrap().to_owned();
        let rows = group["cases"].as_array().unwrap();
        let mut requests = Vec::new();
        for row in rows {
            for flags in MODES {
                requests.push(request(
                    requests.len(),
                    &grammar,
                    row[0].as_str().unwrap(),
                    flags,
                    &json!(["value"]),
                ));
            }
        }
        let responses = run(&executable, &requests, &label);
        for (r, row) in rows.iter().enumerate() {
            let id: String = row[0]
                .as_str()
                .unwrap()
                .bytes()
                .map(|b| format!("{b:02x}"))
                .collect();
            let mut cmp = Comparison::default();
            let baseline = &responses[&(r * MODES.len())];
            cmp.check("allConsumed", &json!(true), &baseline["allConsumed"]);
            cmp.check("mappingError", &Value::Null, &baseline["mappingError"]);
            cmp.check("span", &row[2], &baseline["ast"]["span"]);
            cmp.check(
                "value",
                &row[1],
                &json!(family_text(&baseline["ast"]["fields"]["value"])),
            );
            same_modes(&responses, r, &mut cmp);
            if !cmp.0.is_empty() {
                differences.insert(format!("{label}/{id}"), cmp.0);
            }
        }
    }
    for row in invalid {
        let label = format!(
            "nested-shared-fields/family-invalid/{}",
            row["name"].as_str().unwrap()
        );
        let actual = match (hooks.compile)(row["grammar"].as_str().unwrap()) {
            Ok(_) => json!("generated"),
            Err(actual) => actual,
        };
        // Classic の portability は lower のこの診断を P-COMMONFIELD として記録する。
        assert_eq!(row["error"]["code"], "P-COMMONFIELD", "{label}");
        let expected = json!({
            "stage": "ir",
            "diagnostics": [{
                "code": "E-COMMONFIELD-MISMATCH",
                "message": "Root: incompatible field value on B",
                "span": row["error"]["span"],
            }],
        });
        if actual != expected {
            differences.insert(
                label,
                BTreeMap::from([(
                    "front".into(),
                    json!({"classic": expected, "ubnfc": actual}),
                )]),
            );
        }
    }
    differences
}
