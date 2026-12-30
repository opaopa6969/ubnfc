//! 固定版 Classic の明示的な token stream profile の検査。
use super::{general, nested_body, Context};
use crate::resolve::{ResolvedAtom, ResolvedBody, ResolvedTokenValue, SymbolId};
use crate::syntax::ast::{Annotation, GlobalSetting};
use std::collections::BTreeSet;

pub(super) fn validate(cx: &mut Context<'_>) {
    let grammar = cx.grammar;
    let settings: Vec<_> = grammar
        .settings
        .iter()
        .filter(|s| key(s) == "tokenStream")
        .collect();
    if settings.is_empty() {
        return;
    }
    let mut add = |code, subject: &str, span| {
        let (message, hint) = if code == "E-WHITESPACE-GLOBAL-STYLE" {
            (format!("global @whitespace style must be javaStyle, none, or a non-nullable declarative token: {subject}"),
             "Use javaStyle, none, or the exact name of a non-nullable declarative token.")
        } else {
            (
                subject.to_owned(),
                "Use the supported @tokenStream:enabled profile.",
            )
        };
        cx.add(None, code, message, hint);
        cx.issues.last_mut().unwrap().span = Some(span);
    };
    for (i, s) in settings.iter().enumerate() {
        if i > 0 || !matches!(s, GlobalSetting::String {value, ..} if value == "enabled") {
            add("E-TOKEN-STREAM-SETTING", "tokenStream", span(s));
        }
    }
    if !general::declares_v2(grammar) {
        add("E-TOKEN-STREAM-VERSION", "tokenStream", span(settings[0]));
    }
    for s in &grammar.settings {
        if key(s) == "comment" {
            add("E-TOKEN-STREAM-TRIVIA", "comment", span(s));
        }
    }
    for s in &grammar.settings {
        if let GlobalSetting::String { key, value, span } = s {
            if key == "whitespace" && grammar.tokens.iter().any(|t| t.name == value.trim()
                && matches!(&t.value, ResolvedTokenValue::Declarative {expression} if expression.nullable())) {
                add("E-WHITESPACE-GLOBAL-STYLE", value.trim(), *span);
            }
        }
    }
    let mut references = BTreeSet::new();
    for rule in &grammar.rules {
        body(&rule.body, &mut references);
    }
    for token in &grammar.tokens {
        let invalid = match &token.value {
            ResolvedTokenValue::Eof | ResolvedTokenValue::Empty => false,
            ResolvedTokenValue::Declarative { expression } => {
                references.contains(&token.id) && expression.nullable()
            }
            _ => true,
        };
        if invalid {
            add("E-TOKEN-STREAM-TOKEN", &token.name, token.span);
        }
    }
    // Classic の goal は規則ごとの空白方針（既定の 2 種と @interleave）を認める（#178）。
    let contextual = crate::lexical_contexts::grammar_enabled(grammar);
    for rule in &grammar.rules {
        for a in &rule.annotations {
            let name = match a {
                Annotation::Whitespace { style, .. }
                    if contextual
                        && style.as_ref().is_none_or(|s| {
                            s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("javaStyle")
                        }) =>
                {
                    continue
                }
                Annotation::Interleave { .. } if contextual => continue,
                Annotation::Whitespace { .. } => "whitespace",
                Annotation::Interleave { .. } => "interleave",
                Annotation::Backref { .. } => "backref",
                Annotation::Recovery { .. } => "recovery",
                _ => continue,
            };
            add("E-TOKEN-STREAM-ANNOTATION", name, a.span());
        }
    }
}
fn key(s: &GlobalSetting) -> &str {
    match s {
        GlobalSetting::String { key, .. } | GlobalSetting::Block { key, .. } => key,
    }
}
fn span(s: &GlobalSetting) -> crate::syntax::Span {
    match s {
        GlobalSetting::String { span, .. } | GlobalSetting::Block { span, .. } => *span,
    }
}
fn body(b: &ResolvedBody, refs: &mut BTreeSet<SymbolId>) {
    for e in b.alternatives.iter().flatten() {
        atom(&e.atom, refs);
    }
}
fn atom(a: &ResolvedAtom, refs: &mut BTreeSet<SymbolId>) {
    if let Some(b) = nested_body(a) {
        body(b, refs);
    }
    match a {
        ResolvedAtom::Ref { symbol, .. } => {
            refs.insert(symbol.clone());
        }
        ResolvedAtom::OneOrMore { body, .. } | ResolvedAtom::Bounded { body, .. } => {
            atom(body, refs)
        }
        ResolvedAtom::Separated {
            element, separator, ..
        } => {
            atom(element, refs);
            atom(separator, refs);
        }
        _ => {}
    }
}
