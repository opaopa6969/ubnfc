//! `@autoCommit` と cut 位置の lint（#170）を、Classic の `spec-corpus/auto-commit` の
//! lint.json・warnings.json（fixtures/classic/auto-commit、pin は manifest の references）と比べる。
//! 書き換えた文法の実行結果は crates/ubnfc-rust/tests/classic_parameterized.rs の
//! classic_parity が cases.json（注釈の文法と手書きの `manual` の両方）で比べる。

use serde_json::Value;
use ubnfc_front::autocommit;
use ubnfc_front::pipeline::{compile, validate_file};

fn corpus(file: &str) -> Vec<Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/classic/auto-commit")
        .join(file);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_else(|| panic!("{key}: {row}"))
}

#[test]
fn lint_reports_the_corpus_positions() {
    let rows = corpus("lint.json");
    assert_eq!(rows.len(), 42);
    let mut reported = 0;
    for row in &rows {
        let name = text(row, "name");
        let source = text(row, "grammar");
        let findings = autocommit::lint(source).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let expected = row["findings"].as_array().unwrap();
        assert_eq!(findings.len(), expected.len(), "{name}: {findings:?}");
        for (finding, expected) in findings.iter().zip(expected) {
            assert_eq!(finding.rule, text(expected, "rule"), "{name}");
            assert_eq!(
                &source[finding.span.start..finding.span.end],
                text(expected, "alternative"),
                "{name}"
            );
            assert_eq!(
                &source[finding.span.start..finding.first.end],
                text(expected, "first"),
                "{name}"
            );
            let names: Vec<&str> = finding.commits.iter().map(|(n, _)| n.as_str()).collect();
            let wanted: Vec<&str> = expected["commits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();
            assert_eq!(names, wanted, "{name}");
            for (commit, span) in &finding.commits {
                let written = &source[span.start..span.end];
                assert!(
                    written == commit || written.starts_with(commit.split('_').next().unwrap()),
                    "{name}: {written} for {commit}"
                );
            }
            assert_eq!(finding.inserted, expected["inserted"] == true, "{name}");
            reported += 1;
        }
    }
    assert_eq!(reported, 48);
}

#[test]
fn skipped_annotations_are_warned_about() {
    let rows = corpus("warnings.json");
    assert_eq!(rows.len(), 25);
    for row in &rows {
        let name = text(row, "name");
        let source = text(row, "grammar");
        let warnings =
            autocommit::lint_warnings(source).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let expected = row["warnings"].as_array().unwrap();
        assert_eq!(warnings.len(), expected.len(), "{name}: {warnings:?}");
        for (warning, expected) in warnings.iter().zip(expected) {
            assert_eq!(warning.rule, text(expected, "rule"), "{name}");
            assert_eq!(warning.reason, text(expected, "reason"), "{name}");
            if let Some(message) = expected.get("message") {
                assert_eq!(warning.message(), message.as_str().unwrap(), "{name}");
            }
            assert_eq!(
                &source[warning.span.start..warning.span.end],
                "@autoCommit",
                "{name}"
            );
        }
        // 検証の結果にも同じ警告が同じ位置で出る。
        let owned = source.to_owned();
        // ubnfc が別の理由で拒否する文法（v1 の宣言的 token など）は検証の結果を比べない。
        let Ok(issues) = validate_file("/virtual/main.ubnf", &move |_| Ok(owned.clone())) else {
            continue;
        };
        let skipped: Vec<_> = issues
            .iter()
            .filter(|issue| issue.code == autocommit::SKIPPED)
            .map(|issue| (issue.rule.clone().unwrap(), issue.message.clone()))
            .collect();
        let wanted: Vec<_> = warnings
            .iter()
            .map(|w| (w.rule.clone(), w.message()))
            .collect();
        assert_eq!(skipped, wanted, "{name}");
    }
}

/// 注釈は書いた規則にだけ COMMIT を挿入し、注釈の無い文法の IR は変えない。
#[test]
fn annotation_inserts_commits_into_the_ir() {
    let ir = |text: &str| {
        let text = text.to_owned();
        let mut value = serde_json::to_value(
            compile("/virtual/main.ubnf", &move |_| Ok(text.clone()))
                .unwrap()
                .ir,
        )
        .unwrap();
        value["sources"] = Value::Null;
        value
    };
    let with = "grammar G { @root Root ::= { S } ; @autoCommit S ::= 'let' N @n ';' | 'print' N @n ';' ; N ::= 'n' ; }";
    let without = "grammar G { @root Root ::= { S } ;             S ::= 'let' N @n ';' | 'print' N @n ';' ; N ::= 'n' ; }";
    assert_eq!(with.len(), without.len());
    let (a, b) = (ir(with).to_string(), ir(without).to_string());
    assert!(a.contains(r#""kind":"commit""#), "{a}");
    assert!(!b.contains(r#""kind":"commit""#), "{b}");
}
