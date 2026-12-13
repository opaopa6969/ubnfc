//! 入れ子の container への flat な field capture を、Classic と同じく `E-NESTED-CONTAINER-CAPTURE` で
//! 拒否する（D-169、#253）。
//!
//! `fixtures/flat-container-captures.json` は unlaxer-parser の
//! `spec-corpus/flat-container-captures/cases.json`（#1155 の PR #1167、commit
//! 366a0ee8195b54f65dda11f0b7117430a0e9af6d）をそのまま写したもの。1168 形のそれぞれを雛形の `SHAPE` に
//! 入れた文法について、Classic（validator・Java 生成・Rust 生成）が拒否する capture の名前（`rejected`、
//! null は受理）を持つ。`@nestedCaptures` を付けた規則ではどの形もこの code にならない。

use std::path::Path;
use ubnfc_front::pipeline::{compile, PipelineError};

const CODE: &str = "E-NESTED-CONTAINER-CAPTURE";

fn grammar(template: &str, shape: &str, nested: bool) -> String {
    let params = if shape.contains("@g") { "f, g" } else { "f" };
    let mut text = template.replace("PARAMS", params).replace("SHAPE", shape);
    if nested {
        text = text.replace("@root @mapping", "@root @nestedCaptures @mapping");
    }
    text
}

/// 受理なら None、拒否なら (code, 本文) の一覧。
fn rejection(text: &str) -> Option<Vec<(String, String)>> {
    let source = text.to_owned();
    match compile(Path::new("/virtual/g.ubnf"), &move |_| Ok(source.clone())) {
        Ok(_) => None,
        Err(PipelineError::Validation(issues)) => {
            Some(issues.into_iter().map(|i| (i.code, i.message)).collect())
        }
        Err(other) => Some(vec![("other".to_owned(), other.to_string())]),
    }
}

#[test]
fn flat_container_captures_follow_classic() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/flat-container-captures.json")).unwrap();
    let template = cases["template"].as_str().unwrap();
    let rows = cases["cases"].as_array().unwrap();
    assert_eq!(rows.len(), 1168);
    let mut wrong = Vec::new();
    for row in rows {
        let shape = row["shape"].as_str().unwrap();
        let text = grammar(template, shape, false);
        let got = rejection(&text);
        let ok = match row["rejected"].as_str() {
            Some(name) => got.as_ref().is_some_and(|issues| {
                issues.iter().any(|(code, message)| {
                    code == CODE
                        && message
                            == &format!(
                                "{CODE}: R0: nested container capture @{name}; name the inner element or a mapped wrapper rule"
                            )
                })
            }),
            None => got.is_none(),
        };
        if !ok {
            wrong.push(format!("{shape} (Classic: {}) → {got:?}", row["rejected"]));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} 形が違う:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn nested_captures_rules_are_not_rejected() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/flat-container-captures.json")).unwrap();
    let template = cases["template"].as_str().unwrap();
    for row in cases["cases"].as_array().unwrap() {
        let shape = row["shape"].as_str().unwrap();
        let text = grammar(template, shape, true);
        if let Some(issues) = rejection(&text) {
            assert!(
                issues.iter().all(|(code, _)| code != CODE),
                "{shape}: {issues:?}"
            );
        }
    }
}

/// issue #253 の 5 例（`@whitespace: none` の Pbt 文法）。
#[test]
fn issue_examples_are_rejected() {
    for shape in ["(('a' % ','))", "[['a']]", "[{'a'}]", "('a'+)", "(['a'])"] {
        let text = format!(
            "grammar Pbt {{ @package: pbt.corpus @whitespace: none @root @mapping(N0, params=[f]) R0 ::= {shape} @f ; }}"
        );
        let issues = rejection(&text).unwrap_or_else(|| panic!("{shape}: 受理した"));
        assert!(
            issues.iter().any(|(code, message)| code == CODE
                && message
                    .starts_with("E-NESTED-CONTAINER-CAPTURE: R0: nested container capture @f;")),
            "{shape}: {issues:?}"
        );
    }
}

/// v2 は Classic が読まない ubnfc の言語なので対象外（`examples/json/json.ubnf` の
/// `( { Char } ) @text` など）。D-015 の重ねた suffix は最初の 1 つだけを採るので、capture は
/// 入れ子にならない（`'a'+{2,3} % ','` は `'a'+`）。
#[test]
fn v2_grammars_and_d015_suffix_stacks_are_not_rejected() {
    for text in [
        "grammar G { @ubnf: 2 @package: g @whitespace: none R1 ::= 'r' ; @root @mapping(N0, params=[f]) R0 ::= ({R1}) @f ; }",
        "grammar G { @root R ::= 'a'+{2,3} % ',' @v; }",
        "grammar G { @root R ::= 'a'?{2,3} % ',' @v; }",
        "grammar G { @root R ::= 'a'{2,3} % ',' @v; }",
    ] {
        if let Some(issues) = rejection(text) {
            assert!(
                issues.iter().all(|(code, _)| code != CODE),
                "{text}: {issues:?}"
            );
        }
    }
}

/// Classic は引数付き規則の呼び出しを実体の規則（`Many_…`）への参照にするので、capture の対象は
/// 規則の参照になり受理する（Classic の `parameterized-rules/nullable-repeat-after-expansion`）。
/// ubnfc はその場に展開するが、判定は展開前の構文木で行う（引数の中の capture は E-PARAM-CAPTURE）。
#[test]
fn parameterized_rule_calls_are_rule_references() {
    let text = "grammar G { @package: g @whitespace: none @root @mapping(N0, params=[text]) Root ::= Many(Opt('a')) @text 'b' ; Many(x) ::= { x } ; Opt(x) ::= [ x ] ; }";
    if let Some(issues) = rejection(text) {
        assert!(
            issues.iter().all(|(code, _)| code != CODE),
            "{text}: {issues:?}"
        );
    }
}
