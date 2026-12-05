use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

#[test]
fn generated_stdio_matches_shared_java_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/lsp/stdio.json")).unwrap();
    let base =
        PathBuf::from(std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "../../target".into()))
            .join(format!("lsp-test-{}", std::process::id()));
    let base = if base.is_absolute() {
        base
    } else {
        std::env::current_dir().unwrap().join(base)
    };
    fs::create_dir_all(&base).unwrap();
    let ir =
        ubnfc_front::ir::from_json(include_str!("../../../fixtures/lsp/parity.ir.json")).unwrap();
    let plain = ubnfc_rust::emit(&ir, &Default::default()).unwrap();
    let generated = ubnfc_rust::emit(
        &ir,
        &ubnfc_rust::EmitOptions {
            emit_lsp: true,
            ..Default::default()
        },
    )
    .unwrap();
    for (name, contents) in &plain.files {
        if name != "mod.rs" && name != "Cargo.toml" {
            assert_eq!(contents, &generated.files[name], "{name}");
        }
    }
    assert!(!plain.files.contains_key("lsp.rs"));
    generated.write_to(&base).unwrap();
    fs::create_dir_all(base.join("tests")).unwrap();
    fs::write(
        base.join("tests/wire.rs"),
        include_str!("support/lsp_assertions.rs"),
    )
    .unwrap();
    let tests = Command::new("cargo")
        .args(["test", "--offline"])
        .current_dir(&base)
        .env("CARGO_TARGET_DIR", base.join("target"))
        .output()
        .unwrap();
    assert!(
        tests.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&tests.stdout),
        String::from_utf8_lossy(&tests.stderr)
    );
    let build = Command::new("cargo")
        .args(["build", "--offline", "--bin", "lsp"])
        .current_dir(&base)
        .env("CARGO_TARGET_DIR", base.join("target"))
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut child = Command::new(base.join("target/debug/lsp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for row in fixture["exchanges"].as_array().unwrap() {
        let body = row["request"].to_string();
        write!(input,"Content-Length: {}\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n{}",body.len(),body).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let mut bytes = output.stdout.as_slice();
    let mut actual = Vec::new();
    while !bytes.is_empty() {
        let end = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let length = std::str::from_utf8(&bytes[..end])
            .unwrap()
            .strip_prefix("Content-Length: ")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        actual.push(serde_json::from_slice::<Value>(&bytes[end + 4..end + 4 + length]).unwrap());
        bytes = &bytes[end + 4 + length..];
    }
    let expected: Vec<_> = fixture["exchanges"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r["expected"].as_array().unwrap().iter().cloned())
        .collect();
    assert_eq!(actual, expected);
    fs::remove_dir_all(base).unwrap();
}
