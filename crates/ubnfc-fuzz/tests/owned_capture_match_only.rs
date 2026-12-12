//! `CAPTURE` の値に match-only の部分を入れない（D-164、#248）。
//!
//! Classic（unlaxer-parser `docs/owned-capture-replay.md`「match-only の結果を capture する場合」）の
//! owned capture の値は、子が返した結果の原文である。consumed の collector（連接・明示の群・単一要素の
//! 規則本体・Optional・反復・回復・`@f`・LABEL・CATCH・入れ子の CAPTURE）は先読みした原文を値に入れず、
//! EMPTY・UNTIL の先読み部分も値に入らない。値が先読みの原文になるのは、子の結果の root が正の
//! LOOKAHEAD token そのもののとき（`CAPTURE(w, AHEAD)`）と、括弧なしの choice・本体が括弧なしの
//! choice の規則がそういう候補を選んだときだけ。ubnfc は消費が無ければ常に matched の範囲を値にしていた。
//!
//! 下の期待値は `scripts/fetch-external-fixtures.sh` の pin（unlaxer-parser d3ea73e8）の Classic で同じ文法を
//! 生成・実行した観測（`ParityHarness.JavaApi.observe`、2026-12-13）。各行は入力ごとの
//! `[accepted, consumed, 主診断の kind, 主診断の位置]`（全入力を受理したら kind と位置は null）。
//! unlaxer-parser `spec-corpus/property-based/regressions.json` の 9 例と、規則を決めるための変種を含む。
//!
//! 前提ツールは `campaign.rs` と同じ（`javac` / `java` / mvn 済みの ubnfc-java / `ubnfc-rust`）。

use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;
use ubnfc_fuzz::engine::Engine;
use ubnfc_fuzz::model::Grammar;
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

/// 文法の本文（`grammar Name { ... }` の中身）をそのまま使う。
fn grammar(name: &str, lines: &[&str]) -> Grammar {
    Grammar {
        name: name.to_owned(),
        settings: lines.iter().map(|line| (*line).to_owned()).collect(),
        templates: Vec::new(),
        tokens: Vec::new(),
        rules: Vec::new(),
        import: None,
        features: Default::default(),
    }
}

/// 両 backend の応答が一致することを確かめ、`[accepted, consumed, kind, offset]` を返す。
fn agree(engine: &mut Engine, grammar: &Grammar, inputs: &[&str]) -> Vec<Value> {
    let built = engine
        .prepare(grammar)
        .unwrap_or_else(|d| panic!("{}: {} {}", grammar.name, d.code, d.message));
    let inputs: Vec<String> = inputs.iter().map(|s| (*s).to_owned()).collect();
    let java = engine.run(&built, Backend::Java, &inputs);
    let rust = engine.run(&built, Backend::Rust, &inputs);
    let mut observed = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        let found = differences(&java[index], &rust[index]);
        assert!(
            found.is_empty(),
            "{} {input:?}: {found:#?}\njava={}\nrust={}",
            grammar.name,
            java[index],
            rust[index]
        );
        let response = &java[index];
        let diagnostic = &response["diagnostics"][0];
        observed.push(json!([
            response["accepted"],
            response["consumed"],
            diagnostic["kind"],
            diagnostic["offset"]
        ]));
    }
    observed
}

const TOKENS: &[&str] = &[
    "@package: fuzz.generated",
    "@whitespace: none",
    "token AHEAD = LOOKAHEAD('x')",
    "token E = EMPTY",
    "token U = UNTIL('z')",
];

/// 接頭辞の解析は consumed 0 で成功し、全入力は位置 0 の trailing_input。
fn prefix0() -> Value {
    json!([true, 0, "trailing_input", 0])
}

#[test]
fn owned_capture_values_exclude_match_only_text_like_classic() {
    ubnfc_fuzz::tune_generated_builds();
    let scratch = scratch();
    let mut engine = Engine::new(scratch.0.clone());
    let accepted = |consumed: u64| json!([true, consumed, null, null]);
    let trailing = |at: u64| json!([true, at, "trailing_input", at]);
    let syntax = |at: u64| json!([false, 0, "syntax", at]);
    let cases: Vec<(&str, &[&str], &[&str], Vec<Value>)> =
        vec![
        // regressions.json の 9 例（#248 の表）。
        (
            "GroupLookahead",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, (AHEAD)) SAME_AS(w) ;"],
            &["x"],
            vec![prefix0()],
        ),
        (
            "RuleChainLookahead",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, R1) SAME_AS(w) ;", "R1 ::= AHEAD ;"],
            &["x"],
            vec![prefix0()],
        ),
        (
            "OptionalLookahead",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, [AHEAD]) SAME_AS(w) ;"],
            &["x"],
            vec![prefix0()],
        ),
        (
            "FieldDirectChoiceLookahead",
            &["@root @mapping(N0, params=[f]) R0 ::= CAPTURE(w, (AHEAD | 'q') @f) SAME_AS(w) ;"],
            &["x", "q", "xx"],
            vec![prefix0(), syntax(1), prefix0()],
        ),
        (
            "FieldRuleChoiceLookahead",
            &[
                "@root @mapping(N0, params=[f]) R0 ::= CAPTURE(w, R1 @f) SAME_AS(w) ;",
                "R1 ::= AHEAD | 'q' ;",
            ],
            &["x", "q", "xx"],
            vec![prefix0(), syntax(1), prefix0()],
        ),
        (
            "RecoveryChoiceLookahead",
            &[
                "@root @mapping(N0) R0 ::= CAPTURE(w, R1) SAME_AS(w) ;",
                "@recovery(sync=';') R1 ::= AHEAD | 'q' ;",
            ],
            &["x", "q", "xx"],
            vec![prefix0(), syntax(1), prefix0()],
        ),
        (
            "FieldDirectTokenLookahead",
            &["@root @mapping(N0, params=[f]) R0 ::= CAPTURE(w, AHEAD @f) SAME_AS(w) ;"],
            &["x", "q", "xx"],
            vec![prefix0(), syntax(0), prefix0()],
        ),
        (
            "EmptyConsumedRoot",
            &["@root @mapping(N0) R0 ::= 'a' CAPTURE(w, E) SAME_AS(w) ;"],
            &["ab", "a"],
            vec![trailing(1), accepted(1)],
        ),
        (
            "UntilConsumedRoot",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, U) SAME_AS(w) 'z' ;"],
            &["z", "zz", "abzabz"],
            vec![accepted(1), trailing(1), syntax(3)],
        ),
        // 値が先読みの原文になる形（ubnfc の従来どおり）。
        (
            "DirectToken",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, AHEAD) SAME_AS(w) ;"],
            &["x", "xx", "q"],
            vec![accepted(1), trailing(1), syntax(0)],
        ),
        (
            "BareChoice",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, AHEAD | 'q') SAME_AS(w) ;"],
            &["x", "xx", "q", "qq"],
            vec![accepted(1), trailing(1), syntax(1), accepted(2)],
        ),
        (
            "RuleChoice",
            &[
                "@root @mapping(N0) R0 ::= CAPTURE(w, R1) SAME_AS(w) ;",
                "@mapping(N1) R1 ::= AHEAD | 'q' ;",
            ],
            &["x", "xx", "qq"],
            vec![accepted(1), trailing(1), accepted(2)],
        ),
        (
            "SkipRuleChoice",
            &[
                "@root @mapping(N0) R0 ::= CAPTURE(w, R1) SAME_AS(w) ;",
                "@skip R1 ::= AHEAD | 'q' ;",
            ],
            &["x", "xx"],
            vec![accepted(1), trailing(1)],
        ),
        (
            "RuleChoiceRule",
            &[
                "@root @mapping(N0) R0 ::= CAPTURE(w, R1) SAME_AS(w) ;",
                "R1 ::= R2 | 'q' ;",
                "R2 ::= AHEAD | 'r' ;",
            ],
            &["x", "xx"],
            vec![accepted(1), trailing(1)],
        ),
        // 群・単一要素の規則本体・LABEL・CATCH・入れ子の CAPTURE・反復を挟むと値は空になる。
        (
            "GroupChoice",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, (AHEAD | 'q')) SAME_AS(w) ;"],
            &["x", "qq"],
            vec![prefix0(), accepted(2)],
        ),
        (
            "RuleGroupChoice",
            &[
                "@root @mapping(N0) R0 ::= CAPTURE(w, R1) SAME_AS(w) ;",
                "R1 ::= (AHEAD | 'q') ;",
            ],
            &["x", "qq"],
            vec![prefix0(), accepted(2)],
        ),
        (
            "RuleRuleChoice",
            &[
                "@root @mapping(N0) R0 ::= CAPTURE(w, R1) SAME_AS(w) ;",
                "R1 ::= R2 ;",
                "R2 ::= AHEAD | 'q' ;",
            ],
            &["x", "qq"],
            vec![prefix0(), accepted(2)],
        ),
        (
            "ChainAlternative",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, 'q'? AHEAD | 'r') SAME_AS(w) ;"],
            &["x"],
            vec![prefix0()],
        ),
        (
            "LabelledLookahead",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, LABEL(L, AHEAD)) SAME_AS(w) ;"],
            &["x"],
            vec![prefix0()],
        ),
        (
            "CaughtLookahead",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, CATCH(LABEL(L, 'q'), AHEAD, L)) SAME_AS(w) ;"],
            &["x", "qq"],
            vec![prefix0(), accepted(2)],
        ),
        (
            "NestedCapture",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, CAPTURE(v, AHEAD)) SAME_AS(w) ;"],
            &["x"],
            vec![prefix0()],
        ),
        (
            "RepeatedLookahead",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, AHEAD+) SAME_AS(w) ;"],
            &["x"],
            vec![prefix0()],
        ),
        (
            "EmptyDirect",
            &["@root @mapping(N0) R0 ::= CAPTURE(w, E) SAME_AS(w) ;"],
            &["x", ""],
            vec![prefix0(), accepted(0)],
        ),
    ];
    for (name, rules, inputs, want) in cases {
        let mut lines = TOKENS.to_vec();
        lines.extend_from_slice(rules);
        let grammar = grammar(name, &lines);
        assert_eq!(agree(&mut engine, &grammar, inputs), want, "{name}");
    }
}
