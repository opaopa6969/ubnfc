//! Classic の引数付き規則の事前検査。実体化名は衝突と共有の検査にだけ使う。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::syntax::{ast::*, SourceMap, SyntaxError};

use super::{ELEMENT_LIMIT, NESTING_LIMIT};

const RESERVED: [&str; 7] = [
    "CAPTURE",
    "SAME_AS",
    "CAPTURE_SCOPE",
    "COMMIT",
    "LABEL",
    "CATCH",
    "ERROR",
];

/// 値渡しの実引数を雛形の CAPTURE へ運ぶ隠れた名前渡しの引数の接頭辞。NUL は識別子に
/// 現れないので、利用者の名前とは一致しない（Classic `params.rs` の `VALUE_PREFIX`）。
const VALUE_PREFIX: &str = "\u{0}value";

/// 値渡しの引数 `param` の binding 名（Classic と同じ `F(=p)`）。UBNF の識別子には `(`・`=`・`)`
/// が入らないので、利用者の CAPTURE とは名前を共有しない。
pub(crate) fn capture_name(rule: &str, param: &str) -> String {
    format!("{rule}(={param})")
}

fn is_value_param(template: &TemplateDecl, name: &str) -> bool {
    template
        .params
        .iter()
        .zip(&template.by_value)
        .any(|(param, by_value)| *by_value && param == name)
}

fn error(code: &str, span: Span, message: impl std::fmt::Display) -> SyntaxError {
    SyntaxError {
        message: format!("{code}: {message}"),
        span,
        expected: vec![],
    }
}

type CheckResult<T> = Result<T, SyntaxError>;

pub(crate) fn check(source: &str, file: &UbnfFile) -> CheckResult<()> {
    for grammar in &file.grammars {
        if !grammar.templates.iter().any(|template| template.classic) {
            continue;
        }
        let mut checker = Check::new(source, grammar)?;
        checker.uses()?;
        checker.cycles()?;
        // 値渡しの規則の scope に入るユーザーの CAPTURE は、循環の検査の後・展開の前に拒否する（#167）。
        checker.scoped_captures()?;
        // 混在文法の独自雛形は従来の経路を通る。
        if grammar.templates.iter().all(|t| t.classic) {
            checker.instances()?;
        }
    }
    Ok(())
}

/// Classic の綴りの引数付き規則の呼出しごとの instance 名（Classic と同じ `F_<hash>`）。
/// 鍵は呼出しの原文の byte 範囲。ubnfc は雛形を呼出し位置に group として展開するので、
/// `@autoCommit`（#170）はこの表でその group を Classic の instance 規則の参照として扱う。
/// 検査で拒否される文法では、拒否までに作った分だけを返す。
pub(crate) fn instance_names(grammar: &GrammarDecl) -> BTreeMap<(usize, usize), String> {
    let mut sites = BTreeMap::new();
    if !grammar.templates.is_empty() && grammar.templates.iter().all(|t| t.classic) {
        if let Ok(checker) = Check::new("", grammar) {
            let _ = checker.expand_instances(&mut sites);
        }
    }
    sites
}

pub(crate) fn calling_rules(file: &UbnfFile) -> Vec<BTreeSet<usize>> {
    fn has_call(atom: &Atom) -> bool {
        matches!(atom, Atom::Instantiate { classic: true, .. }) || children(atom).any(calls)
    }

    fn calls(body: &RuleBody) -> bool {
        body.alternatives()
            .iter()
            .flat_map(|seq| &seq.elements)
            .any(|element| {
                has_call(&element.atom) || element.separator.as_ref().is_some_and(has_call)
            })
    }

    file.grammars
        .iter()
        .map(|grammar| {
            grammar
                .rules
                .iter()
                .filter(|rule| calls(&rule.body))
                .map(|rule| rule.span.start)
                .collect()
        })
        .collect()
}

struct Check<'a> {
    source: &'a str,
    grammar: &'a GrammarDecl,
    defs: BTreeMap<&'a str, &'a TemplateDecl>,
    known: BTreeSet<&'a str>,
    edges: BTreeMap<&'a str, Vec<(&'a str, Span)>>,
    unknown: Vec<(&'a str, &'a str, Span)>,
}

#[derive(Clone, Copy)]
struct Scope<'a> {
    name: &'a str,
    template: Option<&'a TemplateDecl>,
    argument: Option<Span>,
}

impl<'a> Check<'a> {
    fn new(source: &'a str, grammar: &'a GrammarDecl) -> CheckResult<Self> {
        let known: BTreeSet<_> = grammar
            .rules
            .iter()
            .map(|r| r.name.as_str())
            .chain(grammar.tokens.iter().map(|t| t.name.as_str()))
            .chain(grammar.templates.iter().map(|t| t.name.as_str()))
            .collect();
        let mut counts = BTreeMap::new();
        for name in grammar
            .rules
            .iter()
            .map(|r| r.name.as_str())
            .chain(grammar.tokens.iter().map(|t| t.name.as_str()))
            .chain(grammar.templates.iter().map(|t| t.name.as_str()))
        {
            *counts.entry(name).or_insert(0usize) += 1;
        }
        let mut defs = BTreeMap::new();
        for def in grammar.templates.iter().filter(|t| t.classic) {
            let name = def.name.as_str();
            let at = def.span;
            if RESERVED.contains(&name) {
                return Err(error(
                    "E-PARAM-RESERVED",
                    at,
                    format_args!("parameterized rule name {name} is reserved by a builtin call"),
                ));
            }
            if !def.annotations.is_empty() {
                return Err(error("E-PARAM-ANNOTATION", at,
                    format_args!("parameterized rule {name} cannot have annotations; only transparent rules take parameters")));
            }
            if counts[name] > 1 {
                return Err(error(
                    "E-PARAM-DUPLICATE",
                    at,
                    format_args!("rule {name} is defined more than once"),
                ));
            }
            let mut params = BTreeSet::new();
            for param in &def.params {
                if !params.insert(param) {
                    return Err(error(
                        "E-PARAM-DUPLICATE",
                        at,
                        format_args!("parameter {param} is declared more than once in rule {name}"),
                    ));
                }
                if known.contains(param.as_str()) {
                    return Err(error(
                        "E-PARAM-SHADOW",
                        at,
                        format_args!(
                            "parameter {param} of rule {name} has the same name as a rule or token"
                        ),
                    ));
                }
            }
            defs.insert(name, def);
        }
        Ok(Self {
            source,
            grammar,
            defs,
            known,
            edges: BTreeMap::new(),
            unknown: Vec::new(),
        })
    }

    fn uses(&mut self) -> CheckResult<()> {
        let mut written: Vec<_> = self
            .grammar
            .rules
            .iter()
            .map(|r| (r.span, r.name.as_str(), &r.body, None))
            .chain(
                self.grammar
                    .templates
                    .iter()
                    .filter(|t| t.classic)
                    .map(|t| (t.span, t.name.as_str(), &t.body, Some(t))),
            )
            .collect();
        written.sort_by_key(|(span, ..)| span.start);
        for (_, name, body, template) in written {
            self.check_body(
                body,
                Scope {
                    name,
                    template,
                    argument: None,
                },
            )?;
        }
        Ok(())
    }

    fn check_body(&mut self, body: &'a RuleBody, scope: Scope<'a>) -> CheckResult<()> {
        for element in body.alternatives().iter().flat_map(|s| &s.elements) {
            if let Some(span) = scope
                .argument
                .or(scope.template.map(|t| t.span))
                .filter(|_| element.capture.is_some() || element.typeof_constraint.is_some())
            {
                return Err(error("E-PARAM-CAPTURE", span,
                    "captures and @typeof are not allowed in parameterized rule bodies or call arguments"));
            }
            self.check_atom(&element.atom, scope)?;
            if let Some(separator) = &element.separator {
                self.check_atom(separator, scope)?;
            }
        }
        Ok(())
    }

    fn arity(&self, def: &TemplateDecl, actual: usize, at: Span) -> SyntaxError {
        let (line, column) = SourceMap::new(self.source).line_col(def.span.start);
        error(
            "E-PARAM-ARITY",
            at,
            format_args!(
            "rule {} expects {} argument(s), got {actual}; defined at line {line}, column {column}",
            def.name, def.params.len()),
        )
    }

    fn check_atom(&mut self, atom: &'a Atom, scope: Scope<'a>) -> CheckResult<()> {
        match atom {
            Atom::Instantiate {
                name,
                args,
                classic: true,
                span,
            } => {
                let Some(def) = self.defs.get(name.as_str()) else {
                    return Err(error(
                        "E-PARAM-UNDEFINED",
                        *span,
                        format_args!(
                            "parameterized rule {name} is not defined in grammar {}",
                            self.grammar.name
                        ),
                    ));
                };
                if def.params.len() != args.len() {
                    return Err(self.arity(def, args.len(), *span));
                }
                if scope.template.is_some() {
                    self.edges
                        .entry(scope.name)
                        .or_default()
                        .push((name, *span));
                }
                for arg in args {
                    self.check_atom(
                        arg,
                        Scope {
                            argument: Some(*span),
                            ..scope
                        },
                    )?;
                }
            }
            Atom::Instantiate { args, .. } => {
                for arg in args {
                    self.check_atom(arg, scope)?;
                }
            }
            Atom::Ref {
                namespace: None,
                name,
                span,
            } => {
                if scope.template.is_some_and(|t| t.params.contains(name)) {
                    return Ok(());
                }
                if let Some(def) = self.defs.get(name.as_str()) {
                    return Err(self.arity(def, 0, *span));
                }
                if !self.known.contains(name.as_str()) {
                    if scope.template.is_some() {
                        return Err(error(
                            "E-PARAM-UNDEFINED",
                            *span,
                            format_args!(
                                "rule {} references undefined parameter, rule or token '{name}'",
                                scope.name
                            ),
                        ));
                    }
                    self.unknown.push((scope.name, name, *span));
                }
            }
            Atom::Builtin {
                call: BuiltinCall::SameAs { name },
                span,
            } if scope.template.is_some_and(|t| is_value_param(t, name)) => {
                return Err(error(
                    "E-PARAM-SHADOW",
                    *span,
                    format_args!(
                        "SAME_AS({name}) in rule {} names value parameter {name}; write {name} to replay its value",
                        scope.name
                    ),
                ));
            }
            _ => {
                for child in children(atom) {
                    self.check_body(child, scope)?;
                }
            }
        }
        Ok(())
    }

    fn cycles(&self) -> CheckResult<()> {
        let mut done = BTreeSet::new();
        let mut active = BTreeSet::new();
        for root in self.grammar.templates.iter().filter(|t| t.classic) {
            if done.contains(root.name.as_str()) {
                continue;
            }
            let root = root.name.as_str();
            let mut stack = vec![(root, 0)];
            active.insert(root);
            while let Some((node, next)) = stack.last_mut() {
                if let Some(&(target, span)) =
                    self.edges.get(node).and_then(|edges| edges.get(*next))
                {
                    *next += 1;
                    if active.contains(target) {
                        let cycle = stack
                            .iter()
                            .map(|&(name, _)| name)
                            .skip_while(|name| *name != target)
                            .chain([target])
                            .collect::<Vec<_>>()
                            .join(" -> ");
                        return Err(error(
                            "E-PARAM-CYCLE",
                            span,
                            format_args!(
                                "parameterized call cycle {cycle}; expansion would not terminate"
                            ),
                        ));
                    }
                    if !done.contains(target) {
                        active.insert(target);
                        stack.push((target, 0));
                    }
                } else {
                    active.remove(*node);
                    done.insert(*node);
                    stack.pop();
                }
            }
        }
        Ok(())
    }

    /// 値渡しの規則の `CAPTURE_SCOPE` の中で照合されるユーザーの `CAPTURE` を拒否する（#167）。
    /// Classic `params.rs` の `reject_scoped_captures` と同じ手順で、書いた文法の上で判定する。
    /// 引数付きの規則ごとに、各引数が展開で残るかと、残るならどの値渡しの規則の scope に入るかを
    /// 呼び出し先から順に求め、次に呼び出し元から順に各規則の展開を囲む scope を求める。
    /// scope の集合は「空か」と「辞書順で最小の規則名」だけで持つ（合流が線形で済む）。
    /// 報告は原文の開始位置が最小の `CAPTURE`、同じなら規則名が最小の scope。
    fn scoped_captures(&self) -> CheckResult<()> {
        if !self.defs.values().any(|d| d.by_value.contains(&true)) {
            return Ok(());
        }
        // 呼び出し先が先（引数付き呼び出しのグラフはここでは循環しない）。
        let mut roots: Vec<&TemplateDecl> = self.defs.values().copied().collect();
        roots.sort_by_key(|d| d.span.start);
        let mut order: Vec<&str> = Vec::new();
        let mut state: BTreeMap<&str, u8> = BTreeMap::new();
        for root in roots {
            let root = root.name.as_str();
            if state.contains_key(root) {
                continue;
            }
            state.insert(root, 1);
            let mut stack = vec![(root, 0usize)];
            while let Some(top) = stack.last_mut() {
                let node = top.0;
                let edges = self.edges.get(node).map_or(&[][..], Vec::as_slice);
                let Some(&(target, _)) = edges.get(top.1) else {
                    state.insert(node, 2);
                    order.push(node);
                    stack.pop();
                    continue;
                };
                top.1 += 1;
                if !state.contains_key(target) {
                    state.insert(target, 1);
                    stack.push((target, 0));
                }
            }
        }
        let mut flow = Flow {
            kept: self
                .defs
                .iter()
                .map(|(&n, d)| (n, vec![false; d.params.len()]))
                .collect(),
            scopes: self
                .defs
                .iter()
                .map(|(&n, d)| (n, vec![None; d.params.len()]))
                .collect(),
        };
        for &rule in &order {
            let def = self.defs[rule];
            let mut events = Vec::new();
            flow.body(&def.body, None, &mut events);
            for (event, rel) in events {
                if let Event::Use(name) = event {
                    if let Some(j) = def.params.iter().position(|p| p == name) {
                        flow.kept.get_mut(rule).unwrap()[j] = true;
                        let scopes = flow.scopes.get_mut(rule).unwrap();
                        scopes[j] = least(scopes[j], rel);
                    }
                }
            }
            if def.by_value.contains(&true) {
                for (j, by_value) in def.by_value.iter().enumerate() {
                    let kept = flow.kept.get_mut(rule).unwrap();
                    let scopes = flow.scopes.get_mut(rule).unwrap();
                    if *by_value {
                        // 値渡しの実引数は scope の先頭の CAPTURE で照合される。
                        kept[j] = true;
                        scopes[j] = Some(rule);
                    } else if kept[j] {
                        scopes[j] = least(scopes[j], Some(rule));
                    }
                }
            }
        }
        // 各規則の展開を囲む scope を、呼び出し元から順に求める。
        let mut around: BTreeMap<&str, Least<'_>> = self
            .defs
            .iter()
            .map(|(&n, d)| (n, d.by_value.contains(&true).then_some(n)))
            .collect();
        let bodies: Vec<(&str, &RuleBody)> = self
            .grammar
            .rules
            .iter()
            .filter(|r| !self.defs.contains_key(r.name.as_str()))
            .map(|r| (r.name.as_str(), &r.body))
            .chain(order.iter().rev().map(|&n| (n, &self.defs[n].body)))
            .collect();
        let mut walked = Vec::with_capacity(bodies.len());
        for &(rule, body) in &bodies {
            let mut events = Vec::new();
            flow.body(body, None, &mut events);
            for &(ref event, rel) in &events {
                if let Event::Call(callee) = *event {
                    let outer = least(rel, around.get(rule).copied().flatten());
                    let entry = around.entry(callee).or_insert(None);
                    *entry = least(*entry, outer);
                }
            }
            walked.push((rule, events));
        }
        let mut found: Option<(usize, &str, &str, Span)> = None;
        for (rule, events) in &walked {
            for &(ref event, rel) in events {
                let Event::Capture(name, span) = *event else {
                    continue;
                };
                let Some(scope) = least(rel, around.get(rule).copied().flatten()) else {
                    continue;
                };
                let candidate = (span.start, scope, name, span);
                if found
                    .as_ref()
                    .is_none_or(|l| (candidate.0, candidate.1) < (l.0, l.1))
                {
                    found = Some(candidate);
                }
            }
        }
        match found {
            Some((_, scope, name, span)) => Err(error(
                "E-PARAM-CAPTURE",
                span,
                format_args!(
                    "CAPTURE({name}, ...) cannot appear in the body or call arguments of rule {scope}, whose value parameters restore every capture when it returns"
                ),
            )),
            None => Ok(()),
        }
    }

    fn instances(&self) -> CheckResult<()> {
        self.expand_instances(&mut BTreeMap::new())
    }

    /// 実体化を数えて検査する。`sites` には呼出しの原文の位置ごとの instance 名を積む。
    fn expand_instances(&self, sites: &mut BTreeMap<(usize, usize), String>) -> CheckResult<()> {
        let arity = self
            .defs
            .values()
            .map(|d| d.params.len())
            .max()
            .unwrap_or(0);
        let hidden: Vec<String> = (0..arity).map(|i| format!("{VALUE_PREFIX}{i}")).collect();
        let captures: BTreeMap<&str, Vec<Option<String>>> = self
            .defs
            .iter()
            .map(|(&name, def)| {
                let names = def
                    .params
                    .iter()
                    .zip(&def.by_value)
                    .map(|(param, by_value)| by_value.then(|| capture_name(name, param)))
                    .collect();
                (name, names)
            })
            .collect();
        let templates: BTreeMap<_, _> = self
            .defs
            .iter()
            .map(|(&name, def)| {
                let body = if def.by_value.contains(&true) {
                    value_template(def, &captures[name], &hidden)
                } else {
                    lower_body(&def.body)
                };
                (name, body)
            })
            .collect();
        let mut expander = Instances {
            defs: &self.defs,
            templates: &templates,
            captures: &captures,
            hidden: &hidden,
            known: &self.known,
            names: BTreeSet::new(),
            keys: BTreeMap::new(),
            total: 0,
            sites: BTreeMap::new(),
        };
        let result = self.grammar.rules.iter().try_for_each(|rule| {
            expander
                .body(&lower_body(&rule.body), &BTreeMap::new(), 1)
                .map(drop)
        });
        sites.append(&mut expander.sites);
        result?;
        if let Some((rule, name, span)) = self
            .unknown
            .iter()
            .find(|(_, name, _)| expander.names.contains(*name))
        {
            return Err(error("E-PARAM-UNDEFINED", *span, format_args!(
                "rule {rule} references '{name}', which only names a rule created by parameterized expansion")));
        }
        Ok(())
    }
}

fn children(atom: &Atom) -> impl Iterator<Item = &RuleBody> {
    let (first, second) = match atom {
        Atom::Group { body, .. }
        | Atom::Optional { body, .. }
        | Atom::Repeat { body, .. }
        | Atom::Builtin {
            call:
                BuiltinCall::Capture { body, .. }
                | BuiltinCall::CaptureScope { body }
                | BuiltinCall::Commit { body, .. }
                | BuiltinCall::Label { body, .. },
            ..
        } => (Some(body), None),
        Atom::Builtin {
            call: BuiltinCall::Catch {
                body, alternative, ..
            },
            ..
        } => (Some(body), Some(alternative)),
        _ => (None, None),
    };
    first.into_iter().chain(second)
}

type Body<'a> = Vec<Vec<Expr<'a>>>;

/// Classic の正規形のうち、検査で使う構造だけを保持する。
enum Expr<'a> {
    Literal(String),
    Ref(&'a str),
    Body(String, Body<'a>, String),
    Atoms(String, Vec<Expr<'a>>),
    Catch(Body<'a>, Body<'a>, &'a [String]),
    Call(&'a str, Vec<Body<'a>>, Span),
}

fn lower_body(body: &RuleBody) -> Body<'_> {
    body.alternatives()
        .iter()
        .map(|sequence| sequence.elements.iter().map(lower_element).collect())
        .collect()
}

fn lower_element(element: &Element) -> Expr<'_> {
    let mut atom = lower_atom(&element.atom);
    for quantifier in [&element.postfix_quantifier, &element.quantifier]
        .into_iter()
        .flatten()
    {
        atom = match quantifier {
            Quantifier::Question { .. } => Expr::Body("o(".into(), vec![vec![atom]], ")".into()),
            Quantifier::Star { .. } => Expr::Body("z(".into(), vec![vec![atom]], ")".into()),
            Quantifier::Plus { .. } => Expr::Atoms("p(".into(), vec![atom]),
            Quantifier::Bounded { min, max, .. } => {
                let end = max
                    .filter(|&n| n != i32::MAX as u64)
                    .map_or_else(|| "*".into(), |n| n.to_string());
                Expr::Atoms(format!("b({min},{end},"), vec![atom])
            }
        };
    }
    if let Some(separator) = &element.separator {
        atom = Expr::Atoms("s(".into(), vec![atom, lower_atom(separator)]);
    }
    atom
}

fn codepoints(text: &str) -> String {
    let mut key = String::new();
    for (i, ch) in text.chars().enumerate() {
        if i > 0 {
            key.push('.');
        }
        write!(key, "{:x}", ch as u32).unwrap();
    }
    key
}

fn lower_atom(atom: &Atom) -> Expr<'_> {
    match atom {
        Atom::Ref {
            namespace: None,
            name,
            ..
        } => Expr::Ref(name),
        Atom::Ref {
            namespace: Some(ns),
            name,
            ..
        } => Expr::Literal(format!("r({ns}.{name})")),
        Atom::Literal { value, .. } => Expr::Literal(format!("t({})", codepoints(value))),
        Atom::Error { message, .. } => Expr::Literal(format!("e({})", codepoints(message))),
        Atom::Group { body, .. } => Expr::Body("g(".into(), lower_body(body), ")".into()),
        Atom::Optional { body, .. } => Expr::Body("o(".into(), lower_body(body), ")".into()),
        Atom::Repeat { body, .. } => Expr::Body("z(".into(), lower_body(body), ")".into()),
        Atom::Instantiate {
            name, args, span, ..
        } => Expr::Call(
            name,
            args.iter()
                .map(|arg| match arg {
                    Atom::Group { body, span } if span.start == body.span().start => {
                        lower_body(body)
                    }
                    arg => vec![vec![lower_atom(arg)]],
                })
                .collect(),
            *span,
        ),
        Atom::Builtin { call, .. } => match call {
            BuiltinCall::SameAs { name } => Expr::Literal(format!("y({name})")),
            BuiltinCall::Capture { name, body } => {
                Expr::Body(format!("c({name},"), lower_body(body), ")".into())
            }
            BuiltinCall::CaptureScope { body } => {
                Expr::Body("k(".into(), lower_body(body), ")".into())
            }
            BuiltinCall::Commit { message, body } => {
                let prefix = message
                    .as_ref()
                    .map_or_else(|| "m(".into(), |m| format!("n({},", codepoints(m)));
                Expr::Body(prefix, lower_body(body), ")".into())
            }
            BuiltinCall::Label { label, body } => {
                Expr::Body(format!("l({label},"), lower_body(body), ")".into())
            }
            BuiltinCall::Catch {
                body,
                alternative,
                labels,
            } => Expr::Catch(lower_body(body), lower_body(alternative), labels),
        },
    }
}

#[derive(Clone, Copy)]
struct Size {
    elements: usize,
    depth: usize,
}

impl Size {
    const EMPTY: Self = Self {
        elements: 0,
        depth: 0,
    };
    const ATOM: Self = Self {
        elements: 1,
        depth: 0,
    };

    fn and(self, other: Self) -> Self {
        Self {
            elements: self.elements.saturating_add(other.elements),
            depth: self.depth.max(other.depth),
        }
    }

    fn body(self) -> Self {
        Self {
            depth: self.depth + 1,
            ..self
        }
    }
}

struct Value {
    key: String,
    size: Size,
}

type Env<'a> = BTreeMap<&'a str, Value>;

fn measure_body(body: &Body<'_>, env: &Env<'_>) -> Size {
    body.iter()
        .flatten()
        .fold(Size::EMPTY, |size, atom| size.and(measure_atom(atom, env)))
        .body()
}

fn measure_atom(atom: &Expr<'_>, env: &Env<'_>) -> Size {
    match atom {
        Expr::Ref(name) => env.get(name).map_or(Size::ATOM, |value| value.size),
        Expr::Body(_, body, _) => Size::ATOM.and(measure_body(body, env)),
        Expr::Atoms(_, atoms) => atoms
            .iter()
            .fold(Size::ATOM, |size, atom| size.and(measure_atom(atom, env))),
        Expr::Catch(body, alternative, _) => {
            let size = measure_body(body, env).and(measure_body(alternative, env));
            Size::ATOM.and(size)
        }
        Expr::Literal(_) | Expr::Call(..) => Size::ATOM,
    }
}

struct Instances<'a> {
    defs: &'a BTreeMap<&'a str, &'a TemplateDecl>,
    templates: &'a BTreeMap<&'a str, Body<'a>>,
    /// 値渡しの引数ごとの binding 名（`F(=p)`）。名前渡しの引数は `None`。
    captures: &'a BTreeMap<&'a str, Vec<Option<String>>>,
    /// 値渡しの実引数を雛形の CAPTURE へ運ぶ隠れた引数名。
    hidden: &'a [String],
    known: &'a BTreeSet<&'a str>,
    names: BTreeSet<String>,
    keys: BTreeMap<String, String>,
    total: usize,
    /// 呼出しの原文の位置（byte）ごとの instance 名。
    sites: BTreeMap<(usize, usize), String>,
}

impl Instances<'_> {
    fn body(&mut self, body: &Body<'_>, env: &Env<'_>, level: usize) -> CheckResult<String> {
        let mut key = String::new();
        for (i, sequence) in body.iter().enumerate() {
            if i > 0 {
                key.push('|');
            }
            for (j, atom) in sequence.iter().enumerate() {
                if j > 0 {
                    key.push(' ');
                }
                self.atom(&mut key, atom, env, level)?;
            }
        }
        Ok(key)
    }

    fn atom(
        &mut self,
        out: &mut String,
        atom: &Expr<'_>,
        env: &Env<'_>,
        level: usize,
    ) -> CheckResult<()> {
        match atom {
            Expr::Literal(key) => out.push_str(key),
            Expr::Ref(name) => match env.get(name) {
                Some(value) => out.push_str(&value.key),
                None => write!(out, "r({name})").unwrap(),
            },
            Expr::Body(prefix, body, suffix) => {
                out.push_str(prefix);
                out.push_str(&self.body(body, env, level + 1)?);
                out.push_str(suffix);
            }
            Expr::Atoms(prefix, atoms) => {
                out.push_str(prefix);
                for (i, atom) in atoms.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    self.atom(out, atom, env, level)?;
                }
                out.push(')');
            }
            Expr::Catch(body, alternative, labels) => {
                let body = self.body(body, env, level + 1)?;
                let alternative = self.body(alternative, env, level + 1)?;
                write!(out, "h(g({body}),g({alternative})").unwrap();
                for label in *labels {
                    write!(out, ",{label}").unwrap();
                }
                out.push(')');
            }
            Expr::Call(name, args, span) => {
                let instance = self.call(name, args, *span, env, level)?;
                write!(out, "r({instance})").unwrap();
            }
        }
        Ok(())
    }

    fn charge(
        &mut self,
        size: Size,
        level: usize,
        span: Span,
        what: &str,
        name: &str,
    ) -> CheckResult<()> {
        let inline = level.saturating_add(size.depth);
        if inline > NESTING_LIMIT {
            return Err(error(
                "E-PARAM-LIMIT",
                span,
                format_args!(
                    "{what} of rule {name} nests {inline} levels; the limit is {NESTING_LIMIT}"
                ),
            ));
        }
        self.total = self.total.saturating_add(size.elements);
        if self.total > ELEMENT_LIMIT {
            return Err(error(
                "E-PARAM-LIMIT",
                span,
                format_args!("expanded parameterized rules exceed {ELEMENT_LIMIT} elements"),
            ));
        }
        Ok(())
    }

    fn call(
        &mut self,
        name: &str,
        args: &[Body<'_>],
        span: Span,
        env: &Env<'_>,
        level: usize,
    ) -> CheckResult<String> {
        let sizes: Vec<_> = args.iter().map(|arg| measure_body(arg, env)).collect();
        let combined = sizes.iter().copied().fold(Size::EMPTY, Size::and);
        self.charge(combined, level, span, "argument", name)?;
        let mut key = format!("{name}(");
        let mut replacements = Env::new();
        for (i, ((arg, size), parameter)) in args
            .iter()
            .zip(sizes)
            .zip(&self.defs[name].params)
            .enumerate()
        {
            let rendered = self.body(arg, env, level + 1)?;
            if i > 0 {
                key.push(',');
            }
            key.push_str(&rendered);
            let value = match arg.as_slice() {
                [sequence] if sequence.len() == 1 => Value {
                    key: rendered,
                    size: measure_atom(&sequence[0], env),
                },
                _ => Value {
                    key: format!("g({rendered})"),
                    size: size.and(Size::ATOM),
                },
            };
            match &self.captures[name][i] {
                // 実引数は雛形の CAPTURE に入り、引数の使用はすべて同じ値の SAME_AS になる。
                Some(capture) => {
                    replacements.insert(self.hidden[i].as_str(), value);
                    replacements.insert(
                        parameter,
                        Value {
                            key: format!("y({capture})"),
                            size: Size::ATOM,
                        },
                    );
                }
                None => {
                    replacements.insert(parameter, value);
                }
            }
        }
        key.push(')');
        if let Some(instance) = self.keys.get(&key) {
            self.sites.insert((span.start, span.end), instance.clone());
            return Ok(instance.clone());
        }
        let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
        let instance = format!("{name}_{hash:016x}");
        if self.known.contains(instance.as_str()) || self.names.contains(&instance) {
            return Err(error(
                "E-PARAM-NAME-COLLISION",
                span,
                format_args!(
                    "expanded rule name {instance} collides with another rule, token or expansion"
                ),
            ));
        }
        let template = &self.templates[name];
        self.charge(
            measure_body(template, &replacements),
            level,
            span,
            "expansion",
            name,
        )?;
        self.keys.insert(key, instance.clone());
        self.sites.insert((span.start, span.end), instance.clone());
        self.names.insert(instance.clone());
        self.body(template, &replacements, level + 1)?;
        Ok(instance)
    }
}

/// 書いた本体の走査で出会うもの（scope は走査した本体からの相対）。
enum Event<'a> {
    Use(&'a str),
    Call(&'a str),
    Capture(&'a str, Span),
}

/// 値渡しの規則の集合を、報告に要る「空か」と「辞書順で最小の規則名」だけで持つ。
type Least<'a> = Option<&'a str>;

fn least<'a>(a: Least<'a>, b: Least<'a>) -> Least<'a> {
    match (a, b) {
        (Some(x), Some(y)) => Some(if y < x { y } else { x }),
        (a, None) => a,
        (None, b) => b,
    }
}

/// 引数付きの規則の各引数が展開で残るか（`kept`）と、その規則の展開の中で囲む値の scope（`scopes`）。
/// 使われない名前渡しの引数は中身ごと捨てられるので走査しない。
struct Flow<'a> {
    kept: BTreeMap<&'a str, Vec<bool>>,
    scopes: BTreeMap<&'a str, Vec<Least<'a>>>,
}

impl<'a> Flow<'a> {
    fn body(&self, body: &'a RuleBody, rel: Least<'a>, out: &mut Vec<(Event<'a>, Least<'a>)>) {
        for element in body.alternatives().iter().flat_map(|s| &s.elements) {
            self.atom(&element.atom, rel, out);
            if let Some(separator) = &element.separator {
                self.atom(separator, rel, out);
            }
        }
    }

    fn atom(&self, atom: &'a Atom, rel: Least<'a>, out: &mut Vec<(Event<'a>, Least<'a>)>) {
        match atom {
            Atom::Instantiate {
                name,
                args,
                classic: true,
                ..
            } => {
                let callee = name.as_str();
                out.push((Event::Call(callee), rel));
                let (Some(kept), Some(scopes)) = (self.kept.get(callee), self.scopes.get(callee))
                else {
                    return;
                };
                for (j, argument) in args.iter().enumerate() {
                    if kept.get(j).copied().unwrap_or(false) {
                        self.atom(argument, least(rel, scopes[j]), out);
                    }
                }
            }
            Atom::Ref {
                namespace: None,
                name,
                ..
            } => out.push((Event::Use(name), rel)),
            Atom::Builtin {
                call: BuiltinCall::Capture { name, body },
                span,
            } => {
                out.push((Event::Capture(name, *span), rel));
                self.body(body, rel, out);
            }
            _ => {
                for child in children(atom) {
                    self.body(child, rel, out);
                }
            }
        }
    }
}

/// 値渡しの引数を持つ規則の雛形 `CAPTURE_SCOPE(CAPTURE(F(=p), <隠れた p>) ... body)`
/// （Classic `params.rs` の `value_template`）。定義ごとに 1 回作り、計数と鍵の生成では普通の
/// 定義本体として扱う。選択肢が 1 つの本体は CAPTURE の後に並べ、選択を含むなら group にする。
fn value_template<'a>(
    def: &'a TemplateDecl,
    captures: &[Option<String>],
    hidden: &'a [String],
) -> Body<'a> {
    let mut elements: Vec<Expr<'a>> = captures
        .iter()
        .enumerate()
        .filter_map(|(i, capture)| {
            let capture = capture.as_ref()?;
            Some(Expr::Body(
                format!("c({capture},"),
                vec![vec![Expr::Ref(hidden[i].as_str())]],
                ")".into(),
            ))
        })
        .collect();
    match lower_body(&def.body).as_slice() {
        [_] => elements.extend(lower_body(&def.body).into_iter().next().unwrap()),
        _ => elements.push(Expr::Body("g(".into(), lower_body(&def.body), ")".into())),
    }
    vec![vec![Expr::Body("k(".into(), vec![elements], ")".into())]]
}
