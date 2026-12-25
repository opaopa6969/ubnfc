//! #270: `support_module` で、複数の文法の共通部分（`rt`）を 1 組にする。
//! 共通部分は文法によらず同じ bytes で、版の印（`UBNFC_SUPPORT_FINGERPRINT`）を持つ。別の版の共通部分と混ざったら、
//! 生成時（`write_support` が違う bytes を見つける）とコンパイル時（各文法の `mod.rs` の照合）に分かる誤りにする。
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use ubnfc_front::ir::{from_json, GrammarIr};
use ubnfc_rust::{emit, support, support_fingerprint, write_support, EmitError, EmitOptions};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let o = Command::new("mktemp")
            .arg("-d")
            .arg(std::env::temp_dir().join("ubnfc-support.XXXXXX"))
            .output()
            .unwrap();
        assert!(o.status.success());
        Self(PathBuf::from(String::from_utf8(o.stdout).unwrap().trim()))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            fs::remove_dir_all(&self.0).unwrap();
        } else {
            eprintln!("generated fixture retained: {}", self.0.display());
        }
    }
}
fn tiny() -> GrammarIr {
    from_json(include_str!("../../../ir/examples/tinycalc.ir.json")).unwrap()
}
fn json() -> GrammarIr {
    from_json(include_str!("../../../ir/examples/json-v2.ir.json")).unwrap()
}
fn shared(path: &str) -> EmitOptions {
    EmitOptions {
        support_module: Some(path.to_owned()),
        ..EmitOptions::default()
    }
}
fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push((
                    path.strip_prefix(root).unwrap().display().to_string(),
                    fs::read(&path).unwrap(),
                ));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn support_has_rt_and_a_version_mark() {
    let files = support().files;
    let names: Vec<_> = files.keys().cloned().collect();
    assert_eq!(
        names,
        [
            "mod.rs",
            "rt/cursor.rs",
            "rt/diag.rs",
            "rt/input.rs",
            "rt/lexcache.rs",
            "rt/memo.rs",
            "rt/mod.rs",
            "rt/scope.rs"
        ]
    );
    let fingerprint = support_fingerprint();
    assert_eq!(fingerprint.len(), 16);
    assert!(files["mod.rs"].contains(&format!(
        "pub const UBNFC_SUPPORT_FINGERPRINT: &str = \"{fingerprint}\";"
    )));
    assert_eq!(support(), support(), "決定的");
    // 共通部分の rt は、文法ごとの出力の rt と同じ bytes。
    let plain = emit(&tiny(), &EmitOptions::default()).unwrap().files;
    for (name, text) in files.iter().filter(|(name, _)| name.starts_with("rt/")) {
        assert_eq!(Some(text), plain.get(name), "{name}");
    }
}

#[test]
fn shared_output_differs_only_in_the_root_module() {
    for ir in [tiny(), json()] {
        let plain = emit(&ir, &EmitOptions::default()).unwrap().files;
        let with = emit(&ir, &shared("crate::ubnfc_support")).unwrap().files;
        for name in plain.keys() {
            let dropped =
                name.starts_with("rt/") || name == "Cargo.toml" || name.starts_with("src/bin/");
            assert_eq!(with.contains_key(name), !dropped, "{name}");
            if !dropped && name != "mod.rs" {
                assert_eq!(
                    plain[name], with[name],
                    "{name}: パーサーの本体は変わらない"
                );
            }
        }
        assert_eq!(
            with.len(),
            plain
                .keys()
                .filter(|n| !n.starts_with("rt/")
                    && *n != "Cargo.toml"
                    && !n.starts_with("src/bin/"))
                .count()
        );
        let root = &with["mod.rs"];
        assert!(
            root.contains("pub use crate::ubnfc_support::rt;\n"),
            "{root}"
        );
        assert!(!root.contains("pub mod rt;"), "{root}");
        assert!(
            root.contains(&format!("\"{}\".as_bytes()", support_fingerprint())),
            "{root}"
        );
        let start = root.find("pub use crate::ubnfc_support::rt;\n").unwrap();
        let end = root.find("    true\n}\n").unwrap() + "    true\n}\n".len();
        assert_eq!(
            plain["mod.rs"],
            root.replacen(&root[start..end], "pub mod rt;\n", 1),
            "root の違いは rt の宣言と照合だけ"
        );
    }
}

#[test]
fn without_the_option_nothing_changes() {
    let plain = emit(&tiny(), &EmitOptions::default()).unwrap().files;
    assert_eq!(
        plain,
        emit(
            &tiny(),
            &EmitOptions {
                support_module: None,
                ..EmitOptions::default()
            }
        )
        .unwrap()
        .files
    );
    assert!(plain.contains_key("rt/cursor.rs") && plain.contains_key("Cargo.toml"));
    assert!(plain
        .values()
        .all(|text| !text.contains("UBNFC_SUPPORT_FINGERPRINT")));
}

#[test]
fn support_module_path_is_validated() {
    for path in [
        "crate::ubnfc_support",
        "super::shared",
        "crate::a::b_1",
        "ubnfc_support",
    ] {
        assert!(emit(&tiny(), &shared(path)).is_ok(), "{path}");
    }
    for path in [
        "",
        "crate::",
        "crate::fn",
        "a::crate",
        "1a",
        "a b",
        "crate::a-b",
        "_",
    ] {
        assert!(
            matches!(
                emit(&tiny(), &shared(path)),
                Err(EmitError::InvalidOption(_))
            ),
            "{path}"
        );
    }
}

#[test]
fn write_support_is_idempotent_and_refuses_another_version() {
    let temp = Temp::new();
    let dir = temp.0.join("ubnfc_support");
    write_support(&dir).unwrap();
    let first = tree(&dir);
    assert_eq!(first.len(), support().files.len());
    write_support(&dir).unwrap();
    assert_eq!(tree(&dir), first, "2 回目以降の生成で変わらない");

    // 別の版の ubnfc が出した共通部分を真似る: 中身の 1 ファイルと版の印が違う。
    let fingerprint = support_fingerprint();
    let memo = dir.join("rt/memo.rs");
    fs::write(
        &memo,
        fs::read_to_string(&memo).unwrap() + "// older ubnfc\n",
    )
    .unwrap();
    let root = dir.join("mod.rs");
    fs::write(
        &root,
        fs::read_to_string(&root)
            .unwrap()
            .replace(&fingerprint, "0123456789abcdef"),
    )
    .unwrap();
    let before = tree(&dir);
    let error = write_support(&dir).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    let message = error.to_string();
    assert!(
        message.contains("0123456789abcdef") && message.contains(&fingerprint),
        "{message}"
    );
    assert!(message.contains("生成し直してください"), "{message}");
    assert_eq!(tree(&dir), before, "何も書かない");
}

/// 2 つの文法を共通部分 1 組で 1 つの crate に入れてコンパイルし、文法ごとの rt を持つ従来の出力と同じ結果を返す。
/// 版の印を書き換えた共通部分では、コンパイルが分かる誤りで止まる。
#[test]
fn two_grammars_compile_against_one_support_and_parse_like_before() {
    let temp = Temp::new();
    let src = temp.0.join("src");
    write_support(src.join("ubnfc_support")).unwrap();
    for (name, ir) in [("tiny", tiny()), ("json", json())] {
        emit(&ir, &shared("crate::ubnfc_support"))
            .unwrap()
            .write_to(src.join(name))
            .unwrap();
        emit(
            &ir,
            &EmitOptions {
                emit_driver: false,
                ..EmitOptions::default()
            },
        )
        .unwrap()
        .write_to(src.join(format!("{name}_alone")))
        .unwrap();
    }
    fs::remove_file(src.join("tiny_alone/Cargo.toml")).unwrap();
    fs::remove_file(src.join("json_alone/Cargo.toml")).unwrap();
    assert_eq!(
        tree(&src)
            .iter()
            .filter(|(name, _)| name.ends_with("cursor.rs"))
            .count(),
        3,
        "共通部分 1 組と、比べるための従来の出力 2 つ"
    );
    let tiny_inputs: Vec<String> = serde_json::from_str::<Vec<serde_json::Value>>(include_str!(
        "../../../ubnfc-java/src/test/resources/golden/tinycalc.json"
    ))
    .unwrap()
    .into_iter()
    .map(|row| row["input"].as_str().unwrap().to_owned())
    .collect();
    assert!(!tiny_inputs.is_empty());
    let json_inputs = [
        "{\"a\":[1,2,{\"b\":null}],\"c\":\"x\"}",
        "[1, 2",
        "",
        "true",
        "{\"a\":}",
        "[1e3, -0.5, \"\\u00e9\"]",
    ];
    fs::write(
        temp.0.join("Cargo.toml"),
        "[package]\nname = \"support-host\"\nversion = \"0.0.0\"\nedition = \"2021\"\nautobins = false\n[workspace]\n\
[features]\nscanners = []\njson = []\n[[bin]]\nname = \"compare\"\npath = \"src/main.rs\"\n",
    )
    .unwrap();
    fs::write(
        src.join("main.rs"),
        format!(
            "#![allow(dead_code, unused_imports)]\nmod ubnfc_support;\nmod tiny;\nmod json;\nmod tiny_alone;\nmod json_alone;\n\
fn main() {{\n\
    let mut n = 0;\n\
    for input in {tiny_inputs:?} {{\n\
        assert_eq!(format!(\"{{:?}}\", tiny::parse(input)), format!(\"{{:?}}\", tiny_alone::parse(input)), \"tiny {{input:?}}\");\n\
        n += 1;\n\
    }}\n\
    for input in {json_inputs:?} {{\n\
        assert_eq!(format!(\"{{:?}}\", json::parse(input)), format!(\"{{:?}}\", json_alone::parse(input)), \"json {{input:?}}\");\n\
        n += 1;\n\
    }}\n\
    println!(\"compared {{n}}\");\n\
}}\n"
        ),
    )
    .unwrap();
    let cargo = |args: &[&str]| {
        Command::new(env!("CARGO"))
            .args(args)
            .arg("--offline")
            .current_dir(&temp.0)
            .env("CARGO_TARGET_DIR", temp.0.join("target"))
            .output()
            .unwrap()
    };
    let run = cargo(&["run", "--quiet"]);
    assert!(
        run.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        format!("compared {}", tiny_inputs.len() + json_inputs.len())
    );

    let root = src.join("ubnfc_support/mod.rs");
    fs::write(
        &root,
        fs::read_to_string(&root)
            .unwrap()
            .replace(&support_fingerprint(), "0123456789abcdef"),
    )
    .unwrap();
    let build = cargo(&["build", "--quiet"]);
    assert!(!build.status.success());
    let stderr = String::from_utf8_lossy(&build.stderr);
    assert!(
        stderr.contains("ubnfc の共通部分の版が合いません"),
        "{stderr}"
    );
    assert!(stderr.contains(&support_fingerprint()), "{stderr}");
}
