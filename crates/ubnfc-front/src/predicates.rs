//! `@predicate('name')`（#179）の生成前検査。Classic `rust/unlaxer-generator/src/semantic_predicates.rs`
//! の `validate`（pin d3ea73e8）と同じ順序で最初の誤りを返す。
//!
//! 規則ごとに（宣言順）重複 → 名前の綴り → `@root` / `@mapping` / `@doc` 以外の規則注釈との併用を見た
//! あと、grammar 全体で `@namePredicate`・token-stream（`@tokenStream` 設定か `@lexicalContext`）・
//! embedding（`@embedding` / `@embedded` 設定）との併用と、名前の数の上限（64）を見る。

use crate::syntax::ast::{Annotation as A, GlobalSetting, GrammarDecl};
use crate::validate::ValidationIssue;

/// grammar が要求できる述語名の数の上限（Classic `MAX_PREDICATES`）。
pub const MAX_PREDICATES: usize = 64;

/// Classic `semantic_predicates::validate_name`（ASCII `[A-Za-z_][A-Za-z0-9_.-]*`、128 byte 以下）。
pub fn valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 128
        && (bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        && bytes[1..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(c))
}

/// IR の規則注釈 `predicate` の名前。
pub fn name_of(annotation: &crate::ir::Annotation) -> Option<&str> {
    if annotation.name != "predicate" {
        return None;
    }
    match annotation.arguments.get("name")? {
        crate::ir::JsonValue::String(name) => Some(name),
        _ => None,
    }
}

/// 規則の宣言順で重複を除いた述語名（入口で登録を確かめる順）。到達しない規則も含む。
pub fn requirements(semantics: &crate::ir::Semantics) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for rule in &semantics.rules {
        for name in rule.annotations.iter().filter_map(name_of) {
            if !names.iter().any(|known| known == name) {
                names.push(name.to_owned());
            }
        }
    }
    names
}

fn predicate(annotation: &A) -> Option<&str> {
    match annotation {
        A::Predicate { name, .. } => Some(name),
        _ => None,
    }
}

/// grammar（import を含む）に `@predicate` があるか。
pub fn declared(grammar: &crate::resolve::ResolvedGrammar) -> bool {
    grammar.units.iter().any(|unit| enabled(&unit.ast))
}

fn enabled(grammar: &GrammarDecl) -> bool {
    grammar
        .rules
        .iter()
        .any(|rule| rule.annotations.iter().any(|a| predicate(a).is_some()))
}

fn setting(grammar: &GrammarDecl, keys: &[&str]) -> bool {
    grammar.settings.iter().any(|s| match s {
        GlobalSetting::String { key, .. } | GlobalSetting::Block { key, .. } => {
            keys.contains(&key.as_str())
        }
    })
}

/// Java の注釈 record 名から `Annotation` を落とした名前（Classic `annotation_name`）。
fn annotation_name(annotation: &A) -> String {
    let name = match annotation {
        A::Root { .. } => "root",
        A::Mapping { .. } => "mapping",
        A::Eval { .. } => "eval",
        A::Whitespace { .. } => "whitespace",
        A::Interleave { .. } => "interleave",
        A::Backref { .. } => "backref",
        A::ScopeTree { .. } => "scopeTree",
        A::Declares { .. } => "declares",
        A::Catalog { .. } => "catalog",
        A::LeftAssoc { .. } => "leftAssoc",
        A::RightAssoc { .. } => "rightAssoc",
        A::LongestChoice { .. } => "longestChoice",
        A::UniqueLongestChoice { .. } => "uniqueLongestChoice",
        A::Predicate { .. } => "predicate",
        A::NamePredicate { .. } => "namePredicate",
        A::PredictiveChoice { .. } => "predictiveChoice",
        A::Precedence { .. } => "precedence",
        A::Doc { .. } => "doc",
        A::Recovery { .. } => "recovery",
        A::Skip { .. } => "skip",
        A::CommonField { .. } => "commonField",
        A::Enum { .. } => "enum",
        A::LexicalContext { .. } => "lexicalContext",
        A::Simple { name, .. } => name,
    };
    format!("@{name}")
}

fn issue(code: &str, subject: &str, grammar: &str, rule: Option<&str>) -> ValidationIssue {
    ValidationIssue {
        code: code.into(),
        message: format!("{code}: {subject}"),
        hint: "semantic-predicates の @predicate の契約（version 1）を満たしてください。".into(),
        rule: rule.map(Into::into),
        grammar: grammar.into(),
        span: None,
    }
}

/// 構文だけで決まる検査（Classic は宣言・mapping・未定義参照の検査より先に行う）。
pub fn validate_syntax(grammar: &crate::resolve::ResolvedGrammar) -> Result<(), ValidationIssue> {
    validate_syntax_decls(grammar.units.iter().map(|unit| &unit.ast))
}

/// `validate_syntax` を宣言の列に行う（resolve の前にも使う）。
pub fn validate_syntax_decls<'a>(
    decls: impl IntoIterator<Item = &'a crate::syntax::ast::GrammarDecl>,
) -> Result<(), ValidationIssue> {
    for ast in decls {
        if !enabled(ast) {
            continue;
        }
        let name = ast.name.as_str();
        for rule in &ast.rules {
            let names: Vec<&str> = rule.annotations.iter().filter_map(predicate).collect();
            if names.len() > 1 {
                return Err(issue(
                    "E-PREDICATE-DUPLICATE",
                    &rule.name,
                    name,
                    Some(&rule.name),
                ));
            }
            let Some(predicate_name) = names.first() else {
                continue;
            };
            if !valid_name(predicate_name) {
                return Err(issue(
                    "E-PREDICATE-NAME",
                    &rule.name,
                    name,
                    Some(&rule.name),
                ));
            }
            if let Some(other) = rule.annotations.iter().find(|a| {
                !matches!(
                    a,
                    A::Predicate { .. } | A::Root { .. } | A::Mapping { .. } | A::Doc { .. }
                )
            }) {
                let subject = format!("{} {}", rule.name, annotation_name(other));
                return Err(issue(
                    "E-PREDICATE-COMBINATION",
                    &subject,
                    name,
                    Some(&rule.name),
                ));
            }
        }
        if ast.rules.iter().any(|r| {
            r.annotations
                .iter()
                .any(|a| matches!(a, A::NamePredicate { .. }))
        }) {
            return Err(issue(
                "E-PREDICATE-COMBINATION",
                "@namePredicate",
                name,
                None,
            ));
        }
        let lexical_context = ast.rules.iter().any(|r| {
            r.annotations
                .iter()
                .any(|a| matches!(a, A::LexicalContext { .. }))
        });
        if setting(ast, &["tokenStream"]) || lexical_context {
            return Err(issue(
                "E-PREDICATE-COMBINATION",
                "token-stream grammar",
                name,
                None,
            ));
        }
        if setting(ast, &["embedding", "embedded"]) {
            return Err(issue(
                "E-PREDICATE-COMBINATION",
                "embedding grammar",
                name,
                None,
            ));
        }
        let mut distinct: Vec<&str> = Vec::new();
        for predicate_name in ast
            .rules
            .iter()
            .flat_map(|r| r.annotations.iter().filter_map(predicate))
        {
            if !distinct.contains(&predicate_name) {
                distinct.push(predicate_name);
            }
        }
        if distinct.len() > MAX_PREDICATES {
            return Err(ValidationIssue {
                message: "E-PREDICATE-LIMIT: at most 64 predicates".into(),
                ..issue("E-PREDICATE-LIMIT", "", name, None)
            });
        }
    }
    Ok(())
}
