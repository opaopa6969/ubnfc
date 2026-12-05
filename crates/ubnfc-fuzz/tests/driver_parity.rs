//! 同じ IR と JSON Lines の要求列を二つの生成 driver に渡す。
use serde_json::Value;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use ubnfc_harness::runner::{Artifact, Backend, Executable, Runner, Scratch};

const REQUESTS: &str = include_str!("../../../fixtures/driver-parity/wire.jsonl");

fn build(backend: Backend, ir: &Path, scratch: &Scratch) -> Executable {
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
    .unwrap()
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
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let rows: Vec<_> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), requests.lines().count());
    rows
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
    for (index, expected) in expected.iter().enumerate() {
        let request = REQUESTS.lines().nth(index).unwrap();
        for (backend, response) in [("java", &java[index]), ("rust", &rust[index])] {
            for section in ["common", backend] {
                if let Some(fields) = expected[section].as_object() {
                    for (key, value) in fields {
                        assert_eq!(response.get(key), Some(value), "{backend} {request}: {key}");
                    }
                }
            }
            if let Some(keys) = expected["absent"].as_array() {
                for key in keys {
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
        assert!(rust[index].get("nativeFailure").is_none(), "{request}");
    }
}
