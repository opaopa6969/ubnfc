//! 共通 IR と期待値を Maven の ExternParityTest と共有する。
use std::{fs, process::Command};
use ubnfc_front::ir::{from_json, to_canonical_json};
use ubnfc_rust::{emit, EmitOptions};

#[test]
fn shared_scanner_observations_and_retry() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = root.join("fixtures/driver-parity/extern.ubnf");
    let compiled = ubnfc_front::pipeline::compile(&source, &|p| fs::read_to_string(p)).unwrap();
    let text = include_str!("../../../fixtures/driver-parity/extern.ir.json");
    assert_eq!(to_canonical_json(&compiled.ir).trim(), text.trim());
    let ir = from_json(text).unwrap();
    let output = emit(
        &ir,
        &EmitOptions {
            emit_driver: false,
            ..Default::default()
        },
    )
    .unwrap();
    let tmp = Command::new("mktemp")
        .args(["-d", "/tmp/ubnfc-extern-parity.XXXXXX"])
        .output()
        .unwrap();
    assert!(tmp.status.success());
    let dir = std::path::PathBuf::from(String::from_utf8(tmp.stdout).unwrap().trim());
    output.write_to(dir.join("src")).unwrap();
    fs::write(dir.join("Cargo.toml"), "[package]\nname=\"extern-parity\"\nversion=\"0.0.0\"\nedition=\"2021\"\n[features]\njson=[]\n[dev-dependencies]\nserde_json=\"1\"\n").unwrap();
    let mut lib = fs::read_to_string(dir.join("src/mod.rs")).unwrap();
    lib.push_str(include_str!("support/extern_parity_assertions.rs"));
    fs::write(dir.join("src/lib.rs"), lib).unwrap();
    fs::write(
        dir.join("cases.json"),
        include_str!("../../../fixtures/driver-parity/extern.json"),
    )
    .unwrap();
    let result = Command::new(env!("CARGO"))
        .args(["test", "--offline"])
        .current_dir(&dir)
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
