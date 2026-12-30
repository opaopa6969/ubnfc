//! `@nestedCaptures` の capture boundary（#172）。
//!
//! nested capture の値は、capture が付いた式から下へ、値の形（`Capture::value_type` の container
//! 列）に沿って辿った境界の木で決まる。1 要素の並び・group・`CAPTURE` / `CAPTURE_SCOPE` /
//! `COMMIT` / `LABEL` は透過し、optional の container には `optional` 式か上限 1 の反復、list には
//! 反復が対応する。形の葉に着いた式が `value` 境界（原文全体が text / i32 の値）。Classic
//! `nested_captures::boundary` と同じ規則で、両 backend はこの表どおりに境界を実解析時に記録し、
//! mapper は記録した境界から値を作る（原文を解析し直さない）。Java の `NestedBoundaries` は同じ規則の写し。
use super::{BuiltinToken, Capture, ExprNode, Semantics, TokenSpec, ValueType};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BoundaryKind {
    Value,
    Optional,
    List,
}

impl BoundaryKind {
    /// 公開の境界の木で使う綴り（Classic の `BoundaryKind`）。
    pub fn name(self) -> &'static str {
        match self {
            Self::Value => "value",
            Self::Optional => "optional",
            Self::List => "list",
        }
    }
}

/// capture の境界（式の添字と種類、capture の式から下への前順）。形と式が合わなければ `Err`。
pub fn boundaries(
    sem: &Semantics,
    capture: &Capture,
) -> Result<Vec<(usize, BoundaryKind)>, String> {
    let index: BTreeMap<&str, usize> = sem
        .expressions
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.as_str(), i))
        .collect();
    let mut out = Vec::new();
    let mut expr = *index
        .get(capture.expr_id.as_str())
        .ok_or_else(|| format!("{}: capture の式がありません", capture.site_id))?;
    let mut ty = &capture.value_type;
    // 深さは front の検査（schema 32）で制限済み。壊れた IR でも停まるよう式の数で打ち切る。
    for _ in 0..=sem.expressions.len() {
        let node = &sem.expressions[expr].node;
        let child = |id: &super::ExprId| {
            index
                .get(id.as_str())
                .copied()
                .ok_or_else(|| format!("{}: 子の式 {id} がありません", capture.site_id))
        };
        match node {
            ExprNode::Seq { items } if items.len() == 1 => {
                expr = child(&items[0])?;
                continue;
            }
            ExprNode::Group { child: c }
            | ExprNode::OwnedCapture { child: c, .. }
            | ExprNode::CaptureScope { child: c }
            | ExprNode::Commit { child: c, .. }
            | ExprNode::Label { child: c, .. } => {
                expr = child(c)?;
                continue;
            }
            _ => {}
        }
        match (ty, node) {
            (
                ValueType::Optional { element },
                ExprNode::Optional { child: c }
                | ExprNode::Repeat {
                    child: c,
                    max: Some(1),
                    ..
                },
            ) => {
                out.push((expr, BoundaryKind::Optional));
                expr = child(c)?;
                ty = element;
            }
            (ValueType::List { element }, ExprNode::Repeat { child: c, .. }) => {
                out.push((expr, BoundaryKind::List));
                expr = child(c)?;
                ty = element;
            }
            // 区切り付き反復（#173）。front は `e (sep e)*` の並びに下ろし、item の式を共有する。
            // list の境界は並び全体、item の境界は共有した item の式（区切りは値にしない）。
            (ValueType::List { element }, ExprNode::Seq { items })
                if separated_item(sem, &index, items).is_some() =>
            {
                out.push((expr, BoundaryKind::List));
                expr = separated_item(sem, &index, items).unwrap();
                ty = element;
            }
            (ValueType::Optional { .. } | ValueType::List { .. }, _) => {
                return Err(format!(
                    "{}: nested の container と式 {} が対応しません",
                    capture.site_id, sem.expressions[expr].id
                ));
            }
            (
                ValueType::Text {}
                | ValueType::Number { .. }
                | ValueType::Node { .. }
                | ValueType::Mixed { .. },
                _,
            ) => {
                out.push((expr, BoundaryKind::Value));
                return Ok(out);
            }
            _ => {
                return Err(format!(
                    "{}: nested の葉は text・int32・node・mixed です",
                    capture.site_id
                ))
            }
        }
    }
    Err(format!("{}: nested の境界が終わりません", capture.site_id))
}

/// `e (sep e)*` に下ろした区切り付き反復の item の式（`[e, Repeat(Seq[sep, e])]`、同じ式 ID の e）。
fn separated_item(
    sem: &Semantics,
    index: &BTreeMap<&str, usize>,
    items: &[super::ExprId],
) -> Option<usize> {
    let [first, rest] = items else {
        return None;
    };
    let repeat = &sem.expressions[*index.get(rest.as_str())?].node;
    let ExprNode::Repeat {
        child,
        min: 0,
        max: None,
        terminator: None,
    } = repeat
    else {
        return None;
    };
    let ExprNode::Seq { items: pair } = &sem.expressions[*index.get(child.as_str())?].node else {
        return None;
    };
    match pair.as_slice() {
        [_, element] if element == first => index.get(first.as_str()).copied(),
        _ => None,
    }
}

/// nested capture の式の部分木（RuleRef は辿らない）。最適化の走査領域から外す。
pub fn subtree(sem: &Semantics, capture: &Capture) -> Vec<usize> {
    let index: BTreeMap<&str, usize> = sem
        .expressions
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.as_str(), i))
        .collect();
    let mut out = Vec::new();
    let mut stack: Vec<usize> = index
        .get(capture.expr_id.as_str())
        .copied()
        .into_iter()
        .collect();
    while let Some(i) = stack.pop() {
        if out.contains(&i) {
            continue;
        }
        out.push(i);
        for id in sem.expressions[i].node.children() {
            if let Some(&c) = index.get(id.as_str()) {
                stack.push(c);
            }
        }
    }
    out.sort_unstable();
    out
}

/// mixed の葉（#173）の候補の種類。text・i32・mapped node / enum。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LeafKind {
    Text,
    Integer,
    Node,
}

/// mixed の value 境界 `expr` の選択の候補（式の添字と葉の種類、候補の順）。境界の式から 1 要素の
/// 並び・group・`CAPTURE` / `CAPTURE_SCOPE` / `COMMIT` / `LABEL`・写像の無い規則の参照を透過して
/// 選択に着く。各候補も同じく透過し、写像のある規則の参照は node、`NumberParser` / `DigitParser`
/// の token は i32、ほかは text。両 backend は候補の成功を記録し、mapper はそれで葉の種類を決める。
pub fn mixed_alternatives(sem: &Semantics, expr: usize) -> Vec<(usize, LeafKind)> {
    let index: BTreeMap<&str, usize> = sem
        .expressions
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.as_str(), i))
        .collect();
    let through = |mut expr: usize| -> usize {
        for _ in 0..=sem.expressions.len() {
            let next = match &sem.expressions[expr].node {
                ExprNode::Seq { items } if items.len() == 1 => Some(&items[0]),
                ExprNode::Group { child }
                | ExprNode::OwnedCapture { child, .. }
                | ExprNode::CaptureScope { child }
                | ExprNode::Commit { child, .. }
                | ExprNode::Label { child, .. } => Some(child),
                ExprNode::RuleRef { symbol_id } => sem
                    .rules
                    .iter()
                    .find(|r| &r.symbol_id == symbol_id && r.mapping_type_id.is_none() && !r.skip)
                    .map(|r| &r.body),
                _ => None,
            };
            match next.and_then(|id| index.get(id.as_str())) {
                Some(&i) => expr = i,
                None => break,
            }
        }
        expr
    };
    let ExprNode::Choice { alternatives, .. } = &sem.expressions[through(expr)].node else {
        return Vec::new();
    };
    alternatives
        .iter()
        .filter_map(|id| index.get(id.as_str()).copied())
        .map(|alternative| {
            let kind = match &sem.expressions[through(alternative)].node {
                ExprNode::RuleRef { symbol_id } => {
                    if sem.rules.iter().any(|r| {
                        &r.symbol_id == symbol_id && r.mapping_type_id.is_some() && !r.skip
                    }) {
                        LeafKind::Node
                    } else {
                        LeafKind::Text
                    }
                }
                ExprNode::TokenRef { symbol_id } => {
                    let integer = sem.tokens.iter().any(|t| {
                        &t.symbol_id == symbol_id
                            && matches!(
                                t.spec,
                                TokenSpec::Builtin {
                                    which: BuiltinToken::Number | BuiltinToken::Digit,
                                    ..
                                }
                            )
                    });
                    if integer {
                        LeafKind::Integer
                    } else {
                        LeafKind::Text
                    }
                }
                _ => LeafKind::Text,
            };
            (alternative, kind)
        })
        .collect()
}
