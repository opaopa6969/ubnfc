use super::*;
use std::collections::BTreeSet;

pub(super) fn lower(cx: &mut Context<'_>, source: &r::ResolvedGrammar) {
    for grammar in &source.grammars {
        if !grammar.settings.iter().any(|s| matches!(s, a::GlobalSetting::String {key, ..} | a::GlobalSetting::Block {key, ..} if key == "tokenStream")) { continue; }
        let mut literals = Vec::new();
        let mut refs = BTreeSet::new();
        for rule in &grammar.rules {
            body(&rule.body, &mut literals, &mut refs);
        }
        let mut inventory: Vec<_> = literals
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
        cx.out.semantics.lexing.push(LexingProfile {
            grammar_id: cx.unit_ids[&grammar.unit].clone(),
            inventory,
        });
    }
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
