use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};
fn check(name: &str, ir: &str, fixture: &str, extensions: bool) {
    let base =
        PathBuf::from(std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "../../target".into()))
            .join(format!("editor-{name}-{}", std::process::id()));
    let base = if base.is_absolute() {
        base
    } else {
        std::env::current_dir().unwrap().join(base)
    };
    let ir = ubnfc_front::ir::from_json(ir).unwrap();
    let plain = ubnfc_rust::emit(&ir, &Default::default()).unwrap();
    let generated = ubnfc_rust::emit(
        &ir,
        &ubnfc_rust::EmitOptions {
            emit_editor: true,
            emit_lsp: extensions,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!plain.files.contains_key("editor.rs"));
    assert!(!plain.files.contains_key("editor_abi.rs"));
    for (name, contents) in &plain.files {
        if name != "mod.rs" && name != "Cargo.toml" {
            assert_eq!(contents, &generated.files[name], "既定の生成物 {name}");
        }
    }
    assert_eq!(
        plain,
        ubnfc_rust::emit(
            &ir,
            &ubnfc_rust::EmitOptions {
                emit_editor: false,
                ..Default::default()
            }
        )
        .unwrap()
    );
    generated.write_to(&base).unwrap();
    fs::write(
        base.join("probe.rs"),
        include_str!("support/editor_probe.rs"),
    )
    .unwrap();
    let mut manifest = fs::OpenOptions::new()
        .append(true)
        .open(base.join("Cargo.toml"))
        .unwrap();
    writeln!(manifest, "\n[[bin]]\nname=\"probe\"\npath=\"probe.rs\"").unwrap();
    if extensions {
        fs::create_dir_all(base.join("tests")).unwrap();
        fs::write(
            base.join("tests/editor.rs"),
            include_str!("support/editor_assertions.rs"),
        )
        .unwrap();
    }
    for args in [
        &["test", "--offline"][..],
        &["build", "--offline", "--bin", "probe"][..],
    ] {
        let out = Command::new("cargo")
            .args(args)
            .current_dir(&base)
            .env("CARGO_TARGET_DIR", base.join("target"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let rows: Value = serde_json::from_str(fixture).unwrap();
    let mut child = Command::new(base.join("target/debug/probe"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for row in rows.as_array().unwrap() {
        writeln!(input, "{}", row["request"]).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let actual: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(actual.len(), rows.as_array().unwrap().len());
    for (row, actual) in rows.as_array().unwrap().iter().zip(actual) {
        assert_eq!(actual, row["expected"], "{}", row["request"]);
    }
    fs::remove_dir_all(base).unwrap();
}
#[test]
fn stax_editor_golden() {
    check(
        "stax",
        include_str!("../../../ir/examples/stax.ir.json"),
        include_str!("../../../fixtures/editor/stax.json"),
        true,
    );
}

#[test]
fn recovery_auto() {
    check(
        "auto",
        include_str!("../../../ubnfc-java/src/test/resources/ir/m3/recovery-auto.ir.json"),
        include_str!("../../../fixtures/editor/recovery-auto.json"),
        false,
    );
}

#[test]
fn recovery_sync() {
    check(
        "sync",
        include_str!("../../../ubnfc-java/src/test/resources/ir/m3/recovery-sync.ir.json"),
        include_str!("../../../fixtures/editor/recovery-sync.json"),
        false,
    );
}

#[test]
fn recovery_skip() {
    check(
        "skip",
        include_str!("../../../ubnfc-java/src/test/resources/ir/m3/recovery-skip.ir.json"),
        include_str!("../../../fixtures/editor/recovery-skip.json"),
        false,
    );
}

#[test]
fn line_endings() {
    check(
        "line-endings",
        include_str!("../../../fixtures/editor/line-endings.ir.json"),
        include_str!("../../../fixtures/editor/line-endings.json"),
        false,
    );
}
