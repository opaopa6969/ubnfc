//! 同じ IR と JSON Lines の要求列を二つの生成 driver に渡す。
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use ubnfc_harness::runner::{Artifact, Backend, Executable, Runner, Scratch};

const REQUESTS: &str = include_str!("../../../fixtures/driver-parity/wire.jsonl");

#[test]
fn generated_drivers_share_ll1_fallbacks() {
    let scratch = Scratch::new().unwrap();
    let ir = checked_runtime_fixture("ll1");
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../../fixtures/driver-parity/ll1.json")).unwrap();
    let modes = [None, Some(true), Some(false)];
    let mut requests = String::new();
    for (id, case) in cases.iter().enumerate() {
        for mode in modes {
            let mut request = json!({
                "id": id, "grammar": "Ll1Probe", "entry": null, "input": case["input"],
                "options": {"lexical": true, "scope": false},
            });
            if let Some(depth) = case.get("maxDepth") {
                request["options"]["maxDepth"] = depth.clone();
            }
            if let Some(ll1) = mode {
                request["options"]["ll1"] = json!(ll1);
                request["options"]["scan"] = json!(false);
            }
            requests.push_str(&format!("{request}\n"));
        }
    }
    let java = exchange(&build(Backend::Java, &ir, &scratch), &requests);
    let rust = exchange(&build(Backend::Rust, &ir, &scratch), &requests);
    for (id, case) in cases.iter().enumerate() {
        let context = format!("case {id}: {case}");
        let consumed = case["consumed"].as_u64().unwrap() as usize;
        let text = case["input"].as_str().unwrap();
        let expected_ast = if case["allConsumed"] == true {
            json!({"type":"Document", "span":[0, consumed], "fields":{"text":text}})
        } else {
            Value::Null
        };
        let java = &java[id * modes.len()..(id + 1) * modes.len()];
        let rust = &rust[id * modes.len()..(id + 1) * modes.len()];
        for (backend, rows) in [("Java", java), ("Rust", rust)] {
            assert_eq!(rows[1], rows[2], "{backend} {context}: LL(1) on/off");
            for (mode, row) in modes.into_iter().zip(rows) {
                assert_eq!(row["id"], id, "{backend} {context}: {row}");
                assert!(row.get("error").is_none(), "{backend} {context}: {row}");
                for key in ["accepted", "allConsumed"] {
                    assert_eq!(row[key], case[key], "{backend} {context}: {key}");
                }
                for key in ["consumed", "matched", "fullConsumed", "fullMatched"] {
                    assert_eq!(row[key], consumed, "{backend} {context}: {key}");
                }
                assert_eq!(row["ast"], expected_ast, "{backend} {context}");
                let mut diagnostics = json!([]);
                if let Some(expected) = case.get("diagnostic") {
                    let primary = expected
                        .get("expected")
                        .unwrap_or(&expected["farthestExpected"]);
                    let mut diagnostic = json!({
                        "kind":expected["kind"], "origin":"Mapper.diagnose",
                        "offset":expected["offset"], "farthestOffset":expected["offset"],
                        "expected":primary, "farthestExpected":expected["farthestExpected"]
                    });
                    if backend == "Rust" {
                        diagnostic["expected"] =
                            expected.get("rustExpected").unwrap_or(primary).clone();
                        diagnostic["farthestExpected"] = expected
                            .get("rustFarthestExpected")
                            .unwrap_or(&expected["farthestExpected"])
                            .clone();
                        diagnostic["rulePath"] = expected["rustRulePath"].clone();
                        diagnostic["deepestRule"] = expected["rustRulePath"]
                            .as_array()
                            .unwrap()
                            .last()
                            .cloned()
                            .unwrap_or(Value::Null);
                    }
                    diagnostics = json!([diagnostic]);
                }
                assert_eq!(row["diagnostics"], diagnostics, "{backend} {context}");
                assert_eq!(
                    row.get("occurrences").is_some(),
                    mode.is_none(),
                    "{backend} {context}"
                );
                if mode.is_none() {
                    let captures = row["prefixCaptures"].as_array().unwrap();
                    if case["accepted"] == true {
                        let prefix: String = text.chars().take(consumed).collect();
                        assert_eq!(captures.len(), 1, "{backend} {context}");
                        assert_eq!(captures[0]["text"], prefix, "{backend} {context}");
                        assert_eq!(
                            captures[0]["span"],
                            json!([0, consumed]),
                            "{backend} {context}"
                        );
                    } else {
                        assert!(captures.is_empty(), "{backend} {context}");
                    }
                }
            }
        }
        assert_eq!(java[0]["occurrences"], rust[0]["occurrences"], "{context}");
    }
}

#[test]
fn native_json_and_p4_distribution_contract() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixtures: Vec<Value> = serde_json::from_str(include_str!(
        "../../../fixtures/driver-parity/distribution.json"
    ))
    .unwrap();
    for fixture in fixtures {
        let scratch = Scratch::new().unwrap();
        let ir = workspace.join(fixture["ir"].as_str().unwrap());
        let cases = fixture["cases"].as_array().unwrap();
        let mut requests = String::new();
        for (id, case) in cases.iter().enumerate() {
            let input = match case["inputFile"].as_str() {
                Some(path) => std::fs::read_to_string(workspace.join(path)).unwrap(),
                None => case["input"].as_str().unwrap().to_owned(),
            };
            let request = json!({
                "id": id, "grammar": fixture["grammar"], "entry": null, "input": input,
                "options": {"lexical": false, "scope": false}
            });
            requests.push_str(&format!("{request}\n"));
        }
        let java = exchange(&build(Backend::Java, &ir, &scratch), &requests);
        let rust = exchange(&build(Backend::Rust, &ir, &scratch), &requests);
        for (id, case) in cases.iter().enumerate() {
            let ast = match case["astFile"].as_str() {
                Some(path) => {
                    serde_json::from_slice(&std::fs::read(workspace.join(path)).unwrap()).unwrap()
                }
                None => case["ast"].clone(),
            };
            for (backend, row) in [("Java", &java[id]), ("Rust", &rust[id])] {
                let context = format!("{backend} {} case {id}", fixture["grammar"]);
                assert_eq!(row["id"], id, "{context}: {row}");
                assert!(row.get("error").is_none(), "{context}: {row}");
                for key in ["accepted", "allConsumed"] {
                    assert_eq!(row[key], case["accepted"], "{context}: {key}");
                }
                for key in ["consumed", "matched", "fullConsumed", "fullMatched"] {
                    assert_eq!(row[key], case["consumed"], "{context}: {key}");
                }
                assert_eq!(row["ast"], ast, "{context}");
                let mut diagnostics = json!([]);
                if let Some(expected) = case.get("diagnostic") {
                    let mut diagnostic = json!({
                        "kind":"syntax", "origin":"Mapper.diagnose",
                        "offset":expected["offset"], "farthestOffset":expected["offset"],
                        "expected":expected["farthestExpected"],
                        "farthestExpected":expected["farthestExpected"]
                    });
                    if backend == "Rust" {
                        diagnostic["expected"] = expected["rustExpected"].clone();
                        diagnostic["rulePath"] = expected["rustRulePath"].clone();
                        diagnostic["deepestRule"] = expected["rustRulePath"]
                            .as_array()
                            .unwrap()
                            .last()
                            .unwrap()
                            .clone();
                    }
                    diagnostics = json!([diagnostic]);
                }
                assert_eq!(row["diagnostics"], diagnostics, "{context}");
            }
        }
    }
}

fn build(backend: Backend, ir: &Path, scratch: &Scratch) -> Executable {
    try_build(backend, ir, scratch).unwrap()
}

fn try_build(
    backend: Backend,
    ir: &Path,
    scratch: &Scratch,
) -> ubnfc_harness::runner::Result<Executable> {
    Runner {
        backend,
        build_dir: scratch.0.join(match backend {
            Backend::Java => "java",
            Backend::Rust => "rust",
        }),
    }
    .build(Artifact::FromIr {
        backend,
        ir_path: ir.to_owned(),
    })
}

fn exchange(driver: &Executable, requests: &str) -> Vec<Value> {
    let mut child = Command::new(&driver.program)
        .args(&driver.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let output = std::thread::scope(|scope| {
        scope.spawn(move || input.write_all(requests.as_bytes()).unwrap());
        child.wait_with_output().unwrap()
    });
    let jvm_notice = std::env::var("JAVA_TOOL_OPTIONS")
        .ok()
        .filter(|_| driver.program == Path::new("java"))
        .map(|options| format!("Picked up JAVA_TOOL_OPTIONS: {options}"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    let driver_errors: Vec<_> = stderr
        .lines()
        .filter(|line| Some(*line) != jvm_notice.as_deref())
        .collect();
    assert!(
        output.status.success() && driver_errors.is_empty(),
        "{}: {driver_errors:?}",
        output.status
    );
    let rows: Vec<_> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), requests.lines().count());
    rows
}

fn assert_wire_row(backend: &str, response: &Value, expected: &Value, request: &str) {
    for section in ["common", backend] {
        if let Some(fields) = expected[section].as_object() {
            for (key, value) in fields {
                assert_eq!(response.get(key), Some(value), "{backend} {request}: {key}");
            }
        }
    }
    if let Some(keys) = expected["absent"].as_array() {
        for key in keys.as_slice() {
            assert!(
                response.get(key.as_str().unwrap()).is_none(),
                "{backend} {request}: {key}"
            );
        }
    }
    if expected[backend].get("error").is_some() {
        assert_eq!(
            response.as_object().unwrap().len(),
            2,
            "{backend} {request}"
        );
    } else {
        assert!(response.get("error").is_none(), "{backend} {request}");
    }
}

#[test]
fn generated_drivers_share_logical_depth_and_rollback() {
    let scratch = Scratch::new().unwrap();
    let ir = checked_runtime_fixture("depth");
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../../fixtures/driver-parity/depth.json")).unwrap();
    let mut requests = String::new();
    for (id, case) in cases.iter().enumerate() {
        let nesting = case["nesting"].as_u64().unwrap() as usize;
        let mut request = json!({
            "id": id, "grammar": "DepthProbe", "entry": null,
            "input": format!("😀{}a{}", "(".repeat(nesting), ")".repeat(nesting)),
            "options": {"lexical": false, "scope": true},
            "observations": {"queries": ["😀"], "parentRollback": true},
        });
        if let Some(limit) = case.get("maxDepth") {
            request["options"]["maxDepth"] = limit.clone();
        }
        requests.push_str(&format!("{request}\n"));
    }
    let java = exchange(&build(Backend::Java, &ir, &scratch), &requests);
    let rust = exchange(&build(Backend::Rust, &ir, &scratch), &requests);
    for (id, case) in cases.iter().enumerate() {
        let java = &java[id];
        let rust = &rust[id];
        let context = format!("case {id}: {case}");
        let accepted = case["accepted"].as_bool().unwrap();
        let end = if accepted {
            2 * case["nesting"].as_u64().unwrap() + 2
        } else {
            0
        };
        let symbol = if accepted {
            json!({"name": "😀", "sourceOffset": 0})
        } else {
            Value::Null
        };
        let declarations = if accepted { json!([symbol]) } else { json!([]) };
        for (backend, row) in [("Java", java), ("Rust", rust)] {
            assert_eq!(row["id"], id, "{backend} {context}: {row}");
            assert_eq!(row["accepted"], accepted, "{backend} {context}: {row}");
            assert_eq!(row["allConsumed"], accepted, "{backend} {context}");
            for key in ["consumed", "matched", "fullConsumed", "fullMatched"] {
                assert_eq!(row[key], end, "{backend} {context}: {key}");
            }
            assert_eq!(
                row["scope"]["declarations"], declarations,
                "{backend} {context}"
            );
            assert_eq!(
                row["scope"]["resolved"],
                json!([{"query": "😀", "symbol": symbol}]),
                "{backend} {context}"
            );
            assert_eq!(
                row["rollback"],
                json!({
                    "cursor": [0, 0],
                    "scope": {"depth": 0, "declarations": [], "references": [], "diagnostics": [],
                        "resolved": [{"query": "😀", "symbol": null}]}
                }),
                "{backend} {context}"
            );
        }
        assert_eq!(java["scope"], rust["scope"], "{context}");
        if accepted {
            assert_eq!(
                java["scope"]["events"].as_array().unwrap().len(),
                3,
                "{context}"
            );
            assert_eq!(java["diagnostics"], json!([]), "{context}");
            assert_eq!(rust["diagnostics"], json!([]), "{context}");
        } else {
            assert_eq!(java["scope"]["events"], json!([]), "{context}");
            for (row, label, farthest) in [
                (
                    java,
                    "maximum parse depth exceeded (maxDepth=8)",
                    json!(["maximum parse depth exceeded (maxDepth=8)"]),
                ),
                (rust, "maximum parse depth exceeded", json!([])),
            ] {
                let diagnostics = row["diagnostics"].as_array().unwrap();
                assert_eq!(diagnostics.len(), 1, "{context}: {diagnostics:?}");
                let d = &diagnostics[0];
                assert_eq!(d["kind"], "syntax", "{context}: {d}");
                assert_eq!(d["offset"], case["offset"], "{context}: {d}");
                assert_eq!(d["farthestOffset"], case["offset"], "{context}: {d}");
                assert_eq!(d["expected"], json!([label]), "{context}: {d}");
                assert_eq!(d["farthestExpected"], farthest, "{context}: {d}");
            }
        }
    }
}

fn checked_runtime_fixture(stem: &str) -> PathBuf {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = workspace.join(format!("fixtures/driver-parity/{stem}.ubnf"));
    let ir = source.with_extension("ir.json");
    let compiled =
        ubnfc_front::pipeline::compile(&source, &|path| std::fs::read_to_string(path)).unwrap();
    assert_eq!(
        ubnfc_front::ir::to_canonical_json(&compiled.ir).trim_end(),
        std::fs::read_to_string(&ir).unwrap().trim_end(),
        "{stem}: fixture IR"
    );
    ir
}

fn check_runtime_cases(driver: &Executable, grammar: &str, cases: &str, variant: Option<&str>) {
    let cases: Vec<Value> = serde_json::from_str(cases).unwrap();
    let requests: String = cases
        .iter()
        .enumerate()
        .map(|(id, case)| {
            let request = json!({
                "id": id, "grammar": grammar, "entry": case["entry"], "input": case["input"],
                "options": {"lexical": true, "scope": false}
            });
            format!("{request}\n")
        })
        .collect();
    for (id, (case, response)) in cases.iter().zip(exchange(driver, &requests)).enumerate() {
        let context = format!("{grammar}, case {id}, input {}", case["input"]);
        let expected = variant.and_then(|key| case.get(key)).unwrap_or(case);
        assert_eq!(response["id"], id, "{context}");
        assert!(response.get("error").is_none(), "{context}: {response}");
        for key in ["accepted", "allConsumed", "consumed"] {
            assert_eq!(response[key], expected[key], "{context}: {key}");
        }
        if let Some(ast) = expected.get("ast") {
            assert_eq!(response.get("ast"), Some(ast), "{context}: ast");
        }
        let captures: Vec<_> = response["prefixCaptures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|capture| {
                json!({"name":capture["name"], "text":capture["text"], "span":capture["span"]})
            })
            .collect();
        assert_eq!(json!(captures), expected["captures"], "{context}: captures");
    }
}

#[test]
fn generated_drivers_share_regex_dfa_contract() {
    let scratch = Scratch::new().unwrap();
    let ir = checked_runtime_fixture("regex");
    for backend in [Backend::Java, Backend::Rust] {
        check_runtime_cases(
            &build(backend, &ir, &scratch),
            "RegexProbe",
            include_str!("../../../fixtures/driver-parity/regex.json"),
            None,
        );
    }
}

#[test]
fn regex_backreference_uses_explicit_java_fallback() {
    let scratch = Scratch::new().unwrap();
    let ir = checked_runtime_fixture("regex-fallback");
    let document: Value = serde_json::from_slice(&std::fs::read(&ir).unwrap()).unwrap();
    let spec = &document["semantics"]["tokens"][0]["spec"];
    assert_eq!(spec.get("dfa"), Some(&Value::Null));
    assert_eq!(spec["fallback"], "javaPattern");
    assert_eq!(document["plan"]["lexical"][0]["strategy"], "javaPattern");
    check_runtime_cases(
        &build(Backend::Java, &ir, &scratch),
        "RegexFallbackProbe",
        include_str!("../../../fixtures/driver-parity/regex-fallback.json"),
        None,
    );
    let error = try_build(Backend::Rust, &ir, &scratch).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Java Pattern fallback is unavailable"),
        "{error}"
    );
}

#[test]
fn generated_drivers_share_case_insensitive_contract() {
    let scratch = Scratch::new().unwrap();
    let ir = checked_runtime_fixture("case-insensitive");
    // JDK 24 が Unicode 16.0 を導入した。照合結果から期待する Unicode 版を逆算しない。
    let version = Command::new("java").arg("--version").output().unwrap();
    assert!(version.status.success());
    let version = std::str::from_utf8(&version.stdout).unwrap();
    let java_major: u32 = version
        .split_whitespace()
        .nth(1)
        .unwrap()
        .split(['.', '-', '+'])
        .next()
        .unwrap()
        .parse()
        .unwrap();
    for (backend, before_unicode_16) in [
        (Backend::Java, java_major < 24),
        (Backend::Rust, char::UNICODE_VERSION < (16, 0, 0)),
    ] {
        check_runtime_cases(
            &build(backend, &ir, &scratch),
            "CaseInsensitiveProbe",
            include_str!("../../../fixtures/driver-parity/case-insensitive.json"),
            before_unicode_16.then_some("beforeUnicode16"),
        );
    }
}

#[test]
fn generated_drivers_share_left_recursion_rewrite_contract() {
    let scratch = Scratch::new().unwrap();
    let ir = checked_runtime_fixture("left-recursion");
    let mut required: Value = serde_json::from_slice(&std::fs::read(&ir).unwrap()).unwrap();
    let features = required["requiredFeatures"].as_array_mut().unwrap();
    assert!(!features.contains(&json!("leftRecursionRewrite")));
    features.push(json!("leftRecursionRewrite"));
    features.sort_by(|a, b| a.as_str().unwrap().cmp(b.as_str().unwrap()));

    let write_variant = |name: &str, document: &Value| {
        let path = scratch.0.join(format!("{name}.ir.json"));
        std::fs::write(&path, serde_json::to_vec(document).unwrap()).unwrap();
        path
    };
    let with_feature = write_variant("required", &required);
    for variant in [&ir, &with_feature] {
        for backend in [Backend::Java, Backend::Rust] {
            check_runtime_cases(
                &build(backend, variant, &scratch),
                "LeftRecursionProbe",
                include_str!("../../../fixtures/driver-parity/left-recursion.json"),
                None,
            );
        }
    }

    let mut wrong_proof = required.clone();
    wrong_proof["semantics"]["normalizations"][0]["proof"]["kind"] = json!("none");
    let mut dangling_proof = required.clone();
    dangling_proof["semantics"]["normalizations"][0]["proof"]["exprIds"][0] =
        json!("missing-proof-expression");
    let mut incomplete_proof = required.clone();
    incomplete_proof["semantics"]["normalizations"][0]["proof"]["exprIds"]
        .as_array_mut()
        .unwrap()
        .remove(0);

    let mut unlowered = required;
    let rewrite = &mut unlowered["semantics"]["normalizations"][0];
    let rule_id = rewrite["ruleId"].clone();
    let original_body = rewrite["originalBody"].clone();
    // 履歴の書換え先と実行本体が一致していても、消費前の再帰を拒否する。
    rewrite["rewrittenBody"] = original_body.clone();
    let rule = unlowered["semantics"]["rules"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|rule| rule["symbolId"] == rule_id)
        .unwrap();
    rule["body"] = original_body;

    for (name, document, expected) in [
        ("wrong-proof", &wrong_proof, "proof required"),
        (
            "dangling-proof",
            &dangling_proof,
            "missing-proof-expression",
        ),
        (
            "incomplete-proof",
            &incomplete_proof,
            "proof must reference both bodies",
        ),
        ("unlowered", &unlowered, "unloweredLeftRecursion"),
    ] {
        let path = write_variant(name, document);
        for backend in [Backend::Java, Backend::Rust] {
            let message = try_build(backend, &path, &scratch).unwrap_err().to_string();
            assert!(message.contains(expected), "{backend:?} {name}: {message}");
        }
    }
}

#[test]
fn generated_drivers_share_the_json_lines_contract() {
    let scratch = Scratch::new().unwrap();
    let ir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ubnfc-rust/tests/ir/operators.ir.json");
    let java = exchange(&build(Backend::Java, &ir, &scratch), REQUESTS);
    let rust = exchange(&build(Backend::Rust, &ir, &scratch), REQUESTS);
    let expected: Vec<Value> = serde_json::from_str(include_str!(
        "../../../fixtures/driver-parity/wire-expected.json"
    ))
    .unwrap();
    assert_eq!(expected.len(), java.len());
    assert_eq!(java[0]["occurrences"], rust[0]["occurrences"]);
    for (index, expected) in expected.iter().enumerate() {
        let request = REQUESTS.lines().nth(index).unwrap();
        assert_wire_row("java", &java[index], expected, request);
        assert_wire_row("rust", &rust[index], expected, request);
        assert!(rust[index].get("nativeFailure").is_none(), "{request}");
    }
}

#[test]
fn generated_drivers_share_diagnostics_and_recoveries() {
    let scratch = Scratch::new().unwrap();
    let fixtures: Vec<Value> = serde_json::from_str(include_str!(
        "../../../fixtures/driver-parity/diagnostics.json"
    ))
    .unwrap();
    let ir_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ubnfc-java/src/test/resources/ir");
    for fixture in fixtures {
        let variant = fixture["ir"].as_str().unwrap();
        let ir = if variant == "lookahead-failure" {
            let oracle: Value = serde_json::from_str(include_str!(
                "../../../corpus/oracle/lookahead-failure.json"
            ))
            .unwrap();
            let source = scratch.0.join("lookahead-failure.ubnf");
            std::fs::write(&source, oracle["grammar"].as_str().unwrap()).unwrap();
            let compiled =
                ubnfc_front::pipeline::compile(&source, &|path| std::fs::read_to_string(path))
                    .unwrap();
            let ir = scratch.0.join("lookahead-failure.ir.json");
            std::fs::write(&ir, ubnfc_front::ir::to_canonical_json(&compiled.ir)).unwrap();
            ir
        } else {
            ir_dir.join(format!("{variant}.ir.json"))
        };
        let cases = fixture["cases"].as_array().unwrap();
        let mut requests = String::new();
        for (id, case) in cases.iter().enumerate() {
            let mut request = json!({
                "id": id, "grammar": fixture["grammar"], "entry": null, "input": case["input"],
                "options": {"lexical": false, "scope": false}
            });
            requests.push_str(&format!("{request}\n"));
            request["options"]["scan"] = Value::Bool(false);
            requests.push_str(&format!("{request}\n"));
        }
        let java = exchange(&build(Backend::Java, &ir, &scratch), &requests);
        let rust = exchange(&build(Backend::Rust, &ir, &scratch), &requests);
        for (id, case) in cases.iter().enumerate() {
            let mut rust_diagnostics = case["diagnostics"].clone();
            if let Some(primary) = case["rustSyntax"].as_object() {
                assert_eq!(rust_diagnostics[0]["kind"], "syntax");
                rust_diagnostics[0]
                    .as_object_mut()
                    .unwrap()
                    .extend(primary.clone());
            }
            for (mode_index, mode) in ["既定", "初回観測なし"].into_iter().enumerate() {
                let context = format!("{variant}, {} ({mode})", case["input"]);
                let java = &java[2 * id + mode_index];
                let rust = &rust[2 * id + mode_index];
                for (backend, response) in [("Java", java), ("Rust", rust)] {
                    assert_eq!(response["id"], id, "{backend} {context}");
                    assert!(
                        response.get("error").is_none(),
                        "{backend} {context}: {response}"
                    );
                    for key in ["accepted", "allConsumed", "recoveries"] {
                        assert_eq!(response[key], case[key], "{backend} {context}: {key}");
                    }
                }
                assert_eq!(java["diagnostics"], case["diagnostics"], "Java {context}");
                assert!(java.get("hints").is_none(), "Java {context}");
                let mut diagnostics = rust["diagnostics"].clone();
                for diagnostic in diagnostics.as_array_mut().unwrap() {
                    let fields = diagnostic.as_object_mut().unwrap();
                    assert!(fields.remove("deepestRule").is_some(), "Rust {context}");
                    assert!(fields.remove("rulePath").is_some(), "Rust {context}");
                }
                assert_eq!(diagnostics, rust_diagnostics, "Rust {context}");
                let hints = if mode_index == 0 {
                    &case["rustHints"]
                } else {
                    case.get("rustFastHints").unwrap_or(&case["rustHints"])
                };
                assert_eq!(rust["hints"], *hints, "Rust {context}: hints");
            }
        }
    }
}

#[test]
fn generated_drivers_share_scope_capture_and_context() {
    let scratch = Scratch::new().unwrap();
    let ir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/driver-parity/scope.ir.json");
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../../fixtures/driver-parity/scope.json")).unwrap();
    let modes = [(true, true), (false, true), (true, false)];
    let mut requests = String::new();
    for (id, case) in cases.iter().enumerate() {
        for (lexical, scope) in modes {
            let request = json!({
                "id": id, "grammar": "ScopeProbe", "entry": null, "input": case["input"],
                "options": {"lexical": lexical, "scope": scope},
                "observations": {"queries": case["queries"], "parentRollback": true},
            });
            requests.push_str(&format!("{request}\n"));
        }
    }
    let java = exchange(&build(Backend::Java, &ir, &scratch), &requests);
    let rust = exchange(&build(Backend::Rust, &ir, &scratch), &requests);
    for (id, case) in cases.iter().enumerate() {
        for (mode, (lexical, scope)) in modes.into_iter().enumerate() {
            let java = &java[id * modes.len() + mode];
            let rust = &rust[id * modes.len() + mode];
            for (backend, response) in [("Java", java), ("Rust", rust)] {
                let context = format!(
                    "{backend}, {} (lexical={lexical}, scope={scope})",
                    case["input"]
                );
                assert_eq!(response["id"], id, "{context}");
                assert!(response.get("error").is_none(), "{context}: {response}");
                for (key, expected) in case["expected"].as_object().unwrap() {
                    let enabled = match key.as_str() {
                        "scope" | "rollback" => scope,
                        "captures" | "occurrences" | "catalogOccurrences" => lexical,
                        _ => true,
                    };
                    assert_eq!(
                        response.get(key),
                        enabled.then_some(expected),
                        "{context}: {key}"
                    );
                }
                if lexical {
                    let trace = response["lexical"].as_array().unwrap().first().unwrap();
                    assert_eq!(trace.get("token").is_some(), backend == "Java", "{context}");
                } else {
                    assert!(response.get("lexical").is_none(), "{context}");
                }
                for key in ["declarations", "references"] {
                    assert_eq!(
                        response.get(key),
                        scope.then(|| &case["expected"]["scope"][key]),
                        "{context}"
                    );
                }
            }
        }
    }
}

#[test]
fn generated_drivers_share_mapping_failure_observations() {
    let scratch = Scratch::new().unwrap();
    let ir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/driver-parity/mapping.ir.json");
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../../fixtures/driver-parity/mapping.json")).unwrap();
    let requests: String = cases
        .iter()
        .map(|case| format!("{}\n", case["request"]))
        .collect();
    let java = exchange(&build(Backend::Java, &ir, &scratch), &requests);
    let rust = exchange(&build(Backend::Rust, &ir, &scratch), &requests);
    for (i, (case, request)) in cases.iter().zip(requests.lines()).enumerate() {
        assert_wire_row("java", &java[i], case, request);
        assert_wire_row("rust", &rust[i], case, request);
        for key in ["mappingErrorKind", "mappingMessage"] {
            assert!(rust[i].get(key).is_none(), "{request}: {key}");
        }
    }
}
