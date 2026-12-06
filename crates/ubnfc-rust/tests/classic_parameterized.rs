//! 固定 Classic corpus を、通常の Rust テストと Maven から同じ手順で検査する。

use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
use ubnfc_front::{
    ir::{
        AstType, Conversion, GrammarIr, ValueType, ValueTypeNumberJava, ValueTypeNumberRust,
        to_canonical_json,
    },
    lower::LowerError,
    pipeline::{self, PipelineError},
    syntax::Span,
};
use ubnfc_harness::runner::{self, Artifact, Backend, Runner, Scratch};

#[path = "support/classic_observations.rs"]
mod observations;
use observations::{Comparison, Differences};

fn verify_source(root: &Path, commit: &str, name: &str, source: &Value) -> Vec<u8> {
    let path = root.join(name);
    let output = Command::new("sha256sum").arg(&path).output().unwrap();
    assert!(output.status.success(), "{}", path.display());
    let digest = std::str::from_utf8(&output.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    assert_eq!(source["sha256"], digest, "{}", path.display());
    let bytes = fs::read(&path).unwrap();
    if let Some(checkout) = std::env::var_os("UNLAXER_PARSER_DIR") {
        let revision = format!("{commit}:{}", source["path"].as_str().unwrap());
        let pinned = Command::new("git")
            .arg("-C")
            .arg(checkout)
            .args(["show", &revision])
            .output()
            .unwrap();
        assert!(
            pinned.status.success(),
            "{revision}: {}",
            String::from_utf8_lossy(&pinned.stderr)
        );
        assert!(
            pinned.stdout == bytes,
            "{revision}: Classic の原本と異なります"
        );
    }
    bytes
}

fn cp_span(source: &str, span: Span) -> [usize; 2] {
    [span.start, span.end].map(|byte| source[..byte].chars().count())
}

fn issue(code: &str, message: &str, span: Option<[usize; 2]>) -> Value {
    json!({"code": code, "message": message, "span": span})
}

fn compile(source: &str, modules: &Value) -> Result<GrammarIr, Value> {
    let result = pipeline::compile("/virtual/classic.ubnf", &|path| {
        if path == Path::new("/virtual/classic.ubnf") {
            Ok(source.to_owned())
        } else {
            path.strip_prefix("/virtual").ok()
                .and_then(Path::to_str)
                .and_then(|name| modules[name].as_str())
                .map(str::to_owned)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "fixture に import がありません"))

        }
    });
    let (stage, diagnostics) = match result {
        Ok(compiled) => return Ok(compiled.ir),
        Err(PipelineError::Syntax { error, .. }) => {
            let code = error.message.split([':', ' ']).next().unwrap();
            let code = if code.starts_with("E-") {
                code
            } else {
                "E-SYNTAX"
            };
            (
                "syntax",
                vec![issue(
                    code,
                    &error.message,
                    Some(cp_span(source, error.span)),
                )],
            )
        }
        Err(PipelineError::Resolve(errors)) => (
            "resolve",
            errors
                .iter()
                .map(|e| issue(&e.code, &e.message, Some(cp_span(source, e.span))))
                .collect(),
        ),
        Err(PipelineError::Validation(issues) | PipelineError::Strict(issues)) => (
            "validate",
            issues
                .iter()
                .map(|e| issue(&e.code, &e.message, None))
                .collect(),
        ),
        Err(PipelineError::Lower(errors)) => (
            "ir",
            errors
                .iter()
                .map(|e| {
                    let (LowerError::Error {
                        code,
                        message,
                        source: span,
                    }
                    | LowerError::Warning {
                        code,
                        message,
                        source: span,
                    }) = e;
                    issue(code, message, span.map(|span| cp_span(source, span)))
                })
                .collect(),
        ),
        Err(PipelineError::Analysis(errors)) => (
            "analysis",
            errors
                .iter()
                .map(|e| issue("E-ANALYSIS", &e.to_string(), None))
                .collect(),
        ),
        Err(error) => panic!("比較用文法の読み込み・IR 内部エラー: {error}"),
    };
    Err(json!({"stage": stage, "diagnostics": diagnostics}))
}

fn successful(command: &mut Command, stage: &str) {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{stage}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn generate(
    serialized: &str,
    folder: &Path,
    java: Option<&Path>,
) -> Result<runner::Executable, Value> {
    if let Some(classpath) = java {
        let ir_path = folder.join("grammar.ir.json");
        fs::write(&ir_path, serialized).unwrap();
        let artifact = Artifact::FromIr {
            ir_path,
            backend: Backend::Java,
        };
        return Runner {
            backend: Backend::Java,
            build_dir: folder.join("build"),
        }
        .build_with_java_generator(artifact, classpath)
        .map_err(|err| {
            let text = err.to_string();
            // CLI のエラー本文を保ち、JDK の stack trace 行番号を取り除く。
            let message = text
                .lines()
                .find_map(|line| {
                    line.strip_prefix(
                        "Exception in thread \"main\" java.lang.IllegalArgumentException: ",
                    )
                })
                .unwrap_or_else(|| panic!("Java 生成またはコンパイル: {err}"));
            let stage = if text.contains("at org.unlaxer.ubnfc.java.ir.IrReader.read(") {
                "loader"
            } else {
                "generation"
            };
            json!({"stage": stage, "diagnostics": [{"message": message}]})
        });
    }
    let loaded = ubnfc_front::ir::from_json(serialized).expect("Rust IR loader");
    ubnfc_rust::emit(&loaded, &Default::default())
        .unwrap_or_else(|err| panic!("Rust 生成: {err}"))
        .write_to(folder)
        .unwrap();
    let target = folder.join("target");
    successful(
        Command::new(env!("CARGO"))
            .current_dir(folder)
            .args([
                "build",
                "--offline",
                "--quiet",
                "--bin",
                "driver",
                "--target-dir",
            ])
            .arg(&target),
        "生成 Rust consumer のコンパイル",
    );
    Ok(runner::Executable {
        program: target.join("debug/driver"),
        args: vec![],
        grammars: BTreeMap::new(),
    })
}

/// 同じ UBNF の通常の Text capture と、IR を手で用意する利用者向けの Number 契約を照合する。
fn number_lexeme_ir(ir: &GrammarIr) -> String {
    let mut ir = ir.clone();
    let [capture] = ir.semantics.captures.as_mut_slice() else {
        panic!("IntScalar には直接 capture が 1 個必要です");
    };
    assert_eq!(capture.name, "value");
    assert_eq!(capture.value_type, ValueType::Text {});
    let number = ValueType::Number {
        java: ValueTypeNumberJava::Lexeme,
        rust: ValueTypeNumberRust,
    };
    capture.value_type = number.clone();
    capture.conversion = Conversion::Number;
    let field = ir
        .semantics
        .ast_types
        .iter_mut()
        .find_map(|ty| match ty {
            AstType::Record { name, fields, .. } if name == "Item" => {
                fields.iter_mut().find(|f| f.name == "value")
            }
            _ => None,
        })
        .unwrap();
    field.value_type = number;
    let field = ir
        .semantics
        .recipes
        .iter_mut()
        .flat_map(|recipe| &mut recipe.fields)
        .find(|field| field.site_ids.contains(&capture.site_id))
        .unwrap();
    field.conversion = Conversion::Number;
    to_canonical_json(&ir)
}

const MODES: [(&str, &[(&str, bool)]); 5] = [
    ("default", &[]),
    ("memo-off", &[("memo", false)]),
    ("plain", &[("scan", false), ("ll1", false)]),
    ("ll1", &[("scan", false), ("ll1", true)]),
    ("scan", &[("scan", true)]),
];

fn observe(scratch: &Path, java: Option<&Path>, corpus: &str, group: &Value) -> Differences {
    let name = group["name"].as_str().unwrap();
    let family = corpus.split('/').next().unwrap();
    let label = format!("{family}/{name}");
    let source = group["grammar"].as_str().unwrap();
    let mut differences = Differences::new();
    let ir = match compile(source, &group["modules"]) {
        Ok(ir) => ir,
        Err(actual) => {
            let classic = observations::expected_front(group);
            if observations::front_matches(source, &classic, &actual) {
                return differences;
            }
            differences.insert(
                label,
                BTreeMap::from([(
                    "front".into(),
                    json!({
                        "classic": classic, "ubnfc": actual
                    }),
                )]),
            );
            return differences;
        }
    };
    let grammar = ir
        .grammar_units
        .iter()
        .find(|u| u.id == ir.entry.grammar_id)
        .unwrap();
    let serialized = to_canonical_json(&ir);
    let executable = match generate(&serialized, scratch, java) {
        Ok(executable) => executable,
        Err(actual) => {
            let classic = observations::expected_front(group);
            differences.insert(
                label,
                BTreeMap::from([(
                    "front".into(),
                    json!({
                        "classic": classic, "ubnfc": actual
                    }),
                )]),
            );
            return differences;
        }
    };
    if group["status"] == "reject" {
        // Classic だけが拒否する場合も、ubnfc の consumer の実行結果を確認する。
        let request = json!({
            "id": 0, "grammar": grammar.name, "entry": null, "input": "",
            "options": {"lexical": false, "scope": false},
        });
        let responses = runner::exchange(&executable.program, &executable.args, &[request])
            .unwrap_or_else(|error| panic!("{label}: 実行: {error}"));
        let response = &responses[&0];
        assert!(response.get("error").is_none(), "{label}: {response}");
        differences.insert(
            label,
            BTreeMap::from([(
                "front".into(),
                json!({
                    "classic": observations::expected_front(group),
                    "ubnfc": {"stage": "execution", "emptyInput": response["allConsumed"]}
                }),
            )]),
        );
        return differences;
    }
    let rows = group
        .get("inputs")
        .unwrap_or(&group["cases"])
        .as_array()
        .unwrap();
    let mut requests = Vec::new();
    for row in rows {
        let input = observations::input(row);
        for (_, flags) in MODES {
            let mut options = json!({"lexical": family == "common-fields", "scope": true});
            if row["resource"] == true { options["maxDepth"] = json!(128); }
            for (name, value) in flags {
                options[name] = json!(value);
            }
            requests.push(json!({
                "id": requests.len(), "grammar": grammar.name, "entry": null,
                "input": input, "options": options,
                "observations": {"parentRollback": row["parentRollback"] == true, "family": family}
            }));
        }
    }
    let responses = runner::exchange(&executable.program, &executable.args, &requests)
        .unwrap_or_else(|error| panic!("{label}: 実行: {error}"));
    assert_eq!(responses.len(), requests.len(), "{label}: 応答数");

    let alternate = match (family, name) {
        ("zero-repeat", "Zero") => {
            let legacy = serialized.replace(
                r#""repeatZeroMax": "emptySuccessWithoutChildOrTerminator""#,
                r#""repeatZeroMax": "attemptChildBeforeCheckingMax""#,
            );
            assert_ne!(legacy, serialized, "{label}: 正準 IR 契約");
            Some(legacy)
        }
        ("numeric-captures", "IntScalar") => Some(number_lexeme_ir(&ir)),
        _ => None,
    };
    if let Some(alternate) = alternate {
        let path = scratch.join("alternate");
        fs::create_dir(&path).unwrap();
        let consumer = generate(&alternate, &path, java)
            .unwrap_or_else(|error| panic!("{label}: 比較用 IR の loader／生成に失敗: {error}"));
        let observed = runner::exchange(&consumer.program, &consumer.args, &requests).unwrap();
        assert_eq!(
            responses, observed,
            "{label}: IR metadata 変更前後の公開結果"
        );
    }
    for (index, row) in rows.iter().enumerate() {
        let id = row["id"]
            .as_str()
            .map_or_else(|| index.to_string(), str::to_owned);
        let mut cmp = Comparison::default();
        let response = |mode| {
            let response = &responses[&(index * MODES.len() + mode)];
            assert!(response.get("error").is_none(), "{label}/{id}: {response}");
            response
        };
        let baseline = response(0);
        observations::compare(family, name, row, baseline, java.is_some(), &mut cmp);
        for (mode, (mode_name, _)) in MODES.iter().enumerate().skip(1) {
            let other = response(mode);
            for field in [
                "accepted",
                "allConsumed",
                "consumed",
                "matched",
                "ast",
                "mappingError",
                "scope",
                "recoveries",
                "rollback",
            ] {
                cmp.check(
                    format!("{mode_name}/{field}"),
                    &baseline[field],
                    &other[field],
                );
            }
            if *mode_name == "memo-off" || baseline["allConsumed"] == false {
                cmp.check(
                    format!("{mode_name}/diagnostics"),
                    &baseline["diagnostics"],
                    &other["diagnostics"],
                );
            }
        }
        if !cmp.0.is_empty() {
            differences.insert(format!("{label}/{id}"), cmp.0);
        }
    }
    differences
}

#[test]
fn classic_parity() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["repository"], "opaopa6969/unlaxer-parser");
    let commit = manifest["commit"].as_str().unwrap();
    assert!(commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let mut groups = Vec::new();
    let mut cases = BTreeMap::new();
    for (name, source) in manifest["references"].as_object().unwrap() {
        verify_source(&root, commit, name, source);
    }
    // supplements は Classic の corpus に無い入力（CRLF など）を、Classic の文書の契約から
    // 書き起こした ubnfc 側の表。原本の pin とは混ぜず、出典（basis）を必須にする。
    let supplements = manifest["supplements"].as_object().into_iter().flatten().map(|(name, source)| {
        assert!(source["basis"].as_str().is_some_and(|basis| !basis.is_empty()), "{name}: 出典がありません");
        (name, source, fs::read(root.join(name)).unwrap())
    });
    let files = manifest["files"].as_object().unwrap().iter().map(|(name, source)| {
        (name, source, verify_source(&root, commit, name, source))
    });
    for (name, source, bytes) in files.collect::<Vec<_>>().into_iter().chain(supplements) {
        let source_groups: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
        let selected = source["groups"].as_array();
        let current_count = groups.len();
        for group in source_groups
            .into_iter()
            .filter(|group| selected.is_none_or(|ids| ids.contains(&group["name"])))
        {
            let family = name.split('/').next().unwrap();
            let group_id = format!("{family}/{}", group["name"].as_str().unwrap());
            let inputs = group
                .get("inputs")
                .or_else(|| group.get("cases"))
                .and_then(Value::as_array);
            let ids: Vec<_> = inputs
                .into_iter()
                .flatten()
                .enumerate()
                .map(|(i, row)| {
                    let id = row["id"]
                        .as_str()
                        .map_or_else(|| i.to_string(), str::to_owned);
                    format!("{group_id}/{id}")
                })
                .collect();
            assert!(
                cases.insert(group_id, ids).is_none(),
                "文法 ID が重複しました"
            );
            groups.push((name, group));
        }
        if let Some(selected) = selected {
            assert_eq!(
                groups.len() - current_count,
                selected.len(),
                "{name}: 指定文法"
            );
        }
    }
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let backend = if java.is_some() { "java" } else { "rust" };
    let scratch = Scratch::new().unwrap();
    let next = AtomicUsize::new(0);
    let differences: Differences = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut differences = Differences::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some((corpus, group)) = groups.get(index) else {
                            break;
                        };
                        let path = scratch.0.join(index.to_string());
                        fs::create_dir(&path).unwrap();
                        differences.extend(observe(&path, java.as_deref(), corpus, group));
                        fs::remove_dir_all(path).unwrap();
                    }
                    differences
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    });
    let recorded: BTreeMap<String, BTreeMap<String, RecordedDifference>> =
        serde_json::from_slice(&fs::read(root.join("differences.json")).unwrap()).unwrap();
    let mut expected = BTreeMap::new();
    let mut unavailable = BTreeSet::new();
    for (id, reason) in manifest["partialCoverage"].as_object().unwrap() {
        assert!(
            reason.as_str().is_some_and(|reason| !reason.is_empty()),
            "{id}"
        );
        unavailable.extend(cases[id].iter().map(String::as_str));
    }
    for (id, row) in recorded["common"].iter().chain(&recorded[backend]) {
        assert!(!row.reason.is_empty(), "{id}: 差の根拠がありません");
        assert!(!row.observed.is_empty(), "{id}: 観測値がありません");
        assert!(
            expected.insert(id, &row.observed).is_none(),
            "{id}: 差の記録が重複しています"
        );
        if row.status == DifferenceStatus::Unsupported {
            if let Some(inputs) = cases.get(id) {
                unavailable.extend(inputs.iter().map(String::as_str));
            } else {
                unavailable.insert(id);
            }
        }
    }
    let changed: Differences = differences
        .iter()
        .filter(|(id, entries)| {
            expected.get(id).is_none_or(|known| {
                known.len() != entries.len()
                    || entries
                        .iter()
                        .any(|(key, pair)| known.get(key) != pair.get("ubnfc"))
            })
        })
        .map(|(id, d)| (id.clone(), d.clone()))
        .collect();
    let stale: Vec<_> = expected
        .keys()
        .filter(|id| !differences.contains_key(**id))
        .collect();
    assert!(
        changed.is_empty() && stale.is_empty(),
        "{backend}: Classic との差が変わりました。消えた差: {stale:?}\n{}",
        serde_json::to_string_pretty(&changed).unwrap()
    );
    let parameterized_matches = cases
        .iter()
        .filter(|(id, _)| id.starts_with("parameterized-rules/") && !differences.contains_key(*id))
        .flat_map(|(_, ids)| ids)
        .filter(|id| !differences.contains_key(*id))
        .count();
    assert_eq!(parameterized_matches, 24, "引数付き規則の共通入力");
    let matching = cases
        .iter()
        .map(|(id, inputs)| {
            if differences.contains_key(id) {
                return 0;
            }
            inputs
                .iter()
                .filter(|id| !differences.contains_key(*id) && !unavailable.contains(id.as_str()))
                .count()
        })
        .sum::<usize>();
    eprintln!(
        "{backend}: {} 文法、fixture 内の観測値が一致した入力 {matching} 件、対象機能を比較できない入力 {} 件、差の記録 {} 件",
        groups.len(),
        unavailable.len(),
        expected.len()
    );
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordedDifference {
    status: DifferenceStatus,
    reason: String,
    observed: BTreeMap<String, Value>,
}

#[derive(serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum DifferenceStatus {
    Intentional,
    Unsupported,
    Unresolved,
}

/// 補助面文字と CRLF の行を前に置いても、拒否の CP 位置・行・列が同じだけずれることを確かめる。
#[test]
fn parameterized_rejection_positions_after_supplementary_and_crlf() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../fixtures/classic/parameterized-rules/cases.json"
    ))
    .unwrap();
    let prefix = "// \u{1D4B3}\u{1F600}\r\n";
    let shift = prefix.chars().count() as u64;
    let mut checked = 0;
    for group in cases.iter().filter(|group| group["status"] == "reject") {
        let name = group["name"].as_str().unwrap();
        let mut classic = observations::expected_front(group);
        if let Some(start) = classic.get("start").and_then(Value::as_u64) {
            classic["start"] = json!(start + shift);
            classic["end"] = json!(classic["end"].as_u64().unwrap() + shift);
            classic["line"] = json!(classic["line"].as_u64().unwrap() + 1);
        }
        // E-PARAM-ARITY の本文は定義の行を含む。前置した 1 行の分だけ進める。
        if let Some(message) = classic.get("message").and_then(Value::as_str) {
            if let Some((head, tail)) = message.split_once("defined at line ") {
                let (line, rest) = tail.split_once(',').unwrap();
                let line: u64 = line.parse().unwrap();
                classic["message"] = json!(format!("{head}defined at line {},{rest}", line + 1));
            }
        }
        let source = format!("{prefix}{}", group["grammar"].as_str().unwrap());
        let actual = compile(&source, &group["modules"]).expect_err(name);
        assert!(
            observations::front_matches(&source, &classic, &actual),
            "{name}: Classic {classic}, ubnfc {actual}"
        );
        checked += 1;
    }
    assert_eq!(checked, 25, "拒否する文法");
}
