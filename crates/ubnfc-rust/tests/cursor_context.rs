//! #269: カーソルの位置で書いている規則と capture。共通 IR と期待値を Maven の CursorContextTest と共有する。
use std::{fs, path::Path, process::Command};
use ubnfc_front::ir::{from_json, to_canonical_json};
use ubnfc_rust::{emit, EmitOptions};

const PROBE: &str = r#"
#[path = "basic/mod.rs"] mod basic;
#[path = "refs/mod.rs"] mod refs;
macro_rules! check {
    ($parser:ident, $grammar:expr, $cases:expr) => {
        for (input, cursor, contexts) in $cases {
            let actual: Vec<String> = $parser::cursor_contexts(input, *cursor)
                .into_iter()
                .map(|c| c.capture.map_or(c.rule.to_owned(), |capture| format!("{}.{capture}", c.rule)))
                .collect();
            assert_eq!(actual, *contexts, "{input:?} @{cursor}");
            let entry = $parser::cursor_contexts_entry($grammar, None, input, *cursor, Default::default()).unwrap();
            assert_eq!(entry, $parser::cursor_contexts(input, *cursor), "{input:?} @{cursor}");
            // 文脈を頼まない解析は文脈を持たない。
            let plain = $parser::parse_with_options(input, $parser::ParseOptions { diagnostics: true, ..Default::default() });
            assert!(plain.diagnostics.iter().all(|d| d.expected_contexts.is_empty()), "{input:?}");
        }
    };
}
#[test]
fn contexts() {
    check!(basic, "CursorContext", BASIC);
    check!(refs, "CursorRefs", REFS);
}
"#;

#[test]
fn cursor_contexts_match_shared_java_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/cursor-context");
    let tmp = Command::new("mktemp")
        .args(["-d", "/tmp/ubnfc-cursor-context.XXXXXX"])
        .output()
        .unwrap();
    assert!(tmp.status.success());
    let dir = std::path::PathBuf::from(String::from_utf8(tmp.stdout).unwrap().trim());
    let mut lib = PROBE.to_owned();
    let cases: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("cases.json")).unwrap()).unwrap();
    for group in cases.as_array().unwrap() {
        let name = group["grammar"].as_str().unwrap();
        let text = fs::read_to_string(root.join(format!("{name}.ir.json"))).unwrap();
        let source = root.join(format!("{name}.ubnf"));
        let compiled = ubnfc_front::pipeline::compile(&source, &|p| fs::read_to_string(p)).unwrap();
        assert_eq!(to_canonical_json(&compiled.ir).trim(), text.trim());
        let options = EmitOptions {
            emit_driver: false,
            ..Default::default()
        };
        emit(&from_json(&text).unwrap(), &options)
            .unwrap()
            .write_to(dir.join("src").join(name))
            .unwrap();
        let rows: Vec<_> = group["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let contexts: Vec<_> = row["contexts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| t.as_str().unwrap())
                    .collect();
                format!(
                    "({:?}, {}, &{contexts:?})",
                    row["input"].as_str().unwrap(),
                    row["cursor"]
                )
            })
            .collect();
        lib.push_str(&format!(
            "const {}: &[(&str, usize, &[&str])] = &[{}];\n",
            name.to_uppercase(),
            rows.join(",")
        ));
    }
    fs::write(dir.join("src/lib.rs"), lib).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname=\"cursor-context\"\nversion=\"0.0.0\"\nedition=\"2021\"\n",
    )
    .unwrap();
    let result = Command::new(env!("CARGO"))
        .args(["test", "--offline"])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    fs::remove_dir_all(dir).unwrap();
}
