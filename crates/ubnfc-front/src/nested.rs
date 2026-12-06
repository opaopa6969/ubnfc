//! `@nestedCaptures`（Classic #619 / unlaxer-parser `docs/typed-nested-captures.md`）の検査と形。
//!
//! Classic の `rust/unlaxer-generator/src/nested_captures.rs`（pin d3ea73e8）を構文木の上に写す。
//! 検査の順序・深さの数え方・本文は Classic と同じ。ubnfc がまだ扱わない組合せ（mapped node /
//! enum の葉、mixed、separated、透過 alias、`@typeof`、同じ mapping の共有）は、Classic が
//! 受理するものでも同じ `E-NESTED-SHAPE` の位置付き拒否にする（後続 issue #173 / #174）。
use crate::syntax::ast::{
    Annotation, Atom, BuiltinCall, Element, GlobalSetting, GrammarDecl, Quantifier, RuleBody,
    RuleDecl, TokenValue,
};
use std::collections::BTreeMap;

/// 規則に付いた機能を持つ Simple 注釈の名前（Classic と同じ綴り）。
pub const ANNOTATION: &str = "nestedCaptures";

/// capture が所有する値の形。葉は text か signed 32-bit 整数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Text,
    Integer,
    /// 外側から内側への container 列と葉。
    Nested {
        leaf: Box<Kind>,
        containers: Vec<Container>,
    },
    /// ubnfc の N1 にない葉（mapped node / enum / mixed）。検査で拒否する。
    Node(String),
    Enum(String),
    Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Optional,
    Many,
}

pub fn enabled(rule: &RuleDecl) -> bool {
    rule.annotations
        .iter()
        .any(|a| matches!(a, Annotation::Simple { name, .. } if name == ANNOTATION))
}

/// 拒否 1 件。`detail` は Classic の説明文（ubnfc だけの拒否は issue 番号付き）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    pub code: &'static str,
    pub rule: String,
    pub detail: String,
}

fn error(rule: &RuleDecl, detail: impl Into<String>) -> Rejection {
    Rejection {
        code: "E-NESTED-SHAPE",
        rule: rule.name.clone(),
        detail: detail.into(),
    }
}

/// 要素の量指定子を Classic の原子の入れ子（外側から）として見た層。
#[derive(Clone, Copy)]
enum Layer<'a> {
    Optional,
    Many,
    Separated(&'a Atom),
}

fn layers(element: &Element) -> Vec<Layer<'_>> {
    let mut out = Vec::new();
    if let Some(separator) = &element.separator {
        out.push(Layer::Separated(separator));
    }
    for quantifier in [&element.quantifier, &element.postfix_quantifier]
        .into_iter()
        .flatten()
    {
        out.push(match quantifier {
            Quantifier::Question { .. } => Layer::Optional,
            _ => Layer::Many,
        });
    }
    out
}

fn bodies(atom: &Atom) -> Option<&RuleBody> {
    match atom {
        Atom::Group { body, .. } => Some(body),
        Atom::Builtin { call, .. } => match call {
            BuiltinCall::Capture { body, .. }
            | BuiltinCall::CaptureScope { body }
            | BuiltinCall::Commit { body, .. }
            | BuiltinCall::Label { body, .. } => Some(body),
            BuiltinCall::Catch { body, .. } => Some(body),
            BuiltinCall::SameAs { .. } => None,
        },
        _ => None,
    }
}

/// 外側の capture site（mapping params が列挙する名前ごとに一つ）。
pub fn sites(rule: &RuleDecl) -> Result<BTreeMap<String, &Element>, Rejection> {
    fn body<'a>(
        rule: &RuleDecl,
        value: &'a RuleBody,
        inside: bool,
        depth: usize,
        out: &mut BTreeMap<String, &'a Element>,
    ) -> Result<(), Rejection> {
        if depth > 64 {
            return Err(error(rule, "capture traversal depth exceeds 64"));
        }
        for sequence in value.alternatives() {
            for element in &sequence.elements {
                if let Some(name) = &element.capture {
                    if inside || out.insert(name.clone(), element).is_some() {
                        return Err(error(rule, "one outer capture site required"));
                    }
                }
                quantified(
                    rule,
                    element,
                    &layers(element),
                    inside || element.capture.is_some(),
                    depth + 1,
                    out,
                )?;
            }
        }
        Ok(())
    }
    fn quantified<'a>(
        rule: &RuleDecl,
        element: &'a Element,
        layers: &[Layer<'a>],
        inside: bool,
        depth: usize,
        out: &mut BTreeMap<String, &'a Element>,
    ) -> Result<(), Rejection> {
        if depth > 64 {
            return Err(error(rule, "capture traversal depth exceeds 64"));
        }
        let Some((layer, rest)) = layers.split_first() else {
            return atom(rule, &element.atom, inside, depth, out);
        };
        quantified(rule, element, rest, true, depth + 1, out)?;
        if let Layer::Separated(separator) = layer {
            atom(rule, separator, true, depth + 1, out)?;
        }
        Ok(())
    }
    fn atom<'a>(
        rule: &RuleDecl,
        value: &'a Atom,
        inside: bool,
        depth: usize,
        out: &mut BTreeMap<String, &'a Element>,
    ) -> Result<(), Rejection> {
        match value {
            Atom::Optional { body: v, .. } | Atom::Repeat { body: v, .. } => {
                body(rule, v, true, depth + 1, out)
            }
            other => match bodies(other) {
                Some(v) => body(rule, v, inside, depth + 1, out),
                None => Ok(()),
            },
        }
    }
    let mut out = BTreeMap::new();
    body(rule, &rule.body, false, 0, &mut out)?;
    Ok(out)
}

fn has(rule: &RuleDecl, pred: impl Fn(&Annotation) -> bool) -> bool {
    rule.annotations.iter().any(pred)
}

fn mapping(rule: &RuleDecl) -> Option<(&String, &Vec<String>)> {
    rule.annotations.iter().find_map(|a| match a {
        Annotation::Mapping {
            class_name, params, ..
        } => Some((class_name, params)),
        _ => None,
    })
}

fn has_typeof(body: &RuleBody) -> bool {
    body.alternatives().iter().flat_map(|s| &s.elements).any(|e| {
        e.typeof_constraint.is_some()
            || bodies(&e.atom).is_some_and(has_typeof)
            || matches!(&e.atom, Atom::Optional { body, .. } | Atom::Repeat { body, .. } if has_typeof(body))
    })
}

/// Classic `validate` と同じ順で、`@nestedCaptures` を持つ規則を検査する。最初の 1 件を返す。
pub fn validate(grammar: &GrammarDecl) -> Option<(usize, Rejection)> {
    let mut validated = Vec::new();
    for (index, rule) in grammar.rules.iter().enumerate() {
        if !enabled(rule) {
            continue;
        }
        if let Err(rejection) = validate_rule(grammar, rule) {
            return Some((index, rejection));
        }
        validated.push(index);
    }
    // 規則をまたぐ比較は、すべての寄与規則の検査の後（Classic と同じ）。
    let mut checked = Vec::new();
    for index in validated {
        let rule = &grammar.rules[index];
        let (class, params) = mapping(rule).unwrap();
        if checked.contains(&class) {
            continue;
        }
        checked.push(class);
        for (other_index, candidate) in grammar.rules.iter().enumerate() {
            if other_index == index || has(candidate, |a| matches!(a, Annotation::Skip { .. })) {
                continue;
            }
            let Some((other_class, other_params)) = mapping(candidate) else {
                continue;
            };
            if other_class != class {
                continue;
            }
            let detail = if !enabled(candidate) || other_params != params {
                format!(
                    "shared nested mapping requires identical opt-in and parameters: {}",
                    candidate.name
                )
            } else {
                format!(
                    "shared nested mapping with {} is not supported yet in ubnfc (#174)",
                    candidate.name
                )
            };
            return Some((index, error(rule, detail)));
        }
    }
    None
}

fn validate_rule(grammar: &GrammarDecl, rule: &RuleDecl) -> Result<(), Rejection> {
    if rule
        .annotations
        .iter()
        .filter(|a| matches!(a, Annotation::Simple { name, .. } if name == ANNOTATION))
        .count()
        != 1
    {
        return Err(error(rule, "duplicate annotation"));
    }
    if has(rule, |a| {
        matches!(a, Annotation::Skip { .. } | Annotation::Enum { .. })
    }) {
        return Err(error(rule, "@skip/@enum rules cannot own nested captures"));
    }
    let Some((_, params)) = mapping(rule) else {
        return Err(error(rule, "@mapping required"));
    };
    if has(rule, |a| {
        matches!(a, Annotation::LeftAssoc { .. } | Annotation::RightAssoc { .. })
    }) {
        return Err(error(
            rule,
            "@leftAssoc/@rightAssoc projection of nested captures is not supported yet (#695)",
        ));
    }
    if has(rule, |a| matches!(a, Annotation::Eval { .. })) {
        return Err(error(
            rule,
            "@eval on a nested capture owner is not supported yet (#694)",
        ));
    }
    if !params.is_empty() && has(rule, |a| matches!(a, Annotation::CommonField { .. })) {
        return Err(error(
            rule,
            "@commonField on a nested owner with fields is not supported yet (#697)",
        ));
    }
    if grammar.settings.iter().any(|s| {
        matches!(s, GlobalSetting::String { key, .. } | GlobalSetting::Block { key, .. } if key == "tokenStream")
    }) {
        return Err(error(
            rule,
            "token stream with nested captures is not supported yet (#696)",
        ));
    }
    let values = sites(rule)?;
    if has_typeof(&rule.body) {
        return Err(error(
            rule,
            "@typeof on a nested capture owner is not supported yet in ubnfc (#174)",
        ));
    }
    if values.len() != params.len() || !params.iter().all(|p| values.contains_key(p)) {
        return Err(error(rule, "mapping must name each unique outer capture"));
    }
    let mut ordered: Vec<&String> = Vec::new();
    for name in params {
        if !ordered.contains(&name) {
            ordered.push(name);
        }
    }
    for name in ordered {
        let kind = element_shape(grammar, values[name], 0).map_err(|e| error(rule, e))?;
        let (leaf, _) = parts(kind);
        let unsupported = match leaf {
            Kind::Node(name) => Some(format!(
                "nested capture of mapped node {name} is not supported yet in ubnfc (#173)"
            )),
            Kind::Enum(name) => Some(format!(
                "nested capture of enum {name} is not supported yet in ubnfc (#173)"
            )),
            Kind::Value => {
                Some("nested mixed value is not supported yet in ubnfc (#173)".to_owned())
            }
            _ => None,
        };
        if let Some(detail) = unsupported {
            return Err(error(rule, detail));
        }
    }
    Ok(())
}

pub fn parts(kind: Kind) -> (Kind, Vec<Container>) {
    if let Kind::Nested { leaf, containers } = kind {
        (*leaf, containers)
    } else {
        (kind, Vec::new())
    }
}

fn wrap(container: Container, inner: Kind) -> Kind {
    let (leaf, mut containers) = parts(inner);
    containers.insert(0, container);
    Kind::Nested {
        leaf: Box::new(leaf),
        containers,
    }
}

/// 要素（量指定子を含む）の形。Classic `shape` の深さの数え方に合わせる。
pub fn element_shape(grammar: &GrammarDecl, element: &Element, depth: usize) -> Result<Kind, String> {
    layered_shape(grammar, element, &layers(element), depth)
}

fn layered_shape(
    grammar: &GrammarDecl,
    element: &Element,
    layers: &[Layer<'_>],
    depth: usize,
) -> Result<Kind, String> {
    if depth > 32 {
        return Err("schema depth exceeds 32".into());
    }
    let Some((layer, rest)) = layers.split_first() else {
        return atom_shape(grammar, &element.atom, depth);
    };
    let inner = layered_shape(grammar, element, rest, depth + 1)?;
    Ok(match layer {
        Layer::Optional => wrap(Container::Optional, inner),
        Layer::Many => wrap(Container::Many, inner),
        Layer::Separated(_) => {
            return Err("nested separated list is not supported yet in ubnfc (#173)".into())
        }
    })
}

fn atom_shape(grammar: &GrammarDecl, atom: &Atom, depth: usize) -> Result<Kind, String> {
    if depth > 32 {
        return Err("schema depth exceeds 32".into());
    }
    Ok(match atom {
        Atom::Optional { body, .. } => {
            wrap(Container::Optional, body_shape(grammar, body, depth + 1)?)
        }
        Atom::Repeat { body, .. } => wrap(Container::Many, body_shape(grammar, body, depth + 1)?),
        Atom::Literal { .. } | Atom::Builtin { call: BuiltinCall::SameAs { .. }, .. } => Kind::Text,
        Atom::Ref { name, namespace: None, .. } => {
            if let Some(token) = grammar.tokens.iter().find(|t| &t.name == name) {
                if integer_token(&token.value) {
                    Kind::Integer
                } else {
                    Kind::Text
                }
            } else {
                let target = grammar
                    .rules
                    .iter()
                    .find(|r| &r.name == name)
                    .ok_or("unknown nested rule")?;
                if has(target, |a| matches!(a, Annotation::Enum { .. })) {
                    Kind::Enum(target.name.clone())
                } else if !has(target, |a| matches!(a, Annotation::Skip { .. }))
                    && mapping(target).is_some()
                {
                    Kind::Node(target.name.clone())
                } else {
                    return Err(format!(
                        "nested capture through helper {name} is not supported yet in ubnfc (#173)"
                    ));
                }
            }
        }
        other => match bodies(other) {
            Some(body) => body_shape(grammar, body, depth + 1)?,
            None => return Err("unsupported nested element".into()),
        },
    })
}

/// `NumberParser` / `DigitParser` の token（Classic と同じく単純名で判定する）。
pub fn integer_token(value: &TokenValue) -> bool {
    matches!(value, TokenValue::ClassRef { dotted, .. }
        if matches!(dotted.rsplit('.').next(), Some("NumberParser" | "DigitParser")))
}

fn body_shape(grammar: &GrammarDecl, body: &RuleBody, depth: usize) -> Result<Kind, String> {
    let mut result: Option<Kind> = None;
    for sequence in body.alternatives() {
        let current = if let [element] = sequence.elements.as_slice() {
            element_shape(grammar, element, depth + 1)?
        } else {
            for element in &sequence.elements {
                if matches!(
                    element_shape(grammar, element, depth + 1)?,
                    Kind::Nested { .. } | Kind::Node(_) | Kind::Enum(_) | Kind::Value
                ) {
                    return Err("multi-element container group needs explicit mapped node".into());
                }
            }
            Kind::Text
        };
        let current = if let Some(old) = &result {
            if matches!(old, Kind::Nested { .. }) || matches!(current, Kind::Nested { .. }) {
                return Err("choice with container alternatives is not supported yet (#693)".into());
            }
            if old != &current || matches!(current, Kind::Node(_) | Kind::Enum(_) | Kind::Value) {
                Kind::Value
            } else {
                current
            }
        } else {
            current
        };
        result = Some(current);
    }
    result.ok_or_else(|| "empty body".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(source: &str) -> Option<String> {
        let file = crate::syntax::parse_file(source).unwrap();
        validate(&file.grammars[0]).map(|(_, r)| r.detail)
    }

    #[test]
    fn shapes_and_rejections_follow_classic() {
        let ok = "grammar G { @root @nestedCaptures @mapping(Root, params=[value]) Root ::= [ {'a'} ] @value; }";
        assert_eq!(first(ok), None);
        let choice = "grammar G { @root @nestedCaptures @mapping(Root, params=[value]) Root ::= (['a'] | ['b']) @value; }";
        assert_eq!(
            first(choice).as_deref(),
            Some("choice with container alternatives is not supported yet (#693)")
        );
        let missing = "grammar G { @root @nestedCaptures Root ::= 'a' @value; }";
        assert_eq!(first(missing).as_deref(), Some("@mapping required"));
    }
}
