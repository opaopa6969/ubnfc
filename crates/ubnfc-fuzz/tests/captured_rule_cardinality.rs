//! owned capture（`CAPTURE`）の中の規則参照が意味値を通す field を、front が内部エラーにしない（D-167、#251）。
//!
//! `R0 ::= (R1 R1) @f1 'b' | 'c' ; R1 ::= 'a' CAPTURE(w0, R0) ;` で、front の IR 検査が「recipe と capture の
//! 意味値 cardinality が不一致」の内部エラーで止まっていた。recipe（lower）は `CAPTURE(w0, R0)` が R0 の
//! node を通すとして `f1` を list にするが、検査側の個数の解析（`pipeline/cardinality.rs`）が
//! `ownedCapture` などの包みを値なしと数え、optional と判定していた。Classic（Java・native）は受理する。
//!
//! 下の期待値は `scripts/fetch-external-fixtures.sh` の pin（unlaxer-parser d3ea73e8）の Classic で同じ文法を
//! 生成・実行した観測（`ParityHarness.JavaApi.observe`、2026-12-13）。各行は入力ごとの
//! `[全入力の受理, consumed, 主診断の kind, 主診断の位置, AST]`。seed 1059・1063 は unlaxer-parser #1056 の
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
fn captured_rule_values_in_list_fields_build_ir_and_follow_classic() {
    ubnfc_fuzz::tune_generated_builds();
    let scratch = scratch();
    let mut engine = Engine::new(scratch.0.clone());
    let cases: Vec<(&str, &[&str], Vec<(&str, Value)>)> = vec![
        (
            "Minimal",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f1])",
                "R0 ::= (R1 R1) @f1 'b' | 'c' ;",
                "R1 ::= 'a' CAPTURE(w0, R0) ;",
            ],
            vec![
                ("c", json!([true, 1, null, null, {"type": "N0", "span": [0, 1], "fields": {"f1": []}}])),
                ("acacb", json!([true, 5, null, null, {"type": "N0", "span": [0, 5], "fields": {"f1": [{"type": "N0", "span": [1, 2], "fields": {"f1": []}}, {"type": "N0", "span": [3, 4], "fields": {"f1": []}}]}}])),
                ("acac", json!([false, 0, "syntax", 4, null])),
                ("acacbb", json!([false, 5, "trailing_input", 5, null])),
            ],
        ),
        (
            "MinimalOptional",
            &[
                "@whitespace: none",
                "@root",
                "@mapping(N0, params=[f1])",
                "R0 ::= (R1 R1) @f1 'b' | 'c' ;",
                "R1 ::= 'a' [CAPTURE(w0, R0)] ;",
            ],
            vec![
                ("c", json!([true, 1, null, null, {"type": "N0", "span": [0, 1], "fields": {"f1": []}}])),
                ("acacb", json!([true, 5, null, null, {"type": "N0", "span": [0, 5], "fields": {"f1": [{"type": "N0", "span": [1, 2], "fields": {"f1": []}}, {"type": "N0", "span": [3, 4], "fields": {"f1": []}}]}}])),
                ("aab", json!([true, 3, null, null, {"type": "N0", "span": [0, 3], "fields": {"f1": []}}])),
            ],
        ),
        (
            "Seed1059",
            &[
                "@whitespace: none",
                "token AHEAD = LOOKAHEAD('x')",
                "token ANYC = ANY",
                "token NEG = NEGATION('ab')",
                "token KW = CI('ab')",
                "token END = EOF",
                "@root @mapping(N0, params=[f1]) R0 ::= [(END | R2 | 'a' R1 R1) 'é' R1] @f1 ([NEG] 'b') | R2 @f1 ('😀' % '界') ;",
                "R1 ::= 'a' CAPTURE(w0, KW R0 'b') 'é' | CAPTURE(w1, 'é') SAME_AS(w1) 'b' ;",
                "R2 ::= ANYC ['y' R2] ('é' | [AHEAD] {'界'}) ;",
            ],
            vec![
                ("", json!([false, 0, "syntax", 0, null])),
                ("b", json!([true, 1, null, null, {"type": "N0", "span": [0, 1], "fields": {"f1": []}}])),
                ("xb", json!([true, 2, null, null, {"type": "N0", "span": [0, 2], "fields": {"f1": []}}])),
                ("éé😀", json!([true, 4, null, null, {"type": "N0", "span": [0, 4], "fields": {"f1": ["éé"]}}])),
                ("😀yaé😀", json!([true, 6, null, null, {"type": "N0", "span": [0, 6], "fields": {"f1": ["😀yaé"]}}])),
                ("😀😀界😀", json!([true, 4, null, null, {"type": "N0", "span": [0, 4], "fields": {"f1": ["😀"]}}])),
                ("aéébéébééébb", json!([false, 0, "syntax", 5, null])),
                ("😀😀界😀\r\n", json!([false, 4, "trailing_input", 4, null])),
                ("́xb", json!([false, 0, "syntax", 2, null])),
                ("😀yaé", json!([false, 0, "syntax", 5, null])),
                ("😀", json!([false, 0, "syntax", 1, null])),
                ("aéébéébééébb😀", json!([false, 0, "syntax", 5, null])),
                ("éé́😀", json!([false, 0, "syntax", 3, null])),
            ],
        ),
        (
            "Seed1063",
            &[
                "@whitespace: none",
                "token ID = org.unlaxer.parser.clang.IdentifierParser",
                "token NUM = org.unlaxer.parser.elementary.NumberParser",
                "token NOTAHEAD = NEGATIVE_LOOKAHEAD('y')",
                "token ANYC = ANY",
                "token KW = CI('ab')",
                "token END = EOF",
                "@root @mapping(N0) R0 ::= {R2} ;",
                "@mapping(N1, params=[f2,f0]) R1 ::= KW @f2 ({KW 'y' NUM} R2 [R2] | ANYC) R2 | CAPTURE(w0, 'é' R2 | END | NOTAHEAD R2 'b') @f0 CAPTURE(w1, ID) SAME_AS(w1) ;",
                "R2 ::= KW [ID R2 R1] 'ab' ;",
            ],
            vec![
                ("", json!([true, 0, null, null, {"type": "N0", "span": [0, 0], "fields": {}}])),
                ("aBabaBxaBabababbababab", json!([false, 4, "trailing_input", 4, null])),
                ("ababaBab", json!([true, 8, null, null, {"type": "N0", "span": [0, 8], "fields": {}}])),
                ("aBabaBab", json!([true, 8, null, null, {"type": "N0", "span": [0, 8], "fields": {}}])),
                ("aBxABababababéaBababéababq1q1ab", json!([false, 0, "trailing_input", 0, null])),
                ("aBxABababababéaBababéababq1q\r\n1ab", json!([false, 0, "trailing_input", 0, null])),
                ("🧩babaBab", json!([false, 0, "trailing_input", 0, null])),
                ("aBxABababababéaBababéababq 1q1ab", json!([false, 0, "trailing_input", 0, null])),
                ("axbabaBab", json!([false, 0, "trailing_input", 0, null])),
                ("a", json!([false, 0, "trailing_input", 0, null])),
                ("aBabaBa", json!([false, 4, "trailing_input", 4, null])),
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
