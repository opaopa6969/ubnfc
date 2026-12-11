//! #186 / #187: 生成 parser の editor CST と、意味規則の engine を、固定 Classic の実行結果と比較する。
use super::*;
use ubnfc_front::semantic_rules::{self, model::SemanticModel, Analysis, EditorCst};

const URI: &str = "memory:rules";
const VERSION: i64 = 7;
const FRAGMENTS: [&str; 7] = ["?", ")", ";", "}", "a", ":", "{"];

fn report(result: &Analysis) -> Value {
    let span = |s: semantic_rules::Span| json!([s.start, s.end]);
    let mut report = json!({
        "status": result.status().name(),
        "diagnostics": result.diagnostics().iter().map(|d| json!([d.code, d.span.start, d.span.end, d.rule, d.uri, d.version])).collect::<Vec<_>>(),
    });
    if let Some(model) = result.model() {
        let data = model.data();
        report["types"] = json!(data
            .types
            .iter()
            .map(|t| {
                let fields: Vec<_> = t
                    .fields
                    .iter()
                    .map(|f| json!([f.name, f.type_id, span(f.span)]))
                    .collect();
                json!([
                    t.id,
                    format!("{:?}", t.kind).to_uppercase(),
                    t.supertypes,
                    fields,
                    span(t.span)
                ])
            })
            .collect::<Vec<_>>());
        report["scopes"] = json!(data
            .scopes
            .iter()
            .map(|s| json!([s.id, s.parent, span(s.span)]))
            .collect::<Vec<_>>());
        report["symbols"] = json!(data
            .symbols
            .iter()
            .map(|s| json!([
                s.id,
                s.name,
                s.type_id,
                s.scope,
                span(s.declaration),
                s.visible_from
            ]))
            .collect::<Vec<_>>());
        report["signatures"] = json!(data
            .signatures
            .iter()
            .map(|s| json!([s.id, s.name, s.parameters, s.result, span(s.span)]))
            .collect::<Vec<_>>());
        report["calls"] = json!(data
            .calls
            .iter()
            .map(|c| {
                let arguments: Vec<_> = c
                    .arguments
                    .iter()
                    .map(|a| json!([a.type_id, span(a.span)]))
                    .collect();
                json!([c.id, c.signatures, arguments, span(c.span)])
            })
            .collect::<Vec<_>>());
        report["sites"] = json!(result
            .sites()
            .iter()
            .map(|s| json!([s.call, s.argument, span(s.span)]))
            .collect::<Vec<_>>());
        if data.types.len() <= 6 {
            report["assignable"] = json!(relations(model));
        }
    }
    report
}

/// 宣言順の全ての型の組の nominal な型関係（UNKNOWN を含む）。
fn relations(model: &SemanticModel) -> Vec<Value> {
    let names: Vec<&str> = model
        .data()
        .types
        .iter()
        .map(|t| t.id.as_str())
        .chain(["?"])
        .collect();
    names
        .iter()
        .flat_map(|a| {
            names
                .iter()
                .map(move |b| json!([a, b, model.is_assignable(a, b).unwrap().name()]))
        })
        .collect()
}

/// `cases.json` の expected と同じ形（照会の結果を除く）。
fn corpus_report(result: &Analysis) -> Value {
    let diagnostics = result.diagnostics();
    let mut report = json!({
        "status": result.status().name(),
        "diagnostics": diagnostics.iter().map(|d| d.code.clone()).collect::<Vec<_>>(),
        "diagnosticSpans": diagnostics.iter().map(|d| json!([d.span.start, d.span.end, d.rule, d.uri, d.version])).collect::<Vec<_>>(),
    });
    if let Some(model) = result.model() {
        let data = model.data();
        report["types"] = json!(data
            .types
            .iter()
            .map(|t| {
                let fields: Vec<_> = t
                    .fields
                    .iter()
                    .map(|f| json!([f.name, f.type_id, f.span.start, f.span.end]))
                    .collect();
                json!([t.id, t.span.start, t.span.end, fields])
            })
            .collect::<Vec<_>>());
        report["symbols"] = json!(data
            .symbols
            .iter()
            .map(|s| json!([
                s.name,
                s.type_id,
                s.declaration.start,
                s.declaration.end,
                s.scope,
                s.visible_from
            ]))
            .collect::<Vec<_>>());
        report["arguments"] = json!(data
            .calls
            .iter()
            .flat_map(|c| &c.arguments)
            .map(|a| json!([a.type_id, a.span.start, a.span.end]))
            .collect::<Vec<_>>());
    }
    report
}

/// 埋込みの本文（`😀{` と改行の後ろ）の診断を、Classic の言語サーバーが publish する形にする。
fn published(result: &Analysis, document: &str) -> Value {
    let offset = document.chars().position(|c| c == '\n').unwrap() + 1;
    let position = |at: usize| {
        let before: String = document.chars().take(offset + at).collect();
        let line = before.rfind('\n').map_or(0, |newline| newline + 1);
        json!({"line": before.matches('\n').count(), "character": before[line..].encode_utf16().count()})
    };
    let status = result.status().name();
    let state = if status == "FAILED" {
        "PARTIAL"
    } else {
        status
    };
    result
        .diagnostics()
        .iter()
        .map(|d| {
            json!({
                "range": {"start": position(d.span.start), "end": position(d.span.end)},
                "code": d.code,
                "message": format!("{}: {} [analysis={status}]", d.code, d.rule),
                "severity": 1,
                "state": state,
            })
        })
        .collect()
}

/// 生成 consumer の CST を Classic のものと（解析の方針を変えて）比べ、その CST で engine を実行して比べる。
pub(super) fn run() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic/semantic-rules");
    let groups: Vec<Value> =
        serde_json::from_slice(&fs::read(root.join("model-cases.json")).unwrap()).unwrap();
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    let mut differences = Vec::new();
    let mut compared = 0;
    // 全規則の実行は Classic の原本 35 件、意味診断は LSP の流れ 16 件のうち本文を持つものと比べる。
    let corpus: Value =
        serde_json::from_slice(&fs::read(root.join("cases.json")).unwrap()).unwrap();
    let corpus: BTreeMap<_, _> = corpus["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| (case["id"].as_str().unwrap(), &case["expected"]))
        .collect();
    let mut corpus_cases = 0;
    let events: Vec<Value> = fs::read_to_string(root.join("diagnostic-events.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for group in &groups {
        let name = group["name"].as_str().unwrap();
        let source = match group["grammarFile"].as_str() {
            Some(file) => fs::read_to_string(root.join(file)).unwrap(),
            None => group["grammar"].as_str().unwrap().to_owned(),
        };
        let grammar = ubnfc_front::syntax::parse_file(&source)
            .unwrap()
            .grammars
            .remove(0);
        let inventory = semantic_rules::inventory(&grammar).unwrap();
        let programs: BTreeMap<_, _> = group["programs"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, rules)| {
                (
                    name.as_str(),
                    semantic_rules::load(&rules.to_string(), &grammar).unwrap(),
                )
            })
            .collect();
        let folder = scratch.0.join(name);
        fs::create_dir(&folder).unwrap();
        let executable = generate(
            &to_canonical_json(&compile(&source).unwrap()),
            &folder,
            java.as_deref(),
        )
        .unwrap();
        let modes = [
            json!({}),
            json!({"memo": false}),
            json!({"editorCst": {"diagnostics": true}}),
            json!({"memo": false, "editorCst": {"diagnostics": true}}),
        ];
        let cases = group["cases"].as_array().unwrap();
        let mut requests = Vec::new();
        for mode in &modes {
            for case in cases {
                let mut options = mode.clone();
                options["lexical"] = json!(false);
                options["scope"] = json!(false);
                let request = &mut options["editorCst"];
                request["completions"] = case.get("fragments").cloned().unwrap_or(json!(FRAGMENTS));
                for limit in ["maxFragments", "maxAttempts"] {
                    if let Some(value) = case.get(limit) {
                        request[limit] = value.clone();
                    }
                }
                requests.push(json!({"id": requests.len(), "grammar": grammar.name, "entry": null, "input": case["source"], "options": options}));
            }
        }
        let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
        assert_eq!(responses.len(), requests.len());
        for index in 0..requests.len() {
            let (case, mode) = (&cases[index % cases.len()], index / cases.len());
            let label = format!("{name}/{} mode {mode}", case["id"].as_str().unwrap());
            let actual = &responses[&index]["editorCst"];
            let expected = &case["expected"]["cst"];
            if actual != expected {
                differences.push(format!("{label}\n  Classic {expected}\n  ubnfc   {actual}"));
                continue;
            }
            let cst = EditorCst::from_json(case["source"].as_str().unwrap(), &actual.to_string())
                .unwrap();
            for program in case["programs"].as_array().unwrap() {
                let program = program.as_str().unwrap();
                let mut current = inventory.clone();
                if let Some(drift) = case["dropField"].as_array() {
                    let shape = current.nodes.get_mut(drift[0].as_str().unwrap()).unwrap();
                    assert!(shape.fields.remove(drift[1].as_str().unwrap()));
                }
                let analysis =
                    semantic_rules::analyze(&programs[program], &current, URI, VERSION, &cst)
                        .unwrap();
                let actual = report(&analysis);
                let expected = &case["expected"]["analysis"][program];
                if &actual != expected {
                    differences.push(format!(
                        "{label} {program}\n  Classic {expected}\n  ubnfc   {actual}"
                    ));
                }
                // 規則を全部使う実行は、Classic の原本の表（実行結果とは独立の期待値）とも比べる。
                let full = name == "model" && program != "types";
                if let Some(expected) = corpus.get(case["id"].as_str().unwrap()).filter(|_| full) {
                    let actual = corpus_report(&analysis);
                    for (key, actual) in actual.as_object().unwrap() {
                        if expected.get(key).is_some_and(|expected| expected != actual) {
                            differences.push(format!(
                                "{label} {key}\n  Classic {}\n  ubnfc   {actual}",
                                expected[key]
                            ));
                        }
                    }
                    if mode == 0 {
                        corpus_cases += 1;
                    }
                }
                if let Some(number) = case["event"].as_u64() {
                    let expected = &events[number as usize];
                    let document = expected["params"]["contentChanges"][0]["text"]
                        .as_str()
                        .or_else(|| expected["params"]["textDocument"]["text"].as_str())
                        .unwrap();
                    let actual = published(&analysis, document);
                    let expected = &expected["expected"][0]["diagnostics"];
                    if &actual != expected {
                        differences.push(format!(
                            "{label} event\n  Classic {expected}\n  ubnfc   {actual}"
                        ));
                    }
                }
                compared += 1;
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} 件の差\n{}",
        differences.len(),
        differences.join("\n")
    );
    assert!(compared > 0);
    assert_eq!(corpus_cases, corpus.len());
}
