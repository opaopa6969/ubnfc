//! capture occurrence と mapping が取り出す意味値の個数を区別する。
//! 未 mapping helper は複数/optional の値を返せる。mapped rule では探索を止める。
use crate::ir::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn join(a: Cardinality, b: Cardinality) -> Cardinality {
    if a == Cardinality::List || b == Cardinality::List {
        Cardinality::List
    } else if a == Cardinality::Optional || b == Cardinality::Optional {
        Cardinality::Optional
    } else {
        Cardinality::Scalar
    }
}

pub(super) struct Values<'a> {
    expressions: BTreeMap<&'a ExprId, &'a Expr>,
    /// 規則の値の個数。再帰する規則も全体の固定点なので、参照の中は辿らない（D-155）。
    rules: BTreeMap<&'a str, Option<Cardinality>>,
}

impl<'a> Values<'a> {
    pub(super) fn new(s: &'a Semantics) -> Self {
        let mut values = Self {
            expressions: s.expressions.iter().map(|e| (&e.id, e)).collect(),
            rules: BTreeMap::new(),
        };
        // 個数は「無し < 1 つ < 省略可 < 列」の順にしか動かないので、規則ごとに高々 3 回で止まる。
        loop {
            let rules: BTreeMap<_, _> = s
                .rules
                .iter()
                .map(|r| {
                    let count = if r.skip {
                        None
                    } else if r.mapping_type_id.is_some() {
                        Some(Cardinality::Scalar)
                    } else {
                        values.count(&r.body, &mut BTreeSet::new())
                    };
                    (r.symbol_id.as_str(), count)
                })
                .collect();
            if rules == values.rules {
                return values;
            }
            values.rules = rules;
        }
    }

    pub(super) fn captured(&self, capture: &Capture) -> Cardinality {
        // #172 / #173: nested の値は境界の木 1 つで、cardinality は値の形の外側の container。
        // 中の mapped node の個数は数えない。
        if capture.value_type.is_nested() {
            return capture.cardinality;
        }
        join(
            capture.cardinality,
            self.count(&capture.expr_id, &mut BTreeSet::new())
                .unwrap_or(Cardinality::Scalar),
        )
    }

    // None は text のみ。区切り文字は mapped 値に加算せず、text のみの
    // helper は一致範囲全体が一つの値になる（lower::captures::shape_body と同じ）。
    fn count(&self, id: &ExprId, visiting: &mut BTreeSet<ExprId>) -> Option<Cardinality> {
        let e = self.expressions.get(id)?;
        if !visiting.insert(id.clone()) {
            return None;
        }
        let count = match &e.node {
            ExprNode::RuleRef { symbol_id } => {
                self.rules.get(symbol_id.as_str()).copied().flatten()
            }
            ExprNode::Seq { items } => items
                .iter()
                .filter_map(|id| self.count(id, visiting))
                .reduce(|_, _| Cardinality::List),
            ExprNode::Choice { alternatives, .. } => {
                let counts: Vec<_> = alternatives
                    .iter()
                    .map(|id| self.count(id, visiting))
                    .collect();
                counts
                    .iter()
                    .any(Option::is_some)
                    .then(|| counts.into_iter().flatten().fold(Cardinality::Scalar, join))
            }
            // D-167（#251）: owned capture などの包みは子の値をそのまま通す（lower::captures::shape_body と
            // Rust backend の semantic_shape と同じ）。値なしと数えると、`R1 ::= 'a' CAPTURE(w, R0)` を 2 回
            // 並べた field が list でなく optional になり、recipe との照合が内部エラーになっていた。
            ExprNode::Group { child }
            | ExprNode::OwnedCapture { child, .. }
            | ExprNode::CaptureScope { child }
            | ExprNode::Commit { child, .. }
            | ExprNode::Label { child, .. } => self.count(child, visiting),
            ExprNode::Catch {
                child, alternative, ..
            } => {
                let counts = [
                    self.count(child, visiting),
                    self.count(alternative, visiting),
                ];
                counts
                    .iter()
                    .any(Option::is_some)
                    .then(|| counts.into_iter().flatten().fold(Cardinality::Scalar, join))
            }
            ExprNode::Optional { child } => self
                .count(child, visiting)
                .map(|c| join(c, Cardinality::Optional)),
            // 量指定子は共存し得る値の個数を決める。`X?`（Repeat max=1）や `{1}` は
            // 内側の個数をそのまま通し、List にはしない（docs/nested-capture-migration.md）。
            ExprNode::Repeat {
                child, min, max, ..
            } => self
                .count(child, visiting)
                .map(|c| join(c, Cardinality::quantified(*min, *max))),
            ExprNode::Separated { element, .. } => {
                self.count(element, visiting).map(|_| Cardinality::List)
            }
            _ => None,
        };
        visiting.remove(id);
        count
    }
}
