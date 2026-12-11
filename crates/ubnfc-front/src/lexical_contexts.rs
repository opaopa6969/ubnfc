//! `@lexicalContext` の生成前検査（#178、D-147）。
//!
//! 固定 Classic の `rust/unlaxer-generator/src/lexical_contexts.rs` と同じ順に最初の誤りを 1 つ返す。
//! 版 → 規則ごとに（重複 → 256 個の上限 → literal → token）→ 宣言的でない token。
//! 宣言的 token の式の誤り（`E-LEXICAL`）は resolve が先に報告する。

use crate::resolve::{Grammar, ResolvedGrammar, ResolvedTokenValue};
use crate::syntax::ast::{Annotation, GrammarDecl, TokenValue};
use crate::syntax::Span;
use crate::validate::ValidationIssue;
use std::collections::BTreeSet;

const HINT: &str = "Select non-nullable declarative tokens and nonempty unique literals.";

/// 検査に要る token の種類。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    /// goal に置ける宣言的 token。
    Terminal,
    /// 空一致する宣言的 token と EOF / EMPTY。goal には置けないが、文法にあってよい。
    Control,
    /// 文法にあってはいけない token。
    Other,
}

type Issue = (&'static str, String, Span);

/// 文法に `@lexicalContext` があるか。
pub fn enabled(annotations: impl IntoIterator<Item = impl AsRef<[Annotation]>>) -> bool {
    annotations.into_iter().any(|rule| {
        rule.as_ref()
            .iter()
            .any(|a| matches!(a, Annotation::LexicalContext { .. }))
    })
}

pub(crate) fn grammar_enabled(grammar: &Grammar) -> bool {
    enabled(grammar.rules.iter().map(|r| &r.annotations))
}

fn check(
    v2: bool,
    whole: Span,
    rules: &[(&str, &[Annotation])],
    tokens: &[(String, Token, Span)],
    complete: bool,
) -> Option<Issue> {
    if !enabled(rules.iter().map(|(_, a)| a)) {
        return None;
    }
    if !v2 {
        return Some(("E-LEXICAL-CONTEXT-VERSION", "requires v2".into(), whole));
    }
    for (name, annotations) in rules {
        let contexts: Vec<_> = annotations
            .iter()
            .filter_map(|a| match a {
                Annotation::LexicalContext {
                    tokens,
                    literals,
                    span,
                } => Some((tokens, literals, *span)),
                _ => None,
            })
            .collect();
        if contexts.len() > 1 {
            return Some((
                "E-LEXICAL-CONTEXT-DUPLICATE",
                (*name).to_owned(),
                contexts[1].2,
            ));
        }
        let Some((selected, literals, span)) = contexts.first() else {
            continue;
        };
        if selected.len() + literals.len() > 256 {
            return Some(("E-LEXICAL-CONTEXT-LIMIT", "256 terminals".into(), *span));
        }
        let mut seen = BTreeSet::new();
        if literals.iter().any(|l| l.is_empty() || !seen.insert(l)) {
            return Some((
                "E-LEXICAL-CONTEXT-LITERAL",
                "empty or duplicate literal".into(),
                *span,
            ));
        }
        let mut seen = BTreeSet::new();
        for token in *selected {
            let known = tokens.iter().find(|(name, _, _)| name == token);
            let valid = match known {
                Some((_, kind, _)) => *kind == Token::Terminal,
                // resolve が止まった文法では、import の先の token は分からない。
                None => !complete,
            };
            if !valid || !seen.insert(token) {
                return Some(("E-LEXICAL-CONTEXT-TOKEN", token.clone(), *span));
            }
        }
    }
    tokens
        .iter()
        .find(|(_, kind, _)| *kind == Token::Other)
        .map(|(name, _, span)| ("E-LEXICAL-CONTEXT-TOKEN", name.clone(), *span))
}

fn issue(grammar: &str, rule: Option<String>, (code, subject, span): Issue) -> ValidationIssue {
    ValidationIssue {
        code: code.into(),
        message: format!("{code}: {subject}"),
        hint: HINT.into(),
        rule,
        grammar: grammar.to_owned(),
        span: Some(span),
    }
}

/// 解決済みの文法（import を含む）の検査。
pub(crate) fn validate(grammar: &Grammar, whole: Span) -> Option<ValidationIssue> {
    let rules: Vec<_> = grammar
        .rules
        .iter()
        .map(|r| (r.name.as_str(), r.annotations.as_slice()))
        .collect();
    let tokens: Vec<_> = grammar
        .tokens
        .iter()
        .map(|t| {
            let kind = match &t.value {
                ResolvedTokenValue::Declarative { expression } if !expression.nullable() => {
                    Token::Terminal
                }
                ResolvedTokenValue::Declarative { .. }
                | ResolvedTokenValue::Eof
                | ResolvedTokenValue::Empty => Token::Control,
                _ => Token::Other,
            };
            (t.name.clone(), kind, t.span)
        })
        .collect();
    let v2 = crate::escape::declares_v2(&grammar.settings);
    check(v2, whole, &rules, &tokens, true).map(|found| issue(&grammar.name, None, found))
}

/// 全 grammar unit の最初の誤り。Classic と同じく名前述語・述語・宣言の検査より先に立てる。
pub(crate) fn validate_all(grammar: &ResolvedGrammar) -> Result<(), ValidationIssue> {
    for unit in &grammar.grammars {
        if let Some(issue) = validate(unit, grammar.units[unit.unit.0].ast.span) {
            return Err(issue);
        }
    }
    Ok(())
}

/// resolve が未定義参照などで止まった文法の検査（宣言だけで決まる範囲）。宣言的 token の式が
/// 誤っているときは、Classic と同じく `E-LEXICAL`（resolve の診断）に譲る。
pub(crate) fn validate_syntax_decls(decls: &[GrammarDecl]) -> Result<(), ValidationIssue> {
    for decl in decls {
        let definitions = decl
            .tokens
            .iter()
            .filter_map(|t| match &t.value {
                TokenValue::Declarative { expression, .. } => {
                    Some((t.name.clone(), expression.clone()))
                }
                _ => None,
            })
            .collect();
        let v2 = crate::escape::declares_v2(&decl.settings);
        let mut tokens = Vec::new();
        for token in &decl.tokens {
            let kind = match &token.value {
                TokenValue::Declarative { .. } => {
                    match crate::declarative::compile(&definitions, &token.name) {
                        Ok(e) if e.nullable() => Token::Control,
                        Ok(_) => Token::Terminal,
                        Err(_) if v2 && decl.imports.is_empty() => return Ok(()),
                        Err(_) => Token::Terminal,
                    }
                }
                TokenValue::Eof { .. } | TokenValue::Empty { .. } => Token::Control,
                _ => Token::Other,
            };
            tokens.push((token.name.clone(), kind, token.span));
        }
        let rules: Vec<_> = decl
            .rules
            .iter()
            .map(|r| (r.name.as_str(), r.annotations.as_slice()))
            .collect();
        if let Some(found) = check(v2, decl.span, &rules, &tokens, decl.imports.is_empty()) {
            return Err(issue(&decl.name, None, found));
        }
    }
    Ok(())
}
