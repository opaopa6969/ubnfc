//! `@nestedCaptures` の capture boundary（#172）。
//!
//! nested capture の値は、capture が付いた式から下へ、値の形（`Capture::value_type` の container
//! 列）に沿って辿った境界の木で決まる。1 要素の並び・group・`CAPTURE` / `CAPTURE_SCOPE` /
//! `COMMIT` / `LABEL` は透過し、optional の container には `optional` 式か上限 1 の反復、list には
//! 反復が対応する。形の葉に着いた式が `value` 境界（原文全体が text / i32 の値）。Classic
//! `nested_captures::boundary` と同じ規則で、両 backend はこの表どおりに境界を実解析時に記録し、
//! mapper は記録した境界から値を作る（原文を解析し直さない）。Java の `NestedBoundaries` は同じ規則の写し。
use super::{Capture, ExprNode, Semantics, ValueType};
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
            (ValueType::Optional { .. } | ValueType::List { .. }, _) => {
                return Err(format!(
                    "{}: nested の container と式 {} が対応しません",
                    capture.site_id, sem.expressions[expr].id
                ));
            }
            (ValueType::Text {} | ValueType::Number { .. }, _) => {
                out.push((expr, BoundaryKind::Value));
                return Ok(out);
            }
            _ => {
                return Err(format!(
                    "{}: nested の葉は text か int32 です",
                    capture.site_id
                ))
            }
        }
    }
    Err(format!("{}: nested の境界が終わりません", capture.site_id))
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
    let mut stack: Vec<usize> = index.get(capture.expr_id.as_str()).copied().into_iter().collect();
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
