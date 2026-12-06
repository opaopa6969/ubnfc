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

fn compile(source: &str) -> Result<GrammarIr, Value> {
    compile_with(source, false).map(|compiled| compiled.ir)
}

fn compile_with(source: &str, strict: bool) -> Result<pipeline::Compiled, Value> {
    let result = pipeline::compile_with_strict(
        "/virtual/classic.ubnf",
        &|path| {
            if path == Path::new("/virtual/classic.ubnf") {
                Ok(source.to_owned())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "fixture に import がありません",
                ))
            }
        },
        strict,
    );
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
                .map(|e| issue(&e.code, &e.message, e.span.map(|span| cp_span(source, span))))
                .collect(),
        ),
        Err(PipelineError::Strict(issues)) => (
            "strict",
            issues
                .iter()
                .map(|e| issue(&e.code, &e.message, e.span.map(|span| cp_span(source, span))))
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
    if family == "simple-annotations" {
        return observe_simple(scratch, java, label, group);
    }
    if corpus.ends_with("/invalid.json")
        || corpus.ends_with("/invalid-cases.json")
        || corpus.ends_with("/invalid-bounds.json")
    {
        return observe_invalid(family, label, group);
    }
    let mut differences = Differences::new();
    let ir = match compile(source) {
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
    "", "n", "n+n", "n+n+n", "n+", "+n", "x", "ax", "by", "ay", "\u{1F600}", "n\r\n",
];

/// Classic の Simple 注釈（#715）の警告・strict・構文拒否と、注釈を除いた文法との生成物の同値性を比べる。
fn observe_simple(scratch: &Path, java: Option<&Path>, label: String, group: &Value) -> Differences {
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
    let compiled = compile_with(source, false)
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
    let strict = match compile_with(source, true) {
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
    if let Some([start, end]) = group.get("span").and_then(Value::as_array).map(Vec::as_slice) {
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
    for (name, source) in manifest["files"].as_object().unwrap() {
        let source_groups: Vec<Value> =
            serde_json::from_slice(&verify_source(&root, commit, name, source)).unwrap();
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
        let actual = compile(&source).expect_err(name);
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
        ]);
        let base = |path: &Path| {
            files
                .get(path)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, path.display().to_string()))
        };
        let entry = ubnfc_front::packages::virtual_path(Path::new("/virtual"), &format!("pkg:{id}"))
            .unwrap()
            .unwrap();
        let ir = pipeline::compile(&entry, &base)
            .unwrap_or_else(|error| panic!("{id}: {error}"))
            .ir;
        // lock の SHA-256 が pin と違えば読まない。
        let mut tampered = files.clone();
        let lock = tampered.get_mut(Path::new("/virtual/ubnf.lock.json")).unwrap();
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
                .map(|i| u8::from_str_radix(std::str::from_utf8(&hex[i..i + 2]).unwrap(), 16).unwrap())
                .collect();
            let input = String::from_utf8(bytes).unwrap();
            assert_eq!(input.chars().count().to_string(), row[4], "{id}/{}: CP 長", row[0]);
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
                assert!(response.get("error").is_none(), "{id}/{}: {response}", row[0]);
                assert_eq!(
                    response["allConsumed"],
                    json!(accepted),
                    "{id}/{} {mode_name}: {response}",
                    row[0]
                );
                if accepted {
                    assert_eq!(response["consumed"].to_string(), row[4], "{id}/{} {mode_name}", row[0]);
                }
            }
        }
    }
}

