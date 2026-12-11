//! 再帰する helper を通る capture の field の型と個数（#233、D-155）。期待値は固定 Classic の
//! `docs/recursive-helpers.md` と `RecursiveSemanticShapes`（有限固定点）の規則。

use std::path::Path;
use ubnfc_front::ir::{AstType, Cardinality, GrammarIr, ValueType};
use ubnfc_front::lower::LowerError;
use ubnfc_front::pipeline::{self, PipelineError};

fn compile(rules: &str) -> Result<GrammarIr, PipelineError> {
    let source = format!(
        "grammar G {{ @whitespace: none @root @mapping(Container, params=[value]) Root ::= H @value; {rules} @mapping(Leaf) Leaf ::= 'l'; @mapping(Twig) Twig ::= 't'; @enum Mode ::= 'on' | 'off'; }}"
    );
    let loader = |_: &Path| Ok(source.clone());
    pipeline::compile("/virtual/recursive.ubnf", &loader).map(|c| c.ir)
}
/// `Container.value` の個数と、値の種類（写像の名前。文字列は `text`）。
fn field(rules: &str) -> (Cardinality, Vec<String>) {
    let ir = compile(rules).unwrap_or_else(|error| panic!("{rules}: {error}"));
    let field = ir
        .semantics
        .ast_types
        .iter()
        .find_map(|t| match t {
            AstType::Record { name, fields, .. } if name == "Container" => Some(&fields[0]),
            _ => None,
        })
        .unwrap();
    let members = match &field.value_type {
        ValueType::Mixed { members } => members.clone(),
        one => vec![one.clone()],
    };
    let mut names: Vec<_> = members
        .iter()
        .map(|t| match t {
            ValueType::Text {} => "text".to_owned(),
            ValueType::Node { type_id } => type_id.rsplit('.').next().unwrap().to_owned(),
            other => panic!("{other:?}"),
        })
        .collect();
    names.sort();
    (field.cardinality, names)
}

#[test]
fn recursive_references_keep_the_kind_and_count_of_their_fixed_point() {
    use Cardinality::{List, Optional, Scalar};
    for (rules, count, names) in [
        // 括弧や前置は値を足さない。再帰した参照を文字列とみなすと text が混ざる。
        ("H ::= '(' H ')' | Leaf;", Scalar, &["Leaf"][..]),
        (
            "H ::= '(' J ')' | Leaf; J ::= '[' H ']';",
            Scalar,
            &["Leaf"],
        ),
        ("H ::= Mode | 'x' H;", Scalar, &["Mode"]),
        ("H ::= '(' H ')' | Leaf | Mode;", Scalar, &["Leaf", "Mode"]),
        ("H ::= '(' H ')' | Leaf | 'x';", Scalar, &["Leaf", "text"]),
        ("H ::= '(' H ')' | 'x';", Scalar, &["text"]),
        // 有限の導出が無い規則は文字列。
        ("H ::= 'x' H;", Scalar, &["text"]),
        // 省略できる枝は、文字列の候補とは別。
        ("H ::= '(' H ')' | [ Leaf ];", Optional, &["Leaf"]),
        // 区切りと並ぶ「まだ分からない省略」は文字列だけの枝とみなす（Classic と同じ）。
        ("H ::= 'x' [ H ] 'y' | Leaf;", Optional, &["Leaf", "text"]),
        // 自分の値と再帰した値が並べば列。
        ("H ::= Leaf [ H ];", List, &["Leaf"]),
        ("H ::= Leaf [ ',' H ];", List, &["Leaf"]),
        ("H ::= Leaf [ J ]; J ::= ',' H;", List, &["Leaf"]),
        ("H ::= Leaf | Twig H;", List, &["Leaf", "Twig"]),
        ("H ::= Mode [ ';' H ];", List, &["Mode"]),
        ("H ::= Leaf [ H ] | 'end';", List, &["Leaf", "text"]),
        ("H ::= '(' { H } ')' | Leaf;", List, &["Leaf", "text"]),
        ("H ::= '(' H ')' | Leaf % ',';", List, &["Leaf"]),
        // `{1}` は個数を増やさない（D-032）。
        ("H ::= '(' H{1} ')' | Leaf;", Scalar, &["Leaf"]),
        ("H ::= '(' H{2} ')' | Leaf;", List, &["Leaf"]),
        // helper の中の capture は helper の局所の名前で、呼出し側の値の形には影響しない。
        ("H ::= Leaf @value [ H ];", List, &["Leaf"]),
    ] {
        let names: Vec<_> = names.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(field(rules), (count, names), "{rules}");
    }
}

/// 互いに参照する規則で種類の並びが入れ替わり続けず、結果は毎回同じ。
#[test]
fn mutual_recursion_converges_deterministically() {
    let rules = "H ::= J | Leaf | 'x'; J ::= '(' H ')' | Twig;";
    let first = compile(rules).unwrap();
    assert_eq!(
        field(rules).1,
        ["Leaf", "Twig", "text"].map(String::from).to_vec()
    );
    assert_eq!(first, compile(rules).unwrap());
}

/// 解析の深さの上限（Classic の `E-RECURSIVE-SHAPE`）。再帰した capture が無ければ解析しない。
#[test]
fn recursive_shape_analysis_is_bounded() {
    let nested = |n: usize| format!("{}Leaf{}", "( 'x' | ".repeat(n), " )".repeat(n));
    let recursive = |n| format!("H ::= '(' H ')' | {};", nested(n));
    assert!(compile(&recursive(40)).is_ok());
    match compile(&recursive(100)) {
        Err(PipelineError::Lower(errors)) => assert!(
            errors.iter().any(
                |e| matches!(e, LowerError::Error { code, .. } if code == "E-RECURSIVE-SHAPE")
            ),
            "{errors:?}"
        ),
        other => panic!("{:?}", other.map(|_| "accepted")),
    }
    assert!(compile(&format!("H ::= {};", nested(100))).is_ok());
}
