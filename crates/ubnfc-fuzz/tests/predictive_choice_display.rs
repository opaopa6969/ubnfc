//! `@predictiveChoice` の表示候補（farthestExpected）を、固定した Classic の観測に揃える（D-162、#243）。
//!
//! Classic の `PredictiveChoiceInterface` は、先頭文字で外れない候補だけを宣言順に試し、成功した候補を
//! 採る。外した候補は呼ばないので、表示候補にも載らない。外れない候補が全滅したら（または外れない候補が
//! 無ければ）全候補を宣言順に試し直す。v1 の広い campaign の seed 40・47 で、Rust は外した候補の失敗経路を
//! 再生して表示候補に載せ（通常の選択と同じ）、Java は入力の終わりで何も試さずに失敗して `'b'` を落としていた。
//!
//! 下の期待値は、`scripts/fetch-external-fixtures.sh` の pin（unlaxer-parser d3ea73e8）の Classic で
//! 同じ文法を生成・実行した `ParseFailureDiagnostics.getExpectedParsers()` と同じ集合（2026-12-12 に観測）。
//! `@predictiveChoice` を外した通常の選択（最後の形）は、Classic・両 backend とも外した候補も載せる。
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

/// 両 backend の応答が一致することを確かめ、主診断の（farthestOffset, farthestExpected）を返す。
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
        let diagnostic = &java[index]["diagnostics"][0];
        observed.push(json!([
            diagnostic["farthestOffset"],
            diagnostic["farthestExpected"]
        ]));
    }
    observed
}

#[test]
fn predictive_choice_display_candidates_follow_classic_on_both_backends() {
    ubnfc_fuzz::tune_generated_builds();
    let scratch = scratch();
    let mut engine = Engine::new(scratch.0.clone());
    let trivia = ["' '", "'*/'", "'/*'", "'//'"];
    let expected = |extra: &[&'static str]| -> Vec<&'static str> {
        let mut labels = trivia.to_vec();
        labels.extend_from_slice(extra);
        labels
    };
    let cases: Vec<(&str, &str, &[&str], Vec<Value>)> = vec![
        (
            // seed 40 の形を縮めたもの: 先頭文字で外れる `'a' 'b'?` は試さず、空で一致する `'x'?` を採る。
            // 'z' の失敗位置 0 の表示候補に、外した候補の 'a'・'b' は載らない（Classic と同じ。旧 Rust は載せた）。
            "PredictiveNullableLast",
            "@predictiveChoice M1 ::= 'a' 'b'? | 'x'? ;",
            &["", "q", "a"],
            vec![
                json!([0, expected(&["'x'", "'z'"])]),
                json!([0, expected(&["'x'", "'z'"])]),
                json!([1, expected(&["'b'", "'z'"])]),
            ],
        ),
        (
            // 外れない候補が全滅したら全候補を試し直す。入力の終わりでも試す
            // （旧 Java は何も試さずに失敗し、'b' が欠けた）。
            "PredictiveAllFail",
            "@predictiveChoice M1 ::= 'a' 'b'? | 'x' ;",
            &["", "q", "a"],
            vec![
                json!([0, expected(&["'a'", "'b'", "'x'", "'z'"])]),
                json!([0, expected(&["'a'", "'b'", "'x'", "'z'"])]),
                json!([1, expected(&["'b'", "'z'"])]),
            ],
        ),
        (
            // 対照: 通常の選択は宣言順に全候補を試すので、'a'・'b' も載る。
            "OrderedNullableLast",
            "M1 ::= 'a' 'b'? | 'x'? ;",
            &["", "q", "a"],
            vec![
                json!([0, expected(&["'a'", "'b'", "'x'", "'z'"])]),
                json!([0, expected(&["'a'", "'b'", "'x'", "'z'"])]),
                json!([1, expected(&["'b'", "'z'"])]),
            ],
        ),
    ];
    for (name, choice, inputs, want) in cases {
        let grammar = grammar(
            name,
            &[
                "@package: fuzz.generated",
                "@whitespace: javaStyle",
                choice,
                "@root Root ::= M1 'z' ;",
            ],
        );
        assert_eq!(agree(&mut engine, &grammar, inputs), want, "{name}");
    }
}
