use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn generate(root: &Path, name: &str, fixture: &Value) -> PathBuf {
    let target = PathBuf::from(
        std::env::var_os("CARGO_TARGET_DIR")
            .unwrap_or_else(|| root.join("target").into_os_string()),
    );
    let work = target.join(format!("dap-{name}-{}", std::process::id()));
    fs::create_dir_all(&work).unwrap();
    let work = work.canonicalize().unwrap();
    let ir_path = root.join(fixture["ir"].as_str().unwrap());
    let ir = ubnfc_front::ir::from_json(&fs::read_to_string(&ir_path).unwrap()).unwrap();
    let plain = ubnfc_rust::emit(&ir, &Default::default()).unwrap();
    let lsp = ubnfc_rust::emit(
        &ir,
        &ubnfc_rust::EmitOptions {
            emit_lsp: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!plain.files.contains_key("dap.rs"));
    assert!(!lsp.files.contains_key("dap.rs"));
    let output = Command::new(env!("CARGO_BIN_EXE_ubnfc-rust"))
        .arg("--ir")
        .arg(ir_path)
        .arg("--out")
        .arg(&work)
        .arg("--emit-dap")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for generated in [&plain, &lsp] {
        for (name, contents) in &generated.files {
            if name != "mod.rs" && name != "Cargo.toml" {
                assert_eq!(
                    contents,
                    &fs::read_to_string(work.join(name)).unwrap(),
                    "{name}"
                );
            }
        }
    }
    if fixture["scanner"] == "p4" {
        assert!(Command::new("python3")
            .arg(root.join("scripts/prepare-p4-rust-server.py"))
            .arg(&work)
            .status()
            .unwrap()
            .success());
    }
    let mut build = Command::new(env!("CARGO"));
    build.args(["build", "--offline", "--bin", "dap"]);
    if fixture.get("provider").is_some() {
        build.args(["--bin", "dap_test"]);
        fs::copy(
            root.join("fixtures/dap/providers/stage5_bridge.rs"),
            work.join("src/bin/dap_test.rs"),
        )
        .unwrap();
        let mut manifest = fs::OpenOptions::new()
            .append(true)
            .open(work.join("Cargo.toml"))
            .unwrap();
        writeln!(
            manifest,
            "\n[[bin]]\nname = \"dap_test\"\npath = \"src/bin/dap_test.rs\""
        )
        .unwrap();
    }
    let output = build
        .current_dir(&work)
        .env("CARGO_TARGET_DIR", work.join("target"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    work
}

fn exchange(binary: &Path, bridge: Option<&str>, program: &str, requests: &Value) -> Vec<Value> {
    let quoted_path = serde_json::to_string(program).unwrap();
    let escaped_path = &quoted_path[1..quoted_path.len() - 1];
    let mut child = Command::new(binary)
        .args(bridge)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let output = std::thread::scope(|scope| {
        scope.spawn(move || {
            for (index, request) in requests.as_array().unwrap().iter().enumerate() {
                let body = json!({
                    "seq": index + 1, "type": "request", "command": request[0], "arguments": request[1],
                }).to_string().replace("<program>", escaped_path);
                write!(input, "Content-Length: {}\r\n\r\n{}", body.len(), body).unwrap();
            }
        });
        child.wait_with_output().unwrap()
    });
    assert!(output.status.success());
    let mut bytes = output.stdout.as_slice();
    let mut messages = Vec::new();
    while !bytes.is_empty() {
        let header_end = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let length: usize = std::str::from_utf8(&bytes[..header_end])
            .unwrap()
            .strip_prefix("Content-Length: ")
            .unwrap()
            .parse()
            .unwrap();
        let body_start = header_end + 4;
        let body = std::str::from_utf8(&bytes[body_start..body_start + length]).unwrap();
        messages.push(serde_json::from_str(&body.replace(escaped_path, "<program>")).unwrap());
        bytes = &bytes[body_start + length..];
    }
    messages
}

fn run(name: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let fixture: Value = serde_json::from_str(
        &fs::read_to_string(root.join(format!("fixtures/dap/{name}.json"))).unwrap(),
    )
    .unwrap();
    let work = generate(&root, name, &fixture);
    for session in fixture["sessions"].as_array().unwrap() {
        let program = if let Some(input) = session["input"].as_str() {
            root.join(input).canonicalize().unwrap()
        } else {
            let path = work.join(format!("{}.demo", session["name"].as_str().unwrap()));
            fs::write(&path, session["text"].as_str().unwrap()).unwrap();
            path
        };
        let bridge = session["bridge"].as_str();
        let bin = if bridge.is_some() { "dap_test" } else { "dap" };
        let messages = exchange(
            &work.join("target/debug").join(bin),
            bridge,
            program.to_str().unwrap(),
            &session["requests"],
        );
        let expected = session["expected"].as_array().unwrap();
        assert_eq!(messages.len(), expected.len(), "{}", session["name"]);
        for (actual, expected) in messages.iter().zip(expected) {
            assert_eq!(
                actual, expected,
                "{} 応答 {}",
                session["name"], expected["seq"]
            );
        }
    }
    fs::remove_dir_all(work).unwrap();
}

#[test]
fn generated_dap_forward_matches_java() {
    run("forward");
}

#[test]
fn generated_dap_breakpoints_match_java() {
    run("breakpoints");
}

#[test]
fn generated_dap_variables_match_java() {
    run("variables");
}

#[test]
fn generated_ubnf_dap_variables_match_java() {
    run("variables-ubnf");
}

#[test]
fn generated_dap_logpoints_match_java() {
    run("logpoints");
}

#[test]
fn generated_dap_reverse_execution_matches_java() {
    run("reverse");
}

#[test]
fn vscode_p4_dap_matches_shared_java_fixture() {
    run("vscode-p4");
}

#[test]
fn generated_dap_locale_matches_java() {
    run("locale");
}
