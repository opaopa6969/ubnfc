use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn generate(name: &str, ir: &str, extension: bool) -> PathBuf {
    let base =
        PathBuf::from(std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "../../target".into()))
            .join(format!("lsp-{name}-{}", std::process::id()));
    let base = if base.is_absolute() {
        base
    } else {
        std::env::current_dir().unwrap().join(base)
    };
    fs::create_dir_all(&base).unwrap();
    let ir = ubnfc_front::ir::from_json(ir).unwrap();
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
    if name == "vscode-p4" {
        assert!(Command::new("python3")
            .arg(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../scripts/prepare-p4-rust-server.py")
            )
            .arg(&base)
            .status()
            .unwrap()
            .success());
    }
    fs::create_dir_all(base.join("tests")).unwrap();
    fs::write(
        base.join("tests/wire.rs"),
        include_str!("support/lsp_assertions.rs"),
    )
    .unwrap();
    if name == "semantic" {
        // 補完の候補を全位置で確かめる試験は、生成 crate の解析器を使う。
        fs::write(
            base.join("tests/semantic.rs"),
            include_str!("support/lsp_semantic_assertions.rs"),
        )
        .unwrap();
        fs::write(
            base.join("tests/semantic.json"),
            include_str!("../../../fixtures/lsp/semantic.json"),
        )
        .unwrap();
    }
    if extension {
        fs::write(
            base.join("src/bin/extensions.rs"),
            match name {
                "quickfix" => include_str!("support/lsp_quickfix_server.rs"),
                "semantic" => include_str!("support/lsp_semantic_server.rs"),
                _ => include_str!("support/lsp_extension_server.rs"),
            },
        )
        .unwrap();
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(base.join("Cargo.toml"))
            .unwrap();
        writeln!(
            file,
            "\n[[bin]]\nname = \"extensions\"\npath = \"src/bin/extensions.rs\""
        )
        .unwrap();
    }
    for args in [
        &["test", "--offline"][..],
        &["build", "--offline", "--bins"][..],
    ] {
        let output = Command::new("cargo")
            .args(args)
            .current_dir(&base)
            .env("CARGO_TARGET_DIR", base.join("target"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    base
}
fn exchange(binary: &Path, args: &[&str], rows: &Value) {
    let mut child = Command::new(binary)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for row in rows.as_array().unwrap() {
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
    let mut actual = actual.into_iter();
    for row in rows.as_array().unwrap() {
        for expected in row["expected"].as_array().unwrap() {
            let mut value = actual.next().expect("応答不足");
            if row["request"]["method"] == "initialize" {
                value["result"]["capabilities"]
                    .as_object_mut()
                    .unwrap()
                    .retain(|key, _| {
                        expected["result"]["capabilities"].get(key).is_some()
                            || row["capabilityKeys"].as_array().is_some_and(|keys| {
                                keys.iter().any(|k| k.as_str() == Some(key.as_str()))
                            })
                            || matches!(
                                key.as_str(),
                                "signatureHelpProvider"
                                    | "documentFormattingProvider"
                                    | "codeActionProvider"
                            )
                    });
            }
            if row["projection"] == "uri" {
                value["params"]
                    .as_object_mut()
                    .unwrap()
                    .remove("diagnostics");
            }
            assert_eq!(
                &value, expected,
                "要求={} provider={args:?}",
                row["request"]
            );
        }
    }
    assert!(actual.next().is_none(), "余分な応答");
}
#[test]
fn generated_stdio_matches_shared_java_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/lsp/stdio.json")).unwrap();
    let base = generate(
        "stdio",
        include_str!("../../../fixtures/lsp/parity.ir.json"),
        false,
    );
    exchange(&base.join("target/debug/lsp"), &[], &fixture["exchanges"]);
    let rejected = Command::new(base.join("target/debug/lsp"))
        .args(["--validator", "/unused-front"])
        .output()
        .unwrap();
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    fs::remove_dir_all(base).unwrap();
}
#[test]
fn injected_extensions_match_shared_java_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/lsp/extensions.json")).unwrap();
    let base = generate(
        "extensions",
        include_str!("../../../fixtures/lsp/extensions.ir.json"),
        true,
    );
    for session in fixture["sessions"].as_array().unwrap() {
        exchange(
            &base.join("target/debug/extensions"),
            &[session["provider"].as_str().unwrap()],
            &session["exchanges"],
        );
    }
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn navigation_matches_java() {
    for name in ["navigation-scope", "navigation-lexical"] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/lsp");
        let fixture: Value =
            serde_json::from_str(&fs::read_to_string(root.join(format!("{name}.json"))).unwrap())
                .unwrap();
        let base = generate(
            name,
            &fs::read_to_string(root.join(format!("{name}.ir.json"))).unwrap(),
            false,
        );
        exchange(&base.join("target/debug/lsp"), &[], &fixture["exchanges"]);
        fs::remove_dir_all(base).unwrap();
    }
}

#[test]
fn diagnostics_match_shared_java_fixtures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in [
        "diagnostics",
        "line-diagnostics",
        "expected-terminals",
        "capture-docs",
        "recovery-auto",
        "recovery-sync",
        "recovery-skip",
    ] {
        let fixture: Value = serde_json::from_str(
            &fs::read_to_string(root.join(format!("fixtures/lsp/{name}.json"))).unwrap(),
        )
        .unwrap();
        let ir = fs::read_to_string(root.join(fixture["ir"].as_str().unwrap())).unwrap();
        let base = generate(name, &ir, false);
        exchange(&base.join("target/debug/lsp"), &[], &fixture["exchanges"]);
        fs::remove_dir_all(base).unwrap();
    }
}

#[test]
fn presentation_matches_java() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["presentation", "presentation-empty"] {
        let fixture: Value = serde_json::from_str(
            &fs::read_to_string(root.join(format!("fixtures/lsp/{name}.json"))).unwrap(),
        )
        .unwrap();
        let ir = fs::read_to_string(root.join(fixture["ir"].as_str().unwrap())).unwrap();
        let base = generate(name, &ir, false);
        exchange(&base.join("target/debug/lsp"), &[], &fixture["exchanges"]);
        fs::remove_dir_all(base).unwrap();
    }
}

#[test]
fn quickfix_matches_shared_java_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/lsp/quickfix.json")).unwrap();
    let base = generate(
        "quickfix",
        include_str!("../../../fixtures/lsp/extensions.ir.json"),
        true,
    );
    for session in fixture["sessions"].as_array().unwrap() {
        exchange(
            &base.join("target/debug/extensions"),
            &[session["provider"].as_str().unwrap()],
            &session["exchanges"],
        );
    }
    fs::remove_dir_all(base).unwrap();
}

/// 意味の診断・補完の候補・hover・意味の直し方の口（#268）。provider は Java の TestSemantic と同じ規則。
#[test]
fn semantic_hooks_match_shared_java_fixture() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/lsp/semantic.json")).unwrap();
    let base = generate(
        "semantic",
        include_str!("../../../fixtures/lsp/semantic.ir.json"),
        true,
    );
    for session in fixture["sessions"].as_array().unwrap() {
        exchange(
            &base.join("target/debug/extensions"),
            &[session["provider"].as_str().unwrap()],
            &session["exchanges"],
        );
    }
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn catalog_matches_shared_java_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let base = generate(
        "catalog",
        include_str!("../../../fixtures/lsp/catalog.ir.json"),
        false,
    );
    let output = Command::new("python3")
        .arg(root.join("scripts/check-lsp-validation.py"))
        .arg("--fixture")
        .arg(root.join("fixtures/lsp/catalog.json"))
        .args(["--backend", "rust", "--"])
        .arg(base.join("target/debug/lsp"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn validation_matches_shared_java_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let base = generate(
        "validation",
        include_str!("../../../ir/fixtures/unlaxer-dsl__grammar__ubnf.ubnf.ir.json"),
        false,
    );
    let build = Command::new("cargo")
        .args(["build", "--bin", "ubnfc", "--message-format=json"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let front = String::from_utf8(build.stdout)
        .unwrap()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find_map(|value| {
            if value["target"]["name"] == "ubnfc" {
                value["executable"].as_str().map(str::to_owned)
            } else {
                None
            }
        })
        .unwrap();
    let output = Command::new("python3")
        .arg(root.join("scripts/check-lsp-validation.py"))
        .arg("--fixture")
        .arg(root.join("fixtures/lsp/validation.json"))
        .args(["--front", &front, "--backend", "rust", "--"])
        .arg(base.join("target/debug/lsp"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn language_matches_java() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in [
        "language-doc",
        "language-ubnf",
        "language-p4",
        "language-scope",
    ] {
        let fixture: Value = serde_json::from_str(
            &fs::read_to_string(root.join(format!("fixtures/lsp/{name}.json"))).unwrap(),
        )
        .unwrap();
        let ir = fs::read_to_string(root.join(fixture["ir"].as_str().unwrap())).unwrap();
        let base = generate(name, &ir, false);
        exchange(&base.join("target/debug/lsp"), &[], &fixture["exchanges"]);
        fs::remove_dir_all(base).unwrap();
    }
}

#[test]
fn vscode_examples_match_shared_java_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["vscode-p4", "vscode-ubnf", "vscode-stax"] {
        let fixture: Value = serde_json::from_str(
            &fs::read_to_string(root.join(format!("fixtures/lsp/{name}.json"))).unwrap(),
        )
        .unwrap();
        assert_eq!(
            fixture["exchanges"][2]["request"]["params"]["textDocument"]["text"],
            fs::read_to_string(root.join(fixture["source"].as_str().unwrap())).unwrap()
        );
        let base = generate(
            name,
            &fs::read_to_string(root.join(fixture["ir"].as_str().unwrap())).unwrap(),
            false,
        );
        // 実機のクライアントは TransportKind.stdio で --stdio を足して起動する。
        exchange(
            &base.join("target/debug/lsp"),
            &["--stdio"],
            &fixture["exchanges"],
        );
        fs::remove_dir_all(base).unwrap();
    }
}
