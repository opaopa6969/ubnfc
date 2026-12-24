//! 文法設定 @limit の検査。参照は解決済みの規則だけを辺にする。
use super::{nested_body, Context, ResolvedAtom as Atom, ResolvedBody};
use crate::syntax::ast::GlobalSetting;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn validate(cx: &mut Context<'_>) {
    for setting in &cx.grammar.settings {
        let GlobalSetting::Block { key, entries, .. } = setting else {
            continue;
        };
        if key != "limit" {
            continue;
        }
        let field = |name: &str| {
            entries
                .iter()
                .find(|e| e.key == name)
                .map(|e| e.value.as_str())
                .unwrap_or("")
        };
        let id = field("id");
        let why = field("why");
        match field("check") {
            "acyclic-rules" => cycles(cx, id, why),
            "literals" => {
                let allow = entries
                    .iter()
                    .filter(|e| e.key == "allow")
                    .map(|e| e.value.as_str())
                    .collect();
                literals(cx, id, why, &allow);
            }
            _ => {}
        }
    }
}

fn visit(body: &ResolvedBody, f: &mut impl FnMut(&Atom)) {
    fn atom(a: &Atom, f: &mut impl FnMut(&Atom)) {
        match a {
            Atom::OneOrMore { body, .. } | Atom::Bounded { body, .. } => atom(body, f),
            Atom::Separated {
                element, separator, ..
            } => {
                atom(element, f);
                atom(separator, f);
            }
            Atom::Ref { .. } | Atom::Literal { .. } => f(a),
            _ => {
                if let Some(body) = nested_body(a) {
                    visit(body, f)
                }
            }
        }
    }
    for element in body.alternatives.iter().flatten() {
        atom(&element.atom, f)
    }
}

fn literals(cx: &mut Context<'_>, id: &str, why: &str, allow: &BTreeSet<&str>) {
    for rule in &cx.grammar.rules {
        visit(&rule.body, &mut |a| {
            if let Atom::Literal { value, span, .. } = a {
                if !allow.contains(value.as_str()) {
                    cx.rule_at(rule,*span,"E-LIMIT-LITERALS",
                        format!("@limit {id}: {} の byte {}..{} に許可されていない綴り {value:?} があります。理由: {why}",rule.name,span.start,span.end),
                        "allow にある綴りを使ってください。");
                }
            }
        });
    }
}

fn cycles(cx: &mut Context<'_>, id: &str, why: &str) {
    let rules = &cx.grammar.rules;
    let index: BTreeMap<_, _> = rules.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    let Some(&root) = cx.grammar.root.and_then(|s| index.get(&s)) else {
        return;
    };
    let mut graph = vec![Vec::new(); rules.len()];
    let mut seen = vec![false; rules.len()];
    let mut pending = vec![root];
    while let Some(i) = pending.pop() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        visit(&rules[i].body, &mut |a| {
            if let Atom::Ref { symbol, .. } = a {
                if let Some(&j) = index.get(symbol) {
                    graph[i].push(j);
                    pending.push(j);
                }
            }
        });
    }
    for group in crate::analysis::scc(&graph) {
        let mut i = group[0];
        if group.len() == 1 && !graph[i].contains(&i) {
            continue;
        }
        // 成分内の辺を順に辿り、同じ頂点に戻った区間だけを示す。
        let mut path = Vec::new();
        let mut positions = BTreeMap::new();
        while !positions.contains_key(&i) {
            positions.insert(i, path.len());
            path.push(rules[i].name.as_str());
            i = *graph[i]
                .iter()
                .find(|j| group.binary_search(j).is_ok())
                .expect("循環成分内に出辺がある");
        }
        let rule = &rules[i];
        path.push(&rule.name);
        let route = path[positions[&i]..].join(" -> ");
        cx.rule_at(
            rule,
            rule.span,
            "E-LIMIT-ACYCLIC-RULES",
            format!(
                "@limit {id}: byte {}..{} で規則参照が循環しています ({route})。理由: {why}",
                rule.span.start, rule.span.end
            ),
            "循環する参照を取り除いてください。",
        );
    }
}
