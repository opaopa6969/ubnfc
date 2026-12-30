use std::collections::{BTreeMap, BTreeSet};

use crate::resolve::{Grammar, ResolvedAtom, ResolvedRule};
use crate::syntax::ast::Annotation;

use super::{captures, first_mapping, last_mapping, Context};

pub(super) fn validate_mapping(rule: &ResolvedRule, cx: &mut Context<'_>) {
    let Some((class, params)) = last_mapping(rule) else {
        return;
    };
    let name = &rule.name;
    let mut unique = Vec::new();
    let mut duplicates = Vec::new();
    for param in params {
        if unique.contains(param) {
            if !duplicates.contains(&param.as_str()) {
                duplicates.push(param.as_str());
            }
        } else {
            unique.push(param.clone());
        }
    }
    if !duplicates.is_empty() {
        cx.rule(
            rule,
            "E-MAPPING-DUPLICATE-PARAM",
            format!(
                "rule {name} @mapping({class}) has duplicate params: [{}]",
                duplicates.join(", ")
            ),
            "Remove duplicate parameter names in @mapping params.",
        );
    }
    let captures = captures(rule);
    for param in &unique {
        if !captures.contains(&param.as_str()) {
            cx.rule(
                rule,
                "E-MAPPING-MISSING-CAPTURE",
                format!("rule {name} @mapping({class}) param '{param}' has no matching capture"),
                format!("Add @{param} capture in the rule body or remove it from params."),
            );
        }
    }
    // Classic（`TypeofConstraints.captures`）と同じく、`@typeof` の両端の capture は params に無くてよい
    // （比較専用の private capture、#174）。
    let constrained = typeof_captures(&rule.body);
    for capture in captures {
        if !unique.iter().any(|p| p == capture) && !constrained.contains(capture) {
            cx.rule(
                rule,
                "E-MAPPING-UNLISTED-CAPTURE",
                format!(
                    "rule {name} has capture @{capture} not listed in @mapping({class}) params"
                ),
                format!("Add '{capture}' to @mapping params."),
            );
        }
    }
}

/// Classic `common_fields::variants` の mapped sum（params の無い写像で、各候補が写像のある
/// 規則の参照 1 つ）。
fn mapped_sum(grammar: &Grammar, rule: &ResolvedRule) -> bool {
    let Some((class, params)) = first_mapping(rule) else {
        return false;
    };
    if !params.is_empty() || class.contains('.') {
        return false;
    }
    rule.body
        .alternatives
        .iter()
        .all(|alternative| match alternative.as_slice() {
            [element] => match &element.atom {
                ResolvedAtom::Ref { symbol, .. } => grammar
                    .rules
                    .iter()
                    .find(|r| r.id == *symbol)
                    .and_then(first_mapping)
                    .is_some_and(|(child, _)| child != class),
                _ => false,
            },
            _ => false,
        })
}

/// 規則本体の `@typeof(reference) @own` の両端の capture 名（Classic `TypeofConstraints.captures`）。
fn typeof_captures(body: &crate::resolve::ResolvedBody) -> BTreeSet<&str> {
    fn walk<'a>(body: &'a crate::resolve::ResolvedBody, out: &mut BTreeSet<&'a str>) {
        for element in body.alternatives.iter().flatten() {
            if let Some(reference) = &element.typeof_constraint {
                out.insert(reference.as_str());
                if let Some(own) = &element.capture {
                    out.insert(own.as_str());
                }
            }
            for inner in super::inner_bodies(&element.atom) {
                walk(inner, out);
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(body, &mut out);
    out
}

/// Classic の `EnumSchema.validate`（unlaxer-dsl）の型名・共有 mapping の検査。enum を持つ文法だけが対象で、
/// Classic と同じく最初の 1 件で止める（#193。検査が無いと IR の内部エラーや lower の別 code になっていた）。
fn enum_schema(cx: &mut Context<'_>) {
    let grammar = cx.grammar;
    let is_enum = |rule: &&crate::resolve::ResolvedRule| {
        rule.annotations
            .iter()
            .any(|a| matches!(a, Annotation::Enum { .. }))
    };
    if !grammar.rules.iter().any(|rule| is_enum(&rule)) {
        return;
    }
    let hint = "Use distinct nonempty literal alternatives and valid enum names.";
    let mut types = std::collections::BTreeSet::from([format!("{}AST", grammar.name)]);
    for rule in grammar.rules.iter().filter(|rule| !is_enum(rule)) {
        if let Some((class, _)) = first_mapping(rule) {
            types.insert(class.to_owned());
            if let Some((head, _)) = class.split_once('.') {
                types.insert(head.to_owned());
            }
        }
    }
    for rule in grammar.rules.iter().filter(is_enum) {
        if !types.insert(rule.name.clone()) {
            let name = &rule.name;
            cx.add(
                None,
                "E-ENUM",
                format!("E-ENUM: {name}: enum type name collision: {name}"),
                hint,
            );
            return;
        }
    }
    if types.contains("EnumValue") {
        cx.add(
            None,
            "E-ENUM",
            "E-ENUM: mapping collides with EnumValue occurrence wrapper",
            hint,
        );
        return;
    }
    let mut shared = std::collections::BTreeMap::new();
    for rule in grammar.rules.iter().filter(|rule| !is_enum(rule)) {
        if let Some((class, params)) = first_mapping(rule) {
            if shared.entry(class).or_insert(params) != &params {
                cx.add(
                    None,
                    "E-ENUM",
                    "E-ENUM: incompatible shared mapping field schema",
                    hint,
                );
                return;
            }
        }
    }
}

pub(super) fn validate_shapes(cx: &mut Context<'_>) {
    enum_schema(cx);
    let grammar = cx.grammar;
    for rule in &grammar.rules {
        if rule
            .annotations
            .iter()
            .any(|a| matches!(a, Annotation::Enum { .. }))
            && !rule
                .body
                .alternatives
                .iter()
                .all(|a| a.len() == 1 && matches!(a[0].atom, ResolvedAtom::Literal { .. }))
        {
            cx.rule(
                rule,
                "E-ENUM-NON-TERMINAL",
                format!(
                    "@enum rule {} must consist only of terminal literals (e.g. 'a' | 'b')",
                    rule.name
                ),
                "Use only quoted string literals as alternatives in an @enum rule.",
            );
        }
        // #174: `@nestedCaptures` の規則の `@commonField` は mapped sum（各候補が写像のある規則の参照
        // 1 つ）の family に限る。sum の規則自身が group を capture する形は Classic と同じく拒否する
        // （`docs/nested-typeof.md`。既存の family schema の対象外）。
        let nested = rule.annotations.iter().any(
            |a| matches!(a, Annotation::Simple { name, .. } if name == crate::nested::ANNOTATION),
        );
        if nested
            && rule
                .annotations
                .iter()
                .any(|a| matches!(a, Annotation::CommonField { .. }))
            && !mapped_sum(grammar, rule)
        {
            cx.rule(
                rule,
                "E-COMMONFIELD-MISMATCH",
                format!(
                    "rule {}: @commonField requires a mapped sum family",
                    rule.name
                ),
                "Make each alternative a single reference to a mapped rule.",
            );
        }
        for annotation in &rule.annotations {
            let Annotation::CommonField { fields, .. } = annotation else {
                continue;
            };
            let Some((class, _)) = first_mapping(rule) else {
                continue;
            };
            for field in fields {
                for permit in &grammar.rules {
                    let Some((permit_class, params)) = first_mapping(permit) else {
                        continue;
                    };
                    if permit_class.starts_with(&format!("{class}.")) && !params.contains(field) {
                        cx.rule(rule, "E-COMMONFIELD-MISMATCH", format!("@commonField({field}) is declared on {} but permit {permit_class} does not have param '{field}'", rule.name),
                            format!("Add @{field} capture to {permit_class} rule."));
                    }
                }
            }
        }
    }
    // MappingShape.astMappings / sumTypeNames と EvaluatorGenerator.generate の契約。
    let mut mappings = BTreeMap::new();
    let mut ordered = Vec::new();
    for rule in &grammar.rules {
        if rule
            .annotations
            .iter()
            .any(|a| matches!(a, Annotation::Skip { .. } | Annotation::Enum { .. }))
        {
            continue;
        }
        if let Some((class, _)) = first_mapping(rule) {
            if let std::collections::btree_map::Entry::Vacant(entry) = mappings.entry(class) {
                entry.insert(rule);
                ordered.push((class, rule));
            }
        }
    }
    let mut sums = BTreeSet::new();
    for &(class, rule) in &ordered {
        if let Some((owner, _)) = class.split_once('.') {
            sums.insert(owner);
        } else if is_sum(grammar, rule) {
            sums.insert(class);
        }
    }
    for (class, rule) in ordered {
        if !sums.contains(class) {
            continue;
        }
        let eval = rule.annotations.iter().find_map(|a| {
            if let Annotation::Eval { entries, .. } = a {
                Some(entries)
            } else {
                None
            }
        });
        if let Some(entries) = eval {
            // UBNFMapper は引用値の2番目を strategy とし、省略時は default。
            // 追加 params を含む場合も、この位置による判定を維持する。
            let strategy = entries.get(1).map_or("default", |e| e.value.as_str());
            if strategy != "manual" {
                cx.rule(rule, "E-EVAL-SUM-TYPE", format!("Automatic @eval requires a concrete mapping, not sum {class}; annotate its variants instead"),
                    "Annotate concrete variants or use strategy='manual'.");
            }
        }
    }
}

fn is_sum(grammar: &Grammar, rule: &ResolvedRule) -> bool {
    let Some((class, params)) = first_mapping(rule) else {
        return false;
    };
    // Java AST の ChoiceBody は 2 選択肢以上。単一参照の alias は SequenceBody。
    if !params.is_empty() || class.contains('.') || rule.body.alternatives.len() < 2 {
        return false;
    }
    rule.body.alternatives.iter().all(|alternative| {
        if alternative.len() != 1 {
            return false;
        }
        let ResolvedAtom::Ref { symbol, .. } = alternative[0].atom else {
            return false;
        };
        let Some(target) = grammar.rules.iter().find(|r| r.id == symbol) else {
            return false;
        };
        if target
            .annotations
            .iter()
            .any(|a| matches!(a, Annotation::Skip { .. }))
        {
            return false;
        }
        first_mapping(target).is_some_and(|(name, _)| {
            name != class && (!name.contains('.') || name.starts_with(&format!("{class}.")))
        })
    })
}
