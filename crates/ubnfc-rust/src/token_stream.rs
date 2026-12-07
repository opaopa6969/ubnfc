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
    let mut s = String::from("fn stream_select(&self,profile:usize,start:usize)->Option<(usize,usize)> {\nlet mut best=None;let mut longest=0;match profile {\n");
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
    s.push_str("_=>{},}best}\n");
    s.push_str("fn stream_trivia_end(&self,profile:usize,start:usize)->Option<usize> {match profile {\n");
    for (i, profile) in g.ir.semantics.lexing.iter().enumerate() {
        let rule = g.ir.semantics.rules.iter().find(|r| g.ir.semantics.symbols.iter().any(|s| s.id == r.symbol_id && s.grammar_id == profile.grammar_id));
        let policy = rule.and_then(|r| g.ir.semantics.trivia.policies.iter().find(|p| p.id == r.trivia_policy_id));
        writeln!(s, "{i}=>{{").unwrap();
        for delimiter in policy.into_iter().flat_map(|p| &p.effective_delimiter_set) {
            match delimiter {
                Delimiter::Lexical { expression, .. } => writeln!(s, "if let Some(end)=({}).match_at(self.text,start) {{if end>start {{return Some(end);}}}}", crate::tokens::lexical_program(expression)).unwrap(),
                Delimiter::Characters { code_points } => writeln!(s, "if let Some((c,n))=self.input.cp_at(start) {{if {code_points:?}.contains(&(c as u64)) {{return Some(start+n);}}}}").unwrap(),
                Delimiter::LineComment { open, .. } => writeln!(s, "if self.text[start..].starts_with({open:?}) {{let mut end=start+{};while let Some((c,n))=self.input.cp_at(end) {{if c=='\\r'||c=='\\n' {{break;}}end+=n;}}return Some(end);}}", open.len()).unwrap(),
                Delimiter::BlockComment { open, close } => writeln!(s, "if self.text[start..].starts_with({open:?}) {{let body=start+{};if let Some(n)=self.text[body..].find({close:?}) {{return Some(body+n+{});}}}}", open.len(), close.len()).unwrap(),
            }
        }
        s.push_str("None},\n");
    }
    s.push_str("_=>None,}}\n");
    s.push_str("fn stream_at(&mut self,profile:usize,start:usize)->Option<(usize,usize)> {let mut frontier=*self.stream_frontiers.get(&profile).unwrap_or(&0);while frontier<=start && frontier<self.text.len() {let hit;let end;if let Some(next)=self.stream_trivia_end(profile,frontier) {hit=None;end=next;} else {hit=self.stream_select(profile,frontier);end=hit.map(|(_,end)|end).unwrap_or_else(||frontier+self.input.cp_at(frontier).unwrap().1);}self.stream_cache.insert((profile,frontier),hit);frontier=end;}self.stream_frontiers.insert(profile,frontier);self.stream_cache.get(&(profile,start)).copied().flatten()}\n");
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
