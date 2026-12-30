use super::*;
use std::collections::BTreeSet;

pub(super) fn lower(cx: &mut Context<'_>, source: &r::ResolvedGrammar) {
    for grammar in &source.grammars {
        let goals = goals(cx, grammar);
        let scannerless = !grammar.settings.iter().any(|s| matches!(s, a::GlobalSetting::String {key, ..} | a::GlobalSetting::Block {key, ..} if key == "tokenStream"));
        if scannerless && goals.is_empty() {
            continue;
        }
        let mut inventory = Vec::new();
        if !scannerless {
            let mut literals = Vec::new();
            let mut refs = BTreeSet::new();
            for rule in &grammar.rules {
                body(&rule.body, &mut literals, &mut refs);
            }
            inventory = literals
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(|value| LexingTerminal::Literal { value })
                .collect();
            for token in &grammar.tokens {
                if refs.contains(&token.id)
                    && matches!(token.value, r::ResolvedTokenValue::Declarative { .. })
                {
                    inventory.push(LexingTerminal::Token {
                        symbol_id: cx.symbol_ids[&token.id].clone(),
                    });
                }
            }
        }
        cx.out.semantics.lexing.push(LexingProfile {
            grammar_id: cx.unit_ids[&grammar.unit].clone(),
            inventory,
            goals,
            scannerless,
        });
    }
}

/// `@lexicalContext` の goal（#178）。literal は選択した順、token は文法内の宣言順。
fn goals(cx: &Context<'_>, grammar: &r::Grammar) -> Vec<LexicalGoal> {
    grammar
        .rules
        .iter()
        .filter_map(|rule| {
            rule.annotations.iter().find_map(|annotation| {
                let a::Annotation::LexicalContext {
                    tokens, literals, ..
                } = annotation
                else {
                    return None;
                };
                let literals = literals
                    .iter()
                    .map(|value| LexingTerminal::Literal {
                        value: value.clone(),
                    });
                let tokens = grammar
                    .tokens
                    .iter()
                    .filter(|token| tokens.contains(&token.name))
                    .map(|token| LexingTerminal::Token {
                        symbol_id: cx.symbol_ids[&token.id].clone(),
                    });
                Some(LexicalGoal {
                    rule_id: cx.symbol_ids[&rule.id].clone(),
                    terminals: literals.chain(tokens).collect(),
                })
            })
        })
        .collect()
}
fn body(b: &r::ResolvedBody, literals: &mut Vec<String>, refs: &mut BTreeSet<r::SymbolId>) {
    for e in b.alternatives.iter().flatten() {
        atom(&e.atom, literals, refs);
    }
}
fn atom(a: &r::ResolvedAtom, literals: &mut Vec<String>, refs: &mut BTreeSet<r::SymbolId>) {
    use r::ResolvedAtom::*;
    match a {
        Literal { value, .. } => {
            if !literals.contains(value) {
                literals.push(value.clone());
            }
        }
        Ref { symbol, .. } => {
            refs.insert(*symbol);
        }
        Group { body: b, .. }
        | Optional { body: b, .. }
        | Repeat { body: b, .. }
        | OwnedCapture { body: b, .. }
        | CaptureScope { body: b, .. }
        | Commit { body: b, .. }
        | Label { body: b, .. }
        | Catch { choice: b, .. } => body(b, literals, refs),
        OneOrMore { body, .. } | Bounded { body, .. } => atom(body, literals, refs),
        Separated {
            element, separator, ..
        } => {
            atom(element, literals, refs);
            atom(separator, literals, refs);
        }
        _ => {}
    }
}
