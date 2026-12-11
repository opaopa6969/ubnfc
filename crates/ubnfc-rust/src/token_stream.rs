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
        return "pub(crate) fn stream_next(_: &str, _: usize, _: usize) -> Option<RawLexeme> { None }\n".into();
    }
    let mut s = String::from("pub(crate) fn stream_next(text:&str,profile:usize,start:usize)->Option<RawLexeme> {if start>=text.len() {return None;}let _=profile;let mut best=None;let mut longest=0;\n");
    for (i, profile) in g.ir.semantics.lexing.iter().enumerate() {
        writeln!(s, "if profile=={i} {{").unwrap();
        let rule = g.ir.semantics.rules.iter().find(|r| {
            g.ir.semantics
                .symbols
                .iter()
                .any(|s| s.id == r.symbol_id && s.grammar_id == profile.grammar_id)
        });
        let policy = rule.and_then(|r| {
            g.ir.semantics
                .trivia
                .policies
                .iter()
                .find(|p| p.id == r.trivia_policy_id)
        });
        let named =
            g.ir.grammar_units
                .iter()
                .find(|unit| unit.id == profile.grammar_id)
                .is_some_and(|unit| {
                    matches!(
                        unit.raw_settings.whitespace,
                        Some(SettingsWhitespace::Named(_))
                    )
                });
        for delimiter in policy.into_iter().flat_map(|p| &p.effective_delimiter_set) {
            let (kind, matcher) = match delimiter {
                Delimiter::Lexical { expression, .. } => ("trivia", format!("({}).match_at(text,start)",crate::tokens::lexical_program(expression))),
                Delimiter::Characters { code_points } => ("space", format!("{{let mut end=start;for c in text[start..].chars() {{if !{code_points:?}.contains(&(c as u64)) {{break;}}end+=c.len_utf8();}}(end>start).then_some(end)}}")),
                Delimiter::LineComment { open, .. } => ("lineComment",format!("if text[start..].starts_with({open:?}) {{let mut end=start+{};for c in text[end..].chars() {{if c=='\\r'||c=='\\n' {{break;}}end+=c.len_utf8();}}Some(end)}}else{{None}}",open.len())),
                Delimiter::BlockComment { open, close } => ("blockComment",format!("if text[start..].starts_with({open:?}) {{let body=start+{};text[body..].find({close:?}).map(|n|body+n+{})}}else{{None}}",open.len(),close.len())),
            };
            let kind = if named { "trivia" } else { kind };
            writeln!(s,"if let Some(end)={matcher} {{if end>start {{return Some(RawLexeme{{kind:{kind:?},name:\"\",start,end,terminal:None}});}}}}").unwrap();
        }
        for (j, terminal) in profile.inventory.iter().enumerate() {
            let (name, matcher) = match terminal {
                LexingTerminal::Literal { value } => (
                    value.as_str(),
                    format!(
                        "text[start..].starts_with({value:?}).then_some(start+{})",
                        value.len()
                    ),
                ),
                LexingTerminal::Token { symbol_id } => {
                    let token = &g.ir.semantics.tokens[g.tokens[symbol_id.as_str()]];
                    let TokenSpec::Declarative { expression } = &token.spec else {
                        unreachable!()
                    };
                    let name = &g
                        .ir
                        .semantics
                        .symbols
                        .iter()
                        .find(|s| s.id == *symbol_id)
                        .unwrap()
                        .name;
                    (
                        name.as_str(),
                        format!(
                            "({}).match_at(text,start)",
                            crate::tokens::lexical_program(expression)
                        ),
                    )
                }
            };
            writeln!(s,"if let Some(end)={matcher} {{if end>start && end-start>longest {{longest=end-start;best=Some(RawLexeme{{kind:\"token\",name:{name:?},start,end,terminal:Some({j})}});}}}}").unwrap();
        }
        s.push_str("}\n");
    }
    s.push_str("let _=longest;best.or_else(||Some(RawLexeme{kind:\"error\",name:\"\",start,end:start+text[start..].chars().next().unwrap().len_utf8(),terminal:None}))}\n");
    s.push_str("fn stream_at(&mut self,profile:usize,start:usize)->Option<(usize,usize)> {let mut frontier=*self.stream_frontiers.get(&profile).unwrap_or(&0);while frontier<=start {let Some(part)=Self::stream_next(self.text,profile,frontier) else {break;};let hit=part.terminal.map(|id|(id,part.end));self.stream_cache.insert((profile,frontier),hit);frontier=part.end;self.stream_lexemes.entry(profile).or_default().push(part);}self.stream_frontiers.insert(profile,frontier);self.stream_cache.get(&(profile,start)).copied().flatten()}\n");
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
