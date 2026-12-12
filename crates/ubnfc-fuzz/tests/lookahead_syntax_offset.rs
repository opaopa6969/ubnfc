//! 正の LOOKAHEAD が matched cursor を進めた後の syntax の主位置を、Rust backend でも
//! max(consumed, matched) で測る（D-165、#249）。
//!
//! Classic は unlaxer-parser #706 以後、Java・Rust とも grammar 呼び出しの失敗位置を
//! max(consumed, matched) で測る（`docs/prior-matched-diagnostics.md`）。ubnfc の Java backend は
//! frame の max(C,M) で同じ位置を返していたが、Rust backend は D-011 の旧 Classic Rust の採取 oracle
//! （葉の失敗位置は consumed）のままで、先読みの直後の葉の失敗を 1 つ手前に置いていた。
//!
//! 下の期待値は `scripts/fetch-external-fixtures.sh` の pin（unlaxer-parser d3ea73e8）の Classic で同じ
//! 文法を生成・実行した観測（`ParityHarness.JavaApi.observe` の `diag`、2026-12-13）。各行は入力ごとの
//! `[全入力の受理, 主診断の kind, 主診断の位置]`（受理なら kind と位置は null）。unlaxer-parser
//! `spec-corpus/property-based/regressions.json` の例と、組み合わせ生成の seed 13 の形、ubnfc の
//! corpus の `lookahead-failure` と `predictive-nullable` を含む。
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

/// 両 backend の応答が（D-011 で弱めた syntax の主位置を除いて）一致することを確かめ、
/// backend ごとの `[accepted, 主診断の kind, 主診断の位置]` を返す（Java と Rust が同じなら 1 つ）。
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
                diagnostic["kind"],
                diagnostic["offset"]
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
fn syntax_offset_after_positive_lookahead_follows_classic_on_both_backends() {
    ubnfc_fuzz::tune_generated_builds();
    let scratch = scratch();
    let mut engine = Engine::new(scratch.0.clone());
    let accepted = || json!([true, null, null]);
    let syntax = |at: u64| json!([false, "syntax", at]);
    let cases: Vec<(&str, &[&str], &[&str], Vec<Value>)> = vec![
        (
            "LookaheadDiagnosticOffset",
            &[
                "@whitespace: none",
                "token AHEAD = LOOKAHEAD('x')",
                "@root @mapping(N0) R0 ::= 'a' AHEAD 'é' ;",
            ],
            &["ax", "axé", "aé", "a"],
            vec![syntax(2), syntax(2), syntax(1), syntax(1)],
        ),
        (
            "LookaheadDiagnosticUnicodeOffset",
            &[
                "@whitespace: none",
                "token AHEAD = LOOKAHEAD('😀')",
                "@root @mapping(N0) R0 ::= 'a\\r\\n' AHEAD 'é' ;",
            ],
            &["a\r\n😀", "a\r\n😀é", "a\r\né", "a\r\n"],
            vec![syntax(4), syntax(4), syntax(3), syntax(3)],
        ),
        (
            "CatchLookaheadInBody",
            &[
                "@whitespace: none",
                "token AHEAD = LOOKAHEAD('x')",
                "@root @mapping(N0) R0 ::= CATCH('a' AHEAD 'é' | LABEL(L, 'q'), 'z', L) ;",
            ],
            &["ax", "axé", "q", "z", "aé"],
            vec![syntax(2), syntax(2), accepted(), accepted(), syntax(1)],
        ),
        (
            "CatchLookaheadInAlternative",
            &[
                "@whitespace: none",
                "token AHEAD = LOOKAHEAD('x')",
                "@root @mapping(N0) R0 ::= CATCH(LABEL(L, 'q'), 'a' AHEAD 'é', L) ;",
            ],
            &["ax", "axé", "aé", "q"],
            vec![syntax(2), syntax(2), syntax(1), accepted()],
        ),
        (
            "OwnedCaptureValueArgumentChain",
            &[
                "@whitespace: none",
                "token AHEAD = LOOKAHEAD('x')",
                "@root @mapping(N0) R0 ::= B('a' AHEAD) ;",
                "B(=t) ::= t ;",
            ],
            &["ax"],
            vec![syntax(2)],
        ),
        (
            // 組み合わせ生成の seed 13 の形（#249 の表の 3 行目）。
            "ValueOwnedLookaheadSeed13",
            &[
                "@whitespace: none",
                "token AHEAD = LOOKAHEAD('ab')",
                "@root @mapping(N0) R0 ::= R1 '!' | R1 '?' ;",
                "R1 ::= CAPTURE(w, Bind(R2)) AHEAD SAME_AS(w) ;",
                "R2 ::= 'ab' | 'a' ;",
                "Bind(=arg) ::= arg ;",
            ],
            &["aaab?", "abab?", "aa?"],
            vec![syntax(4), syntax(4), syntax(2)],
        ),
        (
            // ubnfc の corpus/oracle/lookahead-failure.json（Java 採取値は 1）。
            "LookaheadFailure",
            &[
                "token L=LOOKAHEAD('a')",
                "@root @mapping(Value) Root ::= L 'x';",
            ],
            &["a"],
            vec![syntax(1)],
        ),
        (
            // ubnfc の corpus/oracle/predictive-nullable.json の 3（Java 採取値は 1）。
            "PredictiveNullable",
            &[
                "token E=EMPTY",
                "@root @predictiveChoice @mapping(Node) Root ::= A | B;",
                "@mapping(A) A ::= [ 'a' ] 'x';",
                "@mapping(B) B ::= E 'b';",
            ],
            &["z"],
            vec![syntax(1)],
        ),
    ];
    for (name, rules, inputs, want) in cases {
        let mut lines = vec!["@package: fuzz.generated"];
        lines.extend_from_slice(rules);
        let grammar = grammar(name, &lines);
        assert_eq!(agree(&mut engine, &grammar, inputs), want, "{name}");
    }
}
