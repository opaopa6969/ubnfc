use crate::emit::Generator;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use ubnfc_front::ir::*;

/// 字句 goal（#178、D-147）の実行用の番号。goal は 1 から、その後ろに「goal の無い位置で token
/// mode が使う基本の集合」（`@lexicalContext` のある token stream 文法の inventory）が続く。
pub(crate) struct Goals {
    /// 規則 → その規則の goal。
    pub rules: BTreeMap<String, usize>,
    /// goal の下で評価され得る規則。
    reach: BTreeSet<String>,
    /// grammar → 基本の集合。
    base: BTreeMap<String, usize>,
    terminals: Vec<LexingTerminal>,
    sets: Vec<Vec<LexingTerminal>>,
}

impl Goals {
    pub fn new(ir: &GrammarIr) -> Self {
        let s = &ir.semantics;
        let mut goals = Self {
            rules: BTreeMap::new(),
            reach: s
                .lexical_goal_rules()
                .into_iter()
                .map(str::to_owned)
                .collect(),
            base: BTreeMap::new(),
            terminals: Vec::new(),
            sets: Vec::new(),
        };
        for goal in s.lexing.iter().flat_map(|p| &p.goals) {
            goals.sets.push(goal.terminals.clone());
            goals.rules.insert(goal.rule_id.clone(), goals.sets.len());
        }
        for profile in s
            .lexing
            .iter()
            .filter(|p| !p.scannerless && !p.goals.is_empty())
        {
            goals.sets.push(profile.inventory.clone());
            goals
                .base
                .insert(profile.grammar_id.clone(), goals.sets.len());
        }
        for terminal in goals.sets.iter().flatten() {
            if !goals.terminals.contains(terminal) {
                goals.terminals.push(terminal.clone());
            }
        }
        goals
    }
}

/// goal の下で評価され得る literal / 宣言的 token の参照なら、goal から読む枝の開き
/// （`… else {` まで）を返す。呼出し側は通常の枝と閉じ括弧を続ける。
pub(crate) fn goal_site(
    g: &Generator<'_>,
    expr: &Expr,
    mode: bool,
    label: &str,
    display: Option<&str>,
) -> Option<String> {
    let terminal = match &expr.node {
        ExprNode::Literal { value, .. } if !value.is_empty() => LexingTerminal::Literal {
            value: value.clone(),
        },
        ExprNode::TokenRef { symbol_id }
            if matches!(
                g.ir.semantics.tokens[g.tokens[symbol_id.as_str()]].spec,
                TokenSpec::Declarative { .. }
            ) =>
        {
            LexingTerminal::Token {
                symbol_id: symbol_id.clone(),
            }
        }
        _ => return None,
    };
    let symbol =
        g.ir.semantics
            .symbols
            .iter()
            .find(|s| s.id == expr.rule_id)?;
    let reached = g.goals.reach.contains(&expr.rule_id);
    let base = g.goals.base.get(&symbol.grammar_id);
    let goal = match (reached, base) {
        (true, Some(base)) => format!("if self.lexical_goal!=0 {{self.lexical_goal}} else if self.options.lexing_mode.is_tokens() {{{base}}} else {{0}}"),
        (true, None) => "self.lexical_goal".to_owned(),
        (false, Some(base)) => format!("if self.options.lexing_mode.is_tokens() {{{base}}} else {{0}}"),
        (false, None) => return None,
    };
    // どの集合にも無い terminal は、goal の間は必ず失敗する。
    let id = g.goals.terminals.iter().position(|t| *t == terminal);
    let id = id.map_or_else(|| "usize::MAX".to_owned(), |i| i.to_string());
    let failed = display.map_or_else(String::new, |d| {
        format!(
            "if !out.ok {{self.display_fail(out.state.consumed.max(out.state.matched),{d:?});}}"
        )
    });
    Some(format!("let goal={goal};\nif goal!=0 {{out=self.goal_terminal::<{mode}>(out.state,goal,{id},{},{label:?});{failed}}} else {{\n", display.is_some()))
}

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
            let (name, matcher) = terminal_matcher(g, terminal);
            writeln!(s,"if let Some(end)={matcher} {{if end>start && end-start>longest {{longest=end-start;best=Some(RawLexeme{{kind:\"token\",name:{name:?},start,end,terminal:Some({j})}});}}}}").unwrap();
        }
        s.push_str("}\n");
    }
    s.push_str("let _=longest;best.or_else(||Some(RawLexeme{kind:\"error\",name:\"\",start,end:start+text[start..].chars().next().unwrap().len_utf8(),terminal:None}))}\n");
    s.push_str("fn stream_at(&mut self,profile:usize,start:usize)->Option<(usize,usize)> {let mut frontier=*self.stream_frontiers.get(&profile).unwrap_or(&0);while frontier<=start {let Some(part)=Self::stream_next(self.text,profile,frontier) else {break;};let hit=part.terminal.map(|id|(id,part.end));self.stream_cache.insert((profile,frontier),hit);frontier=part.end;self.stream_lexemes.entry(profile).or_default().push(part);}self.stream_frontiers.insert(profile,frontier);self.stream_cache.get(&(profile,start)).copied().flatten()}\n");
    if !g.goals.sets.is_empty() {
        s.push_str("/// goal（#178）の最長完全一致。同じ長さなら先の terminal。\nfn goal_next(text:&str,goal:usize,start:usize)->Option<(usize,usize)> {let mut best=None;let mut longest=start;\nmatch goal {\n");
        for (i, set) in g.goals.sets.iter().enumerate() {
            writeln!(s, "{}=>{{", i + 1).unwrap();
            for terminal in set {
                let id = g
                    .goals
                    .terminals
                    .iter()
                    .position(|t| t == terminal)
                    .unwrap();
                let (_, matcher) = terminal_matcher(g, terminal);
                writeln!(s, "if let Some(end)={matcher} {{if end>longest {{longest=end;best=Some(({id},end));}}}}").unwrap();
            }
            s.push_str("}\n");
        }
        s.push_str("_=>{}}\nlet _=(text,longest);best}\n");
        s.push_str("fn goal_terminal<const MATCH:bool>(&mut self,state:State,goal:usize,terminal:usize,token:bool,label:&'static str)->Step {let start=state.position::<MATCH>();let text=self.text;let hit=*self.goal_cache.entry((goal,start)).or_insert_with(||Self::goal_next(text,goal,start));let end=hit.filter(|(id,_)|*id==terminal).map(|(_,end)|end);\nif !token {return self.primitive::<MATCH>(state,end.map(|end|end-start),label);}\nlet end=if state.invert {if end.is_none() {Some(start)} else {None}} else {end};match end {Some(end)=>{let mut next=state;if end>start {next.advance::<MATCH>(end-start);}let mut step=Step::yes(next);step.events=self.event(Event::Token {text_span:None,content_span:None,expr:usize::MAX,rule:usize::MAX,span:[start,end]});step},None=>self.fail(state,start,label)}}\n");
    }
    s.push_str("fn stream_terminal<const MATCH:bool>(&mut self,state:State,profile:usize,terminal:usize,label:&'static str)->Step {let start=state.position::<MATCH>();let length=self.stream_at(profile,start).filter(|(id,_)|*id==terminal).map(|(_,end)|end-start);self.primitive::<MATCH>(state,length,label)}\n");
    s
}

/// terminal の名前と、`text` の `start` から照合して終わりの位置を返す式。
fn terminal_matcher<'a>(g: &'a Generator<'_>, terminal: &'a LexingTerminal) -> (&'a str, String) {
    match terminal {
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
                unreachable!("lexical terminal")
            };
            let symbol = g.ir.semantics.symbols.iter().find(|s| s.id == *symbol_id);
            (
                symbol.unwrap().name.as_str(),
                format!(
                    "({}).match_at(text,start)",
                    crate::tokens::lexical_program(expression)
                ),
            )
        }
    }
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
