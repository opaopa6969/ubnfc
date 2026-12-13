//! D-169（#253）: 入れ子の container への flat な field capture の拒否（Classic の
//! `FlatContainerCaptures`、unlaxer-parser #1155）。
//!
//! `@nestedCaptures` の無い規則の capture は、量指定子に付けるとその要素を値にする。capture の対象、
//! または capture した量指定子の要素が、1 要素の群の中の省略・反復・区切り列（`(('a' % ',')) @f`・
//! `[['a']] @f`・`[{'a'}] @f`・`('a'+) @f`）だと、flat な値では構造を表せない。Classic は
//! validator・Java 生成・Rust 生成のすべてで `E-NESTED-CONTAINER-CAPTURE` で拒否するので、同じ判定を
//! 行う。規則ごとに、原文の順で最初に拒否した capture を 1 件だけ報告する。
//!
//! 判定は引数付き規則の展開（`desugar`）より前の構文木で行う。Classic は呼び出し `Many(Opt('a'))` を
//! 実体の規則への参照にするので、capture の対象としては規則の参照（全体を包む）と同じに見る。展開後の
//! 木では、その場に展開した本体と利用者が書いた群を区別できない。量指定子は lower と同じく D-015 の
//! 優先順位（postfix → bounded → separated の最初の 1 つ）だけを採る。
use crate::syntax::ast::{Atom, BuiltinCall, Element, GrammarDecl, Quantifier, RuleBody};
use crate::validate::ValidationIssue;

const CODE: &str = "E-NESTED-CONTAINER-CAPTURE";
const DETAIL: &str = "name the inner element or a mapped wrapper rule";
const HINT: &str = "Capture the inner element, capture a mapped wrapper rule, or use @nestedCaptures to keep the structure.";
/// Classic と同じ深さの打ち切り（それより深い形は深さの検査が拒否する）。
const DEPTH: usize = 256;

/// 展開前の 1 つの grammar の診断（`@nestedCaptures` の規則は対象外）。
pub(crate) fn issues(grammar: &GrammarDecl) -> Vec<ValidationIssue> {
    grammar
        .rules
        .iter()
        .filter(|rule| !crate::nested::enabled(rule))
        .filter_map(|rule| {
            let name = rejected(&rule.body, 0)?;
            Some(ValidationIssue {
                code: CODE.into(),
                message: format!(
                    "{CODE}: {}: nested container capture @{name}; {DETAIL}",
                    rule.name
                ),
                hint: HINT.into(),
                rule: Some(rule.name.clone()),
                grammar: grammar.name.clone(),
                span: None,
            })
        })
        .collect()
}

/// 判定に要るだけの、lower 後の要素の形。
enum Shape {
    /// 葉・選択・2 要素以上の連接・規則の参照。capture は全体を包む。
    Other,
    /// 1 要素の連接。
    Single(Box<Shape>),
    /// 省略・反復・区切り列と、その要素。
    Container(Box<Shape>),
}

/// D-015: 要素に重ねた suffix のうち lower が採る 1 つ。
enum Suffix<'a> {
    None,
    /// `+` と `{n,m}`（Classic の OneOrMore・BoundedRepeat）。
    Repeated,
    /// `?` と `*`（Classic の `[x]`・`{x}` と同じ形）。
    Wrapped,
    Separated(&'a Atom),
}

fn suffix(element: &Element) -> Suffix<'_> {
    match element
        .postfix_quantifier
        .as_ref()
        .or(element.quantifier.as_ref())
    {
        Some(Quantifier::Plus { .. } | Quantifier::Bounded { .. }) => Suffix::Repeated,
        Some(Quantifier::Question { .. } | Quantifier::Star { .. }) => Suffix::Wrapped,
        None => element
            .separator
            .as_ref()
            .map_or(Suffix::None, Suffix::Separated),
    }
}

fn rejected(body: &RuleBody, depth: usize) -> Option<String> {
    if depth > DEPTH {
        return None;
    }
    for sequence in body.alternatives() {
        for element in &sequence.elements {
            // lower は capture する要素を先に lower する。
            if let Some(name) = rejected_in(element, depth + 1) {
                return Some(name);
            }
            if let Some(name) = &element.capture {
                if rejects(&element_shape(element, depth + 1)) {
                    return Some(name.clone());
                }
            }
        }
    }
    None
}

fn rejected_in(element: &Element, depth: usize) -> Option<String> {
    let inner = rejected_atom(&element.atom, depth);
    match suffix(element) {
        Suffix::Separated(separator) => inner.or_else(|| rejected_atom(separator, depth + 1)),
        _ => inner,
    }
}

fn rejected_atom(atom: &Atom, depth: usize) -> Option<String> {
    match atom {
        Atom::Group { body, .. } | Atom::Optional { body, .. } | Atom::Repeat { body, .. } => {
            rejected(body, depth)
        }
        Atom::Builtin { call, .. } => match call {
            BuiltinCall::Capture { body, .. }
            | BuiltinCall::CaptureScope { body }
            | BuiltinCall::Commit { body, .. }
            | BuiltinCall::Label { body, .. } => rejected(body, depth),
            BuiltinCall::Catch {
                body, alternative, ..
            } => rejected(body, depth).or_else(|| rejected(alternative, depth)),
            BuiltinCall::SameAs { .. } => None,
        },
        // 引数付き規則の呼び出しは Classic では実体の規則への参照。その本体は実体の規則として検査される。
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

fn element_shape(element: &Element, depth: usize) -> Shape {
    if depth > DEPTH {
        return Shape::Other;
    }
    match suffix(element) {
        Suffix::None => atom_shape(&element.atom, depth + 1),
        Suffix::Repeated => Shape::Container(Box::new(repeated_atom(&element.atom, depth + 1))),
        Suffix::Wrapped => Shape::Container(Box::new(Shape::Single(Box::new(atom_shape(
            &element.atom,
            depth + 1,
        ))))),
        Suffix::Separated(_) => Shape::Container(Box::new(atom_shape(&element.atom, depth + 1))),
    }
}

fn atom_shape(atom: &Atom, depth: usize) -> Shape {
    if depth > DEPTH {
        return Shape::Other;
    }
    match atom {
        Atom::Group { body, .. } => body_shape(body, depth + 1),
        // 省略と `{...}` の本体: lower が剥がすのは 1 つの literal か規則参照だけで、判定は変わらない
        // （葉の 1 要素の連接は全体を capture する）。
        Atom::Optional { body, .. } | Atom::Repeat { body, .. } => {
            Shape::Container(Box::new(body_shape(body, depth + 1)))
        }
        _ => Shape::Other,
    }
}

fn body_shape(body: &RuleBody, depth: usize) -> Shape {
    match body.alternatives() {
        [sequence] if sequence.elements.len() == 1 => {
            let element = &sequence.elements[0];
            let child = element_shape(element, depth + 1);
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

/// lower の `repeated_atom`: 選択・literal は区切り、連接はそのまま、ほかは包む（規則の参照は葉）。
fn repeated_atom(atom: &Atom, depth: usize) -> Shape {
    match atom_shape(atom, depth + 1) {
        single @ Shape::Single(_) => single,
        container @ Shape::Container(_) => Shape::Single(Box::new(container)),
        Shape::Other => Shape::Other,
    }
}
