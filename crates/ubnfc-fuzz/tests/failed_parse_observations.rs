//! 全入力解析が失敗した（または回復した）ときの**観測**を両バックエンドで突き合わせる。
//!
//! issue #236（D-158）の回帰試験。差分 fuzzing の A-7（失敗した解析の prefix の出現を Rust だけが
//! `captures` に返す）と A-6 の残り（引用符の token・`EMPTY` の最遠候補）を、文法と入力を固定して
//! 確かめる。比較は `observe::differences`（campaign と同じ）。
//!
//! 前提ツールは `campaign.rs` と同じ（`javac` / `java` / mvn 済みの ubnfc-java / `ubnfc-rust`）。

use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;
use ubnfc_fuzz::engine::Engine;
use ubnfc_fuzz::model::{Atom, Body, Element, Grammar, Rule, Token};
use ubnfc_fuzz::observe::differences;
use ubnfc_harness::runner::Backend;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn scratch() -> Scratch {
    let output = Command::new("mktemp").arg("-d").output().unwrap();
    assert!(output.status.success());
    Scratch(PathBuf::from(
        String::from_utf8(output.stdout).unwrap().trim(),
    ))
}

fn token(name: &str, declaration: &str) -> Token {
    Token {
        name: name.into(),
        declaration: declaration.into(),
        samples: Vec::new(),
        feature: "failedParse",
    }
}
fn reference(name: &str) -> Atom {
    Atom::Ref(name.into())
}
fn optional(literal: &str) -> Element {
    Element::new(Atom::Optional(Body::single(vec![Element::new(
        Atom::Literal(literal.into()),
    )])))
}
fn grammar(name: &str, tokens: Vec<Token>, mut rules: Vec<Rule>, root: Vec<Element>) -> Grammar {
    rules.push(Rule::plain(
        vec!["@root".into(), "@mapping(Top, params=[head])".into()],
        "Root".into(),
        Body::single(root),
    ));
    Grammar {
        name: name.into(),
        settings: vec!["@package: fuzz.generated".into()],
        templates: Vec::new(),
        tokens,
        rules,
        import: None,
        features: Default::default(),
    }
}

/// 両 backend の応答が一致することを確かめ、Java の応答（Rust と同じ）を返す。
fn agreed(engine: &mut Engine, grammar: &Grammar, inputs: &[&str]) -> Vec<Value> {
    let built = engine
        .prepare(grammar)
        .unwrap_or_else(|d| panic!("{}: {} {}", grammar.name, d.code, d.message));
    let inputs: Vec<String> = inputs.iter().map(|s| (*s).to_owned()).collect();
    let java = engine.run(&built, Backend::Java, &inputs);
    let rust = engine.run(&built, Backend::Rust, &inputs);
    for (index, input) in inputs.iter().enumerate() {
        let mut found = differences(&java[index], &rust[index]);
        // 回復領域を値に持つ field の AST は D-018 の `recovery-projection` の範囲で、ここでは見ない
        // （`recovery_diagnostics.rs` と同じ）。
        if java[index]["recoveries"] != json!([]) {
            found.retain(|difference| !difference.path.starts_with("/ast"));
        }
        assert!(
            found.is_empty(),
            "{} {input:?}: {found:#?}\njava={}\nrust={}",
            grammar.name,
            java[index],
            rust[index]
        );
    }
    java
}

#[test]
fn failed_and_recovered_parses_publish_the_same_observations() {
    ubnfc_fuzz::tune_generated_builds();
    let scratch = scratch();
    let mut engine = Engine::new(scratch.0.clone());

    // A-6: 引用符の token が先頭で失敗したときの候補は、Classic と同じ引用符の表示だけ。
    for (name, declaration, display) in [
        ("Single", "SingleQuotedParser", "'''"),
        ("Double", "QuotedParser", "'\"'"),
    ] {
        let quoted = grammar(
            name,
            vec![token("S", declaration)],
            vec![],
            vec![Element::captured(reference("S"), "head"), optional("+")],
        );
        for response in agreed(&mut engine, &quoted, &["", "x"]) {
            let expected = response["diagnostics"][0]["farthestExpected"]
                .as_array()
                .unwrap();
            assert!(expected.contains(&json!(display)), "{response}");
            assert!(
                !expected
                    .iter()
                    .any(|hint| hint == "SingleQuoted" || hint == "Quoted"),
                "{response}"
            );
        }
    }

    // A-7: 入力が残って失敗した解析は、prefix の出現を `captures` に出さない。
    let number = grammar(
        "Trailing",
        vec![token("N", "NumberParser")],
        vec![],
        vec![Element::captured(reference("N"), "head"), optional("+")],
    );
    let responses = agreed(&mut engine, &number, &["12", "12+", "12z", "12+z", "z"]);
    assert_eq!(responses[0]["captures"][0]["text"], "12");
    for response in &responses[2..4] {
        assert_eq!(response["captures"], json!([]), "{response}");
        assert_eq!(response["prefixCaptures"][0]["text"], "12", "{response}");
    }

    // A-6: `EMPTY` が入力の終わりで先を読めないときの候補。
    let empty = grammar(
        "EmptyAtEnd",
        vec![token("E", "EMPTY")],
        vec![],
        vec![
            Element::new(reference("E")),
            Element::captured(Atom::Literal("a".into()), "head"),
        ],
    );
    let responses = agreed(&mut engine, &empty, &["", "a", "ab", "b"]);
    assert!(
        !responses[0].to_string().contains("\"ANY\""),
        "{}",
        responses[0]
    );

    // 同期文字列の一覧（最も手前・同位置なら最長・カンマ区切り）と、回復した解析の出現表。
    let recovery = grammar(
        "SyncList",
        vec![],
        vec![Rule::plain(
            vec!["@recovery(sync=': , ::')".into()],
            "Item".into(),
            Body::single(vec![Element::new(Atom::Literal("ok".into()))]),
        )],
        vec![Element::captured(reference("Item"), "head")],
    );
    let responses = agreed(
        &mut engine,
        &recovery,
        &["ok", "bad::", "a:b::", "bad::tail"],
    );
    assert_eq!(responses[1]["recoveries"][0]["span"], json!([0, 5]));
    assert_eq!(responses[2]["recoveries"][0]["span"], json!([0, 2]));
}
