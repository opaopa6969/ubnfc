//! #178: `@lexicalContext` の固定 Classic fixture を、通常の Rust テストと
//! Maven（`UBNFC_CLASSIC_JAVA_CLASSES`）から同じ手順で比べる。
//!
//! - `contextual-lexing/corpus.json`: 8 文法 42 入力の受理・AST・capture・消費・最遠の失敗位置・
//!   静的 inventory を、全 token mode・trivia の保持・最適化の on/off で比べる。
//! - 同じ文法から `@tokenStream` を外した scannerless の文法でも同じ結果になる。
//! - `contextual-lexing/invalid.json`: 生成前検査の code・対象・CP 範囲（LF と CRLF）。
//! - `runtime.json`（runtime の combinator を直接組む 6 行）は UBNF で書けない（構文の先読みが無く、goal の
//!   ある文法には子を呼ぶ adapter token を置けない）。独立した entry が先の解析の goal を引き継がないことは
//!   `independent_entries_do_not_inherit_lexical_goals` で見る。

use super::adapters::{backend_and_java, crlf, Fixtures};
use super::*;

const TOKEN_MODES: [&str; 4] = ["DIRECT", "TRIVIA_CACHE", "TOKENS_LAZY", "TOKENS_EAGER"];
/// diagnostics を作らない解析（失敗したときだけ再解析する）も、ほかの設定と同じ結果になる。
const DIAGNOSTICS_OFF: (&str, &[(&str, bool)]) = ("diagnostics-off", &[("diagnostics", false)]);

fn modules(fixtures: &Fixtures) -> Value {
    json!({"library.ubnf": fixtures.text("contextual-lexing/library.ubnf")})
}

#[test]
fn lexical_context_corpus_matches_classic() {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json("contextual-lexing/corpus.json");
    let groups = corpus.as_array().unwrap();
    assert_eq!(groups.len(), 8);
    assert_eq!(
        groups
            .iter()
            .map(|g| g["cases"].as_array().unwrap().len())
            .sum::<usize>(),
        42
    );
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let source = group["grammar"].as_str().unwrap();
        if let Some(file) = group["grammarFile"].as_str() {
            assert_eq!(source, fixtures.text(&format!("contextual-lexing/{file}")));
        }
        let scannerless = source.replace(" @tokenStream: enabled\n", "");
        for (kind, text) in [("stream", source), ("scannerless", &scannerless)] {
            let name = format!("{}/{kind}", group["name"].as_str().unwrap());
            let ir = compile_modules(text, &modules(&fixtures))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let folder = scratch.0.join(format!("{kind}-{index}"));
            fs::create_dir(&folder).unwrap();
            let executable = generate(&to_canonical_json(&ir), &folder, java.as_deref()).unwrap();
            let rows = group["cases"].as_array().unwrap();
            let mut requests = Vec::new();
            let mut scenarios = Vec::new();
            for mode in TOKEN_MODES {
                for preserve in [true, false] {
                    if kind == "scannerless" && (mode != "DIRECT" || !preserve) {
                        continue;
                    }
                    for (optimization, flags) in MODES.into_iter().chain([DIAGNOSTICS_OFF]) {
                        for row in rows {
                            let mut options = json!({"lexical": true, "scope": false});
                            if kind == "stream" {
                                options["lexingMode"] = json!(mode);
                                options["lexemes"] = json!(true);
                                options["preserveTrivia"] = json!(preserve);
                            }
                            for (key, value) in flags {
                                options[key] = json!(value);
                            }
                            requests.push(
                                json!({"id": requests.len(), "grammar": "Input", "entry": null,
                                "input": row["input"], "options": options, "observations": {}}),
                            );
                            scenarios.push((mode, preserve, optimization, row));
                        }
                    }
                }
            }
            let responses =
                runner::exchange(&executable.program, &executable.args, &requests).unwrap();
            assert_eq!(
                responses.len(),
                requests.len(),
                "{name}: 全要求への応答が必要"
            );
            for ((mode, preserve, optimization, row), (_, response)) in
                scenarios.into_iter().zip(&responses)
            {
                let mut check = |what: &str, actual: &Value, expected: &Value| {
                    if actual != expected {
                        failures.push(format!(
                            "{name}/{} {mode} preserve={preserve} {optimization}: {what} Classic {expected} / ubnfc {actual}",
                            row["name"].as_str().unwrap()
                        ));
                    }
                };
                check("accepted", &response["allConsumed"], &row["accepted"]);
                if row["accepted"] == true {
                    check("ast", &response["ast"], &row["ast"]);
                    if ["default", "memo-off"].contains(&optimization) {
                        // Classic の probe は root の規則の capture だけを読む。子の規則にも capture がある
                        // generics では、期待する capture が入っていることを見る。
                        let captures: Vec<_> = response["captures"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|c| json!({"name": c["name"], "span": c["span"]}))
                            .filter(|c| {
                                index != 0 || row["captures"].as_array().unwrap().contains(c)
                            })
                            .collect();
                        check("captures", &json!(captures), &row["captures"]);
                    }
                } else {
                    check(
                        "farthest",
                        &response["diagnostics"][0]["farthestOffset"],
                        &row["farthest"],
                    );
                }
                for cursor in ["consumed", "matched"] {
                    if let Some(expected) = row.get(cursor) {
                        check(cursor, &response[cursor], expected);
                    }
                }
                if let (Some(lexemes), "stream") = (row["lexemes"].as_array(), kind) {
                    let expected: Vec<_> = lexemes
                        .iter()
                        .filter(|part| {
                            preserve || matches!(part["kind"].as_str(), Some("token" | "error"))
                        })
                        .cloned()
                        .collect();
                    check("lexemes", &response["lexemes"], &json!(expected));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} 件\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn lexical_context_invalid_declarations_match_classic() {
    let fixtures = Fixtures::load();
    let groups = fixtures.json("contextual-lexing/invalid.json");
    let groups = groups.as_array().unwrap();
    assert_eq!(groups.len(), 8);
    let mut failures = Vec::new();
    for group in groups {
        let name = group["name"].as_str().unwrap();
        let source = group["grammar"].as_str().unwrap();
        for (ending, text) in [("LF", source.to_owned()), ("CRLF", crlf(source))] {
            // 期待する範囲は LF の CP。CRLF では前にある改行の数だけずれる。
            let span = [0, 1].map(|i| {
                let offset = group["span"][i].as_u64().unwrap() as usize;
                let newlines = source.chars().take(offset).filter(|c| *c == '\n').count();
                if ending == "CRLF" {
                    offset + newlines
                } else {
                    offset
                }
            });
            let observed = match compile(&text) {
                Ok(_) => json!("受理"),
                Err(error) => {
                    let d = &error["diagnostics"][0];
                    json!([d["code"], d["message"], d["span"]])
                }
            };
            let code = group["code"].as_str().unwrap();
            let expected = json!([
                code,
                format!("{code}: {}", group["subject"].as_str().unwrap()),
                span
            ]);
            if observed != expected {
                failures.push(format!(
                    "{name} {ending}: Classic {expected} / ubnfc {observed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// IR の goal を書き換えると、両 backend の IR 検証が拒否する（生成前検査を迂回させない）。
#[test]
fn tampered_lexical_goals_are_rejected_by_both_backends() {
    let source = "grammar G { @ubnf: v2 token A ::= 'a'; token E ::= ['e']; \
        @root @mapping(V, params=[v]) @lexicalContext(tokens=['A'], literals=['!']) R ::= A @v S; S ::= '!'; }";
    let ir: Value = serde_json::from_str(&to_canonical_json(&compile(source).unwrap())).unwrap();
    let goal = ir["semantics"]["lexing"][0]["goals"][0].clone();
    let terminal = |name: &str| {
        ir["semantics"]["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == name)
            .unwrap()["id"]
            .clone()
    };
    type Tamper<'a> = Box<dyn Fn(&mut Value) + 'a>;
    let cases: Vec<(&str, Tamper)> = vec![
        (
            "feature",
            Box::new(|ir| {
                ir["requiredFeatures"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|f| f != "lexicalContext")
            }),
        ),
        (
            "duplicate-goal",
            Box::new(|ir| {
                ir["semantics"]["lexing"][0]["goals"]
                    .as_array_mut()
                    .unwrap()
                    .push(goal.clone())
            }),
        ),
        (
            "rule",
            Box::new(|ir| {
                ir["semantics"]["lexing"][0]["goals"][0]["ruleId"] = json!("sym:missing")
            }),
        ),
        (
            "nullable",
            Box::new(|ir| {
                ir["semantics"]["lexing"][0]["goals"][0]["terminals"][1]["symbolId"] = terminal("E")
            }),
        ),
        (
            "empty-literal",
            Box::new(|ir| {
                ir["semantics"]["lexing"][0]["goals"][0]["terminals"][0]["value"] = json!("")
            }),
        ),
        (
            "limit",
            Box::new(|ir| {
                ir["semantics"]["lexing"][0]["goals"][0]["terminals"] = (0..257)
                    .map(|i| json!({"kind": "literal", "value": format!("l{i}")}))
                    .collect();
            }),
        ),
        (
            "memo",
            Box::new(|ir| {
                for entry in ir["analysis"]["expressions"].as_array_mut().unwrap() {
                    entry["memoSafety"] = json!({"failure": true, "success": true, "reasons": []});
                }
            }),
        ),
        (
            "no-goals",
            Box::new(|ir| {
                ir["semantics"]["lexing"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("goals");
            }),
        ),
    ];
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (case, tamper) in cases {
        let mut tampered = ir.clone();
        tamper(&mut tampered);
        assert_ne!(tampered, ir, "{case}: 書き換わっていません");
        let serialized = serde_json::to_string(&tampered).unwrap();
        let accepted = ubnfc_front::ir::from_json(&serialized)
            .is_ok_and(|ir| ubnfc_rust::emit(&ir, &Default::default()).is_ok());
        if accepted {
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

/// 規則を entry にした解析は、呼出し元の規則の goal も、直前に失敗した解析の goal も引き継がない。
#[test]
fn independent_entries_do_not_inherit_lexical_goals() {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json("contextual-lexing/corpus.json");
    let source = corpus[2]["grammar"].as_str().unwrap();
    assert_eq!(corpus[2]["name"], "rollback");
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let ir = compile(source).unwrap();
    let executable = generate(&to_canonical_json(&ir), &scratch.0, java.as_deref()).unwrap();
    // (entry, 入力, scannerless 相当の DIRECT / TRIVIA_CACHE の結果, token mode の結果)。
    // goal の無い token mode は inventory 全体から選ぶので、`>>` の先頭は GT でなく SHIFT になる。
    let rows = [
        ("WrongGoal", ">>", Value::Null, Value::Null),
        ("SharedGreater", ">>", json!(1), Value::Null),
        ("SharedGreater", "> >", json!(2), json!(2)),
        ("RightGoal", ">>", json!(2), json!(2)),
        ("Outer", "(>>>", Value::Null, Value::Null),
        ("SharedGreater", "\r\n>", json!(3), json!(3)),
    ];
    let mut requests = Vec::new();
    let mut wants = Vec::new();
    for mode in TOKEN_MODES {
        for (_, flags) in MODES.into_iter().chain([DIAGNOSTICS_OFF]) {
            for (entry, input, direct, tokens) in &rows {
                let mut options = json!({"lexical": true, "scope": false, "lexingMode": mode});
                for (key, value) in flags {
                    options[key] = json!(value);
                }
                requests.push(
                    json!({"id": requests.len(), "grammar": "Input", "entry": entry,
                    "input": input, "options": options, "observations": {}}),
                );
                wants.push((
                    mode,
                    entry,
                    input,
                    if mode.starts_with("TOKENS_") {
                        tokens
                    } else {
                        direct
                    },
                ));
            }
        }
    }
    let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
    for ((mode, entry, input, want), (_, response)) in wants.into_iter().zip(&responses) {
        let observed = if response["accepted"] == true {
            &response["consumed"]
        } else {
            &Value::Null
        };
        assert_eq!(observed, want, "{entry} {input:?} {mode}: {response}");
    }
}
