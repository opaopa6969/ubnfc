//! Java direct / Recipe and Rust owned / arena against the same generated grammar and input.
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    process::Command,
};
use ubnfc_harness::runner::{Artifact, Backend, Runner, Scratch};
use ubnfc_rust::{emit, EmitOptions};

fn run(command: &mut Command) -> Vec<u8> {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}: {}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    output.stdout
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn ast_modes_expose_the_same_tree_and_forward_steps() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let fixtures = root.join("fixtures/ast-contract");
    let groups = read_json(&fixtures.join("cases.json"));
    for group in groups.as_array().unwrap() {
        let grammar = group["grammar"].as_str().unwrap();
        let ir_path = root.join(group["ir"].as_str().unwrap());
        let grammar_path = ir_path.with_extension("").with_extension("ubnf");
        if grammar_path.is_file() {
            let compiled =
                ubnfc_front::pipeline::compile(&grammar_path, &|path| fs::read_to_string(path))
                    .unwrap();
            assert_eq!(
                ubnfc_front::ir::to_canonical_json(&compiled.ir),
                fs::read_to_string(&ir_path).unwrap()
            );
        }
        let cases = group["cases"].as_array().unwrap();
        let requests: Vec<_> = cases
            .iter()
            .map(|case| {
                let input = match case["inputFile"].as_str() {
                    Some(path) => fs::read_to_string(root.join(path)).unwrap(),
                    None => case["input"].as_str().unwrap().to_owned(),
                };
                json!({"input": input, "entry": case["entry"]})
            })
            .collect();
        let scratch = Scratch::new().unwrap();
        let request_path = scratch.0.join("requests.json");
        fs::write(&request_path, json!(requests).to_string()).unwrap();
        let java = java_observations(grammar, &ir_path, &fixtures, &scratch, &request_path);
        let rust = rust_observations(grammar, &ir_path, &root, &fixtures, &scratch, &request_path);
        assert_eq!(java.len(), cases.len());
        assert_eq!(rust.len(), cases.len());
        for (i, ((j, r), expected)) in java.iter().zip(&rust).zip(cases).enumerate() {
            let label = format!("{grammar} case {i}");
            for field in ["ok", "consumed", "matched", "ast", "steps", "recoveries"] {
                assert_eq!(j[field], r[field], "{label} {field}");
            }
            let java_spans = j["valueSpans"].as_array().unwrap();
            let rust_spans = r["valueSpans"].as_array().unwrap();
            assert_eq!(
                java_spans.len(),
                rust_spans.len(),
                "{label} value span count"
            );
            for (a, b) in java_spans.iter().zip(rust_spans) {
                assert_eq!(a, b, "{label} value span");
            }
            let ast = match expected["astFile"].as_str() {
                Some(path) => read_json(&root.join(path)),
                None => expected["ast"].clone(),
            };
            assert_eq!(j["ast"], ast, "{label} golden");
            assert_eq!(j["ok"], expected["ok"], "{label} acceptance");
            assert_eq!(j["recoveries"], expected["recoveries"], "{label} recovery");
            if let Some(steps) = expected.get("steps") {
                assert_eq!(&j["steps"], steps, "{label} forward steps");
            }
            if let Some(spans) = expected.get("javaStringNodeSpans") {
                assert_eq!(
                    &j["javaStringNodeSpans"], spans,
                    "{label} legacy string span"
                );
            }
            if let Some(position) = expected.get("scannerValueSpan") {
                assert!(java_spans.contains(position), "{label} scanner value span");
            }
        }
    }
}

fn java_observations(
    grammar: &str,
    ir: &Path,
    fixtures: &Path,
    scratch: &Scratch,
    requests: &Path,
) -> Vec<Value> {
    let java = Runner {
        backend: Backend::Java,
        build_dir: scratch.0.join("java"),
    }
    .build(Artifact::FromIr {
        backend: Backend::Java,
        ir_path: ir.to_owned(),
    })
    .unwrap();
    let classes = &java.args[1];
    run(Command::new("javac")
        .args([
            "--release",
            "17",
            "-Xlint:all",
            "-Werror",
            "-encoding",
            "UTF-8",
            "-cp",
        ])
        .arg(classes)
        .arg("-d")
        .arg(classes)
        .arg(fixtures.join("AstProbe.java")));
    let bytes = run(Command::new(java.program)
        .arg("-cp")
        .arg(classes)
        .args(["target.contract.AstProbe", grammar])
        .arg(requests));
    serde_json::from_slice(&bytes).unwrap()
}

fn rust_observations(
    grammar: &str,
    ir: &Path,
    root: &Path,
    fixtures: &Path,
    scratch: &Scratch,
    requests: &Path,
) -> Vec<Value> {
    let dir = scratch.0.join("rust");
    let ir = ubnfc_front::ir::from_json(&fs::read_to_string(ir).unwrap()).unwrap();
    emit(
        &ir,
        &EmitOptions {
            emit_driver: false,
            ..Default::default()
        },
    )
    .unwrap()
    .write_to(&dir)
    .unwrap();
    fs::create_dir_all(dir.join("src/bin")).unwrap();
    fs::copy(
        fixtures.join("ast_probe.rs"),
        dir.join("src/bin/ast_probe.rs"),
    )
    .unwrap();
    fs::copy(
        root.join("scanners/rust/scanners.rs"),
        dir.join("scanners.rs"),
    )
    .unwrap();
    let mut manifest = OpenOptions::new()
        .append(true)
        .open(dir.join("Cargo.toml"))
        .unwrap();
    writeln!(
        manifest,
        "\n[[bin]]\nname = \"ast-probe\"\npath = \"src/bin/ast_probe.rs\""
    )
    .unwrap();
    if grammar == "TinyExpressionP4" {
        // Match the standalone P4 crate's scanner path and native stack budget.
        writeln!(
            manifest,
            "\n[profile.dev.package.ubnfc-generated]\nopt-level = 3"
        )
        .unwrap();
    }
    let bytes = run(Command::new(env!("CARGO"))
        .args([
            "run",
            "--offline",
            "--quiet",
            "--features",
            "json",
            "--bin",
            "ast-probe",
            "--",
            grammar,
        ])
        .arg(requests)
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", dir.join("target")));
    serde_json::from_slice(&bytes).unwrap()
}
