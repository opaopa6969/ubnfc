//! `@nestedCaptures`（Classic #619 / unlaxer-parser `docs/typed-nested-captures.md`）の検査と形。
//!
//! Classic の `rust/unlaxer-generator/src/nested_captures.rs`（pin d3ea73e8）を構文木の上に写す。
//! 検査の順序・深さの数え方・本文は Classic と同じ。同じ mapping の共有（形の一致）と
//! `@typeof` の両端の capture（private capture を含む）も Classic と同じ規則で検査する（#174、D-145）。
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
    /// mapped node / enum の葉（規則名）と、mixed の和の葉（#173）。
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

/// 規則本体の `@typeof(reference) ... @own` の組（原文の順。capture の無いものは own が空）。
pub fn typeof_usages(body: &RuleBody) -> Vec<(String, String)> {
    fn walk(body: &RuleBody, out: &mut Vec<(String, String)>) {
        for element in body.alternatives().iter().flat_map(|s| &s.elements) {
            if let Some(reference) = &element.typeof_constraint {
                out.push((
                    element.capture.clone().unwrap_or_default(),
                    reference.clone(),
                ));
            }
            if let Some(inner) = bodies(&element.atom) {
                walk(inner, out);
            }
            if let Atom::Optional { body, .. } | Atom::Repeat { body, .. } = &element.atom {
                walk(body, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(body, &mut out);
    out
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
            if !enabled(candidate) || other_params != params {
                return Some((
                    index,
                    error(
                        rule,
                        format!(
                            "shared nested mapping requires identical opt-in and parameters: {}",
                            candidate.name
                        ),
                    ),
                ));
            }
            // #174: 共有する寄与規則は、各 field の値の形（container の全階層と葉）と
            // node の葉の公称型（Java の mapped 型名）が一致する（Classic と同じ順・本文）。
            let own_sites = match sites(rule) {
                Ok(v) => v,
                Err(rejection) => return Some((index, rejection)),
            };
            let other_sites = match sites(candidate) {
                Ok(v) => v,
                Err(rejection) => return Some((index, rejection)),
            };
            for name in params {
                let own = own_sites[name];
                let Some(other) = other_sites.get(name) else {
                    return Some((
                        index,
                        error(rule, "shared nested mapping is missing a capture"),
                    ));
                };
                let shape = |element: &Element| {
                    element_shape(grammar, element, 0)
                        .map(nominal_free)
                        .map_err(|e| error(rule, e))
                };
                let (left, right) = match (shape(own), shape(other)) {
                    (Ok(left), Ok(right)) => (left, right),
                    (Err(rejection), _) | (_, Err(rejection)) => return Some((index, rejection)),
                };
                if left != right || nominal_leaf(grammar, own) != nominal_leaf(grammar, other) {
                    return Some((
                        index,
                        error(
                            rule,
                            format!(
                                "shared nested mapping requires identical shape for {name} on {}",
                                candidate.name
                            ),
                        ),
                    ));
                }
            }
        }
    }
    None
}

/// 共有の比較で使う形。node の葉の規則名を外す（Classic の `Kind::Node` は名前を持たず、
/// 公称型は `nominal_leaf` で別に比べる）。
fn nominal_free(kind: Kind) -> Kind {
    match kind {
        Kind::Node(_) => Kind::Node(String::new()),
        Kind::Nested { leaf, containers } => Kind::Nested {
            leaf: Box::new(nominal_free(*leaf)),
            containers,
        },
        other => other,
    }
}

/// node の葉の公称型（参照先の規則の mapping 名）。Rust は全 node を `Box<Ast>` で表すが、
/// 共有は Java の公称型で比べる（Classic `nominal_leaf`）。
pub fn nominal_leaf(grammar: &GrammarDecl, element: &Element) -> Option<String> {
    nominal_atom(grammar, &element.atom)
}

fn nominal_atom(grammar: &GrammarDecl, atom: &Atom) -> Option<String> {
    if let Some(element) = inlined_alias(grammar, atom) {
        return nominal_leaf(grammar, element);
    }
    let single = |body: &RuleBody| match body.alternatives() {
        [sequence] => match sequence.elements.as_slice() {
            [element] => nominal_leaf(grammar, element),
            _ => None,
        },
        _ => None,
    };
    match atom {
        Atom::Ref {
            name,
            namespace: None,
            ..
        } => grammar
            .rules
            .iter()
            .find(|r| &r.name == name)
            .and_then(|r| mapping(r).map(|(class, _)| class.clone())),
        Atom::Group { body, .. } | Atom::Optional { body, .. } | Atom::Repeat { body, .. } => {
            single(body)
        }
        Atom::Builtin { call, .. } => match call {
            BuiltinCall::Capture { body, .. }
            | BuiltinCall::CaptureScope { body }
            | BuiltinCall::Commit { body, .. }
            | BuiltinCall::Label { body, .. }
            | BuiltinCall::Catch { body, .. } => single(body),
            BuiltinCall::SameAs { .. } => None,
        },
        _ => None,
    }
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
        matches!(
            a,
            Annotation::LeftAssoc { .. } | Annotation::RightAssoc { .. }
        )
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
    // #174: `@typeof` の両端の capture は、mapping params に無くても比較専用の private capture
    // として所有する（Classic と同じ）。未知の参照・capture の無い `@typeof` は、validate の
    // `E-TYPEOF-UNKNOWN-CAPTURE` / `E-TYPEOF-MISSING-CAPTURE` に任せる。
    let usages = typeof_usages(&rule.body);
    if usages
        .iter()
        .any(|(own, reference)| own.is_empty() || !values.contains_key(reference))
    {
        return Ok(());
    }
    let typeof_names: Vec<&String> = usages
        .iter()
        .flat_map(|(own, reference)| [own, reference])
        .collect();
    let names: std::collections::BTreeSet<&String> =
        params.iter().chain(typeof_names.iter().copied()).collect();
    if values.len() != names.len() || !names.iter().all(|p| values.contains_key(*p)) {
        return Err(error(rule, "mapping must name each unique outer capture"));
    }
    let mut ordered: Vec<&String> = Vec::new();
    for name in params.iter().chain(typeof_names.iter().copied()) {
        if !ordered.contains(&name) {
            ordered.push(name);
        }
    }
    let local_trivia = has(rule, |a| {
        matches!(
            a,
            Annotation::Whitespace { .. } | Annotation::Interleave { .. }
        )
    });
    for name in ordered {
        element_shape(grammar, values[name], 0).map_err(|e| error(rule, e))?;
        // 展開した alias は文法の trivia を保つ。規則の trivia の上書きは host ごとに変わるので拒否する。
        if local_trivia && has_inlined_alias(grammar, &values[name].atom) {
            return Err(error(
                rule,
                "nested capture through a helper under rule-local trivia is not supported",
            ));
        }
    }
    if values.values().any(|value| {
        matches!(
            element_shape(grammar, value, 0).map(parts),
            Ok((Kind::Value, _))
        )
    }) {
        for candidate in &grammar.rules {
            let reserved = mapping(candidate).is_some_and(|(class, _)| {
                class == "NestedValue" || class.starts_with("NestedValue.")
            }) || candidate.name == "NestedValue"
                && has(candidate, |a| matches!(a, Annotation::Enum { .. }));
            if reserved {
                return Err(error(
                    rule,
                    "NestedValue is reserved for the nested mixed sum type",
                ));
            }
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

/// 形の問い合わせ 1 回の alias 展開の状態（Classic `Expansion`）。展開中の helper の列で循環を
/// 見つけ、(規則, 深さ) ごとの形を覚えて、共有される多要素 helper でも線形の時間で検査する。
#[derive(Default)]
struct Expansion {
    stack: Vec<String>,
    memo: BTreeMap<(String, usize), Kind>,
}

/// 要素（量指定子を含む）の形。Classic `shape` の深さの数え方に合わせる。
pub fn element_shape(
    grammar: &GrammarDecl,
    element: &Element,
    depth: usize,
) -> Result<Kind, String> {
    element_shape_in(grammar, element, depth, &mut Expansion::default())
}

fn element_shape_in(
    grammar: &GrammarDecl,
    element: &Element,
    depth: usize,
    helpers: &mut Expansion,
) -> Result<Kind, String> {
    layered_shape(grammar, element, &layers(element), depth, helpers)
}

fn layered_shape(
    grammar: &GrammarDecl,
    element: &Element,
    layers: &[Layer<'_>],
    depth: usize,
    helpers: &mut Expansion,
) -> Result<Kind, String> {
    if depth > 32 {
        return Err("schema depth exceeds 32".into());
    }
    let Some((layer, rest)) = layers.split_first() else {
        return atom_shape(grammar, &element.atom, depth, helpers);
    };
    let inner = layered_shape(grammar, element, rest, depth + 1, helpers)?;
    Ok(match layer {
        Layer::Optional => wrap(Container::Optional, inner),
        // 区切り付き反復は item の list（区切りは値にしない）。
        Layer::Many | Layer::Separated(_) => wrap(Container::Many, inner),
    })
}

fn atom_shape(
    grammar: &GrammarDecl,
    atom: &Atom,
    depth: usize,
    helpers: &mut Expansion,
) -> Result<Kind, String> {
    if depth > 32 {
        return Err("schema depth exceeds 32".into());
    }
    Ok(match atom {
        Atom::Optional { body, .. } => wrap(
            Container::Optional,
            body_shape_in(grammar, body, depth + 1, helpers)?,
        ),
        Atom::Repeat { body, .. } => wrap(
            Container::Many,
            body_shape_in(grammar, body, depth + 1, helpers)?,
        ),
        Atom::Literal { .. }
        | Atom::Builtin {
            call: BuiltinCall::SameAs { .. },
            ..
        } => Kind::Text,
        Atom::Ref {
            name,
            namespace: None,
            ..
        } => {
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
                    alias_shape(grammar, target, depth, helpers)?
                }
            }
        }
        other => match bodies(other) {
            Some(body) => body_shape_in(grammar, body, depth + 1, helpers)?,
            None => return Err("unsupported nested element".into()),
        },
    })
}

/// 写像を持たず注釈も無い、再帰しない helper は透過 alias で、参照の形は本体の形（Classic
/// `alias_shape` と同じ条件・順序・本文）。
fn alias_shape(
    grammar: &GrammarDecl,
    target: &RuleDecl,
    depth: usize,
    helpers: &mut Expansion,
) -> Result<Kind, String> {
    let name = &target.name;
    if helpers.stack.contains(name) {
        return Err(format!(
            "nested capture through recursive helper {name} is not supported"
        ));
    }
    if let Some(cached) = helpers.memo.get(&(name.clone(), depth)) {
        return Ok(cached.clone());
    }
    if has(target, |a| matches!(a, Annotation::Skip { .. })) {
        return Err(format!(
            "nested capture through @skip rule {name} is not supported"
        ));
    }
    if has(target, |a| !matches!(a, Annotation::Doc { .. })) {
        return Err(format!(
            "nested capture through annotated helper {name} is not supported"
        ));
    }
    if has_bindings(&target.body) {
        return Err(format!(
            "nested capture through helper {name} with captures is not supported"
        ));
    }
    helpers.stack.push(name.clone());
    let result = body_shape_in(grammar, &target.body, depth + 1, helpers);
    helpers.stack.pop();
    let result = result?;
    if matches!(parts(result.clone()), (Kind::Value, _)) {
        return Err(format!(
            "nested capture through mixed-choice helper {name} is not supported"
        ));
    }
    helpers.memo.insert((name.clone(), depth), result.clone());
    Ok(result)
}

/// AST の capture・typeof・一般の束縛は、宣言した規則のもの（Classic `has_bindings`）。
fn has_bindings(body: &RuleBody) -> bool {
    body.alternatives().iter().any(|sequence| {
        sequence.elements.iter().any(|element| {
            element.capture.is_some()
                || element.typeof_constraint.is_some()
                || atom_has_bindings(&element.atom)
                || element.separator.as_ref().is_some_and(atom_has_bindings)
        })
    })
}

fn atom_has_bindings(atom: &Atom) -> bool {
    match atom {
        Atom::Builtin { call, .. } => match call {
            BuiltinCall::Capture { .. }
            | BuiltinCall::CaptureScope { .. }
            | BuiltinCall::SameAs { .. } => true,
            BuiltinCall::Commit { body, .. }
            | BuiltinCall::Label { body, .. }
            | BuiltinCall::Catch { body, .. } => has_bindings(body),
        },
        Atom::Group { body, .. } | Atom::Optional { body, .. } | Atom::Repeat { body, .. } => {
            has_bindings(body)
        }
        _ => false,
    }
}

/// nested capture の中で `atom` の代わりになる透過 alias の 1 要素、または通常の葉のままの参照なら
/// `None`（Classic `inlined_alias`。検査を通った文法だけに使うので循環は無い）。
pub fn inlined_alias<'a>(grammar: &'a GrammarDecl, atom: &Atom) -> Option<&'a Element> {
    let Atom::Ref {
        name,
        namespace: None,
        ..
    } = atom
    else {
        return None;
    };
    if grammar.tokens.iter().any(|t| &t.name == name) {
        return None;
    }
    let rule = grammar.rules.iter().find(|r| &r.name == name)?;
    if has(rule, |a| {
        matches!(
            a,
            Annotation::Enum { .. } | Annotation::Skip { .. } | Annotation::Mapping { .. }
        )
    }) {
        return None;
    }
    let [sequence] = rule.body.alternatives() else {
        return None;
    };
    let [element] = sequence.elements.as_slice() else {
        return None;
    };
    Some(element)
}

/// nested の経路（1 要素の本体・反復の item・区切り付きの item）に透過 alias があるか。
/// Classic `expand_aliases(..) != value` と同じ（展開そのものは lower が解決済みの木で行う）。
fn has_inlined_alias(grammar: &GrammarDecl, atom: &Atom) -> bool {
    if inlined_alias(grammar, atom).is_some() {
        return true;
    }
    let single = |body: &RuleBody| match body.alternatives() {
        [sequence] => match sequence.elements.as_slice() {
            [element] => has_inlined_alias(grammar, &element.atom),
            _ => false,
        },
        _ => false,
    };
    match atom {
        Atom::Group { body, .. } | Atom::Optional { body, .. } | Atom::Repeat { body, .. } => {
            single(body)
        }
        Atom::Builtin {
            call: BuiltinCall::Capture { body, .. } | BuiltinCall::CaptureScope { body },
            ..
        } => single(body),
        _ => false,
    }
}

/// 要素の中で最初（原文の順）の helper 参照。参照先の規則には入らない（Classic `helper_in`）。
fn helper_in<'a>(grammar: &GrammarDecl, element: &'a Element) -> Option<&'a str> {
    fn atom<'a>(grammar: &GrammarDecl, value: &'a Atom) -> Option<&'a str> {
        let body = |v: &'a RuleBody| {
            v.alternatives()
                .into_iter()
                .flat_map(|sequence| sequence.elements.iter())
                .find_map(|element| helper_in(grammar, element))
        };
        match value {
            Atom::Ref {
                name,
                namespace: None,
                ..
            } => is_helper(grammar, name).then_some(name.as_str()),
            Atom::Group { body: v, .. }
            | Atom::Optional { body: v, .. }
            | Atom::Repeat { body: v, .. } => body(v),
            Atom::Builtin { call, .. } => match call {
                BuiltinCall::Capture { body: v, .. }
                | BuiltinCall::CaptureScope { body: v }
                | BuiltinCall::Commit { body: v, .. }
                | BuiltinCall::Label { body: v, .. }
                | BuiltinCall::Catch { body: v, .. } => body(v),
                BuiltinCall::SameAs { .. } => None,
            },
            _ => None,
        }
    }
    atom(grammar, &element.atom)
        .or_else(|| element.separator.as_ref().and_then(|s| atom(grammar, s)))
}

fn is_helper(grammar: &GrammarDecl, name: &str) -> bool {
    !grammar.tokens.iter().any(|t| t.name == name)
        && grammar.rules.iter().any(|r| {
            r.name == name
                && !has(r, |a| matches!(a, Annotation::Enum { .. }))
                && (has(r, |a| matches!(a, Annotation::Skip { .. })) || mapping(r).is_none())
        })
}

/// `NumberParser` / `DigitParser` の token（Classic と同じく単純名で判定する）。
pub fn integer_token(value: &TokenValue) -> bool {
    matches!(value, TokenValue::ClassRef { dotted, .. }
        if matches!(dotted.rsplit('.').next(), Some("NumberParser" | "DigitParser")))
}

fn body_shape_in(
    grammar: &GrammarDecl,
    body: &RuleBody,
    depth: usize,
    helpers: &mut Expansion,
) -> Result<Kind, String> {
    let mut result: Option<Kind> = None;
    for sequence in body.alternatives() {
        let current = if let [element] = sequence.elements.as_slice() {
            element_shape_in(grammar, element, depth + 1, helpers)?
        } else {
            for element in &sequence.elements {
                if matches!(
                    element_shape_in(grammar, element, depth + 1, helpers)?,
                    Kind::Nested { .. } | Kind::Node(_) | Kind::Enum(_) | Kind::Value
                ) {
                    return Err("multi-element container group needs explicit mapped node".into());
                }
            }
            Kind::Text
        };
        let current = if let Some(old) = &result {
            if matches!(old, Kind::Nested { .. }) || matches!(current, Kind::Nested { .. }) {
                return Err(
                    "choice with container alternatives is not supported yet (#693)".into(),
                );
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
    let result = result.ok_or("empty body")?;
    // mixed の和は候補ごとに自分の節点で分類する。候補の中の helper はその分類を変えるので拒否する。
    if matches!(result, Kind::Value) {
        for sequence in body.alternatives() {
            if let Some(name) = sequence.elements.iter().find_map(|e| helper_in(grammar, e)) {
                return Err(format!(
                    "mixed choice alternative through helper {name} is not supported"
                ));
            }
        }
    }
    Ok(result)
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
