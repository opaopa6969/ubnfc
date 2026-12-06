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
        // 値渡しの展開とその計数は #167 で扱う。混在文法の独自雛形も従来の経路を通る。
        if grammar
            .templates
            .iter()
            .all(|t| t.classic && !t.by_value.contains(&true))
        {
            checker.instances()?;
        }
    }
    Ok(())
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

    fn instances(&self) -> CheckResult<()> {
        let templates: BTreeMap<_, _> = self
            .defs
            .iter()
            .map(|(&name, def)| (name, lower_body(&def.body)))
            .collect();
        let mut expander = Instances {
            defs: &self.defs,
            templates: &templates,
            known: &self.known,
            names: BTreeSet::new(),
            keys: BTreeMap::new(),
            total: 0,
        };
        for rule in &self.grammar.rules {
            expander.body(&lower_body(&rule.body), &BTreeMap::new(), 1)?;
        }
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
    known: &'a BTreeSet<&'a str>,
    names: BTreeSet<String>,
    keys: BTreeMap<String, String>,
    total: usize,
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
            replacements.insert(parameter, value);
        }
        key.push(')');
        if let Some(instance) = self.keys.get(&key) {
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
        self.names.insert(instance.clone());
        self.body(template, &replacements, level + 1)?;
        Ok(instance)
    }
}
