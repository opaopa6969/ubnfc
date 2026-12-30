//! `@namePredicate`（#180）の生成前検査。Classic `rust/unlaxer-generator/src/lowering.rs` の
//! `validate_name_predicates`（pin d3ea73e8）と同じ順序で最初の誤りを返す。
//!
//! 規則ごとに（宣言順）重複 → id / version の綴り → kind → 結合性・回復注釈との併用 → capture の形を
//! 見たあと、grammar 全体で同じ snapshot id の version の衝突と、snapshot 数の上限（64）を見る。
//! 左再帰は解析の後で `left_recursion` が見る。

use crate::ir::{Annotation, Cardinality, Semantics, ValueType};
use crate::validate::ValidationIssue;

/// 名前述語 1 件（IR の規則注釈 `namePredicate` の引数）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamePredicate {
    pub snapshot: String,
    pub version: String,
    pub name: String,
    pub kind: String,
}

impl NamePredicate {
    pub fn from_annotation(annotation: &Annotation) -> Option<Self> {
        if annotation.name != "namePredicate" {
            return None;
        }
        let text = |key: &str| match annotation.arguments.get(key)? {
            crate::ir::JsonValue::String(value) => Some(value.clone()),
            _ => None,
        };
        Some(Self {
            snapshot: text("snapshot")?,
            version: text("version")?,
            name: text("name")?,
            kind: text("kind")?,
        })
    }
}

/// Classic `names::validate_id`。
pub fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 128
        && bytes[0].is_ascii_alphabetic()
        && bytes
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || b"_./-".contains(c))
}

/// Classic `names::validate_version`（空白を除く printable ASCII 1..128 byte）。
pub fn valid_version(version: &str) -> bool {
    !version.is_empty() && version.len() <= 128 && version.bytes().all(|c| (33..=126).contains(&c))
}

fn issue(code: &str, rule: &str, grammar: &str) -> ValidationIssue {
    ValidationIssue {
        code: code.into(),
        message: format!("{code}: {rule}"),
        hint: "versioned-name-snapshots の @namePredicate の契約を満たしてください。".into(),
        rule: Some(rule.into()),
        grammar: grammar.into(),
        span: None,
    }
}

/// 生成前検査。成功なら grammar 全体の requirement（snapshot id と version、初出順）。
pub fn validate(
    semantics: &Semantics,
    grammar: &str,
) -> Result<Vec<(String, String)>, ValidationIssue> {
    let rule_name = |symbol_id: &str| {
        semantics
            .symbols
            .iter()
            .find(|s| s.id == symbol_id)
            .map_or(symbol_id, |s| s.name.as_str())
            .to_owned()
    };
    for rule in &semantics.rules {
        let predicates: Vec<NamePredicate> = rule
            .annotations
            .iter()
            .filter_map(NamePredicate::from_annotation)
            .collect();
        let name = rule_name(&rule.symbol_id);
        if predicates.len() > 1 {
            return Err(issue("E-NAME-PREDICATE-DUPLICATE", &name, grammar));
        }
        let Some(predicate) = predicates.first() else {
            continue;
        };
        if !valid_id(&predicate.snapshot) || !valid_version(&predicate.version) {
            return Err(issue("E-NAME-PREDICATE-IDENTITY", &name, grammar));
        }
        if !matches!(predicate.kind.as_str(), "type" | "value" | "resolved") {
            return Err(issue("E-NAME-PREDICATE-KIND", &name, grammar));
        }
        if rule
            .annotations
            .iter()
            .any(|a| matches!(a.name.as_str(), "leftAssoc" | "rightAssoc" | "recovery"))
        {
            return Err(issue("E-NAME-PREDICATE-CONFLICT", &name, grammar));
        }
        // capture は TEXT が必ず 1 つ選ばれる形（欠落・optional・複数・AST node は拒否）。
        let sites: Vec<_> = semantics
            .captures
            .iter()
            .filter(|c| c.rule_id == rule.symbol_id && c.name == predicate.name && !c.skip)
            .collect();
        let single_text = matches!(sites.as_slice(), [capture]
            if capture.cardinality == Cardinality::Scalar
                && matches!(capture.value_type, ValueType::Text {}));
        if !single_text {
            return Err(issue("E-NAME-PREDICATE-CAPTURE", &name, grammar));
        }
    }
    let mut versions: Vec<(String, String)> = Vec::new();
    for rule in &semantics.rules {
        for predicate in rule
            .annotations
            .iter()
            .filter_map(NamePredicate::from_annotation)
        {
            match versions.iter().find(|(id, _)| *id == predicate.snapshot) {
                Some((_, previous)) if *previous != predicate.version => {
                    return Err(issue(
                        "E-NAME-PREDICATE-VERSION",
                        &rule_name(&rule.symbol_id),
                        grammar,
                    ));
                }
                Some(_) => {}
                None => versions.push((predicate.snapshot, predicate.version)),
            }
        }
    }
    if versions.len() > 64 {
        return Err(ValidationIssue {
            message: "E-NAME-PREDICATE-LIMIT: at most 64 snapshots".into(),
            ..issue("E-NAME-PREDICATE-LIMIT", "", grammar)
        });
    }
    Ok(versions)
}

/// 名前述語の規則が左再帰なら拒否する（Classic は一般の左再帰と組み合わせない）。
pub fn left_recursion(
    semantics: &Semantics,
    analysis: &crate::ir::Analysis,
    grammar: &str,
) -> Result<(), ValidationIssue> {
    for rule in &semantics.rules {
        if !rule.annotations.iter().any(|a| a.name == "namePredicate") {
            continue;
        }
        let recursive = analysis
            .rules
            .iter()
            .find(|r| r.rule_id == rule.symbol_id)
            .is_some_and(|r| {
                !matches!(r.left_recursion, crate::ir::RuleAnalysisLeftRecursion::None)
            });
        if recursive {
            let name = semantics
                .symbols
                .iter()
                .find(|s| s.id == rule.symbol_id)
                .map_or(rule.symbol_id.as_str(), |s| s.name.as_str());
            return Err(ValidationIssue {
                message: format!("E-NAME-PREDICATE-LEFT-RECURSION: {name}: left recursion"),
                ..issue("E-NAME-PREDICATE-LEFT-RECURSION", name, grammar)
            });
        }
    }
    Ok(())
}

/// grammar（import を含む）に `@namePredicate` があるか。
pub fn declared(grammar: &crate::resolve::ResolvedGrammar) -> bool {
    grammar.units.iter().any(|unit| {
        unit.ast.rules.iter().any(|rule| {
            rule.annotations
                .iter()
                .any(|a| matches!(a, crate::syntax::ast::Annotation::NamePredicate { .. }))
        })
    })
}

/// 構文だけで決まる部分の検査（Classic は宣言・mapping の検査より先に行う）。規則ごとに重複 →
/// id / version の綴り → kind → 結合性・回復注釈との併用 → capture の個数（無い・1 候補で複数）。
/// optional・AST node の capture は lower 後の `validate` が見る。
pub fn validate_syntax(grammar: &crate::resolve::ResolvedGrammar) -> Result<(), ValidationIssue> {
    validate_syntax_decls(grammar.units.iter().map(|unit| &unit.ast))
}

/// `validate_syntax` を宣言の列に行う。resolve が未定義参照で止まる文法でも、Classic と同じく
/// こちらの検査を先に立てるために使う（#179）。
pub fn validate_syntax_decls<'a>(
    decls: impl IntoIterator<Item = &'a crate::syntax::ast::GrammarDecl>,
) -> Result<(), ValidationIssue> {
    use crate::syntax::ast::{Annotation as A, Atom, BuiltinCall, RuleBody};
    fn count(body: &RuleBody, name: &str) -> usize {
        let RuleBody::Choice { alternatives, .. } = body;
        alternatives
            .iter()
            .map(|sequence| {
                sequence
                    .elements
                    .iter()
                    .map(|element| {
                        let own = usize::from(element.capture.as_deref() == Some(name));
                        let nested = match &element.atom {
                            Atom::Group { body, .. }
                            | Atom::Optional { body, .. }
                            | Atom::Repeat { body, .. } => count(body, name),
                            Atom::Builtin { call, .. } => match call {
                                BuiltinCall::Capture { body, .. }
                                | BuiltinCall::CaptureScope { body }
                                | BuiltinCall::Commit { body, .. }
                                | BuiltinCall::Label { body, .. } => count(body, name),
                                BuiltinCall::Catch {
                                    body, alternative, ..
                                } => count(body, name).max(count(alternative, name)),
                                BuiltinCall::SameAs { .. } => 0,
                            },
                            _ => 0,
                        };
                        own + nested
                    })
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(0)
    }
    for decl in decls {
        let grammar_name = decl.name.as_str();
        for rule in &decl.rules {
            let predicates: Vec<_> = rule
                .annotations
                .iter()
                .filter_map(|a| match a {
                    A::NamePredicate {
                        snapshot,
                        version,
                        name,
                        kind,
                        ..
                    } => Some((snapshot, version, name, kind)),
                    _ => None,
                })
                .collect();
            if predicates.len() > 1 {
                return Err(issue(
                    "E-NAME-PREDICATE-DUPLICATE",
                    &rule.name,
                    grammar_name,
                ));
            }
            let Some((snapshot, version, name, kind)) = predicates.first().copied() else {
                continue;
            };
            if !valid_id(snapshot) || !valid_version(version) {
                return Err(issue("E-NAME-PREDICATE-IDENTITY", &rule.name, grammar_name));
            }
            if !matches!(kind.as_str(), "type" | "value" | "resolved") {
                return Err(issue("E-NAME-PREDICATE-KIND", &rule.name, grammar_name));
            }
            if rule.annotations.iter().any(|a| {
                matches!(
                    a,
                    A::LeftAssoc { .. } | A::RightAssoc { .. } | A::Recovery { .. }
                )
            }) {
                return Err(issue("E-NAME-PREDICATE-CONFLICT", &rule.name, grammar_name));
            }
            if count(&rule.body, name) != 1 {
                return Err(issue("E-NAME-PREDICATE-CAPTURE", &rule.name, grammar_name));
            }
        }
    }
    Ok(())
}
