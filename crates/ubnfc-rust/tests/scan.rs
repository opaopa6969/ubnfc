//! D-072: `plan.scans` が front で何を証明し、Rust backend がそれをどう畳むか。
//!
//! 実行時の同値（走査 on / off で観測が一致すること）は差分ファジングの
//! in-backend A/B と、Java と共通の JSON 境界 fixture でも検証する。
use serde_json::{json, Value};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::process::Command;
use ubnfc_front::ir::{GrammarIr, ScanPlanKind};
use ubnfc_front::pipeline::compile;
use ubnfc_harness::runner::{Artifact, Backend, Runner, Scratch};

fn ir(body: &str) -> GrammarIr {
    let text = format!(
        "grammar Scan {{
            @ubnf: 2
            @package: org.example.scan
            @whitespace: none
            token DIGIT = DIGIT
            token SAFE = NEGATION('\"')
            {body}
        }}"
    );
    compile("scan.ubnf", &|_| Ok(text.clone()))
        .expect("compile")
        .ir
}

fn source(ir: &GrammarIr) -> String {
    ubnfc_rust::emit(
        ir,
        &ubnfc_rust::EmitOptions {
            emit_driver: false,
            ..Default::default()
        },
    )
    .expect("emit")
    .files["parser.rs"]
        .clone()
}

#[test]
fn a_character_class_repetition_carries_a_complete_bulk_table_and_one_tight_loop() {
    let ir = ir("@root Root ::= '\"' { DIGIT } '\"' ;");
    let scans = &ir.plan.scans;
    let class = scans
        .iter()
        .find(|s| s.kind == ScanPlanKind::CharClassRepetition)
        .expect("反復の一括走査表");
    // `[0-9]` の bitset（U+0030..U+0039）。ASCII だけなので区間側は空。
    assert_eq!(class.class.as_ref().unwrap().ascii_low, 0x03ff << 48);
    assert_eq!(class.class.as_ref().unwrap().ascii_high, 0);
    assert!(class.class.as_ref().unwrap().ranges.is_empty());
    // 候補が全部クラスなので、表の外の文字では本体が必ず失敗する。
    assert!(class.class.as_ref().unwrap().complete);
    assert!(scans.iter().any(|s| s.root), "走査関数の起点がある");
    let source = source(&ir);
    assert!(
        source.contains(
            "if self.options.scan && !DIAG && !self.options.lexical && !self.options.occurrences && !out.state.invert {"
        ),
        "走査は options.scan / fast mode / 出現表なし / 非 invert のときだけ"
    );
    assert!(source.contains("fn s"), "走査関数を生成する");
    assert!(
        source.contains("u64::from_le_bytes(chunk.try_into().expect(\"8 bytes\"))")
            == cfg!(feature = "swar"),
        "SWAR は feature を指定した生成器だけが出力する"
    );
    assert_eq!(
        source.contains("p-ascii_start==2"),
        cfg!(feature = "swar"),
        "SWAR の word 判定は ASCII 2 byte の消費後に限る"
    );
    // 表が完全なので、走査が止まった位置で本体を呼び直さない。
    assert!(
        !source.contains("let Some(n)=self.s"),
        "完全な表では本体を呼ばない"
    );
}

#[test]
fn an_ordered_choice_of_classes_and_a_longer_alternative_keeps_the_general_path_after_the_run() {
    // `{ Escape | SAFE }` は JSON の文字列本体と同じ形。表は SAFE から
    // Escape の先頭文字 `\` を除いた集合で、表が尽きたら本体を 1 度呼ぶ。
    let ir = ir("@root Root ::= { Escape | SAFE } ; Escape ::= '\\\\' SAFE ;");
    let class = ir
        .plan
        .scans
        .iter()
        .find(|s| s.kind == ScanPlanKind::CharClassRepetition)
        .expect("一括走査表");
    let table = class.class.as_ref().unwrap();
    assert!(!table.complete, "Escape は 1 文字のクラスではない");
    // `"`（0x22）は SAFE の除外、`\`（0x5c）は Escape の先頭文字なので表に無い。
    assert_eq!((table.ascii_low >> 0x22) & 1, 0);
    assert_eq!((table.ascii_high >> (0x5c - 64)) & 1, 0);
    assert_eq!((table.ascii_high >> (0x5d - 64)) & 1, 1);
    assert!(
        source(&ir).contains("let Some(n)=self.s"),
        "表の外は本体へ落とす"
    );
}

#[test]
fn a_capture_inside_the_repetition_keeps_the_reference_path() {
    let ir = ir("@root @mapping(Root, params=[text]) Root ::= { DIGIT @text } ;");
    assert!(
        ir.plan.scans.is_empty(),
        "capture site を含む領域は畳まない"
    );
    assert!(!source(&ir).contains("self.options.scan"));
}

#[test]
fn implicit_trivia_inside_the_repetition_keeps_the_reference_path() {
    let java_style = |body: &str| {
        let text = format!(
            "grammar Scan {{
                @ubnf: 2
                @package: org.example.scan
                @whitespace: javaStyle
                token DIGIT = DIGIT
                {body}
            }}"
        );
        compile("scan.ubnf", &|_| Ok(text.clone()))
            .expect("compile")
            .ir
    };
    // 本体が 2 要素の列なので、周回の中に区切りの読み飛ばしが入る。
    assert!(
        java_style("@root Root ::= { DIGIT DIGIT } ;")
            .plan
            .scans
            .is_empty(),
        "trivia 挿入の境界を持つ式は走査で再生できない"
    );
    // 本体が 1 つの終端なら周回の中に境界は無く（挿入は外側の列の境界に付く）、
    // 暗黙 trivia のある文法でも反復そのものは畳める。
    assert!(!java_style("@root Root ::= { DIGIT } ;")
        .plan
        .scans
        .is_empty());
}

#[test]
fn a_single_terminal_without_a_repetition_is_not_worth_a_scan() {
    let ir = ir("@root Root ::= DIGIT DIGIT ;");
    assert!(ir.plan.scans.is_empty(), "反復の無い領域は回数が減らない");
}

#[test]
fn a_terminal_only_sequence_of_optionals_and_repetitions_becomes_one_scan() {
    // JSON の `Number ::= [ '-' ] Int [ Frac ] [ Exp ]` と同じ形。
    let ir = ir("@root Root ::= [ '-' ] Int [ Frac ] ; Int ::= DIGIT { DIGIT } ; Frac ::= '.' DIGIT { DIGIT } ;");
    let root = ir
        .plan
        .scans
        .iter()
        .find(|s| s.root && s.kind == ScanPlanKind::TerminalSequence)
        .expect("終端だけの列は 1 本の走査");
    assert_eq!(
        root.rule_ids,
        vec!["Scan::Frac".to_owned(), "Scan::Int".to_owned()],
        "走査が畳み込む規則を記録する"
    );
}

#[test]
fn generated_driver_matches_shared_swar_boundaries() {
    let ir = serde_json::from_str(include_str!("../../../ir/examples/json-v2.ir.json")).unwrap();
    let generated = ubnfc_rust::emit(&ir, &Default::default()).unwrap();
    assert_eq!(
        generated.files["parser.rs"].contains("u64::from_le_bytes(chunk"),
        cfg!(feature = "swar"),
        "JSON の走査経路を生成時の feature で切り替える"
    );
    let scratch = Scratch::new().unwrap();
    let sources = scratch.0.join("sources");
    generated.write_to(&sources).unwrap();
    let driver = Runner {
        backend: Backend::Rust,
        build_dir: scratch.0.join("build"),
    }
    .build(Artifact::Prebuilt { dir: sources })
    .unwrap();

    let fixture: Value =
        serde_json::from_str(include_str!("../../../fixtures/driver-parity/swar.json")).unwrap();
    let mut cases = Vec::new();
    for length in fixture["lengths"].as_array().unwrap() {
        let head = "a".repeat(length.as_u64().unwrap() as usize);
        for separator in fixture["separators"].as_array().unwrap() {
            let separator = separator.as_str().unwrap();
            for tail in fixture["tailLengths"].as_array().unwrap() {
                let text = format!(
                    "{head}{separator}{}",
                    "z".repeat(tail.as_u64().unwrap() as usize)
                );
                let input = format!("\"{text}\"");
                let span = json!([0, input.chars().count()]);
                let ast = json!({"type":"JsonDocument", "span":span, "fields":{"value":{
                    "type":"StringNode", "span":span, "fields":{"text":text}
                }}});
                cases.push((input, ast, json!([])));
            }
        }
    }
    for case in fixture["invalid"].as_array().unwrap() {
        let diagnostic = &fixture["diagnostics"][case["diagnostic"].as_str().unwrap()];
        let diagnostics = json!([{
            "kind":"syntax", "origin":"Mapper.diagnose",
            "offset":case["offset"], "farthestOffset":case["offset"],
            "farthestExpected":diagnostic["farthestExpected"],
            // D-112: 主候補の内部名と規則経路は Rust の公開投影。
            "expected":diagnostic["rustExpected"], "rulePath":diagnostic["rustRulePath"],
            "deepestRule":diagnostic["rustRulePath"].as_array().unwrap().last().unwrap()
        }]);
        cases.push((
            case["input"].as_str().unwrap().to_owned(),
            Value::Null,
            diagnostics,
        ));
    }

    let requests = scratch.0.join("requests.jsonl");
    let mut writer = BufWriter::new(File::create(&requests).unwrap());
    for (id, (input, _, _)) in cases.iter().enumerate() {
        for scan in [false, true] {
            let request = json!({
                "id":id, "grammar":"Json", "entry":null, "input":input,
                "options":{"lexical":false, "scope":false, "scan":scan},
            });
            writeln!(writer, "{request}").unwrap();
        }
    }
    writer.flush().unwrap();
    let output = Command::new(driver.program)
        .args(driver.args)
        .stdin(File::open(requests).unwrap())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let rows: Vec<Value> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 2 * cases.len());
    for (id, ((input, ast, diagnostics), pair)) in
        cases.iter().zip(rows.chunks_exact(2)).enumerate()
    {
        let row = &pair[0];
        assert_eq!(row, &pair[1], "{input:?}: options.scan off/on");
        assert!(row.get("error").is_none(), "{input:?}: {row}");
        assert_eq!(row["id"], id, "{input:?}");
        let accepted = !ast.is_null();
        let consumed = if accepted { input.chars().count() } else { 0 };
        for key in ["accepted", "allConsumed"] {
            assert_eq!(row[key], accepted, "{input:?}: {key}");
        }
        for key in ["consumed", "matched", "fullConsumed", "fullMatched"] {
            assert_eq!(row[key], consumed, "{input:?}: {key}");
        }
        assert_eq!(&row["ast"], ast, "{input:?}");
        assert_eq!(&row["diagnostics"], diagnostics, "{input:?}");
    }
}
