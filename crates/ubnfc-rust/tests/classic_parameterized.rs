//! 固定 Classic corpus を、通常の Rust テストと Maven から同じ手順で検査する。

use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};
use ubnfc_front::{
    ir::{
        to_canonical_json, AstType, Cardinality, Conversion, GrammarIr, ValueType,
        ValueTypeNumberJava, ValueTypeNumberRust,
    },
    lower::LowerError,
    pipeline::{self, PipelineError},
    syntax::Span,
};
use ubnfc_harness::runner::{self, Artifact, Backend, Runner, Scratch};

#[path = "support/classic_adapters.rs"]
mod adapters;
#[path = "support/classic_associative.rs"]
mod associative;
#[path = "support/classic_common_field_consumer.rs"]
mod common_field_consumer;
#[path = "support/classic_embedded.rs"]
mod embedded;
#[path = "support/classic_lexical_contexts.rs"]
mod lexical_contexts;
#[path = "support/classic_names.rs"]
mod names;
#[path = "support/classic_nested.rs"]
mod nested;
#[path = "support/classic_nested_eval.rs"]
mod nested_eval;
#[path = "support/classic_observations.rs"]
mod observations;
#[path = "support/classic_operands.rs"]
mod operands;
#[path = "support/package_json.rs"]
mod package_json;
#[path = "support/classic_predicates.rs"]
mod predicates;
#[path = "support/classic_preferred.rs"]
mod preferred;
#[path = "support/classic_semantic_models.rs"]
mod semantic_models;
#[path = "support/classic_shared_calls.rs"]
mod shared_calls;
#[path = "support/token_declaration_order.rs"]
mod token_declaration_order;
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

fn compile(source: &str) -> Result<GrammarIr, Value> {
    compile_modules(source, &Value::Null)
}

fn compile_modules(source: &str, modules: &Value) -> Result<GrammarIr, Value> {
    compile_with(source, modules, false).map(|compiled| compiled.ir)
}

fn compile_with(source: &str, modules: &Value, strict: bool) -> Result<pipeline::Compiled, Value> {
    let result = pipeline::compile_with_strict(
        "/virtual/classic.ubnf",
        &|path| {
            if path == Path::new("/virtual/classic.ubnf") {
                Ok(source.to_owned())
            } else {
                path.strip_prefix("/virtual")
                    .ok()
                    .and_then(Path::to_str)
                    .and_then(|name| modules[name].as_str())
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::NotFound, "fixture に import がありません")
                    })
            }
        },
        strict,
    );
    compiled_or_diagnostics(source, result)
}

/// `manifest`（`ubnf.json`）を持つ fixture の文法。grammar・modules・manifest を `folder` に書き、
/// `unlaxer deps resolve` と同じ lock・cache（[`resolve_packages`]）を作ってから、ディスクの
/// grammar として読む（Classic の `RuleTriviaConformanceTest` の package の行と同じ手順）。
fn compile_package(folder: &Path, group: &Value) -> Result<GrammarIr, Value> {
    let source = group["grammar"].as_str().unwrap();
    fs::create_dir_all(folder).unwrap();
    let grammar = folder.join("classic.ubnf");
    fs::write(&grammar, source).unwrap();
    for (name, text) in group["modules"].as_object().into_iter().flatten() {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text.as_str().unwrap()).unwrap();
    }
    fs::write(folder.join("ubnf.json"), group["manifest"].to_string()).unwrap();
    let standard = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ubnfc-front/packages/std-layout-1.0.0.json"),
    )
    .unwrap();
    resolve_packages(folder, &standard);
    let result = pipeline::compile_with_strict(&grammar, &|path| fs::read_to_string(path), false);
    compiled_or_diagnostics(source, result).map(|compiled| compiled.ir)
}

fn compiled_or_diagnostics(
    source: &str,
    result: Result<pipeline::Compiled, PipelineError>,
) -> Result<pipeline::Compiled, Value> {
    let (stage, diagnostics) = match result {
        Ok(compiled) => return Ok(compiled),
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
        Err(PipelineError::Validation(issues)) => (
            "validate",
            issues
                .iter()
                .map(|e| {
                    issue(
                        &e.code,
                        &e.message,
                        e.span.map(|span| cp_span(source, span)),
                    )
                })
                .collect(),
        ),
        Err(PipelineError::Strict(issues)) => (
            "strict",
            issues
                .iter()
                .map(|e| {
                    issue(
                        &e.code,
                        &e.message,
                        e.span.map(|span| cp_span(source, span)),
                    )
                })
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
        Err(error) => panic!("比較用文法の読み込み・IR 内部エラー: {error}\n{source}"),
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
        rust: ValueTypeNumberRust::Lexeme,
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
    if family == "simple-annotations" {
        return observe_simple(scratch, java, label, group);
    }
    // #193 の不正文法の系統だけ。ほかの系統の invalid.json（cut-labeled-failure など）は
    // 期待する段階・code・位置を fixture に持つので、通常の front 比較で見る。
    if matches!(
        family,
        "zero-repeat" | "codepoint-escapes" | "enums" | "typeof"
    ) && (corpus.ends_with("/invalid.json")
        || corpus.ends_with("/invalid-cases.json")
        || corpus.ends_with("/invalid-bounds.json"))
    {
        return observe_invalid(family, label, group);
    }
    let mut differences = Differences::new();
    let compiled = if group["manifest"].is_object() {
        compile_package(&scratch.join("package"), group)
    } else {
        compile_modules(source, &group["modules"])
    };
    let ir = match compiled {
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
    if family == "common-fields" && matches!(name, "Nested" | "SharedMixedFields") {
        common_field_consumer::compare(scratch, java.is_some(), &executable, &ir, name, rows);
        // 入れ子 family の具体 record の列（宣言順）と合流した field 型は、両 backend の IR 検証が
        // 再計算して照合する（D-126）。順序を崩した IR と、合流型より狭い field 型の IR は拒否する。
        let mut reordered = ir.clone();
        reordered.semantics.common_fields[0]
            .variant_type_ids
            .reverse();
        let mut cardinality = ir.clone();
        let field = &mut cardinality.semantics.common_fields[0].field;
        field.cardinality = match field.cardinality {
            Cardinality::Scalar => Cardinality::List,
            _ => Cardinality::Scalar,
        };
        let mut tampered = vec![("reordered", reordered), ("cardinality", cardinality)];
        if let ValueType::Mixed { members } = &ir.semantics.common_fields[0].field.value_type {
            let mut narrowed = ir.clone();
            narrowed.semantics.common_fields[0].field.value_type = ValueType::Mixed {
                members: members[1..].to_vec(),
            };
            tampered.push(("narrowed", narrowed));
        }
        for (case, tampered) in tampered {
            let serialized = to_canonical_json(&tampered);
            // Rust の IR 検証は常に、Java の IR 検証は Java がある構成で確かめる（片側だけにしない）。
            let rust_rejected = match ubnfc_front::ir::from_json(&serialized) {
                Ok(loaded) => ubnfc_rust::emit(&loaded, &Default::default()).is_err(),
                Err(_) => true,
            };
            assert!(
                rust_rejected,
                "{label}: {case} の commonField を Rust の IR 検証が拒否しませんでした"
            );
            if let Some(classpath) = java {
                let path = scratch.join(format!("tampered-{case}"));
                fs::create_dir(&path).unwrap();
                let result = generate(&serialized, &path, Some(classpath));
                assert!(
                    matches!(result, Err(error) if error["stage"] == "loader"),
                    "{label}: {case} の commonField を Java の IR 検証が拒否しませんでした"
                );
            }
        }
    }
    let mut requests = Vec::new();
    for row in rows {
        let input = observations::input(row);
        for (_, flags) in MODES {
            let mut options = json!({"lexical": family == "common-fields", "scope": true});
            if row["resource"] == true {
                options["maxDepth"] = json!(128);
            }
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

/// Simple 注釈の入力。Calc の式と、`with-auto-commit` の `G` の文を含む。
const SIMPLE_INPUTS: [&str; 12] = [
    "",
    "n",
    "n+n",
    "n+n+n",
    "n+",
    "+n",
    "x",
    "ax",
    "by",
    "ay",
    "\u{1F600}",
    "n\r\n",
];

/// Classic の Simple 注釈（#715）の警告・strict・構文拒否と、注釈を除いた文法との生成物の同値性を比べる。
fn observe_simple(
    scratch: &Path,
    java: Option<&Path>,
    label: String,
    group: &Value,
) -> Differences {
    let source = group["grammar"].as_str().unwrap();
    let mut differences = Differences::new();
    let mut cmp = Comparison::default();
    let Some(classic_warnings) = group.get("warnings") else {
        // rejected.json: 両 frontend が構文エラーにする（位置は fixture に無い）。
        let stage = match compile(source) {
            Err(actual) if actual["stage"] == "syntax" => json!("frontend"),
            Err(actual) => actual,
            Ok(_) => json!("generated"),
        };
        cmp.check("front", &json!("frontend"), &stage);
        if !cmp.0.is_empty() {
            differences.insert(label, cmp.0);
        }
        return differences;
    };
    let compiled = compile_with(source, &Value::Null, false)
        .unwrap_or_else(|error| panic!("{label}: Classic は受理する: {error}"));
    let ignored = |issues: &[ubnfc_front::validate::ValidationIssue]| -> Value {
        issues
            .iter()
            .filter(|i| i.code.starts_with("W-ANNOTATION-"))
            .map(|i| {
                json!({
                    "rule": i.rule, "code": i.code,
                    "span": i.span.map(|span| cp_span(source, span)), "message": i.message,
                })
            })
            .collect()
    };
    let expected: Value = classic_warnings
        .as_array()
        .unwrap()
        .iter()
        .map(|w| json!({"rule": w["rule"], "code": w["code"], "span": w["span"], "message": w["message"]}))
        .collect();
    let actual = ignored(&compiled.warnings);
    cmp.check("warnings", &expected, &actual);
    // strict は警告があれば失敗、無ければ成功（Classic の --strict / --fail-on warning）。
    let strict = match compile_with(source, &Value::Null, true) {
        Ok(_) => json!([]),
        Err(error) if error["stage"] == "strict" => json!(error["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["code"].as_str().unwrap().starts_with("W-ANNOTATION-"))
            .map(|d| json!({"code": d["code"], "span": d["span"], "message": d["message"]}))
            .collect::<Vec<_>>()),
        Err(error) => error,
    };
    let strict_expected: Value = expected
        .as_array()
        .unwrap()
        .iter()
        .map(|w| json!({"code": w["code"], "span": w["span"], "message": w["message"]}))
        .collect();
    cmp.check("strict", &strict_expected, &strict);
    // 注釈を除いた文法と、両生成物の公開結果（受理・AST・診断）が同じ。
    let baseline = compile(group["baseline"].as_str().unwrap())
        .unwrap_or_else(|error| panic!("{label}: baseline: {error}"));
    let mut responses = Vec::new();
    for (index, ir) in [compiled.ir, baseline].iter().enumerate() {
        let path = scratch.join(index.to_string());
        fs::create_dir(&path).unwrap();
        let executable = generate(&to_canonical_json(ir), &path, java)
            .unwrap_or_else(|error| panic!("{label}: 生成: {error}"));
        let grammar = &ir
            .grammar_units
            .iter()
            .find(|u| u.id == ir.entry.grammar_id)
            .unwrap()
            .name;
        let mut requests = Vec::new();
        for input in SIMPLE_INPUTS {
            for (_, flags) in MODES {
                let mut options = json!({"lexical": false, "scope": true});
                for (name, value) in flags {
                    options[name] = json!(value);
                }
                requests.push(json!({
                    "id": requests.len(), "grammar": grammar, "entry": null,
                    "input": input, "options": options,
                }));
            }
        }
        responses.push(
            runner::exchange(&executable.program, &executable.args, &requests)
                .unwrap_or_else(|error| panic!("{label}: 実行: {error}")),
        );
    }
    assert!(
        responses[0].len() == SIMPLE_INPUTS.len() * MODES.len()
            && responses[0].values().all(|r| r.get("error").is_none()),
        "{label}: 応答"
    );
    for (id, response) in &responses[0] {
        cmp.check(format!("baseline/{id}"), &responses[1][id], response);
    }
    if !cmp.0.is_empty() {
        differences.insert(label, cmp.0);
    }
    differences
}

/// Classic が拒否する不正文法（#193）。fixture に code が無い系統は、その fixture を読む
/// Classic のテストが要求する code を使う（`ZeroRepeatGenerationTest` は `E-BOUNDED-INVALID`、
/// `EnumConformanceTest` は `GrammarValidator` の `E-ENUM`）。位置を持つ行は frontend の拒否で、
/// 位置の無い行は validate の拒否として比べる。内部エラーや lower の拒否は差になる。
fn observe_invalid(family: &str, label: String, group: &Value) -> Differences {
    let source = group["grammar"].as_str().unwrap();
    let code = group.get("code").cloned().unwrap_or_else(|| match family {
        "zero-repeat" => json!("E-BOUNDED-INVALID"),
        "enums" => json!("E-ENUM"),
        _ => panic!("{label}: Classic の code がありません"),
    });
    let mut classic = json!({"stage": "validate", "code": code});
    if let Some([start, end]) = group
        .get("span")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        classic = json!({
            "stage": "frontend", "code": code, "start": start, "end": end,
            "line": group["line"], "column": group["column"],
        });
    }
    let mut actual = match compile(source) {
        Ok(_) => json!({"stage": "generated"}),
        Err(actual) => actual,
    };
    // validate は警告も返す。Classic の拒否と比べるのはエラーだけ。
    if let Some(diagnostics) = actual["diagnostics"].as_array_mut() {
        diagnostics.retain(|d| !d["code"].as_str().unwrap().starts_with("W-"));
    }
    let mut differences = Differences::new();
    if !observations::front_matches(source, &classic, &actual) {
        differences.insert(
            label,
            BTreeMap::from([("front".into(), json!({"classic": classic, "ubnfc": actual}))]),
        );
    }
    differences
}

/// #193 の拒否例を直した正常対照。両生成 consumer で、受理する入力と拒否する入力を確かめる。
const INVALID_CONTROLS: [(&str, &str, &[(&str, bool)]); 6] = [
    (
        "zero-repeat/nested-zero",
        "grammar Bounds { @package: boundsprobe @root @mapping(Node) Root ::= ('x'{1,2}){0} 'x'; }",
        &[("x", true), ("xx", false), ("", false)],
    ),
    (
        "zero-repeat/nested-plus",
        "grammar Bounds { @package: boundsprobe @root @mapping(Node) Root ::= ('x'{1,2})+; }",
        &[("x", true), ("xxx", true), ("", false)],
    ),
    (
        "codepoint-escapes/range-surrogate",
        "// \u{1F600}\r\ngrammar Valid {\r\n  @ubnf: 2\r\n  token T = CHAR_RANGE('\\uE000','\\u{10FFFF}')\r\n  @root Root ::= T;\r\n}",
        &[("\u{E000}", true), ("\u{10FFFF}", true), ("\u{D7FF}", false), ("", false)],
    ),
    (
        "enums/type-collision",
        "grammar Valid { @package: enumprobe @enum Mode ::= 'sync'; @mapping(OtherNode) Other ::= 'other'; @root @mapping(Value,params=[value]) Root ::= Mode @value; }",
        &[("sync", true), ("other", false)],
    ),
    (
        "enums/third-shared-mapping",
        "grammar Valid { @enum Mode ::= 'sync'; @enum Other ::= 'other'; @mapping(Shared,params=[value]) First ::= Mode @value; @root @mapping(Shared,params=[value]) Last ::= Other @value; }",
        &[("other", true), ("sync", false)],
    ),
    (
        "typeof/nested-unknown",
        "grammar Typeof {\n @package: typeofprobe\n @whitespace: none\n \n @root @mapping(Pair,params=[left,right]) Root ::= 'a' @left '=' @typeof(left) 'a' @right;\n}",
        &[("a=a", true), ("a=", false)],
    ),
];

#[test]
fn invalid_grammar_controls_run_on_generated_consumers() {
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    for (index, (label, source, inputs)) in INVALID_CONTROLS.iter().enumerate() {
        let ir = compile(source).unwrap_or_else(|error| panic!("{label}: {error}"));
        let path = scratch.0.join(index.to_string());
        fs::create_dir(&path).unwrap();
        let executable = generate(&to_canonical_json(&ir), &path, java.as_deref())
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        let grammar = &ir
            .grammar_units
            .iter()
            .find(|u| u.id == ir.entry.grammar_id)
            .unwrap()
            .name;
        let mut requests = Vec::new();
        for (input, _) in inputs.iter() {
            for (_, flags) in MODES {
                let mut options = json!({"lexical": false, "scope": true});
                for (name, value) in flags {
                    options[name] = json!(value);
                }
                requests.push(json!({
                    "id": requests.len(), "grammar": grammar, "entry": null,
                    "input": input, "options": options,
                }));
            }
        }
        let responses = runner::exchange(&executable.program, &executable.args, &requests)
            .unwrap_or_else(|error| panic!("{label}: 実行: {error}"));
        for (i, (input, accepted)) in inputs.iter().enumerate() {
            for mode in 0..MODES.len() {
                let response = &responses[&(i * MODES.len() + mode)];
                assert!(response.get("error").is_none(), "{label}: {response}");
                assert_eq!(
                    response["allConsumed"],
                    json!(accepted),
                    "{label} {input:?} {}: {response}",
                    MODES[mode].0
                );
            }
        }
    }
}

/// D-155: 再帰 helper の深い入力は、`maxDepth` に達したら AST も捕捉の束縛も残さずに失敗し、同じ
/// consumer の次の解析に影響しない。既定の上限（10,000）は Classic より深いので、Classic の表の
/// 2,000 段は既定では受理する（`differences.json` の `recursive-helpers/direct-node/4`）。
#[test]
fn recursive_helper_depth_limit_is_controlled() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let groups: Vec<Value> = serde_json::from_slice(
        &fs::read(root.join("recursive-helpers/generated-cases.json")).unwrap(),
    )
    .unwrap();
    let group = groups.iter().find(|g| g["name"] == "direct-node").unwrap();
    let rows = group["cases"].as_array().unwrap();
    let deep = rows
        .iter()
        .find(|row| row["expected"]["status"] == "limit")
        .unwrap();
    let shallow = &rows[1];
    let ir = compile(group["grammar"].as_str().unwrap()).unwrap();
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    let executable = generate(&to_canonical_json(&ir), &scratch.0, java.as_deref()).unwrap();
    let mut requests = Vec::new();
    for (_, flags) in MODES {
        for (row, depth) in [(deep, Some(128)), (shallow, Some(128)), (deep, None)] {
            let mut options = json!({"lexical": false, "scope": true});
            if let Some(depth) = depth {
                options["maxDepth"] = json!(depth);
            }
            for (name, value) in flags {
                options[name] = json!(value);
            }
            requests.push(json!({
                "id": requests.len(), "grammar": "Recursive", "entry": null,
                "input": row["input"], "options": options,
            }));
        }
    }
    let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
    for (mode, (name, _)) in MODES.iter().enumerate() {
        let response = |i: usize| &responses[&(mode * 3 + i)];
        let mut cmp = Comparison::default();
        observations::compare(
            "recursive-helpers",
            "direct-node",
            deep,
            response(0),
            java.is_some(),
            &mut cmp,
        );
        assert!(cmp.0.is_empty(), "{name}: {}", response(0));
        for (field, want) in [
            ("accepted", json!(false)),
            ("allConsumed", json!(false)),
            ("consumed", json!(0)),
            ("ast", Value::Null),
        ] {
            assert_eq!(response(0)[field], want, "{name}/{field}");
        }
        assert_eq!(
            response(1)["ast"],
            shallow["expected"]["value"],
            "{name}: 上限に達したあとの解析"
        );
        assert_eq!(
            response(2)["allConsumed"],
            json!(true),
            "{name}: 既定の上限"
        );
    }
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
    let supplements = manifest["supplements"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, source)| {
            assert!(
                source["basis"]
                    .as_str()
                    .is_some_and(|basis| !basis.is_empty()),
                "{name}: 出典がありません"
            );
            (name, source, fs::read(root.join(name)).unwrap())
        });
    let files = manifest["files"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, source)| (name, source, verify_source(&root, commit, name, source)));
    for (name, source, bytes) in files.collect::<Vec<_>>().into_iter().chain(supplements) {
        // nested capture の表は、それぞれの専用テストで照合する。
        if [
            "semantic-rules/",
            "typed-nested-captures/",
            "nested-mapped-leaves/",
            "nested-mixed-values/",
            "nested-separated-captures/",
            "nested-alias-captures/",
            "nested-shared-fields/",
            "nested-typeof/",
            "nested-auto-eval/",
        ]
        .iter()
        .any(|family| name.starts_with(family))
        {
            continue;
        }
        let source_groups: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
        let selected = source["groups"].as_array();
        let current_count = groups.len();
        for group in source_groups
            .into_iter()
            .map(observations::normalize_group)
            .filter(|group| selected.is_none_or(|ids| ids.contains(&group["name"])))
            .flat_map(manual_twin)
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
    assert_eq!(parameterized_matches, 26, "引数付き規則の共通入力");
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

/// 固定 Classic の `typed-nested-captures`（#172）。受理例・失敗例・不正文法・深さの境界を、
/// その構成の backend（`UBNFC_CLASSIC_JAVA_CLASSES` があれば Java）で比べる。差の記録は持たない。
#[test]
fn typed_nested_captures_match_classic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let commit = manifest["commit"].as_str().unwrap();
    let read = |file: &str| -> Value {
        let name = format!("typed-nested-captures/{file}");
        let source = &manifest["files"][&name];
        assert!(source.is_object(), "{name}: manifest にありません");
        serde_json::from_slice(&verify_source(&root, commit, &name, source)).unwrap()
    };
    let array = |value: Value| match value {
        Value::Array(items) => items,
        other => panic!("配列ではありません: {other}"),
    };
    let corpus = nested::Corpus {
        family: "typed-nested-captures",
        cases: array(read("cases.json")),
        failures: Some(read("failures.json")),
        invalid: array(read("invalid.json")),
        depth: array(read("depth-boundaries.json")),
    };
    assert_eq!(corpus.cases.len(), 14, "受理例の文法数");
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    let build = |serialized: &str, folder: &Path| generate(serialized, folder, java.as_deref());
    let hooks = nested::Hooks {
        compile: &compile,
        generate: &build,
        serialize: &|ir| to_canonical_json(ir),
        java: java.is_some(),
    };
    let differences = nested::observe(&scratch.0, &corpus, &hooks);
    assert!(
        differences.is_empty(),
        "{}",
        serde_json::to_string_pretty(&differences).unwrap()
    );
    // 値の形と cardinality・境界が食い違う IR は、両 backend の IR 検証が拒否する。
    let ir = compile(corpus.cases[0]["grammar"].as_str().unwrap()).unwrap();
    let mut cardinality = ir.clone();
    let site = cardinality
        .semantics
        .captures
        .iter_mut()
        .find(|c| c.value_type.is_nested())
        .unwrap();
    site.cardinality = Cardinality::List;
    let mut shape = ir.clone();
    let site = shape
        .semantics
        .captures
        .iter_mut()
        .find(|c| c.value_type.is_nested())
        .unwrap();
    // Optional{List{Text}} を List{Optional{Text}} に入れ替える（式の形と合わない）。
    site.value_type = ValueType::List {
        element: Box::new(ValueType::Optional {
            element: Box::new(ValueType::Text {}),
        }),
    };
    site.cardinality = Cardinality::List;
    for (case, tampered) in [("cardinality", cardinality), ("shape", shape)] {
        let serialized = to_canonical_json(&tampered);
        let rust_rejected = match ubnfc_front::ir::from_json(&serialized) {
            Ok(loaded) => ubnfc_rust::emit(&loaded, &Default::default()).is_err(),
            Err(_) => true,
        };
        assert!(rust_rejected, "{case}: Rust の IR 検証が拒否しませんでした");
        if let Some(classpath) = &java {
            let path = scratch.0.join(format!("tampered-{case}"));
            fs::create_dir(&path).unwrap();
            let result = generate(&serialized, &path, Some(classpath));
            assert!(
                matches!(result, Err(error) if error["stage"] == "loader"),
                "{case}: Java の IR 検証が拒否しませんでした"
            );
        }
    }
}

/// #173 の既知の差（見出し → 理由）。新しい差はこの表に足さず、実装で直す。
const NESTED_LEAVES_DEFERRED: &[(&str, &str)] = &[
    // D-132: enum の canonical JSON の値は variant（原文の literal）。Classic は Java の定数名。
    (
        "nested-alias-captures/AliasEnumListOptional/7",
        "D-132 enum の JSON の値は variant",
    ),
    (
        "nested-mapped-leaves/EnumListOptional/7",
        "D-132 enum の JSON の値は variant",
    ),
    (
        "nested-mapped-leaves/ScopedEnumListOptional/7",
        "D-132 enum の JSON の値は variant",
    ),
    // D-074: mapped node の数値 token の field は原文の文字列（flat の field は変えない）。
    (
        "nested-mapped-leaves/NumericNode/seven",
        "D-074 数値 token の直接 capture は原文の文字列",
    ),
    (
        "nested-mapped-leaves/failures/0",
        "D-074 数値 token の直接 capture は原文の文字列",
    ),
    (
        "nested-mapped-leaves/failures/1",
        "D-074 数値 token の直接 capture は原文の文字列",
    ),
    (
        "nested-mapped-leaves/failures/2",
        "D-074 数値 token の直接 capture は原文の文字列",
    ),
    (
        "nested-alias-captures/failures/decimal",
        "D-074 数値 token の直接 capture は原文の文字列",
    ),
    (
        "nested-alias-captures/failures/negative-overflow",
        "D-074 数値 token の直接 capture は原文の文字列",
    ),
    (
        "nested-alias-captures/failures/overflow",
        "D-074 数値 token の直接 capture は原文の文字列",
    ),
    // D-136: container の無い scalar の node / enum / mixed は flat と同じ field（境界の木を出さない）。
    (
        "nested-alias-captures/AliasScalar/one",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    (
        "nested-mapped-leaves/ScalarNode/scalar",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    (
        "rust:nested-mapped-leaves/ScalarEnum",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    (
        "nested-mapped-leaves/ScalarEnum/scalar",
        "D-136 scalar の nested capture は flat と同じ field、D-132 enum の JSON",
    ),
    (
        "nested-mixed-values/same-enum-choice/5b73796e635d",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    (
        "rust:nested-mixed-values/same-enum-choice/rustType",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    (
        "rust:nested-mixed-values/same-node-choice/rustType",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    (
        "java:nested-mixed-values/same-enum-choice/javaType",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    (
        "java:nested-mixed-values/same-node-choice/javaType",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    // D-136: dotted な mapping 名（`Node.A`）の canonical の type は宣言名（flat と同じ）。
    (
        "nested-mapped-leaves/NestedDottedFamily/[a😀]",
        "D-136 dotted な mapping 名の type は宣言名",
    ),
    // D-136: Classic の nested の text 上限（2 MiB で mapping 失敗）は持たない。
    (
        "nested-mixed-values/text-budget/repeat",
        "D-136 Classic の nested の text 上限は持たない",
    ),
];

/// 固定 Classic の `nested-mapped-leaves`・`nested-mixed-values`・`nested-separated-captures`・
/// `nested-alias-captures`（#173: node / enum / mixed の葉、区切り付き反復、alias）との照合。
/// 既知の差は `NESTED_LEAVES_DEFERRED` の見出しと一致しなければならない（増えても減っても失敗）。
/// `rust:` / `java:` で始まる見出しはその backend だけの差（生成した型の綴り）。
#[test]
fn nested_leaves_match_classic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let commit = manifest["commit"].as_str().unwrap();
    let read = |name: &str| -> Value {
        let source = &manifest["files"][name];
        assert!(source.is_object(), "{name}: manifest にありません");
        serde_json::from_slice(&verify_source(&root, commit, name, source)).unwrap()
    };
    let array = |value: Value| match value {
        Value::Array(items) => items,
        other => panic!("配列ではありません: {other}"),
    };
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    // custom ADAPTER の文法（生成された区切り）には Classic と同じ provider を足す（#163・#164）。
    let build = |serialized: &str, folder: &Path| {
        let ir = ubnfc_front::ir::from_json(serialized).unwrap();
        let custom = ir.semantics.tokens.iter().any(|t| {
            matches!(
                &t.spec,
                ubnfc_front::ir::TokenSpec::Adapter {
                    binding: ubnfc_front::ir::TokenAdapter::Custom { .. },
                    ..
                }
            )
        });
        if custom {
            Ok(adapters::generate_with_providers(
                &ir,
                folder,
                java.as_deref(),
                adapters::GENERATED_BB,
            ))
        } else {
            generate(serialized, folder, java.as_deref())
        }
    };
    let hooks = nested::Hooks {
        compile: &compile,
        generate: &build,
        serialize: &|ir| to_canonical_json(ir),
        java: java.is_some(),
    };
    let corpora = [
        nested::Corpus {
            family: "nested-mapped-leaves",
            cases: array(read("nested-mapped-leaves/cases.json")),
            failures: Some(read("nested-mapped-leaves/failures.json")),
            invalid: array(read("nested-mapped-leaves/invalid.json")),
            depth: Vec::new(),
        },
        nested::Corpus {
            family: "nested-separated-captures",
            cases: array(read("nested-separated-captures/cases.json"))
                .into_iter()
                .chain(array(read("nested-separated-captures/mapped.json")))
                .collect(),
            failures: None,
            invalid: Vec::new(),
            depth: Vec::new(),
        },
        nested::Corpus {
            family: "nested-alias-captures",
            cases: array(read("nested-alias-captures/cases.json")),
            failures: Some(read("nested-alias-captures/failures.json")),
            invalid: array(read("nested-alias-captures/invalid.json")),
            depth: array(read("nested-alias-captures/depth-boundaries.json")),
        },
        nested::Corpus {
            family: "nested-mixed-values",
            cases: Vec::new(),
            failures: None,
            invalid: array(read("nested-mixed-values/invalid.json")),
            depth: Vec::new(),
        },
    ];
    let mut differences = observations::Differences::new();
    for (i, corpus) in corpora.iter().enumerate() {
        let folder = scratch.0.join(format!("corpus-{i}"));
        fs::create_dir(&folder).unwrap();
        differences.extend(nested::observe(&folder, corpus, &hooks));
    }
    let folder = scratch.0.join("mixed");
    fs::create_dir(&folder).unwrap();
    differences.extend(nested::observe_mixed(
        &folder,
        &array(read("nested-mixed-values/cases.json")),
        &hooks,
    ));
    let backend = if java.is_some() { "java:" } else { "rust:" };
    let expected: BTreeMap<&str, &str> = NESTED_LEAVES_DEFERRED
        .iter()
        .filter_map(|&(label, reason)| match label.split_once(':') {
            Some((prefix, rest)) if ["rust", "java"].contains(&prefix) => {
                (label.starts_with(backend)).then_some((rest, reason))
            }
            _ => Some((label, reason)),
        })
        .collect();
    let unexpected: BTreeMap<_, _> = differences
        .iter()
        .filter(|(label, _)| !expected.contains_key(label.as_str()))
        .collect();
    let resolved: Vec<_> = expected
        .keys()
        .filter(|label| !differences.contains_key(**label))
        .collect();
    assert!(
        unexpected.is_empty() && resolved.is_empty(),
        "新しい差: {}\n表にあるが差の無い見出し: {resolved:?}",
        serde_json::to_string_pretty(&unexpected).unwrap()
    );
}

/// #174 の shared mapping・family・`@typeof` の照合で残る差（見出し → 理由）。`rust:` / `java:` の
/// 接頭辞はその backend だけの差。表と実際の差が一致しなければ失敗する（増えても減っても）。
const NESTED_SHARED_DEFERRED: &[(&str, &str)] = &[
    // D-132: enum の JSON の値は variant（原文の literal。Classic は定数名 `U1F600_`）。
    (
        "nested-shared-fields/SharedEnumListOptional/a7",
        "D-132 enum の JSON の値は variant",
    ),
    (
        "nested-shared-fields/SharedEnumListOptional/b7",
        "D-132 enum の JSON の値は variant",
    ),
    (
        "nested-shared-fields/family/FamilyNestedEnum/615b6f6ef09f98805d",
        "D-132 enum の JSON の値は variant",
    ),
    (
        "nested-shared-fields/family/FamilyNestedEnum/625bf09f98805d",
        "D-132 enum の JSON の値は variant",
    ),
    // D-074: mapped node の数値 token の field は原文の文字列（i32 の範囲外・小数も mapping 失敗にしない）。
    (
        "nested-shared-fields/SharedNumericNode/aseven",
        "D-074 mapped node の数値 field は原文の文字列",
    ),
    (
        "nested-shared-fields/SharedNumericNode/bseven",
        "D-074 mapped node の数値 field は原文の文字列",
    ),
    (
        "nested-shared-fields/failures/0",
        "D-074 mapped node の数値 field は原文の文字列",
    ),
    (
        "nested-shared-fields/failures/1",
        "D-074 mapped node の数値 field は原文の文字列",
    ),
    (
        "nested-shared-fields/failures/2",
        "D-074 mapped node の数値 field は原文の文字列",
    ),
    // D-136: scalar の node / enum / mixed は flat と同じ field（数値は原文の文字列、enum は variant）。
    // mixed の値の canonical JSON は中身の値（enum は variant、Classic は種類と範囲の object）。
    // dotted な mapping 名の canonical の `type` は宣言名（Classic は `Family__A`）。
    (
        "nested-typeof/mixed-scalar/313d32",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    (
        "nested-typeof/mixed-scalar/73796e633d6175746f",
        "D-136 scalar の nested capture は flat と同じ field、D-132 enum の JSON",
    ),
    (
        "nested-typeof/mixed-underlying-enum/73796e633d6175746f",
        "D-136 scalar の nested capture は flat と同じ field、D-132 enum の JSON",
    ),
    (
        "nested-typeof/mixed-underlying-i32/313d32",
        "D-136 scalar の nested capture は flat と同じ field",
    ),
    (
        "nested-typeof/mixed-lists-contents-not-compared/317478743d73796e63",
        "D-136 mixed の値の canonical JSON は中身の値",
    ),
    (
        "nested-typeof/nested-mapped-sum/613d61",
        "D-136 dotted な mapping 名の type は宣言名",
    ),
];

/// 固定 Classic の `nested-shared-fields`（共有する mapping・family の共通 field）と
/// `nested-typeof`（nested の `@typeof`）を両 backend の生成 consumer で照合する（#174）。
#[test]
fn nested_shared_and_typeof_match_classic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let commit = manifest["commit"].as_str().unwrap();
    let read = |name: &str| -> Value {
        let source = &manifest["files"][name];
        assert!(source.is_object(), "{name}: manifest にありません");
        serde_json::from_slice(&verify_source(&root, commit, name, source)).unwrap()
    };
    let array = |value: Value| match value {
        Value::Array(items) => items,
        other => panic!("配列ではありません: {other}"),
    };
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    let build = |serialized: &str, folder: &Path| generate(serialized, folder, java.as_deref());
    let hooks = nested::Hooks {
        compile: &compile,
        generate: &build,
        serialize: &|ir| to_canonical_json(ir),
        java: java.is_some(),
    };
    let corpus = nested::Corpus {
        family: "nested-shared-fields",
        cases: array(read("nested-shared-fields/cases.json")),
        failures: Some(read("nested-shared-fields/failures.json")),
        invalid: array(read("nested-shared-fields/invalid.json")),
        depth: Vec::new(),
    };
    let mut differences = observations::Differences::new();
    let folder = scratch.0.join("shared");
    fs::create_dir(&folder).unwrap();
    differences.extend(nested::observe(&folder, &corpus, &hooks));
    differences.extend(nested::observe_family(
        &scratch.0,
        &array(read("nested-shared-fields/family-generated.json")),
        &array(read("nested-shared-fields/family-invalid.json")),
        &hooks,
    ));
    differences.extend(nested::observe_typeof(
        &scratch.0,
        &array(read("nested-typeof/generated-cases.json")),
        &array(read("nested-typeof/invalid-cases.json")),
        &hooks,
    ));
    let backend = if java.is_some() { "java:" } else { "rust:" };
    let expected: BTreeMap<&str, &str> = NESTED_SHARED_DEFERRED
        .iter()
        .filter_map(|&(label, reason)| match label.split_once(':') {
            Some((prefix, rest)) if ["rust", "java"].contains(&prefix) => {
                (label.starts_with(backend)).then_some((rest, reason))
            }
            _ => Some((label, reason)),
        })
        .collect();
    let unexpected: BTreeMap<_, _> = differences
        .iter()
        .filter(|(label, _)| !expected.contains_key(label.as_str()))
        .collect();
    let resolved: Vec<_> = expected
        .keys()
        .filter(|label| !differences.contains_key(**label))
        .collect();
    assert!(
        unexpected.is_empty() && resolved.is_empty(),
        "新しい差: {}\n表にあるが差の無い見出し: {resolved:?}",
        serde_json::to_string_pretty(&unexpected).unwrap()
    );
}

/// 固定 Classic の `nested-auto-eval`（#175）: 既存の auto の evaluator と nested の capture の合成を、
/// 両 backend の生成 consumer の typed evaluator で照合する。manual callback は nested の値全体を受ける。
/// 値・callback の順・選んだ AST の CP 範囲・失敗の範囲を、memo off/on × 診断の各構成と、別の入力の
/// 解析の後の保持した AST の再評価で比べる。全文の拒否は evaluator を呼ばずに位置を比べる。
#[test]
fn nested_auto_eval_matches_classic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let commit = manifest["commit"].as_str().unwrap();
    let read = |name: &str| -> Vec<u8> {
        let source = &manifest["files"][name];
        assert!(source.is_object(), "{name}: manifest にありません");
        verify_source(&root, commit, name, source)
    };
    // README と Classic の probe も原本と同じことを確かめる（期待値の出所と callback の契約）。
    for name in [
        "README.md",
        "LiteralLeaf-probe.rs",
        "LiteralLeaf-probe.java.txt",
        "PassthroughLeaf-probe.rs",
        "PassthroughLeaf-probe.java.txt",
    ] {
        read(&format!("nested-auto-eval/{name}"));
    }
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    let mut differences = Vec::new();
    for name in ["LiteralLeaf", "PassthroughLeaf"] {
        let source = String::from_utf8(read(&format!("nested-auto-eval/{name}.ubnf"))).unwrap();
        let cases: Value =
            serde_json::from_slice(&read(&format!("nested-auto-eval/{name}-cases.json"))).unwrap();
        let ir = compile(&source).unwrap_or_else(|e| panic!("{name}: front: {e}"));
        let folder = scratch.0.join(name);
        fs::create_dir(&folder).unwrap();
        let executable = generate(&to_canonical_json(&ir), &folder, java.as_deref())
            .unwrap_or_else(|e| panic!("{name}: 生成: {e}"));
        differences.extend(nested_eval::compare(
            &folder,
            java.is_some(),
            &executable,
            name,
            cases.as_array().unwrap(),
        ));
    }
    assert!(
        differences.is_empty(),
        "nested-auto-eval の差: {}",
        serde_json::to_string_pretty(&differences).unwrap()
    );
}

/// `@autoCommit`（#170）の `manual` は、注釈の代わりに COMMIT を手で書いた同じ言語。同じ入力を
/// `<name>#manual` の文法として走らせ、注釈の書き換えと同じ結果になることを Classic の値で確かめる。
fn manual_twin(group: Value) -> Vec<Value> {
    let Some(manual) = group.get("manual").cloned() else {
        return vec![group];
    };
    let mut twin = group.clone();
    twin["name"] = json!(format!("{}#manual", group["name"].as_str().unwrap()));
    twin["grammar"] = manual;
    vec![group, twin]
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
        let actual = compile_modules(&source, &group["modules"]).expect_err(name);
        assert!(
            observations::front_matches(&source, &classic, &actual),
            "{name}: Classic {classic}, ubnfc {actual}"
        );
        checked += 1;
    }
    assert_eq!(checked, 25, "拒否する文法");
}

/// Classic の builtin 言語 package（`lang/*@0.1.0`、#181）を pin の raw SHA-256 の lock で照合し、
/// artifact の entry 文法を root にして、同梱 corpus の公開 entry ごとの受理・CP 長を両生成 consumer で比べる。
#[test]
fn builtin_language_packages_run_public_entries() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let commit = manifest["commit"].as_str().unwrap();
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ubnfc-front/packages");
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    let packages = manifest["packages"].as_object().unwrap();
    assert_eq!(packages.len(), 3, "lang/java・typescript・rust");
    for (index, (file, source)) in packages.iter().enumerate() {
        // 同梱物は pin の原本と byte 同一（UNLAXER_PARSER_DIR があれば Git blob とも比べる）。
        let bytes = verify_source(&bundled, commit, file, source);
        let artifact: Value = serde_json::from_slice(&bytes).unwrap();
        let id = artifact["id"].as_str().unwrap();
        let version = artifact["version"].as_str().unwrap();
        let sha = source["sha256"].as_str().unwrap();
        let files = BTreeMap::from([
            (
                PathBuf::from("/virtual/ubnf.json"),
                json!({"schemaVersion": 1, "dependencies": {id: {"version": version, "source": format!("builtin:{id}@{version}")}}}).to_string(),
            ),
            (
                PathBuf::from("/virtual/ubnf.lock.json"),
                json!({"schemaVersion": 1, "roots": {id: version}, "packages": {id: {"id": id, "version": version, "sha256": sha, "dependencies": {}}}}).to_string(),
            ),
            // `deps resolve` は builtin の artifact も cache に書き、読み込みは cache だけを使う（#182）。
            (
                PathBuf::from(format!("/virtual/.ubnf-cache/packages/{sha}.json")),
                String::from_utf8(bytes.clone()).unwrap(),
            ),
        ]);
        let base = |path: &Path| {
            files
                .get(path)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.display().to_string()))
        };
        let entry =
            ubnfc_front::packages::virtual_path(Path::new("/virtual"), &format!("pkg:{id}"))
                .unwrap()
                .unwrap();
        let ir = pipeline::compile(&entry, &base)
            .unwrap_or_else(|error| panic!("{id}: {error}"))
            .ir;
        // lock の SHA-256 が pin と違えば読まない。
        let mut tampered = files.clone();
        let lock = tampered
            .get_mut(Path::new("/virtual/ubnf.lock.json"))
            .unwrap();
        *lock = lock.replace(sha, &"0".repeat(64));
        let tampered_base = |path: &Path| {
            tampered
                .get(path)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.display().to_string()))
        };
        assert!(
            pipeline::compile(&entry, &tampered_base).is_err(),
            "{id}: lock と一致しない artifact を読みました"
        );
        let path = scratch.0.join(index.to_string());
        fs::create_dir(&path).unwrap();
        let executable = generate(&to_canonical_json(&ir), &path, java.as_deref())
            .unwrap_or_else(|error| panic!("{id}: {error}"));
        let grammar = &ir
            .grammar_units
            .iter()
            .find(|u| u.id == ir.entry.grammar_id)
            .unwrap()
            .name;
        let corpus = artifact["files"]["corpus.tsv"].as_str().unwrap();
        let rows: Vec<Vec<&str>> = corpus
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| line.split('\t').collect())
            .collect();
        let mut requests = Vec::new();
        for row in &rows {
            let hex = row[2].as_bytes();
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| {
                    u8::from_str_radix(std::str::from_utf8(&hex[i..i + 2]).unwrap(), 16).unwrap()
                })
                .collect();
            let input = String::from_utf8(bytes).unwrap();
            assert_eq!(
                input.chars().count().to_string(),
                row[4],
                "{id}/{}: CP 長",
                row[0]
            );
            for (_, flags) in MODES {
                let mut options = json!({"lexical": false, "scope": true});
                for (name, value) in flags {
                    options[name] = json!(value);
                }
                requests.push(json!({
                    "id": requests.len(), "grammar": grammar, "entry": row[1],
                    "input": input, "options": options,
                }));
            }
        }
        let responses = runner::exchange(&executable.program, &executable.args, &requests)
            .unwrap_or_else(|error| panic!("{id}: 実行: {error}"));
        for (i, row) in rows.iter().enumerate() {
            let accepted = row[3] == "true";
            for (mode, (mode_name, _)) in MODES.iter().enumerate() {
                let response = &responses[&(i * MODES.len() + mode)];
                assert!(
                    response.get("error").is_none(),
                    "{id}/{}: {response}",
                    row[0]
                );
                assert_eq!(
                    response["allConsumed"],
                    json!(accepted),
                    "{id}/{} {mode_name}: {response}",
                    row[0]
                );
                if accepted {
                    assert_eq!(
                        response["consumed"].to_string(),
                        row[4],
                        "{id}/{} {mode_name}",
                        row[0]
                    );
                }
            }
        }
    }
}

/// 1 件の package 読み込みの観測。成功なら IR、失敗なら最初の診断の code・本文・CP 位置。
fn observe_package(grammar: &Path) -> Result<GrammarIr, Value> {
    match pipeline::compile(grammar, &|path| fs::read_to_string(path)) {
        Ok(compiled) => Ok(compiled.ir),
        Err(PipelineError::Resolve(errors)) => {
            let source = fs::read_to_string(&errors[0].path).unwrap_or_default();
            let span = (errors[0].path == grammar).then(|| cp_span(&source, errors[0].span));
            Err(
                json!({"count": errors.len(), "code": errors[0].code, "hint": errors[0].hint, "span": span}),
            )
        }
        Err(other) => Err(json!({"other": other.to_string()})),
    }
}

/// #182: Classic の read-only package loader（`ubnf_package_json.py` の生成側）と同じ受理と、
/// 同じ `E-PACKAGE` の本文・`@import` 宣言の位置を返す。
#[test]
fn package_loader_matches_classic() {
    use package_json::J;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let commit = manifest["commit"].as_str().unwrap();
    let reference = |name: &str| verify_source(&root, commit, name, &manifest["references"][name]);
    let standard = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ubnfc-front/packages/std-layout-1.0.0.json"),
    )
    .unwrap();
    let J::Arr(cases) = package_json::parse(&reference("packages/package-json-acceptance.json"))
    else {
        panic!("fixture は配列");
    };
    assert_eq!(cases.len(), 481, "Classic の fixture 数");
    let digest = |bytes: &[u8]| ubnfc_front::packages::sha256(bytes);
    let scratch = Scratch::new().unwrap();
    let mut mismatches = Vec::new();
    // 受理した IR ごとに（最初の case、IR、package を使わない同じ文法）。
    let mut accepted: BTreeMap<String, (Vec<String>, GrammarIr, String)> = BTreeMap::new();
    let mut checked = 0;
    for (index, case) in cases.iter().enumerate() {
        // Classic が生成（読み込み）を比べない case は deps resolve 専用（範囲外）。
        if case.get("generate") == Some(&J::Bool(false)) {
            continue;
        }
        checked += 1;
        let id = case.get("id").and_then(J::str).unwrap();
        let folder = scratch.0.join(format!("package-{index}"));
        let setup = package_json::setup(&folder, case, &standard, &digest);
        let text = |name: &str| case.get(name).and_then(J::str);
        let error = if case.get("rustLoadError").is_some() {
            text("rustLoadError")
        } else {
            text("loadError")
        };
        let prefix = text("rustLoadPrefix")
            .or_else(|| text("loadPrefix"))
            .unwrap_or_else(|| "E-PACKAGE: ".into());
        let actual = observe_package(&setup.grammar);
        match (&error, actual) {
            (None, Ok(ir)) => {
                // package の token を同じ文法に直接書いたもの（`layout.T` は edit の本文から）。
                let token = case
                    .get("edits")
                    .and_then(|edits| match edits {
                        J::Arr(items) => items.iter().find_map(|e| e.get("value").and_then(J::str)),
                        _ => None,
                    })
                    .and_then(|body| {
                        let start = body.find("token T ::= ")? + "token T ::= ".len();
                        Some(body[start..start + body[start..].find(';')?].to_owned())
                    });
                let baseline = match text("rootReference") {
                    Some(reference) => {
                        assert_eq!(reference, "layout.T", "{id}");
                        setup
                            .source
                            .replace(&format!(" {}\r\n", setup.declaration), "")
                            .replace(
                                " @root",
                                &format!(
                                    " token T ::= {};\r\n @root",
                                    token.expect("token T の本文")
                                ),
                            )
                            .replace("layout.T", "T")
                    }
                    None => setup
                        .source
                        .replace(&format!(" {}\r\n", setup.declaration), ""),
                };
                accepted
                    .entry(to_canonical_json(&ir))
                    .or_insert_with(|| (Vec::new(), ir, baseline))
                    .0
                    .push(id.clone());
            }
            (Some(error), Err(actual)) => {
                let start = setup.source[..setup.source.find("@import").unwrap()]
                    .chars()
                    .count();
                let expected = json!({
                    "count": 1, "code": "E-IMPORT-UNRESOLVED", "hint": format!("{prefix}{error}"),
                    "span": [start, start + setup.declaration.chars().count()],
                });
                if actual != expected {
                    mismatches.push(format!("{id}: 期待 {expected} / 実際 {actual}"));
                }
            }
            (expected, actual) => mismatches.push(format!(
                "{id}: 期待 {expected:?} / 実際 {}",
                actual.map_or_else(|e| e.to_string(), |_| "受理".into())
            )),
        }
        fs::remove_dir_all(&folder).unwrap();
    }
    assert_eq!(checked, 413, "生成を比べる case 数");
    assert!(
        mismatches.is_empty(),
        "{} 件の差:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
    assert_eq!(
        accepted.values().map(|g| g.0.len()).sum::<usize>(),
        157,
        "受理する case 数"
    );
    // 受理した IR を、この backend の生成 parser で package を使わない同じ文法と比べる。
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let inputs = ["a", "b", "", "aa", " a", "😀", "😀😀"];
    let run = |label: &str, ir: &GrammarIr| {
        let path = scratch.0.join(format!("run-{}", label));
        fs::create_dir(&path).unwrap();
        let executable = generate(&to_canonical_json(ir), &path, java.as_deref())
            .unwrap_or_else(|error| panic!("{label}: 生成: {error}"));
        let grammar = &ir
            .grammar_units
            .iter()
            .find(|u| u.id == ir.entry.grammar_id)
            .unwrap()
            .name;
        let mut requests = Vec::new();
        for input in inputs {
            for (_, flags) in MODES {
                let mut options = json!({"lexical": false, "scope": true});
                for (name, value) in flags {
                    options[name] = json!(value);
                }
                requests.push(json!({
                    "id": requests.len(), "grammar": grammar, "entry": null,
                    "input": input, "options": options,
                }));
            }
        }
        let responses = runner::exchange(&executable.program, &executable.args, &requests)
            .unwrap_or_else(|error| panic!("{label}: 実行: {error}"));
        assert!(
            responses.len() == requests.len()
                && responses.values().all(|r| r.get("error").is_none()),
            "{label}: 応答"
        );
        fs::remove_dir_all(&path).unwrap();
        responses
    };
    let mut baselines = BTreeMap::new();
    for (index, (ids, ir, baseline)) in accepted.values().enumerate() {
        let actual = run(&format!("package-{index}"), ir);
        if !baselines.contains_key(baseline) {
            let compiled =
                compile(baseline).unwrap_or_else(|e| panic!("{}: baseline: {e}", ids[0]));
            let observed = run(&format!("baseline-{}", baselines.len()), &compiled);
            baselines.insert(baseline.clone(), observed);
        }
        let expected = &baselines[baseline];
        let accepted_inputs = expected
            .values()
            .filter(|r| r["allConsumed"] == true)
            .count();
        assert!(
            accepted_inputs > 0,
            "{}: baseline が何も受理しません: {:?}",
            ids[0],
            expected
        );
        // 期待名・規則の道筋の `layout.` は import の別名なので、同じ文法では付かない。
        let actual: BTreeMap<usize, Value> = actual
            .into_iter()
            .map(|(id, r)| {
                (
                    id,
                    serde_json::from_str(&r.to_string().replace("\"layout.", "\"")).unwrap(),
                )
            })
            .collect();
        assert_eq!(
            &actual,
            expected,
            "{}（同じ IR の {} 件）",
            ids[0],
            ids.len()
        );
    }
}

/// `unlaxer deps resolve` と同じ lock・cache を書く（fixture の source は builtin の std/layout と
/// grammar のディレクトリからの local だけ）。
fn resolve_packages(folder: &Path, standard: &[u8]) {
    fn visit(
        folder: &Path,
        standard: &[u8],
        name: &str,
        dependency: &Value,
        packages: &mut serde_json::Map<String, Value>,
    ) {
        let source = dependency["source"].as_str().unwrap();
        let bytes = match source.strip_prefix("local:") {
            Some(local) => fs::read(folder.join(local)).unwrap(),
            None => {
                assert_eq!(source, "builtin:std/layout@1.0.0");
                standard.to_vec()
            }
        };
        let artifact: Value = serde_json::from_slice(&bytes).unwrap();
        let sha = ubnfc_front::packages::sha256(&bytes);
        fs::write(
            folder.join(format!(".ubnf-cache/packages/{sha}.json")),
            &bytes,
        )
        .unwrap();
        let children = artifact["dependencies"].as_object().unwrap();
        let references: serde_json::Map<_, _> = children
            .iter()
            .map(|(id, dep)| (id.clone(), dep["version"].clone()))
            .collect();
        packages.insert(
            name.into(),
            json!({"id": name, "version": artifact["version"], "sha256": sha, "dependencies": references}),
        );
        for (id, dep) in children {
            visit(folder, standard, id, dep, packages);
        }
    }
    let manifest: Value =
        serde_json::from_slice(&fs::read(folder.join("ubnf.json")).unwrap()).unwrap();
    fs::create_dir_all(folder.join(".ubnf-cache/packages")).unwrap();
    let mut roots = serde_json::Map::new();
    let mut packages = serde_json::Map::new();
    for (name, dependency) in manifest["dependencies"].as_object().unwrap() {
        roots.insert(name.clone(), dependency["version"].clone());
        visit(folder, standard, name, dependency, &mut packages);
    }
    fs::write(
        folder.join("ubnf.lock.json"),
        format!(
            "{}\n",
            json!({"schemaVersion": 1, "roots": roots, "packages": packages})
        ),
    )
    .unwrap();
}

/// #182: Classic の `PackageResolverConformanceTest` の読み込み側（packages/invalid.json の
/// load 9 件）・文書の上限（document-limits.tsv）・失敗した推移依存の再試行（retry.json）。
#[test]
fn package_loader_rejections_limits_and_retry_match_classic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let commit = manifest["commit"].as_str().unwrap();
    let reference = |name: &str| verify_source(&root, commit, name, &manifest["references"][name]);
    let standard = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ubnfc-front/packages/std-layout-1.0.0.json"),
    )
    .unwrap();
    let scratch = Scratch::new().unwrap();
    let write_files = |folder: &Path, files: &Value| {
        fs::create_dir_all(folder).unwrap();
        for (name, text) in files.as_object().unwrap() {
            fs::write(folder.join(name), text.as_str().unwrap()).unwrap();
        }
    };
    let fixtures: Vec<Value> = serde_json::from_slice(&reference("packages/invalid.json")).unwrap();
    let mut loads = 0;
    let mut mismatches = Vec::new();
    for (index, fixture) in fixtures.iter().enumerate() {
        // resolve の 9 件は `unlaxer deps resolve`（D-083 の範囲外）。
        if fixture["operation"] != "load" {
            continue;
        }
        loads += 1;
        let name = fixture["name"].as_str().unwrap();
        let folder = scratch.0.join(format!("invalid-{index}"));
        write_files(&folder, &fixture["files"]);
        let mutation = fixture["mutation"].as_str().unwrap_or("none");
        if mutation != "missing-lock" {
            resolve_packages(&folder, &standard);
            let lock_path = folder.join("ubnf.lock.json");
            let mut lock: Value = serde_json::from_slice(&fs::read(&lock_path).unwrap()).unwrap();
            let sha = lock["packages"]["std/layout"]["sha256"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            let cache = folder.join(format!(".ubnf-cache/packages/{sha}.json"));
            match mutation {
                "missing-cache" => fs::remove_file(&cache).unwrap(),
                "hash-mismatch" => fs::write(&cache, "corrupted bytes").unwrap(),
                "stale-lock" => {
                    let path = folder.join("ubnf.json");
                    let mut manifest: Value =
                        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                    manifest["dependencies"]["std/layout"]["version"] = json!("2.0.0");
                    fs::write(path, manifest.to_string()).unwrap();
                }
                "lock-cycle" => {
                    lock["packages"]["std/layout"]["dependencies"]["std/layout"] = json!("1.0.0");
                    fs::write(&lock_path, lock.to_string()).unwrap();
                }
                "invalid-lock-hash" => {
                    lock["packages"]["std/layout"]["sha256"] = json!("../invalid");
                    fs::write(&lock_path, lock.to_string()).unwrap();
                }
                _ => {}
            }
        }
        let grammar = folder.join("root.ubnf");
        let source = fs::read_to_string(&grammar).unwrap();
        let message = fixture["message"].as_str().unwrap();
        match observe_package(&grammar) {
            Err(actual)
                if actual["hint"]
                    .as_str()
                    .is_some_and(|hint| hint.contains(message))
                    && actual["code"] == "E-IMPORT-UNRESOLVED"
                    && actual["span"][0]
                        == json!(source[..source.find("@import").unwrap()].chars().count()) => {}
            other => mismatches.push(format!(
                "{name}: 期待 {message} / 実際 {}",
                other.map_or_else(|e| e.to_string(), |_| "受理".into())
            )),
        }
    }
    assert_eq!(loads, 9, "読み込み側の fixture 数");
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));

    // 文書の上限は UTF-8 の byte 数で 8 MiB（manifest・lock）。
    let limits = String::from_utf8(reference("packages/document-limits.tsv")).unwrap();
    let mut rows = 0;
    for row in limits
        .lines()
        .filter(|r| !r.starts_with('#') && !r.is_empty())
    {
        rows += 1;
        let fixture: Vec<&str> = row.split('\t').collect();
        let folder = scratch.0.join(fixture[0]);
        fs::create_dir(&folder).unwrap();
        fs::write(
            folder.join("ubnf.json"),
            r#"{"schemaVersion":1,"dependencies":{"std/layout":{"version":"1.0.0","source":"builtin:std/layout@1.0.0"}}}"#,
        )
        .unwrap();
        resolve_packages(&folder, &standard);
        let document = folder.join(if fixture[1] == "manifest" {
            "ubnf.json"
        } else {
            "ubnf.lock.json"
        });
        let base = fs::read_to_string(&document).unwrap();
        let base = base.trim_end();
        let prefix = format!("{},\"padding\":\"", &base[..base.len() - 1]);
        let suffix = "\"}";
        let bytes: usize = fixture[3].parse().unwrap();
        let fill = bytes - prefix.len() - suffix.len();
        let source = format!(
            "{prefix}{}{suffix}",
            fixture[2].repeat(fill / fixture[2].len()) + &"a".repeat(fill % fixture[2].len())
        );
        assert_eq!(source.len(), bytes, "{}", fixture[0]);
        fs::write(&document, source).unwrap();
        let grammar = folder.join("root.ubnf");
        fs::write(
            &grammar,
            "grammar G { @import layout from 'pkg:std/layout' @ubnf: v2 @root Start ::= 'a'; }",
        )
        .unwrap();
        let actual = observe_package(&grammar);
        if fixture[4] == "LIMIT" {
            let subject = fixture[1];
            assert_eq!(
                actual.err().map(|e| e["hint"].clone()),
                Some(json!(format!("E-PACKAGE: {subject} exceeds 8 MiB"))),
                "{}",
                fixture[0]
            );
        } else {
            assert!(actual.is_ok(), "{}: {:?}", fixture[0], actual.err());
        }
        fs::remove_dir_all(&folder).unwrap();
    }
    assert_eq!(rows, 18, "上限の fixture 数");

    // 推移依存の検証に失敗した親を、検証済みとして再利用しない（cache を直せば読める）。
    let retry: Value = serde_json::from_slice(&reference("packages/retry.json")).unwrap();
    let folder = scratch.0.join("retry");
    write_files(&folder, &retry["files"]);
    resolve_packages(&folder, &standard);
    let cached = folder.join(format!(
        ".ubnf-cache/packages/{}.json",
        ubnfc_front::packages::sha256(&standard)
    ));
    let mut corrupted = standard.clone();
    corrupted.push(b' ');
    fs::write(&cached, corrupted).unwrap();
    let grammar = folder.join("root.ubnf");
    let message = retry["message"].as_str().unwrap();
    for _ in 0..2 {
        let error = observe_package(&grammar)
            .err()
            .expect("壊れた推移依存を読みました");
        assert!(error["hint"].as_str().unwrap().contains(message), "{error}");
    }
    fs::write(&cached, &standard).unwrap();
    assert!(
        observe_package(&grammar).is_ok(),
        "直した cache を読めません"
    );
}

/// #182: manifest・lock は symlink をたどらない字句的な grammar の位置で読む
/// （Classic の `package-grammar-paths.json` 14 件）。
#[cfg(unix)]
#[test]
fn package_base_is_the_lexical_grammar_directory() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let name = "packages/package-grammar-paths.json";
    let cases: Vec<Value> = serde_json::from_slice(&verify_source(
        &root,
        manifest["commit"].as_str().unwrap(),
        name,
        &manifest["references"][name],
    ))
    .unwrap();
    assert_eq!(cases.len(), 14);
    let standard = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../ubnfc-front/packages/std-layout-1.0.0.json"),
    )
    .unwrap();
    let scratch = Scratch::new().unwrap();
    let work = scratch.0.join("work");
    fs::create_dir_all(work.join("a")).unwrap();
    fs::create_dir_all(scratch.0.join("physical/deep")).unwrap();
    std::os::unix::fs::symlink("../../physical/deep", work.join("a/link")).unwrap();
    let source = "grammar Main { @import layout from 'pkg:std/layout' @ubnf: v2 @whitespace: layout.SPACES @root @mapping(Value) Start ::= 'a'; }\n";
    fs::write(work.join("g.ubnf"), source).unwrap();
    // 物理パスで親をたどると、この別の文法（package も無い）を読んでしまう。
    fs::write(
        scratch.0.join("g.ubnf"),
        "grammar Physical { @root Start ::= 'p'; }",
    )
    .unwrap();
    fs::write(
        work.join("ubnf.json"),
        r#"{"schemaVersion":1,"dependencies":{"std/layout":{"version":"1.0.0","source":"builtin:std/layout@1.0.0"}}}"#,
    )
    .unwrap();
    resolve_packages(&work, &standard);
    fs::create_dir(work.join("alias")).unwrap();
    std::os::unix::fs::symlink("../g.ubnf", work.join("alias/g.ubnf")).unwrap();
    std::os::unix::fs::symlink("../ubnf.json", work.join("alias/ubnf.json")).unwrap();
    resolve_packages(&work.join("alias"), &standard);
    for case in &cases {
        if case["id"] == "symlink-file" {
            // alias/ の lock・cache だけが残る。symlink の先（work/）では読めない。
            fs::remove_file(work.join("ubnf.lock.json")).unwrap();
        }
        let path = work.join(
            case["grammar"]
                .as_str()
                .unwrap()
                .replace("${WORK}", work.to_str().unwrap()),
        );
        let ir = observe_package(&path).unwrap_or_else(|e| panic!("{case}: {e}"));
        let grammar = ir
            .grammar_units
            .iter()
            .find(|u| u.id == ir.entry.grammar_id)
            .unwrap();
        assert_eq!(grammar.name, "Main", "{case}");
    }
}

/// #185: loader が束縛する固定文法を、両 backend の実生成物でも実行する。
#[test]
fn semantic_rules_inventory_grammar_runs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
    let manifest: Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let commit = manifest["commit"].as_str().unwrap();
    for name in [
        "semantic-rules/model.ubnf",
        "semantic-rules/rules.json",
        "semantic-rules/schema-cases.json",
    ] {
        verify_source(&root, commit, name, &manifest["files"][name]);
    }
    let source = fs::read_to_string(root.join("semantic-rules/model.ubnf")).unwrap();
    let grammar = ubnfc_front::syntax::parse_file(&source)
        .unwrap()
        .grammars
        .remove(0);
    let program = ubnfc_front::semantic_rules::load(
        &fs::read_to_string(root.join("semantic-rules/rules.json")).unwrap(),
        &grammar,
    )
    .unwrap();
    assert_eq!(program.rules().len(), 9);
    let ir = compile(&source).unwrap();
    let scratch = Scratch::new().unwrap();
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let executable = generate(&to_canonical_json(&ir), &scratch.0, java.as_deref()).unwrap();
    let inputs = [
        "",
        "\r\n",
        "let x:Int;",
        "/*😀*/\r\nlet x:Int;",
        "let",
        "let x:Int; let",
    ];
    let modes = [
        json!({}),
        json!({"memo":false}),
        json!({"scan":false,"ll1":false}),
        json!({"scan":false,"ll1":true}),
        json!({"scan":true}),
    ];
    let mut requests = Vec::new();
    for flags in &modes {
        for input in inputs {
            let mut options = flags.clone();
            options["lexical"] = json!(true);
            options["scope"] = json!(false);
            requests.push(json!({"id":requests.len(),"grammar":"TypedModel","entry":null,"input":input,"options":options}));
        }
    }
    let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
    for (index, response) in &responses {
        let input_index = *index as usize % inputs.len();
        assert!(response.get("error").is_none(), "{response}");
        assert_eq!(
            response["allConsumed"],
            json!(input_index < 4),
            "{response}"
        );
        if *index as usize >= inputs.len() {
            let baseline = &responses[&input_index];
            for key in ["ok", "allConsumed", "ast", "diagnostics"] {
                assert_eq!(response[key], baseline[key], "mode {index}, {key}");
            }
        }
    }
}

/// #186: 意味規則の入力（editor CST）と意味モデルを、固定 Classic の結果と比べる。
#[test]
fn semantic_models_match_classic() {
    semantic_models::run();
}

#[test]
fn token_stream_modes_match_classic() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../fixtures/classic/token-stream/corpus.json"
    ))
    .unwrap();
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    for group in cases {
        let name = group["name"].as_str().unwrap();
        let folder = scratch.0.join(name);
        fs::create_dir(&folder).unwrap();
        let source = group["grammar"].as_str().unwrap();
        fs::write(folder.join("main.ubnf"), source).unwrap();
        if name == "named-package-layout" {
            fs::write(folder.join("ubnf.json"), r#"{"schemaVersion":1,"dependencies":{"std/layout":{"version":"1.0.0","source":"builtin:std/layout@1.0.0"}}}"#).unwrap();
            resolve_packages(
                &folder,
                include_bytes!("../../ubnfc-front/packages/std-layout-1.0.0.json"),
            );
        }
        let ir = pipeline::compile(folder.join("main.ubnf"), &|p| fs::read_to_string(p))
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .ir;
        let executable = generate(&to_canonical_json(&ir), &folder, java.as_deref()).unwrap();
        let mut scenarios = Vec::new();
        let mut requests = Vec::new();
        let rows = group["cases"].as_array().unwrap();
        for mode in ["DIRECT", "TRIVIA_CACHE", "TOKENS_LAZY", "TOKENS_EAGER"] {
            for preserve in [true, false] {
                for (optimization, flags) in MODES
                    .into_iter()
                    .chain([("diagnostics-off", &[("diagnostics", false)][..])])
                {
                    for (row_index, row) in rows.iter().enumerate() {
                        let mut options = json!({"lexingMode":mode,"lexical":true,"scope":false,"lexemes":true,"preserveTrivia":preserve});
                        for (key, value) in flags {
                            options[key] = json!(value);
                        }
                        requests.push(json!({"id":requests.len(),"grammar":"Input","entry":null,"input":row["input"],"options":options,"observations":{}}));
                        scenarios.push((mode, preserve, optimization, row_index));
                    }
                }
            }
        }
        // 同じ生成 driver に全設定をまとめて送る。設定を跨ぐ session の独立性も比べる。
        let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
        assert_eq!(
            responses.len(),
            requests.len(),
            "{name}: 全要求への応答が必要"
        );
        let mut mode_responses = std::collections::BTreeMap::new();
        for ((mode, preserve, optimization, row_index), (_, response)) in
            scenarios.into_iter().zip(responses)
        {
            let row = &rows[row_index];
            let mut same = response.clone();
            same.as_object_mut().unwrap().remove("lexemes");
            same.as_object_mut().unwrap().remove("id");
            let key = (mode.starts_with("TOKENS_"), optimization, row_index);
            if let Some(first) = mode_responses.get(&key) {
                assert_eq!(&same, first, "{name}/{} {mode} {optimization} preserve={preserve}: 受理・AST・診断・captureが同じ",row["name"]);
            } else {
                mode_responses.insert(key, same);
            }
            let expected = if mode.starts_with("TOKENS_") && row["tokens"].is_object() {
                &row["tokens"]
            } else {
                row
            };
            assert_eq!(
                response["allConsumed"], expected["accepted"],
                "{name}/{} {mode}: {response}",
                row["name"]
            );
            if expected["accepted"] == true {
                assert_eq!(response["ast"], row["ast"], "{name}/{} {mode}", row["name"]);
            } else if expected["farthest"].is_number() {
                assert_eq!(
                    response["diagnostics"][0]["farthestOffset"], expected["farthest"],
                    "{name}/{} {mode}: {response}",
                    row["name"]
                );
            }
            if expected["accepted"] == true
                && row["captures"].is_array()
                && ["default", "memo-off"].contains(&optimization)
            {
                let captures: Vec<_> = response["captures"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| json!({"name":c["name"],"span":c["span"]}))
                    .collect();
                assert_eq!(
                    json!(captures),
                    row["captures"],
                    "{name}/{} {mode} {optimization}",
                    row["name"]
                );
            }
            let lexemes: Vec<_> = row["lexemes"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|part| preserve || matches!(part["kind"].as_str(), Some("token" | "error")))
                .cloned()
                .collect();
            assert_eq!(
                response["lexemes"],
                json!(lexemes),
                "{name}/{} {mode} {optimization} preserve={preserve}",
                row["name"]
            );
            assert_eq!(response["lexingSource"], row["input"]);
            if preserve {
                let restored: String = response["lexemes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p["text"].as_str().unwrap())
                    .collect();
                assert_eq!(restored, row["input"].as_str().unwrap());
            }
            for cursor in ["consumed", "matched"] {
                if let Some(want) = expected.get(cursor) {
                    assert_eq!(&response[cursor], want, "{name}/{} {mode}", row["name"]);
                }
            }
        }
    }
}

#[test]
fn token_stream_invalid_profiles_match_classic() {
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../fixtures/classic/token-stream/invalid.json"
    ))
    .unwrap();
    for case in cases {
        let error = compile(case["grammar"].as_str().unwrap())
            .expect_err("不正 profile は生成前に拒否する");
        assert!(
            error["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d["code"] == case["code"]),
            "{}: {error}",
            case["name"]
        );
    }
}

#[test]
fn token_stream_import_does_not_change_plain_entry_diagnostics() {
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    let mut baseline = None;
    for (name, setting) in [("plain", ""), ("profile", "@tokenStream: enabled")] {
        let folder = scratch.0.join(name);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("main.ubnf"), "grammar Input { @import lib from 'lib.ubnf' @ubnf: v2 @root @mapping(Value) Root ::= 'a'; }").unwrap();
        fs::write(
            folder.join("lib.ubnf"),
            format!("grammar Library {{ @ubnf: v2 {setting} Value ::= 'x'; }}"),
        )
        .unwrap();
        let ir = pipeline::compile(folder.join("main.ubnf"), &|p| fs::read_to_string(p))
            .unwrap()
            .ir;
        let executable = generate(&to_canonical_json(&ir), &folder, java.as_deref()).unwrap();
        let requests = [
            json!({"id":0,"grammar":"Input","entry":null,"input":"ab","options":{"lexical":true,"scope":false},"observations":{}}),
        ];
        let result = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
        let diagnostics = result[&0]["diagnostics"].clone();
        if let Some(expected) = &baseline {
            assert_eq!(expected, &diagnostics);
        } else {
            baseline = Some(diagnostics);
        }
    }
}

/// tinyexpression #249: 実 P4 文法（`pkg:std/layout` の `SPACES_AND_COMMENTS` と lexical module）を
/// `TINYEXPRESSION_DIR`（`scripts/external-pins.env` の pin）から読み、
/// `src/test/resources/p4-layout/actual-p4.json` の 14 入力（空白・TAB・LF・CRLF・行／block comment・
/// 未閉鎖 comment・文字列・Java fence・import・宣言）の全入力の受理と、prefix の受理・消費位置・照合位置を、
/// この構成の backend の生成 parser の全モードで比べる。期待値は tinyexpression #250 が Classic の
/// Java 生成 parser（旧 javaStyle と新 layout の両方）で確かめた独立の値で、ubnfc の観測ではない。
/// 同じ文法を旧 javaStyle の綴り（`@whitespace: javaStyle`・規則の `@interleave(profile=javaStyle)`、
/// package なし）に戻した文法とも、応答全体（AST の全 field・span、診断を含む）を比べる。
#[test]
fn tinyexpression_p4_layout_matches_classic() {
    let root = std::env::var_os("TINYEXPRESSION_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tinyexpression"),
        PathBuf::from,
    );
    assert!(
        root.is_dir(),
        "fixture がありません: {} (TINYEXPRESSION_DIR)",
        root.display()
    );
    let grammar = root.join("tools/tinyexpression-p4-lsp-vscode/grammar/tinyexpression-p4.ubnf");
    let cases: Vec<Value> = serde_json::from_slice(
        &fs::read(root.join("src/test/resources/p4-layout/actual-p4.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(cases.len(), 14, "tinyexpression の fixture 数");
    let layout = pipeline::compile(&grammar, &|path| fs::read_to_string(path))
        .unwrap_or_else(|error| panic!("P4: {error}"))
        .ir;
    // 旧 javaStyle の綴り（tinyexpression の scripts/prepare-ubnfc-layout.py が戻す形と同じ置換）。
    let source = fs::read_to_string(&grammar).unwrap();
    let legacy = source
        .replace("  @import layout from 'pkg:std/layout'\n", "")
        .replace(
            "@whitespace: layout.SPACES_AND_COMMENTS",
            "@whitespace: javaStyle",
        )
        .replace(
            "@whitespace(layout.SPACES_AND_COMMENTS)",
            "@interleave(profile=javaStyle)",
        );
    assert!(
        !legacy.contains("layout.")
            && legacy.matches("@interleave(profile=javaStyle)").count() == 3,
        "P4 の layout の綴りが想定と違います"
    );
    let legacy_path = grammar.with_file_name("tinyexpression-p4-legacy.ubnf");
    let legacy_ir = pipeline::compile(&legacy_path, &|path| {
        if path == legacy_path {
            Ok(legacy.clone())
        } else {
            fs::read_to_string(path)
        }
    })
    .unwrap_or_else(|error| panic!("P4 の旧 javaStyle 版: {error}"))
    .ir;
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let scratch = Scratch::new().unwrap();
    let run = |label: &str, ir: &GrammarIr| {
        let path = scratch.0.join(label);
        fs::create_dir(&path).unwrap();
        let executable = generate(&to_canonical_json(ir), &path, java.as_deref())
            .unwrap_or_else(|error| panic!("{label}: 生成: {error}"));
        let grammar = &ir
            .grammar_units
            .iter()
            .find(|u| u.id == ir.entry.grammar_id)
            .unwrap()
            .name;
        let mut requests = Vec::new();
        for case in &cases {
            for (_, flags) in MODES {
                let mut options = json!({"lexical": false, "scope": true});
                for (name, value) in flags {
                    options[name] = json!(value);
                }
                requests.push(json!({
                    "id": requests.len(), "grammar": grammar, "entry": case["entry"],
                    "input": case["input"], "options": options,
                }));
            }
        }
        let responses = runner::exchange(&executable.program, &executable.args, &requests)
            .unwrap_or_else(|error| panic!("{label}: 実行: {error}"));
        assert_eq!(responses.len(), requests.len(), "{label}: 応答数");
        responses
    };
    let actual = run("layout", &layout);
    let baseline = run("legacy", &legacy_ir);
    let mut mismatches = Vec::new();
    for (index, case) in cases.iter().enumerate() {
        let id = case["id"].as_str().unwrap();
        for (mode, (mode_name, _)) in MODES.iter().enumerate() {
            let response = &actual[&(index * MODES.len() + mode)];
            assert!(
                response.get("error").is_none(),
                "{id}/{mode_name}: {response}"
            );
            let observed = json!({
                "ok": response["allConsumed"],
                "prefix": [response["accepted"], response["consumed"], response["matched"]],
            });
            let expected = json!({"ok": case["ok"], "prefix": case["prefix"]});
            if observed != expected {
                mismatches.push(format!(
                    "{id}/{mode_name}: 期待 {expected} / 実際 {observed}"
                ));
            }
            if response != &baseline[&(index * MODES.len() + mode)] {
                mismatches.push(format!(
                    "{id}/{mode_name}: 旧 javaStyle 版と応答が違います\nlayout={response}\nlegacy={}",
                    baseline[&(index * MODES.len() + mode)]
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
