use crate::emit::Generator;
use std::fmt::Write;
use ubnfc_front::ir::*;

pub(crate) fn terminal(g: &Generator<'_>, expr: &Expr) -> Option<(usize, usize)> {
    let grammar = &g
        .ir
        .semantics
        .symbols
        .iter()
        .find(|s| s.id == expr.rule_id)?
        .grammar_id;
    let (i, profile) =
        g.ir.semantics
            .lexing
            .iter()
            .enumerate()
            .find(|(_, p)| &p.grammar_id == grammar)?;
    let j = profile
        .inventory
        .iter()
        .position(|terminal| match (terminal, &expr.node) {
            (LexingTerminal::Literal { value: a }, ExprNode::Literal { value: b, .. }) => a == b,
            (LexingTerminal::Token { symbol_id: a }, ExprNode::TokenRef { symbol_id: b }) => a == b,
            _ => false,
        })?;
    Some((i, j))
}
pub(crate) fn generate(g: &Generator<'_>) -> String {
    if g.ir.semantics.lexing.is_empty() {
        return String::new();
    }
    let mut s = String::from("fn stream_at(&mut self,profile:usize,start:usize)->Option<(usize,usize)> {\nif let Some(hit)=self.stream_cache.get(&(profile,start)){return *hit;}\nlet mut best=None;let mut longest=0;match profile {\n");
    for (i, profile) in g.ir.semantics.lexing.iter().enumerate() {
        writeln!(s, "{i}=>{{").unwrap();
        for (j, terminal) in profile.inventory.iter().enumerate() {
            let matcher = match terminal {
                LexingTerminal::Literal { value } => format!(
                    "self.text[start..].starts_with({value:?}).then_some(start+{})",
                    value.len()
                ),
                LexingTerminal::Token { symbol_id } => {
                    let token = &g.ir.semantics.tokens[g.tokens[symbol_id.as_str()]];
                    let TokenSpec::Declarative { expression } = &token.spec else {
                        unreachable!()
                    };
                    format!(
                        "({}).match_at(self.text,start)",
                        crate::tokens::lexical_program(expression)
                    )
                }
            };
            writeln!(s, "if let Some(end)={matcher} {{if end>start && end-start>longest {{longest=end-start;best=Some(({j},end));}}}}").unwrap();
        }
        s.push_str("},\n");
    }
    s.push_str("_=>{},}self.stream_cache.insert((profile,start),best);best}\n");
    s.push_str("fn stream_terminal<const MATCH:bool>(&mut self,state:State,profile:usize,terminal:usize,label:&'static str)->Step {let start=state.position::<MATCH>();let length=self.stream_at(profile,start).filter(|(id,_)|*id==terminal).map(|(_,end)|end-start);self.primitive::<MATCH>(state,length,label)}\n");
    s
}

pub(crate) fn enabled(g: &Generator<'_>, expr: &Expr) -> bool {
    let Some(symbol) = g.ir.semantics.symbols.iter().find(|s| s.id == expr.rule_id) else {
        return false;
    };
    g.ir.semantics
        .lexing
        .iter()
        .any(|p| p.grammar_id == symbol.grammar_id)
}
