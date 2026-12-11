//! #189: 写像された候補の snapshot を、固定 Classic の候補の表（`candidates` / `select` を持つ 5 つの表）と
//! 比べる。通常の Rust テストと Maven（`UBNFC_CLASSIC_JAVA_CLASSES`）から同じ手順で動く。
//!
//! 表の `candidates` は、木の preorder の [単純名, 深さ, 開始 CP, 終わり CP, 評価値]、`select` は
//! `select("Item")` の番号、`default` は名前を指定しない選択の番号（省略は 0）。

use super::adapters::{backend_and_java, crlf, Fixtures};
use super::*;

/// 23 文法は preferred-ast、残りは候補の深さを持つ結合演算子・family の表。
const CORPORA: [(&str, usize); 5] = [
    ("preferred-ast", 23),
    ("associative-projection", 21),
    ("associative-delimiters", 7),
    ("associative-nullable-delimiters", 6),
    ("family-projection", 9),
];
/// D-074（数値の capture は原文の字句）による既決の差。Classic は Java の int・Rust の i32 への変換で写像に
/// 失敗する（`stage: map`）。ubnfc は字句を値にするので候補を 1 つ作る。
const NUMERIC_TEXT: [(&str, &str); 1] = [("preferred-ast/NumericFailure", "😀2147483648")];
/// Classic の `eval` が節点の値でなく計算の結果を返すため、評価値を比べない文法。
const COMPUTED: [&str; 3] = [
    "associative-projection/AutomaticSpine",
    "associative-projection/DirectMappedOperands",
    "associative-projection/NestedLiteralOperand",
];
/// Classic の既定の優先名を指定しない選択と同じになる名前（Java の `isBlank` と、無い名前）。
const BLANK: [&str; 4] = ["", " ", "\u{2003}", "Missing"];
const MAPPED_MODES: [(&str, &[(&str, bool)]); 3] =
    [("default", &[]), ("memo-off", &[("memo", false)]), ("diagnostics-off", &[("diagnostics", false)])];

fn snapshots_ir(source: &str) -> Result<GrammarIr, PipelineError> {
    pipeline::compile_preferred(
        "/virtual/preferred.ubnf",
        &|path| {
            (path == Path::new("/virtual/preferred.ubnf"))
                .then(|| source.to_owned())
                .ok_or_else(|| io::ErrorKind::NotFound.into())
        },
        false,
    )
    .map(|compiled| compiled.ir)
}

/// Classic の `eval` と同じ綴りの評価値。決まらなければ `None`。
fn evaluation(label: &str, ast: &Value) -> Option<String> {
    let Value::Object(_) = ast else {
        return ast.as_str().map(str::to_owned);
    };
    let fields = ast["fields"].as_object()?;
    let item = |v: &Value| evaluation(label, v);
    if let Some(op) = fields.get("op") {
        let list = |v: &Value| {
            v.as_array().unwrap().iter().map(item).collect::<Option<Vec<_>>>().map(|v| v.join("|"))
        };
        if fields["left"].is_null() {
            return Some(format!("L:{}", list(op)?));
        }
        let name = ast["type"].as_str()?.rsplit('.').next()?;
        return Some(format!("{}({},{},{})", &name[..1], item(&fields["left"])?, list(op)?, list(&fields["right"])?));
    }
    if fields.len() == 1 {
        let value = item(fields.values().next()?)?;
        let prefix = if label.contains("/Mixed") && label.ends_with("Spine") { "F:" } else { "" };
        return Some(format!("{prefix}{value}"));
    }
    fields.is_empty().then(|| "empty".to_owned())
}

struct Row {
    label: String,
    mode: String,
    grammar: String,
    entry: Option<String>,
    input: String,
    limits: Value,
    expected: Value,
}

/// 要求の表を 1 つの consumer で動かし、`check` に渡す。
fn exchange(executable: &runner::Executable, rows: &[(Row, Value)]) -> Vec<Value> {
    let requests: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(id, (row, options))| {
            let mut options = options.clone();
            options["lexical"] = json!(false);
            options["scope"] = json!(false);
            let mut mapped = row.limits.clone();
            mapped["select"] = json!([null, BLANK[0], BLANK[1], BLANK[2], BLANK[3], "Item"]);
            options["mapped"] = mapped;
            json!({"id": id, "grammar": row.grammar, "entry": row.entry, "input": row.input,
                "options": options, "observations": {}})
        })
        .collect();
    let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
    assert_eq!(responses.len(), rows.len(), "全要求への応答が必要");
    responses
        .into_iter()
        .zip(rows)
        .map(|((_, response), (row, _))| {
            assert!(response.get("error").is_none(), "{} {:?}: {response}", row.label, row.input);
            response
        })
        .collect()
}

#[test]
fn preferred_candidates_match_classic() {
    let fixtures = Fixtures::load();
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    let mut compared = 0;
    let mut grammars = 0;
    let mut numeric = 0;
    for (corpus, count) in CORPORA {
        let table = fixtures.json(&format!("{corpus}/cases.json"));
        let groups = table.as_array().unwrap();
        assert_eq!(groups.len(), count, "{corpus}");
        for group in groups {
            grammars += 1;
            let name = group["name"].as_str().unwrap();
            let label = format!("{corpus}/{name}");
            let source = group["grammar"].as_str().unwrap();
            let ir = snapshots_ir(source).unwrap_or_else(|e| panic!("{label}: {e}"));
            let folder = scratch.0.join(grammars.to_string());
            fs::create_dir(&folder).unwrap();
            let executable = generate(&to_canonical_json(&ir), &folder, java.as_deref()).unwrap();
            let lexing: &[&str] = if source.contains("@tokenStream") {
                &["DIRECT", "TRIVIA_CACHE", "TOKENS_LAZY", "TOKENS_EAGER"]
            } else {
                &["DIRECT"]
            };
            let mut rows = Vec::new();
            for lexing in lexing {
                for (mode, flags) in MAPPED_MODES {
                    for case in group["cases"].as_array().unwrap() {
                        let mut options = json!({"lexingMode": lexing});
                        if group["bindings"] == true {
                            options["bindings"] = json!({"ubnf.name.names.version": ["v1"],
                                "ubnf.name.names.type": ["T"], "ubnf.name.names.value": []});
                        }
                        for (key, value) in flags {
                            options[key] = json!(value);
                        }
                        rows.push((
                            Row {
                                label: label.clone(),
                                mode: format!("{lexing} {mode}"),
                                grammar: name.to_owned(),
                                entry: None,
                                input: case["input"].as_str().unwrap().to_owned(),
                                limits: json!({}),
                                expected: case.clone(),
                            },
                            options,
                        ));
                    }
                }
            }
            let responses = exchange(&executable, &rows);
            let mut previous: Option<Value> = None;
            for ((row, _), response) in rows.iter().zip(&responses) {
                compared += 1;
                let mapped = &response["mapped"];
                let mut check = |what: &str, actual: Value, expected: Value| {
                    if actual != expected {
                        failures.push(format!("{} {:?} {}: {what} Classic {expected} / ubnfc {actual}", row.label, row.input, row.mode));
                    }
                };
                // 前の snapshot は、後の解析のあとも変わらない。
                if let Some(previous) = previous.replace(mapped.clone()) {
                    check("retained", response["mappedRetained"].clone(), previous);
                }
                if NUMERIC_TEXT.contains(&(row.label.as_str(), row.input.as_str())) {
                    assert_eq!(row.expected["stage"], "map");
                    numeric += 1;
                    check("D-074", mapped["candidates"][0]["ast"]["fields"]["value"].clone(), json!("2147483648"));
                    continue;
                }
                if let Some(stage) = row.expected.get("stage") {
                    check("stage", mapped["stage"].clone(), stage.clone());
                    continue;
                }
                let Some(candidates) = mapped["candidates"].as_array() else {
                    check("candidates", mapped.clone(), row.expected["candidates"].clone());
                    continue;
                };
                let text: Vec<char> = row.input.chars().collect();
                let mut observed = Vec::new();
                let mut expected = Vec::new();
                for (index, want) in row.expected["candidates"].as_array().unwrap().iter().enumerate() {
                    let found = candidates.get(index).cloned().unwrap_or(Value::Null);
                    observed.push(json!([found["name"], found["depth"], found["span"][0], found["span"][1]]));
                    expected.push(json!([want[0], want[1], want[2], want[3]]));
                    let [start, end] = [2, 3].map(|i| want[i].as_u64().unwrap() as usize);
                    check("text", found["text"].clone(), json!(text[start..end].iter().collect::<String>()));
                    if found["ast"].is_object() {
                        check("ast.span", found["ast"]["span"].clone(), found["span"].clone());
                        let last = |v: &Value| v.as_str().map(|n| n.rsplit('.').next().unwrap().to_owned());
                        check("ast.type", json!(last(&found["ast"]["type"])), found["name"].clone());
                    }
                    let value = want[4].as_str().unwrap();
                    if COMPUTED.contains(&row.label.as_str()) || value == "pair" {
                        continue;
                    }
                    let actual = match value.strip_prefix("items=") {
                        Some(_) => found["ast"]["fields"]["items"].as_array().map(|v| format!("items={}", v.len())),
                        None => evaluation(&row.label, &found["ast"]),
                    };
                    let actual = actual.map(|v| if row.label.ends_with("/RootEnum") { v.to_uppercase() } else { v });
                    check("eval", json!(actual), json!(value));
                }
                if candidates.len() != expected.len() {
                    observed.push(json!(candidates.len()));
                }
                check("candidates", json!(observed), json!(expected));
                let default = row.expected.get("default").cloned().unwrap_or(json!(0));
                check("default", mapped["default"].clone(), default.clone());
                let mut select = vec![default; 5];
                select.push(row.expected["select"].clone());
                check("select", mapped["select"].clone(), json!(select));
            }
        }
    }
    assert_eq!(numeric, MAPPED_MODES.len());
    assert!(failures.is_empty(), "{} / {compared} 件\n{}", failures.len(), failures.join("\n"));
}
