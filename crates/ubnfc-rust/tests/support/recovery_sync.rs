//! #302: Classic の回復の共通コーパス（`fixtures/spec-corpus/README.md`）を両 backend で動かす。

use super::adapters::backend_and_java;
use super::*;

fn groups(text: &str) -> Vec<Value> {
    serde_json::from_str(text).unwrap()
}

/// Classic の期待値を ubnfc の決定済みの表現へ写す。直接数値 capture は原文字列（D-074）、AST は
/// 全入力を読めた解析だけが返す（D-024）。
fn ubnfc_ast(row: &Value) -> Value {
    fn lexemes(value: &mut Value) {
        match value {
            Value::Object(node) if node.contains_key("fields") => lexemes(&mut node["fields"]),
            Value::Object(fields) => fields.values_mut().for_each(lexemes),
            Value::Array(items) => items.iter_mut().for_each(lexemes),
            Value::Number(number) => *value = json!(number.to_string()),
            _ => {}
        }
    }
    let whole = row["prefix"][1] == json!(observations::input(row).chars().count());
    let mut ast = if whole {
        row["ast"].clone()
    } else {
        Value::Null
    };
    lexemes(&mut ast);
    ast
}

/// 両 backend で比べる観測。回復領域の文字列 capture への投影は backend 別の未決事項
/// （D-018 `recovery-projection`）なので、回復した解析の AST は行指向の文法（`lines`）だけで比べる。
fn recovery_view(response: &Value, lines: bool) -> Value {
    let diagnostics = response["diagnostics"].as_array().unwrap();
    let mut recovered = Vec::new();
    for diagnostic in diagnostics.iter().filter(|d| d["kind"] == "recovery") {
        let mut diagnostic = diagnostic.clone();
        // 規則の経路は Rust だけが持つ項目。
        for key in ["deepestRule", "rulePath"] {
            diagnostic.as_object_mut().unwrap().remove(key);
        }
        recovered.push(diagnostic);
    }
    // syntax の主診断の候補は言語別の表記なので（D-014）、種類・位置と最遠の候補だけを比べる。
    let positions = diagnostics
        .iter()
        .map(|d| {
            json!([
                d["kind"],
                d["offset"],
                d["farthestOffset"],
                d["farthestExpected"]
            ])
        })
        .collect::<Vec<_>>();
    json!({
        "prefix": [response["accepted"], response["consumed"], response["matched"]],
        "allConsumed": response["allConsumed"],
        "ast": if lines || recovered.is_empty() { response["ast"].clone() } else { Value::Null },
        "recoveries": response["recoveries"],
        "recoveryDiagnostics": recovered,
        "diagnostics": positions,
    })
}

/// 1 文法を生成して動かし、食い違いと比べた件数を返す。Java の実行では、同じ IR の Rust の結果とも比べる。
fn check(scratch: &Path, java: Option<&Path>, group: &Value) -> (Vec<String>, usize) {
    let name = group["name"].as_str().unwrap();
    let ir = compile(group["grammar"].as_str().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
    let grammar = &ir
        .grammar_units
        .iter()
        .find(|u| u.id == ir.entry.grammar_id)
        .unwrap()
        .name;
    let rows = group["cases"].as_array().unwrap();
    let mut requests = Vec::new();
    for row in rows {
        for memo in [true, false] {
            requests.push(json!({
                "id": requests.len(), "grammar": grammar, "entry": null, "input": row["input"],
                "options": {"lexical": true, "scope": true, "memo": memo},
            }));
        }
    }
    let run = |java: Option<&Path>| {
        let backend = if java.is_some() { "java" } else { "rust" };
        let folder = scratch.join(format!("{name}-{backend}"));
        fs::create_dir(&folder).unwrap();
        let executable = generate(&to_canonical_json(&ir), &folder, java)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
        fs::remove_dir_all(folder).unwrap();
        responses
    };
    let responses = run(java);
    let rust = java.is_some().then(|| run(None));
    let mut failures = Vec::new();
    for (id, response) in &responses {
        let mut row = rows[id / 2].clone();
        if row.get("ast").is_some() {
            row["ast"] = ubnfc_ast(&row);
        }
        let label = format!("{name}/{} memo={}", row["id"], id % 2 == 0);
        let mut comparison = Comparison::default();
        observations::compare(
            "recovery",
            name,
            &row,
            response,
            java.is_some(),
            &mut comparison,
        );
        if !comparison.0.is_empty() {
            failures.push(format!("{label}: {:?}", comparison.0));
        }
        if let Some(rust) = &rust {
            let [java, rust] = [response, &rust[id]]
                .map(|r| recovery_view(r, matches!(name, "Lines" | "AnyLineBreak")));
            if java != rust {
                failures.push(format!("{label}: Java {java}\nRust {rust}"));
            }
        }
    }
    (failures, responses.len())
}

#[test]
fn recovery_corpus_matches_classic_on_both_backends() {
    let mut all = groups(include_str!(
        "../../../../fixtures/spec-corpus/recovery/corpus.json"
    ));
    // 旧 commit の写しと同じ文法は `classic_parity` が両 backend で比べている。
    let known = groups(include_str!(
        "../../../../fixtures/classic/recovery/corpus.json"
    ));
    assert_eq!(all.len(), 20);
    all.retain(|group| !known.contains(group));
    all.extend(groups(include_str!(
        "../../../../fixtures/spec-corpus/recovery/partial.json"
    )));
    // `sync='\r\n,\n,\r'` の行指向の文法。Classic の `docs/error-recovery.md` の CRLF・CR の表の写し。
    let mut lines = all.iter().find(|g| g["name"] == "Lines").unwrap().clone();
    let source = lines["grammar"]
        .as_str()
        .unwrap()
        .replace("sync='\\n'", "sync='\\r\\n,\\n,\\r'")
        .replace("NL ::= '\\n'", "NL ::= '\\r\\n' | '\\n' | '\\r'");
    assert!(source.contains("sync='\\r\\n,") && source.contains("NL ::= '\\r\\n' |"));
    lines["name"] = json!("AnyLineBreak");
    lines["grammar"] = json!(source);
    lines["cases"] = json!([
        {"id": "crlf", "input": "do a\r\nxx\r\ndo b\r\n", "prefix": [true, 16, 16], "recoveries": [[6, 10]]},
        {"id": "cr", "input": "do a\rxx\rdo b\r", "prefix": [true, 13, 13], "recoveries": [[5, 8]]},
        {"id": "lf", "input": "do a\nxx\ndo b\n", "prefix": [true, 13, 13], "recoveries": [[5, 8]]},
    ]);
    all.push(lines);
    assert_eq!(
        all.len(),
        3 + 6 + 1,
        "corpus.json の新しい文法・partial.json・AnyLineBreak"
    );

    let (backend, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let next = AtomicUsize::new(0);
    let results: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    while let Some(group) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                        results.push(check(&scratch.0, java.as_deref(), group));
                    }
                    results
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    let failures: Vec<_> = results.iter().flat_map(|r| &r.0).cloned().collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let count: usize = results.iter().map(|r| r.1).sum();
    eprintln!(
        "{backend}: 回復の共通コーパス {} 文法、{count} 件",
        all.len()
    );
}

#[test]
fn blank_sync_is_rejected() {
    let cases = groups(include_str!(
        "../../../../fixtures/spec-corpus/recovery/invalid.json"
    ));
    assert_eq!(cases.len(), 4);
    for case in cases {
        let source = case["grammar"].as_str().unwrap();
        let error = compile(source).unwrap_err();
        assert_eq!(error["stage"], "validate", "{case}");
        let [issue] = error["diagnostics"].as_array().unwrap().as_slice() else {
            panic!("{error}");
        };
        assert_eq!(issue["code"], "E-ANNOTATION-RECOVERY-SYNC", "{case}");
        assert_eq!(
            issue["message"],
            "rule Root uses @recovery(sync=...) without a sync token"
        );
    }
}
