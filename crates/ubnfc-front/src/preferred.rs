//! 候補 snapshot（#189）の呼出し位置の深さ。
//!
//! 固定 Classic の `rust/unlaxer-generator/src/preferred_plan.rs` を解決済みの文法の上に写す。
//! 深さは規則の木でなく、Classic（Java）の token tree の包みの数で数える。最適化後の式からは
//! 決めず、原文の形だけから決める。区切り付き反復の 2 個目以降の加算（+2）は、区切りと要素の組の
//! 式（`…/lower/separated/2`）の加算値として持つ。

use crate::ir::{ExprNode, Semantics, SourceCallSite, SourceCandidate, SourceProjection};
use crate::lower::{LowerError, SEPARATED_PAIR};
use crate::resolve::{
    ResolvedAtom as A, ResolvedBody, ResolvedElement, ResolvedGrammar, ResolvedRule, SymbolId,
};
use crate::syntax::ast::Annotation;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet};

/// 1 つの呼出し位置が持てる深さの上限（Classic と同じ）。
pub const MAX_DEPTH: u64 = 4096;

fn error(code: &str, message: impl Into<String>) -> LowerError {
    LowerError::Error {
        code: code.into(),
        message: message.into(),
        source: None,
    }
}

/// 呼出し位置 1 つ。`sole` は、右結合の規則で右側が無かったとき（呼出しが 1 つだけ）の深さ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Call {
    target: SymbolId,
    depth: u64,
    sole: Option<u64>,
}

/// `grammar` は lower と同じ前処理（[`crate::lower::source_grammar`]）を済ませたもの。
pub(crate) fn project(
    grammar: &ResolvedGrammar,
    semantics: &Semantics,
) -> Result<SourceProjection, LowerError> {
    let rules: Vec<&ResolvedRule> = grammar.grammars.iter().flat_map(|g| &g.rules).collect();
    if rules.len() != semantics.rules.len() {
        return Err(error(
            "E-PREFERRED-CALL-SITE",
            "規則の数が IR と一致しません",
        ));
    }
    let ids: BTreeMap<SymbolId, &str> = rules
        .iter()
        .zip(&semantics.rules)
        .map(|(r, ir)| (r.id, ir.symbol_id.as_str()))
        .collect();
    let shapes = Shapes::new(&rules);
    let calls = calls(&rules, &shapes)?;
    let mut call_sites = Vec::new();
    for ((rule, ir), calls) in rules.iter().zip(&semantics.rules).zip(&calls) {
        let mismatch = || {
            error(
                "E-PREFERRED-CALL-SITE",
                format!(
                    "{}: 原文の規則呼出しが IR の式と対応しません（候補 snapshot は使えません）",
                    rule.name
                ),
            )
        };
        if semantics
            .normalizations
            .iter()
            .any(|n| n.rule_id == ir.symbol_id)
        {
            return Err(mismatch());
        }
        let mut pending = calls.iter();
        for expr in semantics
            .expressions
            .iter()
            .filter(|e| e.rule_id == ir.symbol_id)
        {
            let (depth, sole) = match &expr.node {
                ExprNode::RuleRef { symbol_id } => {
                    let call = pending.next().ok_or_else(mismatch)?;
                    if ids.get(&call.target) != Some(&symbol_id.as_str())
                        || !(1..=MAX_DEPTH).contains(&call.depth)
                    {
                        return Err(mismatch());
                    }
                    (call.depth, call.sole)
                }
                _ if expr.id.as_str().ends_with(SEPARATED_PAIR) => (2, None),
                _ => continue,
            };
            call_sites.push(SourceCallSite {
                expr_id: expr.id.clone(),
                depth,
                sole_depth: sole,
            });
        }
        if pending.next().is_some() {
            return Err(mismatch());
        }
    }
    let mut candidate_rules = Vec::new();
    for (rule, ir) in rules.iter().zip(&semantics.rules) {
        if ir.skip {
            continue;
        }
        let has = |test: fn(&Annotation) -> bool| rule.annotations.iter().any(test);
        // 根の enum は、Classic の生成する包み（`<規則名>Node`）が候補になる。
        let wrapper = has(|a| matches!(a, Annotation::Enum { .. }))
            && has(|a| matches!(a, Annotation::Root { .. }));
        if wrapper || has(|a| matches!(a, Annotation::Mapping { .. })) {
            candidate_rules.push(SourceCandidate {
                rule_id: ir.symbol_id.clone(),
                name: wrapper.then(|| format!("{}Node", rule.name)),
            });
        }
    }
    let mut projection = SourceProjection {
        call_sites,
        candidate_rules,
        fingerprint: String::new(),
    };
    projection.fingerprint = projection.expected_fingerprint();
    Ok(projection)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Empty,
    Text,
    Node,
    Value,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Count {
    One,
    Optional,
    Many,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape(Kind, Count);

const TEXT: Shape = Shape(Kind::Text, Count::One);
/// 省略できる枝。文字列の候補とは別に扱う。
const EMPTY: Shape = Shape(Kind::Empty, Count::Optional);

fn widest(a: Count, b: Count) -> Count {
    if a == Count::Many || b == Count::Many {
        Count::Many
    } else if a == Count::Optional || b == Count::Optional {
        Count::Optional
    } else {
        Count::One
    }
}
fn wrap(shape: Shape, count: Count) -> Shape {
    if shape.0 == Kind::Text {
        shape
    } else {
        Shape(shape.0, widest(shape.1, count))
    }
}
fn merge(a: Shape, b: Shape, sequence: bool) -> Shape {
    Shape(
        if a.0 == b.0 { a.0 } else { Kind::Value },
        if sequence {
            Count::Many
        } else {
            widest(a.1, b.1)
        },
    )
}

struct Shapes<'a> {
    rules: BTreeMap<SymbolId, &'a ResolvedRule>,
    recursive: OnceCell<Result<BTreeMap<SymbolId, Shape>, LowerError>>,
}

fn skipped(rule: &ResolvedRule) -> bool {
    rule.annotations
        .iter()
        .any(|a| matches!(a, Annotation::Skip { .. }))
}
fn mapped(rule: &ResolvedRule) -> bool {
    rule.annotations
        .iter()
        .any(|a| matches!(a, Annotation::Mapping { .. } | Annotation::Enum { .. }))
}
/// 1 要素の本体の要素。
fn one(body: &ResolvedBody) -> Option<&A> {
    match body.alternatives.as_slice() {
        [sequence] => match sequence.as_slice() {
            [element] => Some(&element.atom),
            _ => None,
        },
        _ => None,
    }
}
type Sequence = Vec<ResolvedElement>;

/// CATCH の本体と代わりの候補を 1 列に並べたもの（Classic の choice）。resolve はそれぞれを group にした
/// 2 候補で持つ。
fn catch_operands(choice: &ResolvedBody) -> impl Iterator<Item = &ResolvedBody> {
    choice
        .alternatives
        .iter()
        .filter_map(|sequence| match sequence.as_slice() {
            [ResolvedElement {
                atom: A::Group { body, .. },
                ..
            }] => Some(body),
            _ => None,
        })
}
fn sequences(body: &ResolvedBody) -> Vec<&Sequence> {
    body.alternatives.iter().collect()
}
fn catch_sequences(choice: &ResolvedBody) -> Vec<&Sequence> {
    catch_operands(choice)
        .flat_map(|body| &body.alternatives)
        .collect()
}
/// 中身の本体をそのまま値の形にする包み。
fn transparent(atom: &A) -> Option<&ResolvedBody> {
    match atom {
        A::Group { body, .. }
        | A::OwnedCapture { body, .. }
        | A::CaptureScope { body, .. }
        | A::Commit { body, .. }
        | A::Label { body, .. }
        | A::Catch { choice: body, .. } => Some(body),
        _ => None,
    }
}

impl<'a> Shapes<'a> {
    fn new(rules: &[&'a ResolvedRule]) -> Self {
        Self {
            rules: rules.iter().map(|r| (r.id, *r)).collect(),
            recursive: OnceCell::new(),
        }
    }
    /// 再帰する規則の形。必要になったときに 1 度だけ有限固定点を解く。
    fn fixed(&self, id: SymbolId) -> Result<Shape, LowerError> {
        self.recursive
            .get_or_init(|| self.fixed_point())
            .as_ref()
            .map(|shapes| shapes[&id])
            .map_err(Clone::clone)
    }
    fn fixed_point(&self) -> Result<BTreeMap<SymbolId, Shape>, LowerError> {
        let terminal = |rule: &ResolvedRule| {
            if skipped(rule) {
                Some(TEXT)
            } else if mapped(rule) {
                Some(Shape(Kind::Node, Count::One))
            } else {
                None
            }
        };
        let mut current: BTreeMap<SymbolId, Option<Shape>> = self
            .rules
            .iter()
            .map(|(id, rule)| (*id, terminal(rule)))
            .collect();
        let mut work = 0;
        for _ in 0..4 * self.rules.len() + 4 {
            let mut next = current.clone();
            for (id, rule) in &self.rules {
                if terminal(rule).is_none() {
                    next.insert(*id, fixed_body(&rule.body, &current, &mut work, 0)?);
                }
            }
            if next == current {
                return Ok(next
                    .into_iter()
                    .map(|(id, s)| (id, s.filter(|s| s.0 != Kind::Empty).unwrap_or(TEXT)))
                    .collect());
            }
            current = next;
        }
        Err(recursive("transparent shape analysis did not converge"))
    }
    /// 規則が写像された値を 1 つでも持つか。`visited` は枝を戻っても消さない。
    fn contains_mapped(&self, id: SymbolId, visited: &mut HashSet<SymbolId>) -> bool {
        if !visited.insert(id) {
            return false;
        }
        let Some(rule) = self.rules.get(&id) else {
            return false;
        };
        !skipped(rule) && (mapped(rule) || self.body_contains(&rule.body, visited))
    }
    fn body_contains(&self, body: &ResolvedBody, visited: &mut HashSet<SymbolId>) -> bool {
        body.alternatives
            .iter()
            .flatten()
            .any(|e| self.atom_contains(&e.atom, visited))
    }
    fn atom_contains(&self, atom: &A, visited: &mut HashSet<SymbolId>) -> bool {
        match atom {
            A::Ref { symbol, .. } => self.contains_mapped(*symbol, visited),
            A::Optional { body, .. } | A::Repeat { body, .. } => self.body_contains(body, visited),
            A::OneOrMore { body, .. } | A::Bounded { body, .. } => {
                self.atom_contains(body, visited)
            }
            A::Separated {
                element, separator, ..
            } => self.atom_contains(element, visited) || self.atom_contains(separator, visited),
            _ => transparent(atom).is_some_and(|body| self.body_contains(body, visited)),
        }
    }
    fn body(&self, body: &ResolvedBody, seen: &mut HashSet<SymbolId>) -> Result<Shape, LowerError> {
        let mut result: Option<Shape> = None;
        for sequence in &body.alternatives {
            let candidate = self.sequence(sequence, seen)?;
            result = Some(result.map_or(candidate, |r| merge(r, candidate, false)));
        }
        Ok(result.unwrap_or(TEXT))
    }
    fn sequence(
        &self,
        sequence: &[ResolvedElement],
        seen: &mut HashSet<SymbolId>,
    ) -> Result<Shape, LowerError> {
        let mut result: Option<Shape> = None;
        for element in sequence {
            let candidate = self.atom(&element.atom, seen)?;
            if candidate.0 != Kind::Text {
                result = Some(result.map_or(candidate, |r| merge(r, candidate, true)));
            }
        }
        Ok(result.unwrap_or(TEXT))
    }
    fn atom(&self, atom: &A, seen: &mut HashSet<SymbolId>) -> Result<Shape, LowerError> {
        Ok(match atom {
            A::Ref { symbol, .. } => {
                let Some(rule) = self.rules.get(symbol) else {
                    return Ok(TEXT);
                };
                if skipped(rule) {
                    return Ok(TEXT);
                }
                if mapped(rule) {
                    return Ok(Shape(Kind::Node, Count::One));
                }
                if !self.contains_mapped(*symbol, &mut HashSet::new()) {
                    return Ok(TEXT);
                }
                if !seen.insert(*symbol) {
                    return self.fixed(*symbol);
                }
                let shape = self.body(&rule.body, seen)?;
                seen.remove(symbol);
                shape
            }
            A::Optional { body, .. } => wrap(self.body(body, seen)?, Count::Optional),
            A::Repeat { body, .. } => wrap(self.body(body, seen)?, Count::Many),
            A::OneOrMore { body, .. }
            | A::Bounded { body, .. }
            | A::Separated { element: body, .. } => wrap(self.atom(body, seen)?, Count::Many),
            _ => match transparent(atom) {
                Some(body) => self.body(body, seen)?,
                None => TEXT,
            },
        })
    }
    fn of_body(&self, body: &ResolvedBody) -> Result<Shape, LowerError> {
        self.body(body, &mut HashSet::new())
    }
    /// capture の値の形（量指定の包みを除いた中身）。
    fn site(&self, atom: &A) -> Result<Shape, LowerError> {
        match atom {
            A::Optional { body, .. } | A::Repeat { body, .. } => match one(body) {
                Some(atom) => self.site(atom),
                None => self.of_body(body),
            },
            A::OneOrMore { body, .. }
            | A::Bounded { body, .. }
            | A::Separated { element: body, .. } => self.site(body),
            _ => self.atom(atom, &mut HashSet::new()),
        }
    }
}

fn recursive(message: &str) -> LowerError {
    error("E-RECURSIVE-SHAPE", message)
}
/// 有限導出が未確定の枝は None（Classic `fixed_body`）。
fn fixed_body(
    body: &ResolvedBody,
    state: &BTreeMap<SymbolId, Option<Shape>>,
    work: &mut usize,
    depth: usize,
) -> Result<Option<Shape>, LowerError> {
    check_work(work, depth)?;
    let mut result: Option<Shape> = None;
    let depth = depth + usize::from(body.alternatives.len() != 1);
    for sequence in &body.alternatives {
        check_work(work, depth)?;
        let mut value = Some(EMPTY);
        let mut has_text = false;
        for element in sequence {
            match fixed_atom(&element.atom, state, work, depth + 1)? {
                None => {
                    value = None;
                    break;
                }
                Some(s) if s.0 == Kind::Text => has_text = true,
                Some(s) => value = value.map(|v| fixed_join(v, s, true)),
            }
        }
        if has_text && value == Some(EMPTY) {
            value = Some(TEXT);
        }
        if let Some(candidate) = value {
            result = Some(result.map_or(candidate, |r| fixed_join(r, candidate, false)));
        }
    }
    Ok(result)
}
fn fixed_atom(
    atom: &A,
    state: &BTreeMap<SymbolId, Option<Shape>>,
    work: &mut usize,
    depth: usize,
) -> Result<Option<Shape>, LowerError> {
    check_work(work, depth)?;
    Ok(match atom {
        A::Ref { symbol, .. } => state.get(symbol).map_or(Some(TEXT), |shape| *shape),
        A::Optional { body, span, .. } | A::Repeat { body, span } => {
            // 後置の `?` / `*` は選択の本体を挟まない（範囲の先頭が中身と同じ）。
            let child = match one(body).filter(|atom| atom.span().start == span.start) {
                Some(child) => {
                    check_work(work, depth + 1)?;
                    fixed_atom(child, state, work, depth + 2)?
                }
                None => fixed_body(body, state, work, depth + 1)?,
            };
            let count = if matches!(atom, A::Optional { .. }) {
                Count::Optional
            } else {
                Count::Many
            };
            fixed_wrap(child, count, true)
        }
        A::OneOrMore { body, .. } => fixed_wrap(
            fixed_atom(body, state, work, depth + 1)?,
            Count::Many,
            false,
        ),
        A::Bounded { body, min, .. } => fixed_wrap(
            fixed_atom(body, state, work, depth + 1)?,
            Count::Many,
            *min == 0,
        ),
        A::Separated {
            element, separator, ..
        } => {
            if matches!(fixed_atom(separator, state, work, depth + 1)?, Some(s) if s.0 != Kind::Text && s.0 != Kind::Empty)
            {
                return Err(error(
                    "E-PREFERRED-SEPARATOR",
                    "写像された値を持つ区切りは候補 snapshot では使えません",
                ));
            }
            fixed_wrap(
                fixed_atom(element, state, work, depth + 1)?,
                Count::Many,
                false,
            )
        }
        _ => match transparent(atom) {
            Some(body) => fixed_body(body, state, work, depth + 1)?,
            None => Some(TEXT),
        },
    })
}
fn fixed_wrap(shape: Option<Shape>, count: Count, nullable: bool) -> Option<Shape> {
    match shape {
        None if nullable => Some(EMPTY),
        Some(s) if s.0 == Kind::Empty => Some(s),
        other => other.map(|s| wrap(s, count)),
    }
}
fn fixed_join(a: Shape, b: Shape, sequence: bool) -> Shape {
    let other = match (a.0, b.0) {
        (Kind::Empty, _) => b,
        (_, Kind::Empty) => a,
        _ => return merge(a, b, sequence),
    };
    if sequence {
        other
    } else {
        wrap(other, Count::Optional)
    }
}
fn check_work(work: &mut usize, depth: usize) -> Result<(), LowerError> {
    *work += 1;
    if *work > 1_000_000 {
        return Err(recursive("analysis work exceeds 1000000"));
    }
    if depth > 256 {
        return Err(recursive("expression depth exceeds 256"));
    }
    Ok(())
}

/// 規則 1 つの、深さを 1 つ増やす要素と列（番地で区別する）。
struct Plan<'a> {
    shapes: &'a Shapes<'a>,
    nested: bool,
    atoms: HashSet<*const A>,
    sequences: HashSet<*const Sequence>,
    sites: Vec<&'a A>,
}
impl<'a> Plan<'a> {
    fn bind(&mut self, atom: &A) {
        self.atoms.insert(atom);
    }
    fn bound(&self, atom: &A) -> bool {
        self.atoms.contains(&std::ptr::from_ref(atom))
    }
    /// capture の値になる要素に印を付ける。
    fn bind_values(&mut self, atom: &A) {
        match atom {
            A::Optional { body, .. } | A::Repeat { body, .. } => {
                if let Some(atom) = one(body) {
                    self.bind_values(atom);
                }
            }
            A::OneOrMore { body, .. }
            | A::Bounded { body, .. }
            | A::Separated { element: body, .. } => self.bind_values(body),
            _ => self.bind(atom),
        }
    }
    fn visit(&mut self, body: &'a ResolvedBody) {
        for element in body.alternatives.iter().flatten() {
            if element.capture.is_some() {
                self.sites.push(&element.atom);
                if self.nested {
                    self.bind(&element.atom);
                } else {
                    self.bind_values(&element.atom);
                }
            }
            self.visit_atom(&element.atom);
        }
    }
    fn visit_atom(&mut self, atom: &'a A) {
        match atom {
            A::Optional { body, .. } | A::Repeat { body, .. } => self.visit(body),
            A::OneOrMore { body, .. } | A::Bounded { body, .. } => self.visit_atom(body),
            A::Separated {
                element, separator, ..
            } => {
                self.visit_atom(element);
                self.visit_atom(separator);
            }
            _ => {
                if let Some(body) = transparent(atom) {
                    self.visit(body);
                }
            }
        }
    }
    /// 意味値の集まりを作る文法で、Classic が値の境界として足す包み。
    fn semantic_body(&mut self, body: &ResolvedBody) -> Result<(), LowerError> {
        self.semantic_sequences(
            &sequences(body),
            self.shapes.of_body(body)?.0 == Kind::Value,
        )
    }
    fn semantic_sequences(&mut self, body: &[&Sequence], mixed: bool) -> Result<(), LowerError> {
        for sequence in body.iter().copied() {
            if mixed && self.shapes.sequence(sequence, &mut HashSet::new())?.0 == Kind::Text {
                match sequence.as_slice() {
                    [element] => self.bind(&element.atom),
                    _ => {
                        self.sequences.insert(std::ptr::from_ref(sequence));
                    }
                }
            }
            for element in sequence {
                self.semantic_atom(&element.atom)?;
            }
        }
        Ok(())
    }
    fn semantic_item(&mut self, atom: &A) -> Result<(), LowerError> {
        let shape = self.shapes.atom(atom, &mut HashSet::new())?;
        if shape.0 == Kind::Value && shape.1 != Count::Many {
            self.bind(atom);
        }
        self.semantic_atom(atom)
    }
    fn semantic_atom(&mut self, atom: &A) -> Result<(), LowerError> {
        match atom {
            A::Optional { body, .. } | A::Repeat { body, .. } => {
                let shape = self.shapes.of_body(body)?;
                if shape.0 == Kind::Value && shape.1 != Count::Many {
                    if let Some(atom) = one(body) {
                        self.bind(atom);
                    }
                }
                self.semantic_body(body)
            }
            A::OneOrMore { body, .. } | A::Bounded { body, .. } => self.semantic_item(body),
            A::Separated {
                element, separator, ..
            } => {
                self.semantic_item(element)?;
                self.semantic_atom(separator)
            }
            A::Catch { choice, .. } => {
                let mixed = self.shapes.of_body(choice)?.0 == Kind::Value;
                self.semantic_sequences(&catch_sequences(choice), mixed)
            }
            _ => transparent(atom).map_or(Ok(()), |body| self.semantic_body(body)),
        }
    }
    fn body(&self, body: &ResolvedBody, depth: u64, out: &mut Vec<Call>) {
        self.sequences(&sequences(body), depth, out);
    }
    fn sequences(&self, body: &[&Sequence], depth: u64, out: &mut Vec<Call>) {
        for sequence in body.iter().copied() {
            let extra = if body.len() > 1 && sequence.len() > 1 {
                1 + u64::from(self.sequences.contains(&std::ptr::from_ref(sequence)))
            } else {
                0
            };
            for element in sequence {
                self.atom(&element.atom, depth + extra + 1, out);
            }
        }
    }
    fn call(&self, symbol: SymbolId, depth: u64, out: &mut Vec<Call>) {
        if self.shapes.rules.contains_key(&symbol) {
            out.push(Call {
                target: symbol,
                depth,
                sole: None,
            });
        }
    }
    fn atom(&self, atom: &A, depth: u64, out: &mut Vec<Call>) {
        if self.nested && self.bound(atom) {
            return self.nested_atom(atom, depth + 1, out);
        }
        let depth = depth + u64::from(self.bound(atom));
        match atom {
            A::Ref { symbol, .. } => self.call(*symbol, depth, out),
            // CATCH の本体と代わりは、それぞれ独立した group。
            A::Catch { choice, .. } => {
                for body in catch_operands(choice) {
                    self.body(body, depth, out);
                }
            }
            A::OwnedCapture { body, .. } | A::CaptureScope { body, .. } | A::Commit { body, .. } | A::Label { body, .. } => {
                match one(body).filter(|atom| matches!(atom, A::Ref { symbol, .. } if self.shapes.rules.contains_key(symbol))) {
                    Some(child) => self.atom(child, depth, out),
                    None => self.body(body, depth, out),
                }
            }
            A::Group { body, .. } => self.body(body, depth, out),
            A::Optional { body, .. } => match one(body).filter(|atom| matches!(atom, A::Ref { .. } | A::Literal { .. })) {
                Some(child) => self.atom(child, depth + 1, out),
                None => self.body(body, depth + 1, out),
            },
            A::Repeat { body, .. } => match one(body).filter(|atom| matches!(atom, A::Ref { .. })) {
                Some(child) => self.atom(child, depth + 1, out),
                None => self.body(body, depth + 1, out),
            },
            A::OneOrMore { body, .. } | A::Bounded { body, .. } => {
                let extra = if matches!(**body, A::Ref { .. }) { 1 } else { 2 };
                self.atom(body, depth + extra, out);
            }
            A::Separated { element, separator, .. } => {
                self.atom(element, depth + 1, out);
                // Classic は +3。2 個目以降の組の +2 を除いた分。
                self.atom(separator, depth + 1, out);
            }
            A::Literal { .. } | A::Error { .. } | A::Replay { .. } => {}
        }
    }
    fn nested_atom(&self, atom: &A, depth: u64, out: &mut Vec<Call>) {
        match atom {
            A::Optional { body, .. } | A::Repeat { body, .. } => {
                self.nested_body(body, depth + 2, out)
            }
            A::OneOrMore { body, .. } | A::Bounded { body, .. } => {
                self.nested_atom(body, depth + 2, out)
            }
            A::Separated {
                element, separator, ..
            } => {
                self.nested_atom(element, depth + 2, out);
                // Classic は +5。2 個目以降の組の +2 を除いた分。
                self.atom(separator, depth + 3, out);
            }
            A::Ref { symbol, .. } => self.call(*symbol, depth + 1, out),
            A::Catch { choice, .. } => self.sequences(&catch_sequences(choice), depth + 1, out),
            _ => {
                if let Some(body) = transparent(atom) {
                    self.nested_body(body, depth, out);
                }
            }
        }
    }
    fn nested_body(&self, body: &ResolvedBody, depth: u64, out: &mut Vec<Call>) {
        match one(body) {
            Some(child) => self.nested_atom(child, depth, out),
            None => self.body(body, depth + 1, out),
        }
    }
}

/// 規則ごとの、原文の順の呼出し（トークンの参照を除く）。
fn calls(rules: &[&ResolvedRule], shapes: &Shapes<'_>) -> Result<Vec<Vec<Call>>, LowerError> {
    let annotated =
        |rule: &ResolvedRule, test: fn(&Annotation) -> bool| rule.annotations.iter().any(test);
    let mut plans: Vec<Plan<'_>> = Vec::new();
    for rule in rules {
        let mut plan = Plan {
            shapes,
            nested: annotated(
                rule,
                |a| matches!(a, Annotation::Simple { name, .. } if name == crate::nested::ANNOTATION),
            ),
            atoms: HashSet::new(),
            sequences: HashSet::new(),
            sites: Vec::new(),
        };
        plan.visit(&rule.body);
        plans.push(plan);
    }
    let mut semantic = false;
    'rules: for (plan, rule) in plans.iter().zip(rules) {
        if annotated(rule, |a| {
            matches!(
                a,
                Annotation::LeftAssoc { .. } | Annotation::RightAssoc { .. }
            )
        }) {
            continue;
        }
        for atom in &plan.sites {
            let shape = shapes.site(atom)?;
            if shape.0 != Kind::Text && shape.1 != Count::One {
                semantic = true;
                break 'rules;
            }
        }
    }
    let mut out = Vec::new();
    for (plan, rule) in plans.iter_mut().zip(rules) {
        if semantic && !plan.nested {
            plan.semantic_body(&rule.body)?;
        }
        let mut calls = Vec::new();
        if annotated(rule, |a| matches!(a, Annotation::RightAssoc { .. })) {
            // 右結合 `Base { Op Self }` は Java では `Base Op Self | Base`。右側があれば全部が深さ 2 から、
            // 無ければ Base が深さ 1 から数える。
            let shape = || {
                error(
                    "E-PREFERRED-CALL-SITE",
                    format!("{}: 右結合の正規形ではありません", rule.name),
                )
            };
            let [sequence] = rule.body.alternatives.as_slice() else {
                return Err(shape());
            };
            let [base, tail] = sequence.as_slice() else {
                return Err(shape());
            };
            let A::Repeat { body, .. } = &tail.atom else {
                return Err(shape());
            };
            let [tail] = body.alternatives.as_slice() else {
                return Err(shape());
            };
            let mut sole = Vec::new();
            plan.atom(&base.atom, 2, &mut calls);
            plan.atom(&base.atom, 1, &mut sole);
            for (call, sole) in calls.iter_mut().zip(sole) {
                call.sole = Some(sole.depth);
            }
            for element in tail {
                plan.atom(&element.atom, 2, &mut calls);
            }
        } else {
            plan.body(&rule.body, 0, &mut calls);
        }
        out.push(calls);
    }
    Ok(out)
}
