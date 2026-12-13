//! GrammarValidator の診断契約。コード・文言は仕様表より Java 実装を優先する。
//!
//! 未定義参照は resolve が E-RULE-UNDEFINED として拒否する。負の precedence は
//! syntax の u64 では表現不能なので、E-PRECEDENCE-NEGATIVE には到達しない。
//! @eval の和型拒否は EvaluatorGenerator の例外を E-EVAL-SUM-TYPE に構造化する。

mod annotations;
mod flat_container;
mod general;
mod mapping;
mod operators;
mod token_stream;
pub(crate) mod simple;

use crate::resolve::{Grammar, ResolvedAtom, ResolvedBody, ResolvedGrammar, ResolvedRule};
use crate::syntax::ast::Annotation;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub code: String,
    pub message: String,
    pub hint: String,
    pub rule: Option<String>,
    pub grammar: String,
    /// 診断の対象の位置（規則が属する grammar unit の原文の byte 範囲）。位置を持つ診断だけが設定する。
    pub span: Option<crate::syntax::Span>,
}

impl ValidationIssue {
    pub fn severity(&self) -> &'static str {
        if self.code.starts_with("W-") {
            "WARNING"
        } else {
            "ERROR"
        }
    }

    pub fn category(&self) -> &'static str {
        for (prefix, category) in [
            ("W-CHOICE-", "CHOICE"),
            ("W-RECOVERY-IN-CHOICE", "CHOICE"),
            ("W-ANNOTATION-", "ANNOTATION"),
            ("E-MAPPING-", "MAPPING"),
            ("E-ASSOC-", "ASSOCIATIVITY"),
            ("E-RIGHTASSOC-", "ASSOCIATIVITY"),
            ("E-WHITESPACE-", "WHITESPACE"),
            ("E-MEMO-", "MEMOIZATION"),
            ("E-PRECEDENCE-", "PRECEDENCE"),
            ("E-ANNOTATION-", "ANNOTATION"),
            ("E-RULE-", "RULE"),
            ("E-TOKEN-", "TOKEN"),
        ] {
            if self.code.starts_with(prefix) {
                return category;
            }
        }
        "GENERAL"
    }

    pub fn format(&self) -> String {
        format!(
            "{} [code: {}] [hint: {}]",
            self.message, self.code, self.hint
        )
    }
}

impl std::fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.format())
    }
}

pub fn validate(resolved: &ResolvedGrammar) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    // D-169: 入れ子の container の判定は、lower と同じく suffix の優先順位（D-015）を当てた形で見る。
    let normalized = crate::lower::suffix_normalized(resolved);
    for (index, grammar) in resolved.grammars.iter().enumerate() {
        let mut context = Context {
            grammar,
            issues: &mut issues,
            profiles: crate::packages::whitespace_profiles(resolved, grammar),
        };
        let v2 = general::declares_v2(grammar);
        general::validate(&mut context);
        token_stream::validate(&mut context);
        if let Some(issue) =
            crate::lexical_contexts::validate(grammar, resolved.units[grammar.unit.0].ast.span)
        {
            context.issues.push(issue);
        }
        mapping::validate_shapes(&mut context);
        let scope = grammar.rules.iter().any(|r| {
            r.annotations
                .iter()
                .any(|a| matches!(a, Annotation::ScopeTree { .. }))
        });
        for rule in &grammar.rules {
            mapping::validate_mapping(rule, &mut context);
            operators::validate_rule(rule, &mut context);
            annotations::validate(rule, scope, v2, &mut context);
        }
        // D-169: Classic の綴り（v1）の文法だけ。v2 は Classic が読まない ubnfc の言語で、
        // `( { Char } ) @text` のような text の capture は一致範囲の字句 1 つとして定まっている。
        if !v2 {
            for rule in &normalized.grammars[index].rules {
                flat_container::validate(rule, &mut context);
            }
        }
        operators::validate_topology(&mut context);
        operators::left_recursion(&mut context);
    }
    issues.sort_by(issue_order);
    issues
}

/// 診断の決定的な順序。grammar の順に、位置の無い診断は（規則名、code、本文、hint）、
/// 位置を持つ診断（Classic の Simple 注釈の警告）はその後に Classic と同じ（開始、終了、code）の順。
pub(crate) fn issue_order(a: &ValidationIssue, b: &ValidationIssue) -> std::cmp::Ordering {
    let span = |i: &ValidationIssue| i.span.map(|s| (s.start, s.end));
    a.grammar
        .cmp(&b.grammar)
        .then_with(|| span(a).is_some().cmp(&span(b).is_some()))
        .then_with(|| span(a).cmp(&span(b)))
        .then_with(|| {
            (&a.rule, &a.code, &a.message, &a.hint).cmp(&(&b.rule, &b.code, &b.message, &b.hint))
        })
}

struct Context<'a> {
    grammar: &'a Grammar,
    issues: &'a mut Vec<ValidationIssue>,
    /// `@whitespace` に書ける package 由来の profile 名（`layout.SPACES_AND_COMMENTS`）。
    /// `crate::packages::whitespace_profiles` が std/layout と同一の import だけを入れる。
    profiles: std::collections::BTreeSet<String>,
}

impl Context<'_> {
    /// 予約 profile、std/layout の同値 profile、または解決済み宣言的 token。
    fn whitespace_ok(&self, style: &str) -> bool {
        general::valid_whitespace(style)
            || self.profiles.contains(style)
            || self.grammar.tokens.iter().any(|t| {
                t.name == style
                    && matches!(
                        t.value,
                        crate::resolve::ResolvedTokenValue::Declarative { .. }
                    )
            })
    }

    fn add(
        &mut self,
        rule: Option<&str>,
        code: &str,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) {
        self.issues.push(ValidationIssue {
            span: None,
            code: code.into(),
            message: message.into(),
            hint: hint.into(),
            rule: rule.map(str::to_owned),
            grammar: self.grammar.name.clone(),
        });
    }
    /// 位置付きの規則の診断（Classic の Simple 注釈の警告など）。
    fn rule_at(
        &mut self,
        rule: &ResolvedRule,
        span: crate::syntax::Span,
        code: &str,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) {
        self.add(Some(&rule.name), code, message, hint);
        self.issues.last_mut().unwrap().span = Some(span);
    }
    fn rule(
        &mut self,
        rule: &ResolvedRule,
        code: &str,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) {
        self.add(Some(&rule.name), code, message, hint);
    }
}

fn captures(rule: &ResolvedRule) -> Vec<&str> {
    let mut names = Vec::new();
    for site in &rule.captures {
        if !names.contains(&site.name.as_str()) {
            names.push(site.name.as_str());
        }
    }
    names
}

fn first_mapping(rule: &ResolvedRule) -> Option<(&str, &[String])> {
    rule.annotations.iter().find_map(mapping_annotation)
}
fn last_mapping(rule: &ResolvedRule) -> Option<(&str, &[String])> {
    rule.annotations.iter().rev().find_map(mapping_annotation)
}
fn mapping_annotation(annotation: &Annotation) -> Option<(&str, &[String])> {
    if let Annotation::Mapping {
        class_name, params, ..
    } = annotation
    {
        Some((class_name, params))
    } else {
        None
    }
}

fn single_sequence(body: &ResolvedBody) -> Option<&[crate::resolve::ResolvedElement]> {
    if body.alternatives.len() == 1 {
        Some(&body.alternatives[0])
    } else {
        None
    }
}

/// Java の各検査が辿る従来の Group/Optional/Repeat だけを選ぶ。
/// OneOrMore/Bounded/Separated の参照解決と capture 列挙は resolve が全て辿る。
fn nested_body(atom: &ResolvedAtom) -> Option<&ResolvedBody> {
    match atom {
        ResolvedAtom::Group { body, .. }
        | ResolvedAtom::OwnedCapture { body, .. }
        | ResolvedAtom::CaptureScope { body, .. }
        | ResolvedAtom::Commit { body, .. }
        | ResolvedAtom::Label { body, .. }
        | ResolvedAtom::Catch { choice: body, .. }
        | ResolvedAtom::Optional { body, .. }
        | ResolvedAtom::Repeat { body, .. } => Some(body),
        _ => None,
    }
}

/// 原子が直接含む本体。量指定子（`+`、`{m,n}`）と区切り付き反復の内側の原子も辿る。
/// 範囲・`@typeof` の検査が、量指定子で包んだ group の中を見落とさないようにする（#193）。
fn inner_bodies(atom: &ResolvedAtom) -> Vec<&ResolvedBody> {
    match atom {
        ResolvedAtom::Group { body, .. }
        | ResolvedAtom::Optional { body, .. }
        | ResolvedAtom::Repeat { body, .. } => vec![body],
        ResolvedAtom::OneOrMore { body, .. } | ResolvedAtom::Bounded { body, .. } => {
            inner_bodies(body)
        }
        ResolvedAtom::Separated {
            element, separator, ..
        } => {
            let mut bodies = inner_bodies(element);
            bodies.extend(inner_bodies(separator));
            bodies
        }
        _ => Vec::new(),
    }
}

fn trim(value: &str) -> &str {
    value.trim_matches(|c: char| c <= '\u{20}')
}
