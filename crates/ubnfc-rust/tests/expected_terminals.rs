//! #266: 書ける終端。共通 IR と期待値を Maven の ExpectedTerminalsTest と共有する。
use std::{fs, path::Path, process::Command};
use ubnfc_front::ir::{from_json, to_canonical_json};
use ubnfc_rust::{emit, EmitOptions};

const PROBE: &str = r#"
#[path = "basic/mod.rs"] mod basic;
#[path = "nested/mod.rs"] mod nested;
macro_rules! check {
    ($parser:ident, $cases:expr) => {
        for (input, farthest, terminals) in $cases {
            let options = $parser::ParseOptions { diagnostics: true, ..Default::default() };
            let wanted = $parser::ParseOptions { expected_terminals: true, ..options };
            let plain = $parser::parse_with_options(input, options);
            let mut asked = $parser::parse_with_options(input, wanted);
            {
                let d = asked.diagnostics.first().or(asked.hints.first()).expect("diagnostic");
                assert_eq!((d.farthest_cp, d.expected_terminals.as_slice()), (*farthest, *terminals), "{input:?}");
            }
            // 失敗した解析は、診断を頼まなくても値を持つ。
            let failed = $parser::parse_with_options(input, $parser::ParseOptions { diagnostics: false, ..wanted });
            assert_eq!(failed.diagnostics, asked.diagnostics, "{input:?}");
            // ほかの値は、頼んでも変わらない。
            for d in asked.diagnostics.iter_mut().chain(&mut asked.hints) { d.expected_terminals.clear(); d.expected_contexts.clear(); }
            assert_eq!(plain.diagnostics, asked.diagnostics, "{input:?}");
            assert_eq!(plain.hints, asked.hints, "{input:?}");
            assert_eq!((plain.ok, plain.consumed_cp, plain.ast), (asked.ok, asked.consumed_cp, asked.ast), "{input:?}");
        }
    };
}
#[test]
fn terminals() {
    check!(basic, BASIC);
    check!(nested, NESTED);
}
"#;

#[test]
fn writable_terminals_match_shared_java_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/expected-terminals");
    let tmp = Command::new("mktemp")
        .args(["-d", "/tmp/ubnfc-expected-terminals.XXXXXX"])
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
                let terminals: Vec<_> = row["terminals"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| t.as_str().unwrap())
                    .collect();
                format!(
                    "({:?}, {}, &{terminals:?})",
                    row["input"].as_str().unwrap(),
                    row["farthest"]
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
        "[package]\nname=\"expected-terminals\"\nversion=\"0.0.0\"\nedition=\"2021\"\n",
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
