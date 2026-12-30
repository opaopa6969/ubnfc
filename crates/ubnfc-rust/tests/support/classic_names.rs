//! #180: `@namePredicate` と版付き名前 snapshot の固定 Classic fixture を、通常の Rust テストと
//! Maven（`UBNFC_CLASSIC_JAVA_CLASSES`）から同じ手順で比べる。
//!
//! - `name-predicate/invalid.json`: 生成前検査の最初の code（LF と CRLF）。
//! - `name-predicate/corpus.json`: 4 文法 24 入力の受理・prefix・AST の全 field と span・名前失敗の
//!   種類・位置・expected・CP 範囲を、生成した consumer で各モードについて比べる。
//! - `name-snapshots/runtime.json`: Classic の runtime 試験の 17 行。UBNF で書けない 2 行（子 entry・
//!   同じ候補の複数 capture）を除き、同じ言語の文法で選ばれた候補・カーソル・失敗の種類と範囲を比べる。
//!
//! snapshot は parse bindings（`ubnf.name.<id>.version` / `.type` / `.value`）で渡す。

use super::adapters::{backend_and_java, crlf, exchange_both, Fixtures, SMILE_X};
use super::*;

/// Classic の snapshot（`{version, types, values}` か null）を parse bindings に直す。
fn snapshot_bindings(id: &str, snapshot: &Value) -> Value {
    if snapshot.is_null() {
        return json!({});
    }
    json!({
        format!("ubnf.name.{id}.version"): [snapshot["version"]],
        format!("ubnf.name.{id}.type"): snapshot["types"],
        format!("ubnf.name.{id}.value"): snapshot["values"],
    })
}

/// 全入力解析の主診断（`Mapper.diagnose`）。無ければ回復の診断（Classic の diagnose は回復した解析を
/// `recovery` の失敗に畳む。cut-labeled-failure の比較と同じ）。
fn primary(response: &Value) -> Option<&Value> {
    let diagnostics = response["diagnostics"].as_array().unwrap();
    diagnostics
        .iter()
        .find(|d| d["origin"] == "Mapper.diagnose")
        .or_else(|| diagnostics.iter().find(|d| d["origin"] == "recovery"))
}

#[test]
fn name_predicate_invalid_grammars_match_classic() {
    let fixtures = Fixtures::load();
    let groups = fixtures.json("name-predicate/invalid.json");
    let groups = groups.as_array().unwrap();
    assert_eq!(groups.len(), 12);
    let mut failures = Vec::new();
    for group in groups {
        let name = group["name"].as_str().unwrap();
        let source = group["grammar"].as_str().unwrap();
        for (label, text) in [("LF", source.to_owned()), ("CRLF", crlf(source))] {
            let code = match compile(&text) {
                Ok(_) => "accepted".to_owned(),
                Err(error) => error["diagnostics"][0]["code"].as_str().unwrap().to_owned(),
            };
            if code != group["code"] {
                failures.push(format!(
                    "{name} {label}: Classic {} / ubnfc {code}",
                    group["code"]
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// IR の namePredicate を書き換えると、両 backend の IR 検証が拒否する（生成前検査を迂回させない）。
#[test]
fn tampered_name_predicate_ir_is_rejected_by_both_backends() {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json("name-predicate/corpus.json");
    let source = corpus[0]["grammar"].as_str().unwrap();
    let ir = compile(source).unwrap();
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (case, key, value) in [
        ("kind", "kind", "class"),
        ("identity", "snapshot", "9bad"),
        ("version", "version", "v 1"),
        ("capture", "name", "argumentless"),
    ] {
        let mut tampered = ir.clone();
        let rule = tampered
            .semantics
            .rules
            .iter_mut()
            .find(|r| r.annotations.iter().any(|a| a.name == "namePredicate"))
            .unwrap();
        let annotation = rule
            .annotations
            .iter_mut()
            .find(|a| a.name == "namePredicate")
            .unwrap();
        annotation
            .arguments
            .insert(key.into(), ubnfc_front::ir::JsonValue::String(value.into()));
        let serialized = to_canonical_json(&tampered);
        let rust_rejected = match ubnfc_front::ir::from_json(&serialized) {
            Ok(loaded) => ubnfc_rust::emit(&loaded, &Default::default()).is_err(),
            Err(_) => true,
        };
        if !rust_rejected {
            failures.push(format!("{case}: Rust の IR 検証が拒否しませんでした"));
        }
        if let Some(classpath) = java.as_deref() {
            let path = scratch.0.join(format!("tampered-{case}"));
            fs::create_dir(&path).unwrap();
            if !matches!(generate(&serialized, &path, Some(classpath)), Err(error) if error["stage"] == "loader")
            {
                failures.push(format!("{case}: Java の IR 検証が拒否しませんでした"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn name_predicate_corpus_matches_classic() {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json("name-predicate/corpus.json");
    let groups = corpus.as_array().unwrap();
    assert_eq!(groups.len(), 4);
    assert_eq!(
        groups
            .iter()
            .map(|g| g["cases"].as_array().unwrap().len())
            .sum::<usize>(),
        24
    );
    let (backend, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        let source = group["grammar"].as_str().unwrap();
        let ir = compile(source).unwrap_or_else(|e| panic!("{name}: {e}"));
        let grammar = &ir.grammar_units[0].name;
        let cases = group["cases"].as_array().unwrap();
        let mut requests = Vec::new();
        for case in cases {
            for (_, flags) in MODES {
                let mut options = json!({"lexical": false, "scope": true,
                    "bindings": snapshot_bindings("cxx23", &case["snapshot"])});
                for (flag, value) in flags {
                    options[flag] = json!(value);
                }
                requests.push(json!({
                    "id": requests.len(), "grammar": grammar, "entry": null,
                    "input": case["input"], "options": options,
                }));
            }
        }
        let path = scratch.0.join(format!("corpus-{index}"));
        fs::create_dir(&path).unwrap();
        let (responses, mismatched) =
            exchange_both(&path, java.as_deref(), &ir, SMILE_X, name, &requests);
        failures.extend(mismatched);
        for (n, case) in cases.iter().enumerate() {
            for (mode, (mode_name, _)) in MODES.iter().enumerate() {
                let response = &responses[&(n * MODES.len() + mode)];
                assert!(response.get("error").is_none(), "{name}: {response}");
                let mut cmp = Comparison::default();
                let recovered = !response["recoveries"].as_array().unwrap().is_empty();
                cmp.check(
                    "accepted",
                    &case["accepted"],
                    &json!(response["allConsumed"] == true && !recovered),
                );
                cmp.check(
                    "prefix",
                    &case["prefix"],
                    &json!([
                        response["accepted"],
                        response["consumed"],
                        response["matched"]
                    ]),
                );
                cmp.check("mappingError", &Value::Null, &response["mappingError"]);
                if let Some(ast) = case.get("ast") {
                    cmp.check("ast", ast, &response["ast"]);
                }
                let diagnostic = primary(response);
                if let Some(want) = case.get("diagnostic") {
                    // Classic の expected は 1 つの文字列。主診断の expected にそれが含まれるかを見る。
                    // 回復の診断の expected は Classic が固定文言、ubnfc が回復した位置の候補（既存の
                    // recovery 系統と同じ差）なので、回復は種類と位置だけを比べる。
                    let observed = diagnostic.map_or(Value::Null, |d| {
                        let contains = d["kind"] == "recovery"
                            || d["expected"].as_array().is_some_and(|all| all.contains(&want["expected"]));
                        json!({"kind": d["kind"], "offset": d["offset"],
                            "expected": if contains { want["expected"].clone() } else { d["expected"].clone() }})
                    });
                    cmp.check("diagnostic", want, &observed);
                } else {
                    cmp.check(
                        "diagnostic",
                        &Value::Null,
                        diagnostic.unwrap_or(&Value::Null),
                    );
                }
                if let Some(span) = case.get("nameSpan") {
                    let observed = diagnostic.map_or(Value::Null, |d| {
                        let offset = d["offset"].as_u64().unwrap();
                        json!([
                            offset,
                            offset + d["length"].as_u64().unwrap_or(u64::MAX - offset)
                        ])
                    });
                    cmp.check("nameSpan", span, &observed);
                }
                if !cmp.0.is_empty() {
                    failures.push(format!(
                        "{name}/{} {mode_name}: {}",
                        case["id"].as_str().unwrap(),
                        serde_json::to_string(&cmp.0).unwrap()
                    ));
                }
            }
        }
        fs::remove_dir_all(path).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{backend}: Classic と異なります\n{}",
        failures.join("\n")
    );
}

/// Classic の runtime 試験の文法と同じ言語（名前の字句に前後の空白を含む）。`recovery` の行は root に
/// 構文回復を付ける。
fn runtime_grammar(recovery: bool) -> String {
    let root = if recovery {
        "@root @recovery(sync=';')"
    } else {
        "@root"
    };
    format!(
        "grammar NameRuntime {{\n  @ubnf: v2\n  @package: org.example.namepredicate\n\
  token NAME ::= (' ' | '\\t' | 'T' | 'U' | '😀')+;\n  token ARG ::= CHAR_RANGE('a','z')+;\n\
  {root} @mapping(Statement, params=[value])\n  Start ::= Declaration @value | Expression @value;\n\
  @namePredicate(snapshot='cxx23', version='v1', name='name', kind='type')\n\
  @mapping(Declaration, params=[name])\n  Declaration ::= NAME @name '(' ARG ')' ';';\n\
  @namePredicate(snapshot='cxx23', version='v1', name='name', kind='resolved')\n\
  @mapping(Expression, params=[name])\n  Expression ::= NAME @name '(' ARG ')' ['++'] ';';\n}}\n"
    )
}

#[test]
fn name_snapshot_runtime_matches_classic() {
    let fixtures = Fixtures::load();
    let rows = fixtures.json("name-predicate/runtime.json");
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 17);
    // UBNF で書けない行。子 entry（入れ子の name scope）は生成器が全 requirement を root に集めるので
    // 作れず、同じ候補の複数 capture は生成前に E-NAME-PREDICATE-CAPTURE で拒否する（invalid.json）。
    let unsupported = |row: &Value| row["child"] == true || row["capture"] == "multiple";
    assert_eq!(rows.iter().filter(|row| unsupported(row)).count(), 2);
    let (backend, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for recovery in [false, true] {
        let selected: Vec<&Value> = rows
            .iter()
            .filter(|row| !unsupported(row) && (row["recovery"] == true) == recovery)
            .collect();
        let source = runtime_grammar(recovery);
        let ir = compile(&source).unwrap_or_else(|e| panic!("{e}\n{source}"));
        let mut requests = Vec::new();
        for row in &selected {
            for (_, flags) in MODES {
                let mut options =
                    json!({"lexical": false, "scope": true, "bindings": row["bindings"]});
                for (flag, value) in flags {
                    options[flag] = json!(value);
                }
                requests.push(json!({
                    "id": requests.len(), "grammar": "NameRuntime", "entry": null,
                    "input": row["input"], "options": options,
                }));
            }
        }
        let path = scratch.0.join(format!("runtime-{recovery}"));
        fs::create_dir(&path).unwrap();
        let label = if recovery {
            "runtime-recovery"
        } else {
            "runtime"
        };
        let (responses, mismatched) =
            exchange_both(&path, java.as_deref(), &ir, SMILE_X, label, &requests);
        failures.extend(mismatched);
        for (n, row) in selected.iter().enumerate() {
            let expected = &row["expected"];
            for (mode, (mode_name, _)) in MODES.iter().enumerate() {
                let response = &responses[&(n * MODES.len() + mode)];
                assert!(response.get("error").is_none(), "{response}");
                let selection = match response["ast"]["fields"]["value"]["type"].as_str() {
                    Some("Declaration") => "declaration",
                    Some("Expression") => "expression",
                    _ => "none",
                };
                let diagnostic = primary(response).filter(|d| d["kind"] != "syntax");
                let observed = json!({
                    "accepted": response["accepted"],
                    "cursor": response["consumed"],
                    "matched": response["matched"],
                    "selection": selection,
                    "kind": diagnostic.map_or(json!("none"), |d| d["kind"].clone()),
                    "span": diagnostic.map_or(Value::Null, |d| {
                        let offset = d["offset"].as_u64().unwrap();
                        json!([offset, offset + d["length"].as_u64().unwrap_or(0)])
                    }),
                    // CST は原文の全体（受理した行は全入力を消費する）。
                    "cst": if response["allConsumed"] == true { row["input"].clone() } else { Value::Null },
                });
                let mut cmp = Comparison::default();
                for key in [
                    "accepted",
                    "cursor",
                    "matched",
                    "selection",
                    "kind",
                    "span",
                    "cst",
                ] {
                    cmp.check(key, &expected[key], &observed[key]);
                }
                if !cmp.0.is_empty() {
                    failures.push(format!(
                        "{} {mode_name}: {}",
                        row["name"].as_str().unwrap(),
                        serde_json::to_string(&cmp.0).unwrap()
                    ));
                }
            }
        }
        fs::remove_dir_all(path).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{backend}: Classic と異なります\n{}",
        failures.join("\n")
    );
}
