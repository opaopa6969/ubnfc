//! 候補 snapshot の呼出し位置（#189、D-150）。深さは固定 Classic の `preferred_plan.rs` の期待値。

use std::path::Path;
use ubnfc_front::ir::{
    from_json, to_canonical_json, validate_references, ExprNode, GrammarIr, RequiredFeature,
};
use ubnfc_front::lower::LowerError;
use ubnfc_front::pipeline::{self, PipelineError};

fn preferred(source: &str) -> Result<GrammarIr, PipelineError> {
    let loader = |_: &Path| Ok(source.to_owned());
    pipeline::compile_preferred("/virtual/preferred.ubnf", &loader, false).map(|c| c.ir)
}

fn ordinary(source: &str) -> Result<GrammarIr, PipelineError> {
    let loader = |_: &Path| Ok(source.to_owned());
    pipeline::compile("/virtual/preferred.ubnf", &loader).map(|c| c.ir)
}

fn code(source: &str) -> String {
    match preferred(source) {
        Err(PipelineError::Lower(errors)) => match &errors[0] {
            LowerError::Error { code, .. } | LowerError::Warning { code, .. } => code.clone(),
        },
        Ok(_) => "accepted".to_owned(),
        Err(other) => panic!("{other}"),
    }
}

/// 規則ごとの呼出しの (呼出し先の規則の番号, 深さ)。区切り付き反復の組は (規則の数, 2)。
fn calls(ir: &GrammarIr) -> Vec<Vec<(usize, u64)>> {
    let s = &ir.semantics;
    let sites = &s.source_projection.as_ref().unwrap().call_sites;
    s.rules
        .iter()
        .map(|rule| {
            s.expressions
                .iter()
                .filter(|e| e.rule_id == rule.symbol_id)
                .filter_map(|e| {
                    let site = sites.iter().find(|site| site.expr_id == e.id)?;
                    let target = match &e.node {
                        ExprNode::RuleRef { symbol_id } => s
                            .rules
                            .iter()
                            .position(|r| r.symbol_id == *symbol_id)
                            .unwrap(),
                        _ => s.rules.len(),
                    };
                    Some((target, site.depth))
                })
                .collect()
        })
        .collect()
}

/// Classic の `recursive_collection_call_depths_match_java_token_wrappers`（#730）。
#[test]
fn recursive_collection_call_depths_match_classic() {
    for repeated in ["R1+", "{R1}", "R1{1,2}", "R1 % ','"] {
        for base in ["", " | 'a'"] {
            let source = format!(
                "grammar Pbt {{ @root @mapping(N0, params=[f2]) R0 ::= (R1 R1) @f2; \
                 R1 ::= 'n' R0 | 'y' ({repeated}){base}; }}"
            );
            let mut found = calls(&preferred(&source).unwrap());
            for rule in &mut found {
                rule.retain(|(target, _)| *target < 2);
                rule.dedup();
            }
            assert_eq!(found, vec![vec![(1, 3)], vec![(0, 2), (1, 4)]], "{source}");
        }
    }
}

/// 区切り付き反復は、要素（と区切り）の深さに、2 個目以降の組の加算を足す。
#[test]
fn separated_pairs_add_two() {
    let ir = preferred(
        "grammar G { @root @mapping(P, params=[items]) R ::= A % C @items; @mapping(I, params=[text]) A ::= 'a' @text; C ::= ','; }",
    )
    .unwrap();
    let root = &calls(&ir)[0];
    assert_eq!(
        root.iter()
            .filter(|c| c.0 == 1)
            .map(|c| c.1)
            .collect::<std::collections::BTreeSet<_>>(),
        [3].into()
    );
    assert!(root.contains(&(3, 2)), "{root:?}");
    // 区切りは Classic では組の中だけにあり、深さ 4 = 2 + 2。
    assert!(root.contains(&(2, 2)), "{root:?}");
}

/// 通常の生成の IR は変わらない。候補の IR は、要求の feature と `sourceProjection` だけが増える。
#[test]
fn the_ordinary_ir_is_unchanged() {
    let source = "grammar G { @root @mapping(P, params=[items]) R ::= { A } @items; @mapping(I, params=[text]) A ::= 'a' @text; }";
    let plain = ordinary(source).unwrap();
    assert!(plain.semantics.source_projection.is_none());
    assert!(!to_canonical_json(&plain).contains("sourceProjection"));
    let mut ir = preferred(source).unwrap();
    let json = to_canonical_json(&ir);
    assert_eq!(json, to_canonical_json(&preferred(source).unwrap()));
    assert_eq!(from_json(&json).unwrap(), ir);
    assert!(ir
        .required_features
        .contains(&RequiredFeature::PreferredSnapshots));
    ir.required_features
        .retain(|f| *f != RequiredFeature::PreferredSnapshots);
    ir.semantics.source_projection = None;
    assert_eq!(ir, plain);
}

/// Classic が候補 snapshot だけを無効にする形は、候補の IR だけを拒否する。
#[test]
fn unsupported_shapes_reject_only_the_snapshot() {
    for (source, expected) in [
        // 再帰する規則の、写像された値を持つ区切り。
        (
            "grammar G { @root @mapping(P, params=[items]) R ::= W @items; W ::= A % (B | C) | '(' W ')'; \
             @mapping(I, params=[text]) A ::= 'a' @text; @mapping(J, params=[text]) B ::= ',' @text; C ::= ';'; }",
            "E-PREFERRED-SEPARATOR",
        ),
        // 左再帰は反復に直すので、原文の呼出しと式が対応しない。
        (
            "grammar G { @root @mapping(P, params=[text]) R ::= E @text; E ::= E '+' T | T; T ::= 'a'; }",
            "E-PREFERRED-CALL-SITE",
        ),
    ] {
        ordinary(source).unwrap_or_else(|e| panic!("{e}: {source}"));
        assert_eq!(code(source), expected, "{source}");
    }
}

#[test]
fn tampered_projections_are_rejected() {
    let source = "grammar G { @root @mapping(P, params=[items]) R ::= { A } @items; @mapping(I, params=[text]) A ::= 'a' @text; @skip S ::= 's'; }";
    let ir = preferred(source).unwrap();
    assert_eq!(validate_references(&ir), vec![]);
    type Tamper = fn(&mut GrammarIr);
    let cases: [(&str, Tamper, &str); 8] = [
        (
            "feature",
            |ir| {
                ir.required_features
                    .retain(|f| *f != RequiredFeature::PreferredSnapshots)
            },
            "preferredSnapshots",
        ),
        (
            "fingerprint",
            |ir| ir.semantics.source_projection.as_mut().unwrap().fingerprint = "0".repeat(16),
            "fingerprint",
        ),
        (
            "missing",
            |ir| {
                ir.semantics
                    .source_projection
                    .as_mut()
                    .unwrap()
                    .call_sites
                    .clear()
            },
            "no source call site",
        ),
        (
            "zero",
            |ir| ir.semantics.source_projection.as_mut().unwrap().call_sites[0].depth = 0,
            "1..=4096",
        ),
        (
            "deep",
            |ir| {
                ir.semantics.source_projection.as_mut().unwrap().call_sites[0].sole_depth =
                    Some(4097)
            },
            "1..=4096",
        ),
        (
            "duplicate",
            |ir| {
                let sites = &mut ir.semantics.source_projection.as_mut().unwrap().call_sites;
                let site = sites[0].clone();
                sites.push(site);
            },
            "call sites are unknown",
        ),
        (
            "order",
            |ir| {
                ir.semantics
                    .source_projection
                    .as_mut()
                    .unwrap()
                    .candidate_rules
                    .reverse()
            },
            "candidates are unknown",
        ),
        (
            "skip",
            |ir| {
                let skipped = ir
                    .semantics
                    .rules
                    .iter()
                    .find(|r| r.skip)
                    .unwrap()
                    .symbol_id
                    .clone();
                let rows = &mut ir
                    .semantics
                    .source_projection
                    .as_mut()
                    .unwrap()
                    .candidate_rules;
                let mut row = rows[0].clone();
                row.rule_id = skipped;
                rows.push(row);
            },
            "skipped rule",
        ),
    ];
    for (name, tamper, expected) in cases {
        let mut tampered = ir.clone();
        tamper(&mut tampered);
        if name != "fingerprint" {
            let projection = tampered.semantics.source_projection.as_mut().unwrap();
            projection.fingerprint = projection.expected_fingerprint();
        }
        let errors = validate_references(&tampered);
        assert!(
            errors.iter().any(|e| e.to_string().contains(expected)),
            "{name}: {errors:?}"
        );
    }
}
