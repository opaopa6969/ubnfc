//! D-169（#253）: 入れ子の container への flat な field capture の拒否（Classic の
//! `FlatContainerCaptures`、unlaxer-parser #1155）。
//!
//! `@nestedCaptures` の無い規則の capture は、量指定子に付けるとその要素を値にする。capture の対象、
//! または capture した量指定子の要素が、1 要素の群の中の省略・反復・区切り列（`(('a' % ',')) @f`・
//! `[['a']] @f`・`[{'a'}] @f`・`('a'+) @f`）だと、flat な値では構造を表せない。Classic は
//! validator・Java 生成・Rust 生成のすべてで `E-NESTED-CONTAINER-CAPTURE` で拒否するので、
//! 同じ判定を解決済みの構文木で行う。規則ごとに、原文の順で最初に拒否した capture を 1 件だけ報告する。
use super::Context;
use crate::resolve::{ResolvedAtom, ResolvedBody, ResolvedRule};
use crate::syntax::ast::Annotation;

const CODE: &str = "E-NESTED-CONTAINER-CAPTURE";
const DETAIL: &str = "name the inner element or a mapped wrapper rule";
const HINT: &str = "Capture the inner element, capture a mapped wrapper rule, or use @nestedCaptures to keep the structure.";
/// Classic と同じ深さの打ち切り（それより深い形は深さの検査が拒否する）。
const DEPTH: usize = 256;

pub(super) fn validate(rule: &ResolvedRule, context: &mut Context<'_>) {
    let nested = rule
        .annotations
        .iter()
        .any(|a| matches!(a, Annotation::Simple { name, .. } if name == crate::nested::ANNOTATION));
    if nested {
        return;
    }
    if let Some(name) = rejected(&rule.body, 0) {
        context.rule(
            rule,
            CODE,
            format!(
                "{CODE}: {}: nested container capture @{name}; {DETAIL}",
                rule.name
            ),
            HINT,
        );
    }
}

/// 判定に要るだけの、lower 後の要素の形。
enum Shape {
    /// 葉・選択・2 要素以上の連接。capture は全体を包む。
    Other,
    /// 1 要素の連接。
    Single(Box<Shape>),
    /// 省略・反復・区切り列と、その要素。
    Container(Box<Shape>),
}

fn rejected(body: &ResolvedBody, depth: usize) -> Option<String> {
    if depth > DEPTH {
        return None;
    }
    for sequence in &body.alternatives {
        for element in sequence {
            // lower は capture する要素を先に lower する。
            if let Some(name) = rejected_in(&element.atom, depth + 1) {
                return Some(name);
            }
            if let Some(name) = &element.capture {
                if rejects(&shape(&element.atom, depth + 1)) {
                    return Some(name.clone());
                }
            }
        }
    }
    None
}

fn rejected_in(atom: &ResolvedAtom, depth: usize) -> Option<String> {
    match atom {
        ResolvedAtom::Group { body, .. }
        | ResolvedAtom::Optional { body, .. }
        | ResolvedAtom::Repeat { body, .. }
        | ResolvedAtom::OwnedCapture { body, .. }
        | ResolvedAtom::CaptureScope { body, .. }
        | ResolvedAtom::Commit { body, .. }
        | ResolvedAtom::Label { body, .. }
        | ResolvedAtom::Catch { choice: body, .. } => rejected(body, depth),
        ResolvedAtom::OneOrMore { body, .. } | ResolvedAtom::Bounded { body, .. } => {
            rejected_in(body, depth + 1)
        }
        ResolvedAtom::Separated {
            element, separator, ..
        } => rejected_in(element, depth + 1).or_else(|| rejected_in(separator, depth + 1)),
        _ => None,
    }
}

/// lower の `capture(name, expression)` が拒否するか。
fn rejects(shape: &Shape) -> bool {
    match shape {
        Shape::Single(child) => {
            let mut inner = child.as_ref();
            while let Shape::Single(nested) = inner {
                inner = nested;
            }
            matches!(inner, Shape::Container(_))
        }
        Shape::Container(child) => rejects(child),
        Shape::Other => false,
    }
}

fn shape(atom: &ResolvedAtom, depth: usize) -> Shape {
    if depth > DEPTH {
        return Shape::Other;
    }
    match atom {
        ResolvedAtom::Group { body, .. } => body_shape(body, depth + 1),
        // 省略と `{...}` の本体: lower が剥がすのは 1 つの literal か規則参照だけで、判定は変わらない
        // （葉の 1 要素の連接は全体を capture する）。
        ResolvedAtom::Optional { body, .. } | ResolvedAtom::Repeat { body, .. } => {
            Shape::Container(Box::new(body_shape(body, depth + 1)))
        }
        ResolvedAtom::OneOrMore { body, .. } | ResolvedAtom::Bounded { body, .. } => {
            Shape::Container(Box::new(repeated_atom(body, depth + 1)))
        }
        ResolvedAtom::Separated { element, .. } => {
            Shape::Container(Box::new(shape(element, depth + 1)))
        }
        _ => Shape::Other,
    }
}

fn body_shape(body: &ResolvedBody, depth: usize) -> Shape {
    match body.alternatives.as_slice() {
        [sequence] if sequence.len() == 1 => {
            let element = &sequence[0];
            let child = shape(&element.atom, depth + 1);
            Shape::Single(Box::new(if element.capture.is_some() {
                captured(child)
            } else {
                child
            }))
        }
        _ => Shape::Other,
    }
}

/// `capture` の後の形。container の中へ降り、それ以外は全体を包む。
fn captured(shape: Shape) -> Shape {
    match shape {
        Shape::Container(child) => Shape::Container(Box::new(captured(*child))),
        _ => Shape::Other,
    }
}

/// lower の `repeated_atom`: 選択・literal は区切り、連接はそのまま、ほかは包む。
fn repeated_atom(atom: &ResolvedAtom, depth: usize) -> Shape {
    if matches!(atom, ResolvedAtom::Ref { .. }) {
        return Shape::Other;
    }
    match shape(atom, depth + 1) {
        single @ Shape::Single(_) => single,
        container @ Shape::Container(_) => Shape::Single(Box::new(container)),
        Shape::Other => Shape::Other,
    }
}
