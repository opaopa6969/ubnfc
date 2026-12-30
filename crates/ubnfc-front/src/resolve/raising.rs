//! COMMIT / LABEL の静的検査（D-127）。Classic の `rust/unlaxer-generator/src/raising.rs`
//! （#700・#722・#749）と同じ判定を、引数付き規則を展開した後の解決済みの木で行う。
//!
//! - `E-COMMIT-EMPTY-MESSAGE`: `COMMIT(body, '')`。
//! - `E-RAISING-REPETITION`: 無制限の反復の項目が通常失敗せず（成功か raised failure）、成功すると
//!   必ず入力を消費し、その項目が raise し得る種類をどの文脈も捕捉できないもの。入力が尽きた周回で
//!   必ず raise するので、その反復は成功し得ない。
//!
//! label は `CATCH` の本体（#169）、committed error は `@recovery` 規則が捕捉する。解析は Classic
//! と同じく保守的で、ある参照文脈で捕捉できるなら拒否しない。rule 参照の不動点は worklist で求める。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::model::{
    Grammar, ResolvedAtom, ResolvedBody, ResolvedElement, ResolvedGrammar, ResolvedRule, SymbolId,
    SymbolKind,
};
use crate::syntax::ast::{Annotation, GlobalSetting, Span};

/// committed error の種類。label は識別子なので衝突しない。
const COMMIT: &str = "#commit";

pub(super) struct Problem<'a> {
    pub rule: &'a ResolvedRule,
    pub span: Span,
    pub code: &'static str,
    pub message: String,
}

struct Site<'a> {
    rule: SymbolId,
    atom: &'a ResolvedAtom,
    /// 無制限の反復のときだけ、その rule の中で囲んでいる CATCH 本体の label。
    catching: Option<BTreeSet<&'a str>>,
}

struct Reference<'a> {
    from: SymbolId,
    to: SymbolId,
    catching: BTreeSet<&'a str>,
}

#[derive(Default)]
struct Walk<'a> {
    declared: BTreeSet<&'a str>,
    sites: Vec<Site<'a>>,
    references: Vec<Reference<'a>>,
}

impl<'a> Walk<'a> {
    fn body(
        &mut self,
        cx: &Cx<'a>,
        rule: SymbolId,
        body: &'a ResolvedBody,
        catching: &BTreeSet<&'a str>,
    ) {
        for element in body.alternatives.iter().flatten() {
            self.atom(cx, rule, &element.atom, catching);
        }
    }

    fn atom(
        &mut self,
        cx: &Cx<'a>,
        rule: SymbolId,
        atom: &'a ResolvedAtom,
        catching: &BTreeSet<&'a str>,
    ) {
        use ResolvedAtom as A;
        if repeated(atom).is_some_and(|item| {
            matches!(item, A::Commit { .. } | A::Label { .. }) || cx.rule_ref(item).is_some()
        }) {
            self.sites.push(Site {
                rule,
                atom,
                catching: Some(catching.clone()),
            });
        }
        match atom {
            A::Label { label, body, .. } => {
                self.declared.insert(label);
                self.sites.push(Site {
                    rule,
                    atom,
                    catching: None,
                });
                self.body(cx, rule, body, catching);
            }
            A::Commit { body, .. } => {
                self.sites.push(Site {
                    rule,
                    atom,
                    catching: None,
                });
                self.body(cx, rule, body, catching);
            }
            A::Catch { choice, labels, .. } => {
                self.sites.push(Site {
                    rule,
                    atom,
                    catching: None,
                });
                // 捕捉するのは本体だけで、代わりは捕捉の後に走る（Classic と同じ）。
                let (body, alternative) = ResolvedAtom::catch_operands(choice);
                let mut inner = catching.clone();
                inner.extend(labels.iter().map(String::as_str));
                self.body(cx, rule, body, &inner);
                self.body(cx, rule, alternative, catching);
            }
            A::Ref { symbol, .. } => {
                if cx.rules.contains_key(symbol) {
                    self.references.push(Reference {
                        from: rule,
                        to: *symbol,
                        catching: catching.clone(),
                    });
                }
            }
            A::OwnedCapture { body, .. }
            | A::CaptureScope { body, .. }
            | A::Group { body, .. }
            | A::Optional { body, .. }
            | A::Repeat { body, .. } => self.body(cx, rule, body, catching),
            A::OneOrMore { body, .. } | A::Bounded { body, .. } => {
                self.atom(cx, rule, body, catching)
            }
            A::Separated {
                element, separator, ..
            } => {
                self.atom(cx, rule, element, catching);
                self.atom(cx, rule, separator, catching);
            }
            A::Literal { .. } | A::Error { .. } | A::Replay { .. } => {}
        }
    }
}

struct Cx<'a> {
    rules: BTreeMap<SymbolId, &'a ResolvedRule>,
    /// `''` が幅 0 で成功するか。Classic と同じく `@tokenStream` か `@lexicalContext` の文法だけ
    /// （#749、#178）。
    empty_literal_succeeds: bool,
}

impl<'a> Cx<'a> {
    fn rule_ref(&self, atom: &ResolvedAtom) -> Option<SymbolId> {
        match atom {
            ResolvedAtom::Ref { symbol, .. } if self.rules.contains_key(symbol) => Some(*symbol),
            _ => None,
        }
    }
}

struct Raising<'a> {
    cx: &'a Cx<'a>,
    into: BTreeMap<SymbolId, Vec<usize>>,
    out: BTreeMap<SymbolId, Vec<usize>>,
    nullable: BTreeSet<SymbolId>,
    raisable: BTreeMap<SymbolId, BTreeSet<&'a str>>,
    catchable: BTreeMap<SymbolId, BTreeSet<&'a str>>,
    recovered: BTreeSet<SymbolId>,
    always: BTreeSet<SymbolId>,
    only: BTreeSet<SymbolId>,
}

/// `@recovery` の mode。Classic と同じく `auto` / `skip` 以外は sync。
fn recovery(rule: &ResolvedRule) -> Option<bool> {
    rule.annotations.iter().find_map(|a| match a {
        Annotation::Recovery { mode, .. } => Some(
            !mode
                .as_deref()
                .is_some_and(|m| m.eq_ignore_ascii_case("auto") || m.eq_ignore_ascii_case("skip")),
        ),
        _ => None,
    })
}

pub(super) fn problems<'a>(
    resolved: &'a ResolvedGrammar,
    grammar: &'a Grammar,
) -> Vec<Problem<'a>> {
    let cx = Cx {
        rules: grammar
            .rules
            .iter()
            .filter(|r| resolved.symbol(r.id).kind == SymbolKind::Rule)
            .map(|r| (r.id, r))
            .collect(),
        empty_literal_succeeds: grammar.settings.iter().any(|s| match s {
            GlobalSetting::String { key, .. } | GlobalSetting::Block { key, .. } => {
                key == "tokenStream"
            }
        }) || crate::lexical_contexts::grammar_enabled(grammar),
    };
    let mut walk = Walk::default();
    for rule in &grammar.rules {
        walk.body(&cx, rule.id, &rule.body, &BTreeSet::new());
    }
    let mut problems = Vec::new();
    for site in walk.sites.iter().filter(|s| s.catching.is_none()) {
        let rule = cx.rules[&site.rule];
        let mut problem = |span: Span, code: &'static str, message: String| {
            problems.push(Problem {
                rule,
                span,
                code,
                message: format!("rule {}: {message}", rule.name),
            })
        };
        match site.atom {
            ResolvedAtom::Commit { message, span, .. } if message.is_empty() => problem(
                *span,
                "E-COMMIT-EMPTY-MESSAGE",
                "COMMIT の message が空です".to_owned(),
            ),
            ResolvedAtom::Catch { labels, span, .. } if labels.is_empty() => problem(
                *span,
                "E-CATCH-EMPTY",
                "CATCH には捕捉する label が 1 つ以上必要です".to_owned(),
            ),
            ResolvedAtom::Catch { labels, span, .. } => {
                let mut seen = BTreeSet::new();
                for label in labels {
                    if !seen.insert(label.as_str()) {
                        problem(
                            *span,
                            "E-CATCH-DUPLICATE-LABEL",
                            format!("CATCH の label {label} が重複しています"),
                        );
                    } else if !walk.declared.contains(label.as_str()) {
                        problem(
                            *span,
                            "E-CATCH-UNKNOWN-LABEL",
                            format!("CATCH の label {label} を raise する LABEL がありません"),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    let has_raise = walk.sites.iter().any(|s| {
        s.catching.is_none()
            && matches!(
                s.atom,
                ResolvedAtom::Commit { .. } | ResolvedAtom::Label { .. }
            )
    });
    if !has_raise {
        return problems;
    }
    let raising = Raising::new(&cx, &walk);
    for site in walk.sites.iter().filter(|s| s.catching.is_some()) {
        if raising.uncaught(site) {
            let rule = cx.rules[&site.rule];
            let span = site.atom.span();
            problems.push(Problem {
                rule,
                span,
                code: "E-RAISING-REPETITION",
                message: format!(
                    "rule {}: COMMIT / LABEL を項目とする無制限の反復は、必ずその失敗で終わります（byte {}..{}）",
                    rule.name, span.start, span.end
                ),
            });
        }
    }
    problems
}

impl<'a> Raising<'a> {
    fn new(cx: &'a Cx<'a>, walk: &Walk<'a>) -> Self {
        let order: Vec<SymbolId> = cx.rules.keys().copied().collect();
        let mut r = Self {
            cx,
            into: order.iter().map(|&n| (n, Vec::new())).collect(),
            out: order.iter().map(|&n| (n, Vec::new())).collect(),
            nullable: BTreeSet::new(),
            raisable: order.iter().map(|&n| (n, BTreeSet::new())).collect(),
            catchable: order.iter().map(|&n| (n, BTreeSet::new())).collect(),
            recovered: BTreeSet::new(),
            always: BTreeSet::new(),
            only: BTreeSet::new(),
        };
        for (index, reference) in walk.references.iter().enumerate() {
            r.into.get_mut(&reference.to).unwrap().push(index);
            r.out.get_mut(&reference.from).unwrap().push(index);
        }
        let mut work: VecDeque<SymbolId> = order.iter().copied().collect();
        while let Some(name) = work.pop_front() {
            if r.nullable.contains(&name) || !r.nullable_body(&cx.rules[&name].body) {
                continue;
            }
            r.nullable.insert(name);
            work.extend(r.into[&name].iter().map(|&i| walk.references[i].from));
        }
        for site in walk.sites.iter().filter(|s| s.catching.is_none()) {
            let kind = match site.atom {
                ResolvedAtom::Commit { .. } => COMMIT,
                ResolvedAtom::Label { label, .. } => label.as_str(),
                _ => continue,
            };
            r.raisable.get_mut(&site.rule).unwrap().insert(kind);
        }
        work.extend(order.iter().copied());
        while let Some(name) = work.pop_front() {
            let kinds = r.raisable[&name].clone();
            for &index in &r.into[&name] {
                let from = walk.references[index].from;
                let source = r.raisable.get_mut(&from).unwrap();
                let before = source.len();
                source.extend(kinds.iter().copied());
                if source.len() != before {
                    work.push_back(from);
                }
            }
        }
        for name in &order {
            if recovery(cx.rules[name]).is_some() {
                r.recovered.insert(*name);
            }
        }
        work.extend(order.iter().copied());
        while let Some(name) = work.pop_front() {
            let labels = r.catchable[&name].clone();
            let recovered = r.recovered.contains(&name);
            for &index in &r.out[&name] {
                let reference = &walk.references[index];
                let target = r.catchable.get_mut(&reference.to).unwrap();
                let before = target.len();
                target.extend(reference.catching.iter().copied());
                target.extend(labels.iter().copied());
                let mut changed = target.len() != before;
                if recovered {
                    changed |= r.recovered.insert(reference.to);
                }
                if changed {
                    work.push_back(reference.to);
                }
            }
        }
        work.extend(order.iter().copied());
        while let Some(name) = work.pop_front() {
            let rule = cx.rules[&name];
            let mode = recovery(rule);
            let mut changed = false;
            if !r.always.contains(&name)
                && r.always_body(&rule.body)
                && (mode.is_none() || !r.raisable[&name].contains(COMMIT))
            {
                changed |= r.always.insert(name);
            }
            if !r.only.contains(&name) && r.only_body(&rule.body) && mode.is_none_or(|sync| sync) {
                changed |= r.only.insert(name);
            }
            if changed {
                work.extend(r.into[&name].iter().map(|&i| walk.references[i].from));
            }
        }
        r
    }

    fn uncaught(&self, site: &Site<'a>) -> bool {
        let Some(item) = repeated(site.atom) else {
            return false;
        };
        if !self.only_raises(item) {
            return false;
        }
        let mut kinds = BTreeSet::new();
        match item {
            ResolvedAtom::Commit { body, .. } => {
                kinds.insert(COMMIT);
                kinds.extend(self.raised_in(site.rule, body));
            }
            ResolvedAtom::Label { label, body, .. } => {
                kinds.insert(label.as_str());
                kinds.extend(self.raised_in(site.rule, body));
            }
            _ => match self.cx.rule_ref(item) {
                Some(name) if self.only.contains(&name) && !self.always.contains(&name) => {
                    kinds.extend(self.raisable[&name].iter().copied());
                }
                _ => return false,
            },
        }
        let catching = site.catching.as_ref().unwrap();
        !kinds.iter().any(|kind| {
            if *kind == COMMIT {
                self.recovered.contains(&site.rule)
            } else {
                catching.contains(kind) || self.catchable[&site.rule].contains(kind)
            }
        })
    }

    fn raised_in(&self, rule: SymbolId, body: &'a ResolvedBody) -> BTreeSet<&'a str> {
        let mut walk = Walk::default();
        walk.body(self.cx, rule, body, &BTreeSet::new());
        let mut kinds = BTreeSet::new();
        for site in walk.sites.iter().filter(|s| s.catching.is_none()) {
            match site.atom {
                ResolvedAtom::Commit { .. } => {
                    kinds.insert(COMMIT);
                }
                ResolvedAtom::Label { label, .. } => {
                    kinds.insert(label.as_str());
                }
                _ => {}
            }
        }
        for reference in &walk.references {
            kinds.extend(self.raisable[&reference.to].iter().copied());
        }
        kinds
    }

    fn nullable_body(&self, body: &ResolvedBody) -> bool {
        body.alternatives
            .iter()
            .any(|sequence| sequence.iter().all(|e| self.nullable_atom(&e.atom)))
    }

    fn nullable_atom(&self, atom: &ResolvedAtom) -> bool {
        use ResolvedAtom as A;
        match atom {
            // 通常の文法の `''` は Classic の WordParser("") と同じく必ず失敗する（#749）。
            A::Literal { value, .. } => value.is_empty() && self.cx.empty_literal_succeeds,
            A::Error { .. } => false,
            A::Ref { symbol, .. } => {
                !self.cx.rules.contains_key(symbol) || self.nullable.contains(symbol)
            }
            A::OwnedCapture { body, .. }
            | A::CaptureScope { body, .. }
            | A::Group { body, .. }
            | A::Commit { body, .. }
            | A::Label { body, .. }
            | A::Catch { choice: body, .. } => self.nullable_body(body),
            A::OneOrMore { body, .. } => self.nullable_atom(body),
            A::Bounded { body, min, .. } => *min == 0 || self.nullable_atom(body),
            A::Separated { element, .. } => self.nullable_atom(element),
            A::Optional { .. } | A::Repeat { .. } | A::Replay { .. } => true,
        }
    }

    /// 通常失敗せず、成功すると必ず入力を消費する。
    fn only_raises(&self, atom: &ResolvedAtom) -> bool {
        match atom {
            ResolvedAtom::Commit { body, .. } | ResolvedAtom::Label { body, .. } => {
                !self.nullable_body(body)
            }
            _ if self
                .cx
                .rule_ref(atom)
                .is_some_and(|n| self.only.contains(&n)) =>
            {
                true
            }
            _ => self.always_raises(atom),
        }
    }

    fn always_raises(&self, atom: &ResolvedAtom) -> bool {
        if let Some(item) = repeated(atom) {
            return self.only_raises(item);
        }
        self.cx
            .rule_ref(atom)
            .is_some_and(|n| self.always.contains(&n))
    }

    fn only_body(&self, body: &ResolvedBody) -> bool {
        match sole(body) {
            Some([single]) => self.only_raises(&single.atom),
            Some([first, ..]) => self.always_raises(&first.atom),
            _ => false,
        }
    }

    fn always_body(&self, body: &ResolvedBody) -> bool {
        sole(body).is_some_and(|elements| self.always_raises(&elements[0].atom))
    }
}

fn sole(body: &ResolvedBody) -> Option<&[ResolvedElement]> {
    match body.alternatives.as_slice() {
        [sequence] if !sequence.is_empty() => Some(sequence),
        _ => None,
    }
}

/// 無制限の反復（`{ X }`、`X*`、`X+`、`X{n,}`）の項目。
fn repeated(atom: &ResolvedAtom) -> Option<&ResolvedAtom> {
    match atom {
        ResolvedAtom::Repeat { body, .. } => match sole(body) {
            Some([item]) => Some(&item.atom),
            _ => None,
        },
        ResolvedAtom::OneOrMore { body, .. }
        | ResolvedAtom::Bounded {
            body, max: None, ..
        } => Some(body),
        _ => None,
    }
}
