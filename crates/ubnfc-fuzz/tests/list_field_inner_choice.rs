//! list の field で、内側の choice が写像規則を候補に持つとき、その choice を値の site にする（D-168、#252）。
//!
//! `R0 ::= (R1 R1 | ('x' 'y' | R1) '界') @f2 ;`（`R1` は写像規則）に入力 `xy界` で、Classic は `f2 = ["xy"]`、
//! ubnfc は `["xy界"]` を返した。Classic は list の field の値を、意味値を持つ内側の choice の候補ごとに集め、
//! 字句の候補（`'x' 'y'`）を採ればその字句を値にし、後ろの `'界'` は値に入れない。内側の choice に写像規則が
//! 無ければ（`'x' 'y' | 'q'`）、字句の候補全体（`xy界`）が 1 つの値になる。scalar の field では Classic も
//! 一致範囲全体（`xy界`）を値にする。
//!
//! 下の期待値は `scripts/fetch-external-fixtures.sh` の pin（unlaxer-parser d3ea73e8）の Classic で同じ文法を
//! 生成・実行した観測（`ParityHarness.JavaApi.observe`、2026-12-13）。各行は入力ごとの
//! `[全入力の受理, consumed, 主診断の kind, 主診断の位置, AST]`。seed 1065 は unlaxer-parser #1056 の
//! 組み合わせ生成（PR #1159 の `GrammarGenerator`、`Limits.CI`）の文法。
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

/// 両 backend の応答が一致することを確かめ、`[allConsumed, consumed, kind, offset, ast]` を返す。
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
        let row = |response: &Value| {
            let diagnostic = &response["diagnostics"][0];
            json!([
                response["allConsumed"],
                response["consumed"],
                diagnostic["kind"],
                diagnostic["offset"],
                response["ast"]
            ])
        };
        let (java, rust) = (row(&java[index]), row(&rust[index]));
        observed.push(if java == rust {
            java
        } else {
            json!({ "java": java, "rust": rust })
        });
    }
    observed
}

#[test]
fn list_field_inner_choice_values_follow_classic() {
    ubnfc_fuzz::tune_generated_builds();
    let scratch = scratch();
    let mut engine = Engine::new(scratch.0.clone());
    let cases: Vec<(&str, &[&str], Vec<(&str, Value)>)> = vec![
        (
            "InnerChoiceList",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | ('x' 'y' | R1) '界') @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                ("xy界", json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": ["xy"]}}])),
                ("a界", json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}]}}])),
                ("aa", json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}, {"type": "N1", "span": [1, 2], "fields": {}}]}}])),
            ],
        ),
        (
            "InnerTextChoiceList",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | ('x' 'y' | 'q') '界') @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                ("xy界", json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": ["xy界"]}}])),
                ("q界", json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": ["q界"]}}])),
                ("aa", json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}, {"type": "N1", "span": [1, 2], "fields": {}}]}}])),
            ],
        ),
        (
            "InnerChoiceScalar",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (('x' 'y' | R1) '界') @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                ("xy界", json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": "xy界"}}])),
                ("a界", json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": {"type": "N1", "span": [0, 1], "fields": {}}}}])),
            ],
        ),
        (
            "Seed1065",
            &[
                "@whitespace: none",
                "token ID = org.unlaxer.parser.clang.IdentifierParser",
                "token NOTAHEAD = NEGATIVE_LOOKAHEAD('y')",
                "@root @mapping(N0, params=[f0,f2]) R0 ::= 'ab' @f0 R2 @f0 '界' | ((NOTAHEAD | NOTAHEAD R2) [','] R2 | ('x' 'y' | ',' 'é' R2) ('界' % ',')) @f2 | R1 ;",
                "@mapping(N1, params=[f0]) R1 ::= ID 'ab' @f0 ;",
                "@mapping(N2) R2 ::= ('界' ',') ;",
            ],
            vec![
                ("", json!([false, 0, "syntax", 0, null])),
                (",é界,界", json!([true, 5, null, null, {"type": "N0", "span": [0, 5], "fields": {"f0": [], "f2": [{"type": "N2", "span": [2, 4], "fields": {}}]}}])),
                ("xab", json!([false, 0, "syntax", 3, null])),
                ("界,", json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f0": [], "f2": ["", {"type": "N2", "span": [0, 2], "fields": {}}]}}])),
                ("xy界,界,界", json!([true, 7, null, null, {"type": "N0", "span": [0, 7], "fields": {"f0": [], "f2": ["xy"]}}])),
                ("q1ab", json!([false, 0, "syntax", 4, null])),
                ("xaa", json!([false, 0, "syntax", 3, null])),
                ("xb", json!([false, 0, "syntax", 2, null])),
                (",éb界,界", json!([false, 0, "syntax", 2, null])),
                ("\txab", json!([false, 0, "syntax", 0, null])),
                ("xxab", json!([false, 0, "syntax", 4, null])),
                ("q", json!([false, 0, "syntax", 1, null])),
            ],
        ),
    ];
    for (name, rules, rows) in cases {
        let mut lines = vec!["@package: fuzz.generated"];
        lines.extend_from_slice(rules);
        let grammar = grammar(name, &lines);
        let inputs: Vec<&str> = rows.iter().map(|(input, _)| *input).collect();
        let want: Vec<Value> = rows.into_iter().map(|(_, row)| row).collect();
        assert_eq!(agree(&mut engine, &grammar, &inputs), want, "{name}");
    }
}

/// 値の境界（D-168）の近い形。どこで一致範囲を 1 つの字句値に畳み、どこで内側の選択の値を残すかを
/// Classic の観測（上と同じ pin・同じ方法、2026-12-13）と比べる。畳むのは scalar の site（選択の site も）、
/// 写像の無い helper 規則の参照、反復・省略の項目。畳まないのは list の field の内側で選択の候補になった
/// 連接・群（`Prefix`・`ExtraGroup`・`NestedMixedDeeper`・`ListTwoAltsGroups`）。
#[test]
fn value_boundaries_follow_classic() {
    ubnfc_fuzz::tune_generated_builds();
    let scratch = scratch();
    let mut engine = Engine::new(scratch.0.clone());
    let cases: Vec<(&str, &[&str], Vec<(&str, Value)>)> = vec![
        (
            "RepeatList",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= {('x' 'y' | R1) '界'} @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": ["xy界"]}}]),
                ),
                (
                    "a界",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}]}}]),
                ),
                (
                    "xy界a界",
                    json!([true, 5, null, null, {"type": "N0", "span": [0, 5], "fields": {"f2": ["xy界", {"type": "N1", "span": [3, 4], "fields": {}}]}}]),
                ),
            ],
        ),
        (
            "Optional",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= [('x' 'y' | R1) '界'] @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": "xy界"}}]),
                ),
                (
                    "a界",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": {"type": "N1", "span": [0, 1], "fields": {}}}}]),
                ),
                (
                    "",
                    json!([true, 0, null, null, {"type": "N0", "span": [0, 0], "fields": {"f2": null}}]),
                ),
            ],
        ),
        (
            "ExtraGroup",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | (('x' 'y' | R1) '界')) @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": ["xy"]}}]),
                ),
                (
                    "a界",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}]}}]),
                ),
            ],
        ),
        (
            "Prefix",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | 'p' ('x' 'y' | R1)) @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "pxy",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": ["xy"]}}]),
                ),
                (
                    "pa",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [1, 2], "fields": {}}]}}]),
                ),
            ],
        ),
        (
            "TwoInner",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 R1 | ('x' | R1) ('y' | R1)) @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": ["x", "y"]}}]),
                ),
                (
                    "ay",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}, "y"]}}]),
                ),
                (
                    "xa",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": ["x", {"type": "N1", "span": [1, 2], "fields": {}}]}}]),
                ),
            ],
        ),
        (
            "TwoInnerScalarAlt",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (('x' | R1) ('y' | R1)) @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": ["x", "y"]}}]),
                ),
                (
                    "ay",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}, "y"]}}]),
                ),
            ],
        ),
        (
            "ListTextAlt",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | 'x' 'y' '界') @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": ["xy界"]}}]),
                ),
                (
                    "aa",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}, {"type": "N1", "span": [1, 2], "fields": {}}]}}]),
                ),
            ],
        ),
        (
            "ListRepeatSites",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= ('x' 'y' | R1) @f2 '界' ('x' 'y' | R1) @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界a",
                    json!([true, 4, null, null, {"type": "N0", "span": [0, 4], "fields": {"f2": ["xy", {"type": "N1", "span": [3, 4], "fields": {}}]}}]),
                ),
                (
                    "a界xy",
                    json!([true, 4, null, null, {"type": "N0", "span": [0, 4], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}, "xy"]}}]),
                ),
            ],
        ),
        (
            "NestedMixedDeeper",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | ((('x' 'y' | R1) '界') '!')) @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界!",
                    json!([true, 4, null, null, {"type": "N0", "span": [0, 4], "fields": {"f2": ["xy"]}}]),
                ),
                (
                    "a界!",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}]}}]),
                ),
            ],
        ),
        (
            "RepeatItemGroup",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= ( ('x' 'y' | R1) '界' )+ @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": ["xy界"]}}]),
                ),
                (
                    "xy界a界",
                    json!([true, 5, null, null, {"type": "N0", "span": [0, 5], "fields": {"f2": ["xy界", {"type": "N1", "span": [3, 4], "fields": {}}]}}]),
                ),
            ],
        ),
        (
            "HelperList",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | H) @f2 ;",
                "H ::= ('x' 'y' | R1) '界' ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": ["xy界"]}}]),
                ),
                (
                    "a界",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}]}}]),
                ),
            ],
        ),
        (
            "HelperScalar",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= H @f2 ;",
                "H ::= ('x' 'y' | R1) '界' ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": "xy界"}}]),
                ),
                (
                    "a界",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": {"type": "N1", "span": [0, 1], "fields": {}}}}]),
                ),
            ],
        ),
        (
            "HelperInAltSeq",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | H '!') @f2 ;",
                "H ::= ('x' 'y' | R1) '界' ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![(
                "xy界!",
                json!([true, 4, null, null, {"type": "N0", "span": [0, 4], "fields": {"f2": ["xy界"]}}]),
            )],
        ),
        (
            "OptionalItemInAlt",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | [('x' 'y' | R1) '界'] '!') @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界!",
                    json!([true, 4, null, null, {"type": "N0", "span": [0, 4], "fields": {"f2": ["xy界"]}}]),
                ),
                (
                    "!",
                    json!([true, 1, null, null, {"type": "N0", "span": [0, 1], "fields": {"f2": []}}]),
                ),
            ],
        ),
        (
            "ScalarSiteChoice",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (('x' 'y' | R1) '界' | 'z') @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xy界",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": "xy界"}}]),
                ),
                (
                    "a界",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": {"type": "N1", "span": [0, 1], "fields": {}}}}]),
                ),
                (
                    "z",
                    json!([true, 1, null, null, {"type": "N0", "span": [0, 1], "fields": {"f2": "z"}}]),
                ),
            ],
        ),
        (
            "ScalarSiteSeqGroup",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= ('p' (('x' 'y' | R1) '界')) @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "pxy界",
                    json!([true, 4, null, null, {"type": "N0", "span": [0, 4], "fields": {"f2": "pxy界"}}]),
                ),
                (
                    "pa界",
                    json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f2": {"type": "N1", "span": [1, 2], "fields": {}}}}]),
                ),
            ],
        ),
        (
            "ListTwoAltsGroups",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= (R1 R1 | 'p' (('x' 'y' | R1) '界') 'q') @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![(
                "pxy界q",
                json!([true, 5, null, null, {"type": "N0", "span": [0, 5], "fields": {"f2": ["xy"]}}]),
            )],
        ),
        (
            "MappedSiteInList",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f2])",
                "R0 ::= ('x' 'y' | R1) @f2 ('x' 'y' '界' | R1) @f2 ;",
                "@mapping(N1)",
                "R1 ::= 'a' ;",
            ],
            vec![
                (
                    "xyxy界",
                    json!([true, 5, null, null, {"type": "N0", "span": [0, 5], "fields": {"f2": ["xy", "xy界"]}}]),
                ),
                (
                    "aa",
                    json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f2": [{"type": "N1", "span": [0, 1], "fields": {}}, {"type": "N1", "span": [1, 2], "fields": {}}]}}]),
                ),
            ],
        ),
        // 写像の無い helper 規則の本体が選択でも、規則の参照が境界（`spec-corpus/recursive-helpers` の
        // `mixed-value`。Classic の期待値はその fixture）。
        (
            "RecursiveHelper",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(Container, params=[value])",
                "Root ::= H @value ;",
                "H ::= '(' H ')' | Leaf | 'x' ;",
                "@mapping(Leaf, params=[text])",
                "Leaf ::= '😀' @text ;",
            ],
            vec![
                (
                    "(x)",
                    json!([true, 3, null, null, {"type": "Container", "span": [0, 3], "fields": {"value": "(x)"}}]),
                ),
                (
                    "(😀)",
                    json!([true, 3, null, null, {"type": "Container", "span": [0, 3], "fields": {"value": {"type": "Leaf", "span": [1, 2], "fields": {"text": "😀"}}}}]),
                ),
            ],
        ),
    ];
    for (name, rules, rows) in cases {
        let mut lines = vec!["@package: fuzz.generated"];
        lines.extend_from_slice(rules);
        let grammar = grammar(name, &lines);
        let inputs: Vec<&str> = rows.iter().map(|(input, _)| *input).collect();
        let want: Vec<Value> = rows.into_iter().map(|(_, row)| row).collect();
        assert_eq!(agree(&mut engine, &grammar, &inputs), want, "{name}");
    }
}
