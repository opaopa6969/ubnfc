use std::{fs, process::Command};
use ubnfc_front::pipeline::{compile, validate_file};

const CYCLE: &str = "@limit: { id: 'flat' check: 'acyclic-rules' why: '深さを固定する' }";

#[test]
fn only_reachable_cycles_report_a_real_path() {
    for (rules, path) in [
        (
            "A ::= 'a' [ C ]; B ::= 'b' A; C ::= 'c' B;",
            "A -> C -> B -> A",
        ),
        ("A ::= 'a' [ A ];", "A -> A"),
    ] {
        let source = format!(
            "grammar G {{ @ubnf: 2 {CYCLE} @root Start ::= A; {rules} Dead ::= 'x' Dead; }}"
        );
        let issues = validate_file("g.ubnf", &|_| Ok(source.clone())).unwrap();
        let errors: Vec<_> = issues
            .iter()
            .filter(|i| i.code == "E-LIMIT-ACYCLIC-RULES")
            .collect();
        assert_eq!(errors.len(), 1, "{issues:?}");
        let error = errors[0];
        assert_eq!(error.severity(), "ERROR");
        assert!(error.message.contains(path) && error.message.contains("深さを固定する"));
        assert_eq!(error.span.unwrap().start, source.find("A ::=").unwrap());
        assert!(compile("g.ubnf", &|_| Ok(source.clone())).is_err());
    }
}

#[test]
fn literal_span_points_at_the_disallowed_spelling() {
    let source="grammar G { @ubnf: 2 @limit: {id:'words' check:'literals' why:'語彙を固定する' allow:'可'} @root Start ::= '可' [ '不可' ]; }";
    let issues = validate_file("g.ubnf", &|_| Ok(source.into())).unwrap();
    assert_eq!(issues.len(), 1, "{issues:?}");
    let error = &issues[0];
    assert_eq!(error.code, "E-LIMIT-LITERALS");
    assert_eq!(error.severity(), "ERROR");
    let span = error.span.unwrap();
    assert_eq!(&source[span.start..span.end], "'不可'");
    assert!(error.message.contains("不可") && error.message.contains("語彙を固定する"));
}

#[test]
fn invalid_settings_are_errors() {
    for setting in [
        "@limit: x",
        "@limit: {check:'acyclic-rules' why:'理由'}",
        "@limit: {id:'x' why:'理由'}",
        "@limit: {id:'x' check:'acyclic-rules'}",
        "@limit: {id:'x' check:'acyclic-rules' why:''}",
        "@limit: {id:'x' check:'acyclic-rules' why:'  '}",
        "@limit: {id:'x' check:'unknown' why:'理由'}",
        "@limit: {id:'x' check:'literals' why:'理由'}",
        &format!("{CYCLE} {CYCLE}"),
    ] {
        let source = format!("grammar G {{ {setting} @root Start ::= 'a'; }}");
        let issues = validate_file("g.ubnf", &|_| Ok(source.clone())).unwrap();
        assert!(
            issues.iter().any(|i| i.code == "E-LIMIT-CONFIG"),
            "{setting}: {issues:?}"
        );
    }
}

#[test]
fn strict_accepts_multiple_limits_and_unreachable_recursion() {
    let source=format!("grammar G {{ @ubnf: 2 {CYCLE}
        @limit: {{id:'words' check:'literals' why:'語彙を固定する' decision:'ADR-001' allow:'a' allow:','}}
        @root Start ::= 'a' [ ',' ]; Dead ::= 'a' [ Dead ]; }}");
    let file = std::env::temp_dir().join(format!("limit-{}.ubnf", std::process::id()));
    fs::write(&file, &source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ubnfc"))
        .args(["validate", "--strict", "--grammar"])
        .arg(&file)
        .output()
        .unwrap();
    fs::remove_file(file).unwrap();
    assert!(
        out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(),
        "{out:?}"
    );
    compile("g.ubnf", &|_| Ok(source.clone())).unwrap();
}
