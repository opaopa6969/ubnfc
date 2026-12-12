//! 写像の無い入口（`@root` に `@mapping` が無い）の AST を両バックエンドで確かめる（D-160、D-028 (a)）。
//!
//! 入口の AST 値は **node**（写像した規則・enum）で数える。node が 1 個ならその node、2 個以上なら
//! mapping 失敗（Java は入口の node の列で決め、Classic も投影した node の数で決める。
//! `docs/generated-scope-effects.md`）。node と字句が混ざるときは字句を数えない。
//! node が無く値が字句 1 つだけのときは、Rust はその字句を、Java は `ast: null` を返す。これは
//! `docs/harness-driver-protocol.md` に記録済みの差で、比較（`observe::differences`）が同じとみなす。
//!
//! 差分 fuzz の v1 帯 seed 17 は根 `Root ::= Op0 @head L1? @head …` が node を 2 個（`Bin0` と enum）
//! 通し、java=`ast: Bin0`（先頭を採る）、rust=mapping 失敗を返した（`diff:/mappingError/present`）。
//! seed 10 は写像の無い文法の根 `Root ::= T0 @head ( … ) @head` が入力 `0` で字句 1 つだけを通し、
//! java=`ast: null`、rust=`ast: "0"` を返した（`diff:/ast`）。後者は記録済みの差。
//! seed 26 は写像の無い文法の根 `Root ::= L2 @head …`（`L2 ::= L1 L1{2,3} | …`、`L1 ::= '-'? @v1`）が
//! 入力 `---` で字句を 3 つ通し、java=`ast: null`、rust=mapping 失敗を返した（`diff:/mappingError/present`）。
//! node が無く字句が 2 つ以上なら、両方とも AST なしの成功（D-028 (a)・D-156）。
//!
//! 前提ツールは `campaign.rs` と同じ（`javac` / `java` / mvn 済みの ubnfc-java / `ubnfc-rust`）。

use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;
use ubnfc_fuzz::engine::Engine;
use ubnfc_fuzz::model::{Atom, Body, Element, Grammar, Quant, Rule, Seq};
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

fn lit(text: &str) -> Element {
    Element::new(Atom::Literal(text.into()))
}
fn reference(name: &str) -> Element {
    Element::new(Atom::Ref(name.into()))
}
fn quantified(mut element: Element, quant: Quant) -> Element {
    element.quant = Some(quant);
    element
}
fn captured(mut element: Element, name: &str) -> Element {
    element.capture = Some(name.into());
    element
}

/// `@enum E ::= 'alpha'`、写像 `M ::= 'm' E @v`、字句だけの `L ::= '-'? @v`、写像の無い根 `Root ::= <root>`。
fn grammar(name: &str, root: Seq) -> Grammar {
    Grammar {
        name: name.to_owned(),
        settings: vec!["@package: fuzz.generated".to_owned()],
        templates: Vec::new(),
        tokens: Vec::new(),
        rules: vec![
            Rule::plain(
                vec!["@enum".to_owned()],
                "E".into(),
                Body::single(vec![lit("alpha")]),
            ),
            Rule::plain(
                vec!["@mapping(A, params=[v])".to_owned()],
                "M".into(),
                Body::single(vec![lit("m"), captured(reference("E"), "v")]),
            ),
            Rule::plain(
                Vec::new(),
                "L".into(),
                Body::single(vec![captured(quantified(lit("-"), Quant::Question), "v")]),
            ),
            Rule::plain(vec!["@root".to_owned()], "Root".into(), Body::single(root)),
        ],
        import: None,
        features: Default::default(),
    }
}

/// 両 backend の応答を突き合わせ、全入力受理した応答の `(ast, mappingError の有無)` を返す（Java 側）。
fn agree(engine: &mut Engine, grammar: &Grammar, inputs: &[&str]) -> Vec<(Value, bool)> {
    let built = engine
        .prepare(grammar)
        .unwrap_or_else(|d| panic!("{}: {} {}", grammar.name, d.code, d.message));
    let inputs: Vec<String> = inputs.iter().map(|s| (*s).to_owned()).collect();
    let java = engine.run(&built, Backend::Java, &inputs);
    let rust = engine.run(&built, Backend::Rust, &inputs);
    let mut values = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        let found = differences(&java[index], &rust[index]);
        assert!(
            found.is_empty(),
            "{} {input:?}: {found:#?}\njava={}\nrust={}",
            grammar.name,
            java[index],
            rust[index]
        );
        assert_eq!(
            java[index]["allConsumed"],
            Value::Bool(true),
            "{} {input:?}: {}",
            grammar.name,
            java[index]
        );
        values.push((
            java[index]["ast"].clone(),
            !java[index]["mappingError"].is_null(),
        ));
    }
    values
}

#[test]
fn unmapped_entries_count_only_nodes_on_both_backends() {
    ubnfc_fuzz::tune_generated_builds();
    let scratch = scratch();
    let mut engine = Engine::new(scratch.0.clone());
    let a = json!({"type": "A", "span": [0, 6], "fields": {"v": "ALPHA"}});

    let cases: Vec<(&str, Seq, &[&str], Vec<(Value, bool)>)> = vec![
        (
            // seed 10 の形: 写像の無い文法で、根の capture が字句だけを通す（記録済みの差。
            // Rust は字句を AST にし、比較は同じとみなす）。
            "EntryText",
            vec![captured(lit("a"), "head")],
            &["a"],
            vec![(json!(null), false)],
        ),
        (
            "EntryTextTwice",
            vec![
                captured(lit("a"), "head"),
                captured(quantified(lit("b"), Quant::Question), "head"),
            ],
            &["a", "ab"],
            vec![(json!(null), false), (json!(null), false)],
        ),
        (
            // seed 26 の形: node が無く字句が 2 つ以上なら AST なしの成功（Rust は mapping 失敗にしていた）。
            "EntryTexts",
            vec![
                reference("L"),
                quantified(reference("L"), Quant::Bounded(2, Some(3))),
            ],
            &["---"],
            vec![(json!(null), false)],
        ),
        (
            // node 1 個と字句: 字句は数えないので、その node が AST。
            "EntryNodeAndText",
            vec![captured(reference("M"), "head"), captured(lit("x"), "head")],
            &["malphax"],
            vec![(a.clone(), false)],
        ),
        (
            // seed 17 の形: node が 2 個なら mapping 失敗（Java は先頭を採っていた）。
            "EntryTwoNodes",
            vec![reference("M"), quantified(reference("E"), Quant::Question)],
            &["malpha", "malphaalpha"],
            vec![(a.clone(), false), (json!(null), true)],
        ),
        (
            "EntryEnum",
            vec![reference("E")],
            &["alpha"],
            vec![(json!("ALPHA"), false)],
        ),
    ];
    for (name, root, inputs, expected) in cases {
        let grammar = grammar(name, root);
        assert_eq!(agree(&mut engine, &grammar, inputs), expected, "{name}");
    }
}
