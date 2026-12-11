//! 再帰する規則（写像も注釈も無い helper）の値の形を、規則の参照のグラフ上の有限固定点で求める。
//!
//! 固定 Classic の `RecursiveSemanticShapes`（#582）を解決済みの文法の上に写す。「有限の導出がまだ
//! 分からない」（`None`）と「何も作らない」（[`Shape::EMPTY`]）は文字列の候補と区別する。どちらも
//! 文字列とみなすと、node だけの helper に文字列が混ざり、list が単独の値になる。

use crate::ir::Cardinality;
use crate::lower::LowerError;
use crate::resolve::{ResolvedAtom as A, ResolvedBody, ResolvedRule, SymbolId};
use std::collections::{BTreeMap, BTreeSet};

/// 値の形。`kinds` は値になる種類で、`None` は文字列、`Some` は写像された規則。空は何も作らない。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shape {
    pub kinds: BTreeSet<Option<SymbolId>>,
    pub count: Cardinality,
}
impl Shape {
    pub fn text() -> Self {
        Self {
            kinds: BTreeSet::from([None]),
            count: Cardinality::Scalar,
        }
    }
    /// 写像された規則 1 つの値。
    pub fn node(rule: SymbolId) -> Self {
        Self {
            kinds: BTreeSet::from([Some(rule)]),
            count: Cardinality::Scalar,
        }
    }
    fn empty() -> Self {
        Self {
            kinds: BTreeSet::new(),
            count: Cardinality::Optional,
        }
    }
    pub fn is_text(&self) -> bool {
        self.kinds.len() == 1 && self.kinds.contains(&None)
    }
    fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }
    /// 量指定の包み。文字列と「何も作らない」は個数が増えない。
    fn wrap(mut self, count: Cardinality) -> Self {
        if !self.is_text() && !self.is_empty() {
            self.count = widest(self.count, count);
        }
        self
    }
    fn join(mut self, other: Self, sequence: bool) -> Self {
        let (a, b) = (self.is_empty(), other.is_empty());
        if a || b {
            let value = if a { other } else { self };
            return if sequence {
                value
            } else {
                value.wrap(Cardinality::Optional)
            };
        }
        self.kinds.extend(other.kinds);
        self.count = if sequence {
            Cardinality::List
        } else {
            widest(self.count, other.count)
        };
        self
    }
}
fn widest(a: Cardinality, b: Cardinality) -> Cardinality {
    if a == Cardinality::List || b == Cardinality::List {
        Cardinality::List
    } else if a == Cardinality::Optional || b == Cardinality::Optional {
        Cardinality::Optional
    } else {
        Cardinality::Scalar
    }
}

/// 1 要素の本体の要素。
pub(crate) fn one(body: &ResolvedBody) -> Option<&A> {
    match body.alternatives.as_slice() {
        [sequence] => match sequence.as_slice() {
            [element] => Some(&element.atom),
            _ => None,
        },
        _ => None,
    }
}
/// 中身の本体をそのまま値の形にする包み。
pub(crate) fn transparent(atom: &A) -> Option<&ResolvedBody> {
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

/// 解き方。`terminal` は中を辿らない規則の形、`bounded` は `X{min,max}` の個数、`separator` は
/// 写像された値を持つ区切りの扱い（エラーにするならその内容）。
pub(crate) struct Solver<'a> {
    pub rules: BTreeMap<SymbolId, &'a ResolvedRule>,
    pub terminal: &'a dyn Fn(&ResolvedRule) -> Option<Shape>,
    pub bounded: fn(u64, Option<u64>) -> Cardinality,
    pub separator: Option<LowerError>,
}

type State = BTreeMap<SymbolId, Option<Shape>>;

impl Solver<'_> {
    /// すべての規則の形。有限の導出が無い規則は文字列とみなす。
    pub fn solve(&self) -> Result<BTreeMap<SymbolId, Shape>, LowerError> {
        let mut current: State = self
            .rules
            .iter()
            .map(|(id, rule)| (*id, (self.terminal)(rule)))
            .collect();
        let open: Vec<_> = current
            .iter()
            .filter(|(_, shape)| shape.is_none())
            .map(|(id, _)| *id)
            .collect();
        let mut work = 0;
        for _ in 0..4 * self.rules.len() + 4 {
            let mut next = current.clone();
            for id in &open {
                next.insert(
                    *id,
                    self.body(&self.rules[id].body, &current, &mut work, 0)?,
                );
            }
            if next == current {
                return Ok(next
                    .into_iter()
                    .map(|(id, s)| (id, s.filter(|s| !s.is_empty()).unwrap_or_else(Shape::text)))
                    .collect());
            }
            current = next;
        }
        Err(recursive("transparent shape analysis did not converge"))
    }
    /// 有限の導出が未確定の枝は `None`（Classic `fixed_body`）。
    fn body(
        &self,
        body: &ResolvedBody,
        state: &State,
        work: &mut usize,
        depth: usize,
    ) -> Result<Option<Shape>, LowerError> {
        check_work(work, depth)?;
        let mut result: Option<Shape> = None;
        let depth = depth + usize::from(body.alternatives.len() != 1);
        for sequence in &body.alternatives {
            check_work(work, depth)?;
            let mut value = Some(Shape::empty());
            let mut has_text = false;
            for element in sequence {
                match self.atom(&element.atom, state, work, depth + 1)? {
                    None => {
                        value = None;
                        break;
                    }
                    Some(s) if s.is_text() => has_text = true,
                    Some(s) => value = value.map(|v| v.join(s, true)),
                }
            }
            if has_text && value.as_ref().is_some_and(Shape::is_empty) {
                value = Some(Shape::text());
            }
            if let Some(candidate) = value {
                result = Some(match result {
                    None => candidate,
                    Some(r) => r.join(candidate, false),
                });
            }
        }
        Ok(result)
    }
    fn atom(
        &self,
        atom: &A,
        state: &State,
        work: &mut usize,
        depth: usize,
    ) -> Result<Option<Shape>, LowerError> {
        check_work(work, depth)?;
        Ok(match atom {
            A::Ref { symbol, .. } => state
                .get(symbol)
                .map_or_else(|| Some(Shape::text()), Clone::clone),
            A::Optional { body, span, .. } | A::Repeat { body, span } => {
                // 後置の `?` / `*` は選択の本体を挟まない（範囲の先頭が中身と同じ）。
                let child = match one(body).filter(|atom| atom.span().start == span.start) {
                    Some(child) => {
                        check_work(work, depth + 1)?;
                        self.atom(child, state, work, depth + 2)?
                    }
                    None => self.body(body, state, work, depth + 1)?,
                };
                let count = if matches!(atom, A::Optional { .. }) {
                    Cardinality::Optional
                } else {
                    Cardinality::List
                };
                wrap(child, count, true)
            }
            A::OneOrMore { body, .. } => wrap(
                self.atom(body, state, work, depth + 1)?,
                Cardinality::List,
                false,
            ),
            A::Bounded { body, min, max, .. } => wrap(
                self.atom(body, state, work, depth + 1)?,
                (self.bounded)(*min, *max),
                *min == 0,
            ),
            A::Separated {
                element, separator, ..
            } => {
                let shape = self.atom(separator, state, work, depth + 1)?;
                if let Some(error) = &self.separator {
                    if shape.is_some_and(|s| !s.is_text() && !s.is_empty()) {
                        return Err(error.clone());
                    }
                }
                wrap(
                    self.atom(element, state, work, depth + 1)?,
                    Cardinality::List,
                    false,
                )
            }
            _ => match transparent(atom) {
                Some(body) => self.body(body, state, work, depth + 1)?,
                None => Some(Shape::text()),
            },
        })
    }
}
fn wrap(shape: Option<Shape>, count: Cardinality, nullable: bool) -> Option<Shape> {
    match shape {
        None if nullable => Some(Shape::empty()),
        other => other.map(|s| s.wrap(count)),
    }
}
fn recursive(message: &str) -> LowerError {
    LowerError::Error {
        code: "E-RECURSIVE-SHAPE".into(),
        message: message.into(),
        source: None,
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
