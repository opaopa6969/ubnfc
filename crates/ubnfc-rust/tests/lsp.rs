use serde_json::Value;
use std::{
    fs,
    io::{BufRead, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn generate(name: &str, ir: &str, extension: bool) -> PathBuf {
    generate_with(name, ir, extension, &[])
}
/// `declaration_contexts` は Java の `--declaration-context` と同じ指定（#276）。
fn generate_with(
    name: &str,
    ir: &str,
    extension: bool,
    declaration_contexts: &[String],
) -> PathBuf {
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
            declaration_contexts: declaration_contexts.to_vec(),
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
    if name == "robust" || name == "locale" || name.starts_with("unclosed") {
        // 解析器の内部エラーと長い解析は、ふつうの文法では起こせないので、解析の入口に仕掛けを足す（#280）。
        // 解析の量を数える仕掛け（#294）は、環境変数 UBNFC_PARSE_LOG があるときだけ動く。
        let module = fs::read_to_string(base.join("mod.rs")).unwrap();
        let export =
            "pub use parser::{parse,parse_with_options,parse_with_scanner,parse_entry_with_options};";
        assert_eq!(module.matches(export).count(), 1);
        let faults = if name.starts_with("unclosed") {
            ""
        } else {
            "    assert!(!text.contains(\"BOOM\"), \"試験\");\n\
    if text.contains(\"SLOW\") { std::thread::sleep(std::time::Duration::from_millis(1500)); }\n"
        };
        fs::write(
            base.join("mod.rs"),
            module.replace(
                export,
                &format!(
                    "pub use parser::{{parse,parse_with_scanner,parse_entry_with_options}};\n\
pub fn parse_with_options(text: &str, options: ParseOptions) -> ParseResult {{\n\
    if let Some(log) = std::env::var_os(\"UBNFC_PARSE_LOG\") {{\n\
        use std::io::Write;\n\
        let mut file = std::fs::OpenOptions::new().append(true).open(log).unwrap();\n\
        writeln!(file, \"{{}}\", text.chars().count()).unwrap();\n\
    }}\n\
{faults}    parser::parse_with_options(text, options)\n}}"
                ),
            ),
        )
        .unwrap();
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
    // 応答を受けてから次を送る。変更の診断は、次の変更が続けて届くと送られない（#280）。
    let mut output = std::io::BufReader::new(child.stdout.take().unwrap());
    let (sender, actual) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Some(message) = read(&mut output) {
            if sender.send(message).is_err() {
                return;
            }
        }
    });
    for row in rows.as_array().unwrap() {
        let body = row["request"].to_string();
        write!(input,"Content-Length: {}\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n{}",body.len(),body).unwrap();
        for expected in row["expected"].as_array().unwrap() {
            let mut value = actual
                .recv_timeout(std::time::Duration::from_secs(60))
                .unwrap_or_else(|error| panic!("応答不足（{error}）: {}", row["request"]));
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
    drop(input);
    assert!(child.wait().unwrap().success());
    assert!(actual.recv().is_err(), "余分な応答");
}
/// 1 フレームを読む。出力が終わっていれば None。
fn read(output: &mut impl BufRead) -> Option<Value> {
    let mut header = String::new();
    if output.read_line(&mut header).unwrap() == 0 {
        return None;
    }
    let length = header
        .strip_prefix("Content-Length: ")
        .unwrap()
        .trim_end()
        .parse()
        .unwrap();
    output.read_line(&mut header).unwrap();
    assert!(header.ends_with("\r\n\r\n"));
    let mut body = vec![0; length];
    output.read_exact(&mut body).unwrap();
    Some(serde_json::from_slice(&body).unwrap())
}
/// Java と共通の台本 scripts/check-lsp-robust.py（#280）。
fn robust(script: &[&str], server: &[&str]) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new("python3")
        .arg("-B")
        .arg(root.join("scripts/check-lsp-robust.py"))
        .args(script)
        .arg("--")
        .args(server)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{script:?}\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    print!("{}", String::from_utf8_lossy(&output.stdout));
}
/// 生成 LSP の診断の堅さ（#280）: 改行と BOM の位置、確かめられない文書、変更が続くあいだの待ち、誤り 2 万件の時間。
#[test]
fn robust_diagnostics_match_shared_java_fixture() {
    let base = generate(
        "robust",
        include_str!("../../../fixtures/lsp/robust.ir.json"),
        false,
    );
    let server = base.join("target/debug/lsp");
    let server = server.to_str().unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/lsp/robust.json");
    robust(&["fixture", fixture.to_str().unwrap()], &[server]);
    robust(&["typing"], &[server]);
    robust(&["many", "use a#;"], &[server]);
    fs::remove_dir_all(base).unwrap();
}
/// 成功する前半が無いか遠い文書で、前半探しの解析の量が文書の長さに比例する（#294）。Java と共通の台本。
/// JSON（入口に EOF がある）の閉じていない配列と、入口に EOF の無い文法の、遠い前半。
#[test]
fn unclosed_documents_parse_linearly() {
    let json = generate(
        "unclosed-json",
        include_str!("../../../ir/examples/json-v2.ir.json"),
        false,
    );
    let server = json.join("target/debug/lsp");
    robust(
        &["unclosed", "[", "1,", "none"],
        &[server.to_str().unwrap()],
    );
    let robust_base = generate(
        "unclosed-robust",
        include_str!("../../../fixtures/lsp/robust.ir.json"),
        false,
    );
    let server = robust_base.join("target/debug/lsp");
    robust(
        &["unclosed", "use", " \n", "none"],
        &[server.to_str().unwrap()],
    );
    robust(
        &["unclosed", "let a; use b; use", " \n", "14"],
        &[server.to_str().unwrap()],
    );
    fs::remove_dir_all(json).unwrap();
    fs::remove_dir_all(robust_base).unwrap();
}
/// 文の言語（#272）: `initialize` の `locale` で、同じ入力の診断・hover・補完を日本語か英語で返す。
#[test]
fn locale_matches_shared_java_fixture() {
    let base = generate(
        "locale",
        include_str!("../../../fixtures/lsp/locale.ir.json"),
        false,
    );
    let server = base.join("target/debug/lsp");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/lsp/locale.json");
    robust(
        &["fixture", fixture.to_str().unwrap()],
        &[server.to_str().unwrap()],
    );
    fs::remove_dir_all(base).unwrap();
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
        if name == "recovery-sync" {
            let server = base.join("target/debug/lsp");
            robust(&["many", "😀;"], &[server.to_str().unwrap()]);
        }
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

/// #284: 補完の候補は、カーソル下の語の始まりに書けるものだけ。回復と COMMIT のある文法。
#[test]
fn completion_matches_java() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["completion-sync", "completion-auto", "completion-commit"] {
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

/// #276: 宣言の種別（`--declaration-context`）を付けた stax で、同名フィールドの定義の候補と、型位置・本体位置・
/// `.` の後の補完を Java と同じ fixture で比べる。
#[test]
fn declaration_contexts_match_shared_java_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture: Value = serde_json::from_str(
        &fs::read_to_string(root.join("fixtures/lsp/declaration-context.json")).unwrap(),
    )
    .unwrap();
    // 開く文書は examples/stax の fixture と同じ本文（VS Code の台本と同じ入力）。
    for (i, source) in fixture["sources"].as_array().unwrap().iter().enumerate() {
        assert_eq!(
            fixture["exchanges"][i + 1]["request"]["params"]["textDocument"]["text"],
            fs::read_to_string(root.join(source.as_str().unwrap())).unwrap()
        );
    }
    let contexts: Vec<String> = fixture["declarationContexts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    // VS Code の stax と同じ指定（Java の build-lsp.sh と Rust の build-rust-vscode-servers.sh が読む一覧）。
    let listed: Vec<String> =
        fs::read_to_string(root.join("examples/stax/lsp/declaration-contexts.txt"))
            .unwrap()
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned)
            .collect();
    assert_eq!(contexts, listed);
    let base = generate_with(
        "declaration-context",
        &fs::read_to_string(root.join(fixture["ir"].as_str().unwrap())).unwrap(),
        false,
        &contexts,
    );
    exchange(&base.join("target/debug/lsp"), &[], &fixture["exchanges"]);
    fs::remove_dir_all(base).unwrap();
}

/// #276: 指定の検証は Java の `LspEmitter.declarationContext` と同じ条件。指定がなければ生成物は従来のまま。
#[test]
fn declaration_contexts_are_validated_and_optional() {
    let ir = ubnfc_front::ir::from_json(include_str!("../../../ir/examples/stax.ir.json")).unwrap();
    let emit = |contexts: &[&str], emit_lsp: bool| {
        ubnfc_rust::emit(
            &ir,
            &ubnfc_rust::EmitOptions {
                emit_lsp,
                declaration_contexts: contexts.iter().map(|c| c.to_string()).collect(),
                ..Default::default()
            },
        )
    };
    let plain = emit(&[], true).unwrap();
    assert_eq!(
        plain.files["lsp_navigation.rs"],
        include_str!("../templates/lsp_navigation.rs")
    );
    assert!(!plain.files["editor_support.rs"].contains("fn declaration_contexts"));
    let classified = emit(&["StructDef=type,word", "Stax::FieldDecl=field"], true).unwrap();
    let support = &classified.files["editor_support.rs"];
    assert!(
        support.contains("\"Stax::StructDef\" => &[\"type\", \"word\"],"),
        "{support}"
    );
    assert!(
        support.contains("\"Stax::FieldDecl\" => true,"),
        "{support}"
    );
    assert!(classified.files["lsp_navigation.rs"].contains("fn completion_contexts("));
    for (name, contents) in &plain.files {
        if name != "lsp_navigation.rs" && name != "editor_support.rs" {
            assert_eq!(contents, &classified.files[name], "{name}");
        }
    }
    for (contexts, message) in [
        (
            &["WordRef=word"][..],
            "宣言規則ではありません: Stax::WordRef",
        ),
        (&["WordDef=unknown"], "catalog に無い context です: unknown"),
        (&["WordDef=word,"], "catalog に無い context です: "),
        (
            &["StructDef=type", "StructDef=word"],
            "宣言 context の重複: Stax::StructDef",
        ),
        (&["StructDef"], "Rule=context[,context]"),
        (&["StructDef= "], "Rule=context[,context]"),
        (&["StructDef=type=word"], "Rule=context[,context]"),
    ] {
        let error = emit(contexts, true).unwrap_err().to_string();
        assert!(error.contains(message), "{contexts:?}: {error}");
    }
    assert!(emit(&["WordDef=word"], false)
        .unwrap_err()
        .to_string()
        .contains("emit_lsp"));
}

/// #275: 1 つの文書を範囲ごとに別の文法で読む（`RegionServer`）。examples/multi-grammar の外枠 Sheet と子 Items・Calc を
/// 共通部分 1 組（#270 の `support_module`）で 1 つの crate に入れ、Java の応答で埋めた fixtures/lsp/regions.json に比べる。
#[test]
fn regions_match_shared_java_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let example = root.join("examples/multi-grammar");
    let base =
        PathBuf::from(std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "../../target".into()))
            .join(format!("lsp-regions-{}", std::process::id()));
    let base = if base.is_absolute() {
        base
    } else {
        std::env::current_dir().unwrap().join(base)
    };
    let src = base.join("src");
    fs::create_dir_all(&src).unwrap();
    ubnfc_rust::write_support(src.join("ubnfc_support")).unwrap();
    for grammar in ["sheet", "items", "calc"] {
        let ir = ubnfc_front::ir::from_json(
            &fs::read_to_string(example.join(format!("{grammar}.ir.json"))).unwrap(),
        )
        .unwrap();
        let generated = ubnfc_rust::emit(
            &ir,
            &ubnfc_rust::EmitOptions {
                emit_lsp: true,
                support_module: Some("crate::ubnfc_support".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(generated.files.contains_key("lsp_regions.rs"));
        generated.write_to(src.join(grammar)).unwrap();
    }
    fs::copy(example.join("rust/main.rs"), src.join("main.rs")).unwrap();
    // 決まった応答を返す子（生成した文法では出しにくい経路の試験）。Java の ScriptedRegions と同じ決まり。
    fs::create_dir_all(src.join("bin")).unwrap();
    fs::write(
        src.join("bin/scripted.rs"),
        include_str!("support/lsp_regions_scripted.rs"),
    )
    .unwrap();
    fs::write(
        base.join("Cargo.toml"),
        "[package]\nname = \"regions-host\"\nversion = \"0.0.0\"\nedition = \"2021\"\nautobins = false\n[workspace]\n\
[features]\nscanners = []\njson = []\n[[bin]]\nname = \"regions\"\npath = \"src/main.rs\"\n\
[[bin]]\nname = \"scripted\"\npath = \"src/bin/scripted.rs\"\n",
    )
    .unwrap();
    let cargo = |args: &[&str]| {
        let output = Command::new(env!("CARGO"))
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
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    cargo(&["build", "--offline", "--quiet"]);
    // 生成した振り分け（lsp_regions.rs）と例の main に、コンパイラと clippy の警告が無い。
    let warnings = cargo(&["clippy", "--offline", "--message-format=short"]);
    for line in warnings.lines() {
        assert!(
            !line.contains("lsp_regions.rs")
                && !line.contains("src/main.rs")
                && !line.contains("scripted.rs"),
            "{line}"
        );
    }
    let fixture: Value =
        serde_json::from_str(&fs::read_to_string(root.join("fixtures/lsp/regions.json")).unwrap())
            .unwrap();
    for session in fixture["sessions"].as_array().unwrap() {
        exchange(
            &base.join("target/debug/regions"),
            &[session["provider"].as_str().unwrap()],
            &session["exchanges"],
        );
    }
    regions_isolated(&fixture);
    let scripted = root.join("fixtures/lsp/regions-scripted.json");
    let fixture: Value = serde_json::from_str(&fs::read_to_string(&scripted).unwrap()).unwrap();
    exchange(
        &base.join("target/debug/scripted"),
        &[scripted.to_str().unwrap()],
        &fixture["exchanges"],
    );
    let server = base.join("target/debug/scripted");
    let scripted = scripted.to_str().unwrap();
    robust(
        &["regions", scripted],
        &[server.to_str().unwrap(), scripted],
    );
    fs::remove_dir_all(base).unwrap();
}

/// 区画の口の効き目（Java の `RegionServerTest.isolated` と同じ）: sections では、書きかけの行の外の診断が、
/// 書きかけの前の診断を 1 行ずらしたものと同じ。plain では、書きかけの行より下の誤りが巻き込まれて消える。
fn regions_isolated(fixture: &Value) {
    let line = fixture["isolatedLine"].as_u64().unwrap();
    let notes = |provider: &str| -> std::collections::BTreeMap<String, Vec<Value>> {
        let session = fixture["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["provider"] == provider)
            .unwrap();
        session["exchanges"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|row| {
                Some((
                    row["note"].as_str()?.to_owned(),
                    row["expected"][0]["params"]["diagnostics"]
                        .as_array()
                        .unwrap()
                        .clone(),
                ))
            })
            .collect()
    };
    fn shift(value: &mut Value, line: u64) {
        match value {
            Value::Array(items) => items.iter_mut().for_each(|item| shift(item, line)),
            Value::Object(object) => {
                if object.contains_key("character") {
                    if let Some(n) = object.get("line").and_then(Value::as_u64) {
                        if n >= line {
                            object.insert("line".into(), (n + 1).into());
                        }
                    }
                }
                object.values_mut().for_each(|item| shift(item, line));
            }
            _ => {}
        }
    }
    let start = |d: &Value| d["range"]["start"]["line"].as_u64().unwrap();
    let sections = notes("sections");
    let (inside, outside): (Vec<_>, Vec<_>) = sections["after"]
        .iter()
        .cloned()
        .partition(|d| start(d) == line);
    assert!(!inside.is_empty(), "書きかけの行に誤りが出ていない");
    let mut shifted = Value::Array(sections["before"].clone());
    shift(&mut shifted, line);
    assert!(!sections["before"].is_empty(), "比べる誤りが無い");
    assert_eq!(
        shifted,
        Value::Array(outside),
        "書きかけの行がほかの区画の誤りを変えた"
    );
    let plain = notes("plain");
    let mut shifted = Value::Array(plain["before"].clone());
    shift(&mut shifted, line);
    for diagnostic in shifted.as_array().unwrap() {
        assert!(!plain["after"].contains(diagnostic), "{diagnostic}");
    }
}
