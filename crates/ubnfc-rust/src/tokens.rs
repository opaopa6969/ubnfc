use crate::{emit::Generator, EmitError};
use std::fmt::Write;
use ubnfc_front::ir::*;
pub(crate) fn generate(g: &Generator<'_>) -> Result<String, EmitError> {
    let mut s = String::new();
    for (i, t) in g.ir.semantics.tokens.iter().enumerate() {
        writeln!(
            s,
            "fn token_{i}<const MATCH:bool>(&mut self,state:State,label:&'static str,display:&'static str)->Step {{let _=label;let out={{"
        )
        .unwrap();
        let dfa =
            g.ir.plan
                .lexical
                .iter()
                .find(|p| p.token_id == t.symbol_id && p.strategy == LexicalPlanStrategy::Dfa)
                .and_then(|p| p.dfa.as_ref());
        if let Some(dfa) = dfa {
            writeln!(s,"let start=state.position::<MATCH>();let mut p=start;let mut current={}u64;let mut end=None;loop {{",dfa.start_state).unwrap();
            let accepting = dfa
                .states
                .iter()
                .filter(|st| st.accepting)
                .map(|st| st.id)
                .collect::<Vec<_>>();
            writeln!(s,"if p>start && {accepting:?}.contains(&current) {{end=Some(p);}}let Some((c,n))=self.input.cp_at(p) else {{break;}};let next=match (current,c as u32) {{").unwrap();
            for st in &dfa.states {
                for tr in &st.transitions {
                    writeln!(
                        s,
                        "({},{}..={})=>Some({}),",
                        st.id, tr.range.start, tr.range.end, tr.target
                    )
                    .unwrap();
                }
            }
            writeln!(s,"_=>None,}};let Some(next)=next else {{break;}};current=next;p+=n;}}self.primitive::<MATCH>(state,end.map(|p|p-start),label)}};if !out.ok {{self.display_fail(state.consumed.max(state.matched),display);}}out\n}}").unwrap();
            continue;
        }
        match &t.spec {
            TokenSpec::Adapter { binding, .. } => match binding {
                TokenAdapter::Builtin { builtin: BuiltinAdapter::StringLiteral } =>
                    s.push_str("self.string_adapter::<MATCH>(state,label)\n"),
                TokenAdapter::Builtin { builtin } => {
                    let kind = match builtin {
                        BuiltinAdapter::CodeStart => 0,
                        BuiltinAdapter::CodeEnd => 1,
                        BuiltinAdapter::LongCodeBlock => 2,
                        BuiltinAdapter::StringLiteral => unreachable!(),
                    };
                    writeln!(s,"self.fence_adapter::<MATCH>(state,{kind},label)").unwrap();
                }
                TokenAdapter::Custom { rust_function, failure, consumes, .. } =>
                    writeln!(s,"self.custom_adapter::<MATCH>(state,{rust_function},{},{},label)",
                        option_text(failure.as_deref()), option_text(consumes.as_deref())).unwrap(),
            },
            TokenSpec::Declarative{expression}=>{
                writeln!(s,"let start=state.position::<MATCH>();let end={}.match_at(self.text,start);let end=if state.invert {{if end.is_none() {{Some(start)}} else {{None}}}} else {{end}};match end {{Some(end)=>{{let mut next=state;if end>start {{next.advance::<MATCH>(end-start);}}let mut step=Step::yes(next);step.events=self.event(Event::Token {{text_span:None,content_span:None,expr:usize::MAX,rule:usize::MAX,span:[start,end]}});step}},None=>self.fail(state,start,label)}}",lexical_program(expression)).unwrap();
            },
            TokenSpec::Builtin{which,code_points}=>{
                match which {
                    BuiltinToken::Number=>writeln!(s,"self.number::<MATCH>(state,label)").unwrap(),
                    BuiltinToken::Identifier=>writeln!(s,"self.identifier::<MATCH>(state,label)").unwrap(),
                    BuiltinToken::SingleQuoted|BuiltinToken::Quoted=>writeln!(s,"self.quoted::<MATCH>(state,{:?},label)",if *which==BuiltinToken::Quoted {'"'} else {'\''}).unwrap(),
                    BuiltinToken::EndOfSource=>writeln!(s,"self.eof::<MATCH>(state,label)").unwrap(),
                    BuiltinToken::Space=>{writeln!(s,"let length=self.text.as_bytes().get(state.position::<MATCH>()).filter(|b|matches!(b,9..=13|32)).map(|_|1);self.primitive::<MATCH>(state,length,label)").unwrap();},
                    _=>{
                        let condition=match which {
                            BuiltinToken::Digit=>"c.is_ascii_digit()".into(),BuiltinToken::Alphabet=>"c.is_ascii_alphabetic()".into(),BuiltinToken::AlphabetUnderScore=>"c.is_ascii_alphabetic() || *c=='_'".into(),BuiltinToken::AlphabetNumericUnderScore=>"c.is_ascii_alphanumeric() || *c=='_'".into(),BuiltinToken::CodePointSet=>format!("{:?}.contains(&(*c as u64))",code_points),_=>unreachable!()
                        };
                        writeln!(s,"let length=self.input.cp_at(state.position::<MATCH>()).filter(|(c,_)|{condition}).map(|(_,n)|n);self.primitive::<MATCH>(state,length,label)").unwrap();
                    }
                }
            },
            TokenSpec::Any{}=>writeln!(s,"self.any::<MATCH>(state,label)").unwrap(),
            TokenSpec::Eof{}=>writeln!(s,"self.eof::<MATCH>(state,label)").unwrap(),
            TokenSpec::Empty{}=>s.push_str("self.empty(state)\n"),
            TokenSpec::Until{terminator,..}=>writeln!(s,"self.until::<MATCH>(state,{terminator:?},{:?})",format!("'{terminator}'")).unwrap(),
            TokenSpec::CaseInsensitive{word,word_boundary,..}=>writeln!(s,"self.literal::<MATCH>(state,{word:?},false,u32::MAX,{word_boundary},label)").unwrap(),
            TokenSpec::CharRange{min,max}=>writeln!(s,"let length=self.input.cp_at(state.position::<MATCH>()).filter(|(c,_)|({min}..={max}).contains(&(*c as u64))).map(|(_,n)|n);self.primitive::<MATCH>(state,length,label)").unwrap(),
            TokenSpec::Negation{excluded}=>writeln!(s,"let length=self.input.cp_at(state.position::<MATCH>()).filter(|(c,_)|!{excluded:?}.contains(*c)).map(|(_,n)|n);self.primitive::<MATCH>(state,length,label)").unwrap(),
            TokenSpec::Lookahead{pattern}|TokenSpec::NegativeLookahead{pattern}=>{
                if pattern.is_empty() { s.push_str("let child=self.fail(state.begin(),state.begin().matched,label);\n"); } else { writeln!(s,"let child=self.literal::<true>(state.begin(),{pattern:?},true,{},false,label);",g.lexicon.id(pattern,true)).unwrap(); }
                if matches!(t.spec,TokenSpec::NegativeLookahead{..}) {writeln!(s,"if child.ok {{self.fail(state,state.matched,label)}} else {{Step::yes(state.commit(state.begin()))}}").unwrap();}
                else {s.push_str("Step {state:if child.ok {state.commit(child.state)} else {state},events:EventId(0),..child}\n");}
            },
            TokenSpec::Extern{logical_id,..}=>writeln!(s,"self.scan::<MATCH>(state,{logical_id:?},label)").unwrap(),
            TokenSpec::Regex{..}=>unreachable!("validated DFA"),
        }
        if matches!(t.spec, TokenSpec::Extern { .. }) {
            s.push_str("};let _=display;out}\n");
        } else {
            s.push_str("};if !out.ok {self.display_fail(state.consumed.max(state.matched),display);}out}\n");
        }
    }
    for (i, p) in g.ir.semantics.trivia.policies.iter().enumerate() {
        writeln!(
            s,
            "fn trivia_{i}<const MATCH:bool>(&mut self,state:State)->Step {{"
        )
        .unwrap();
        if g.ir.plan.trivia_cache.enabled || !g.ir.semantics.lexing.is_empty() {
            let cache = if p.token_stream {
                "self.options.lexing_mode != LexingMode::Direct"
            } else {
                "true"
            };
            writeln!(s,"let cache_trivia={cache};let key=Key{{expression:{i},state,matched_mode:MATCH,version:0}};if cache_trivia {{if let Some((hit,display))=self.trivia_cache.get(key) {{self.display_merge(display);return hit;}}}}").unwrap();
        }
        s.push_str(if g.ir.plan.trivia_cache.enabled || !g.ir.semantics.lexing.is_empty() {
            "self.display_enter(state.consumed.max(state.matched));let mut out=Step::yes(state);loop {let before=out.state.position::<MATCH>();\n"
        } else {
            "self.display_reach(state.consumed.max(state.matched));let mut out=Step::yes(state);loop {let before=out.state.position::<MATCH>();\n"
        });
        // 先頭 byte がどの区切りの先頭でもなければ、下の各 block は何も進めず候補 label を
        // 記録して終わる。その label 列を 1 回の failures で記録して抜ける（記録内容・位置は同じ）。
        if let Some(bytes) = crate::predict::trivia_first_bytes(p) {
            let mut labels = Vec::new();
            let mut diag = String::new();
            for d in &p.effective_delimiter_set {
                match d {
                    Delimiter::Lexical { .. } => {
                        unreachable!("字句 program は先頭 byte で除外しない")
                    }
                    Delimiter::Characters { .. } => labels.push("' '".to_owned()),
                    Delimiter::LineComment { open, .. } => {
                        labels.push(format!("'{open}'"));
                        if p.effective_delimiter_set.len() == 1 {
                            let label = format!("'{open}'");
                            diag = format!("let d=self.diag_fail(out.state.consumed.max(out.state.matched),{label:?});out.diag=self.diag_join(out.diag,d);");
                        }
                    }
                    Delimiter::BlockComment { open, close } => {
                        labels.push(format!("'{open}'"));
                        labels.push(format!("'{close}'"));
                    }
                }
            }
            let pattern = bytes
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join("|");
            if p.token_stream {
                if !pattern.is_empty() {
                    writeln!(
                        s,
                        "if !matches!(self.text.as_bytes().get(before),Some({pattern})) {{break;}}"
                    )
                    .unwrap();
                }
            } else if pattern.is_empty() {
                writeln!(s,"if true {{{diag}self.display_failures(out.state.consumed.max(out.state.matched),&{labels:?});break;}}").unwrap();
            } else {
                writeln!(s,"if !matches!(self.text.as_bytes().get(before),Some({pattern})) {{{diag}self.display_failures(out.state.consumed.max(out.state.matched),&{labels:?});break;}}").unwrap();
            }
        }
        for d in &p.effective_delimiter_set {
            s.push_str("{let start=out.state.position::<MATCH>();let mut p=start;\n");
            match d {
                Delimiter::Lexical{expression,..}=>writeln!(s,"let _=&mut p;if let Some(end)=({}).match_at(self.text,start) {{if end>start {{out.state.advance::<MATCH>(end-start);continue;}}break;}}",lexical_program(expression)).unwrap(),
                Delimiter::Characters{code_points}=>writeln!(s,"while let Some((c,n))=self.input.cp_at(p) {{if !{:?}.contains(&(c as u64)) {{break;}}p+=n;}}if p>start {{out.state.advance::<MATCH>(p-start);continue;}}",code_points).unwrap(),
                Delimiter::LineComment{open,..}=>{
                    writeln!(s,"if self.input.starts_with(p,{open:?}) {{p+={};while let Some((c,n))=self.input.cp_at(p) {{if matches!(c,'\\n'|'\\r') {{break;}}p+=n;}}let end=if self.input.starts_with(p,\"\\r\\n\") {{p+2}} else {{self.input.cp_at(p).map_or(p,|(_,n)|p+n)}};out.state.advance::<MATCH>(p-start);if !MATCH {{out.state.matched=end;}}continue;}}",open.len()).unwrap();
                    if !p.token_stream && p.effective_delimiter_set.len()==1 {
                        let label=format!("'{open}'");
                        writeln!(s,"let d=self.diag_fail(out.state.consumed.max(out.state.matched),{label:?});out.diag=self.diag_join(out.diag,d);").unwrap();
                    }
                },
                Delimiter::BlockComment{open,close}=>writeln!(s,"if self.input.starts_with(p,{open:?}) {{let body=p+{};if let Some(n)=self.text[body..].find({close:?}) {{p=body+n+{};out.state.advance::<MATCH>(p-start);continue;}}}}",open.len(),close.len()).unwrap(),
            }
            if !p.token_stream {
                match d {
                Delimiter::Lexical { label, .. } => writeln!(s,"self.display_fail(out.state.consumed.max(out.state.matched),{label:?});").unwrap(),
                Delimiter::Characters { .. } => s.push_str("self.display_fail(out.state.consumed.max(out.state.matched),\"' '\");\n"),
                Delimiter::LineComment { open, .. } => writeln!(s,"self.display_fail(out.state.consumed.max(out.state.matched),{:?});",format!("'{open}'")).unwrap(),
                Delimiter::BlockComment { .. } if p.token_stream => {},
                Delimiter::BlockComment { open, close } => writeln!(s,"if self.input.starts_with(start,{open:?}) {{self.display_fail(self.text.len(),{:?});self.display_fail(self.text.len(),\"WildCardStringParser\");}} else {{self.display_fail(out.state.consumed.max(out.state.matched),{:?});self.display_fail(out.state.consumed.max(out.state.matched),{:?});}}",format!("'{close}'"),format!("'{open}'"),format!("'{close}'")).unwrap(),
            }
            }
            s.push_str("}\n");
        }
        s.push_str("if out.state.position::<MATCH>()==before {break;}}\n");
        if g.ir.plan.trivia_cache.enabled || !g.ir.semantics.lexing.is_empty() {
            s.push_str("if cache_trivia {if self.trivia_cache.len()<self.options.limits.memo_entries {let snapshot=self.display_snapshot();self.trivia_cache.insert(key,(out,snapshot));}else {self.resource_failure.get_or_insert((state.consumed,\"trivia memo budget exceeded\"));}}\n");
        }
        s.push_str(if g.ir.plan.trivia_cache.enabled || !g.ir.semantics.lexing.is_empty() {
            "self.display_reach(out.state.consumed.max(out.state.matched));self.display_leave();out}\n"
        } else {
            "self.display_reach(out.state.consumed.max(out.state.matched));out}\n"
        });
        // 診断を記録しない読み飛ばし。候補除外の判定位置（predict.rs）にだけ使う。
        if p.effective_delimiter_set.is_empty() {
            writeln!(
                s,
                "fn skip_{i}<const MATCH:bool>(&self,state:State)->State {{state}}"
            )
            .unwrap();
            continue;
        }
        // 診断を記録しない読み飛ばしは (policy, 位置, mode) だけの関数なので、位置で直接引ける
        // 表に入れる（`next_non_trivia`）。policy は区切り集合で正規化する。
        let canonical = crate::predict::canonical_policies(g.ir)[i];
        writeln!(s,"fn skip_{i}<const MATCH:bool>(&self,state:State)->State {{let origin=state.position::<MATCH>();\nif self.lex_enabled {{if let Some((dc,dm))=self.trivia_skip.get({canonical},MATCH,origin) {{\nif dc==u32::MAX {{return state;}}\nlet mut hit=state;if MATCH {{hit.matched=origin+dm as usize;}} else {{hit.consumed=origin+dc as usize;hit.matched=origin+dm as usize;}}\nreturn hit;}}}}\nlet mut out=state;loop {{let before=out.position::<MATCH>();").unwrap();
        if let Some(bytes) = crate::predict::trivia_first_bytes(p) {
            let pattern = bytes
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join("|");
            if !pattern.is_empty() {
                writeln!(
                    s,
                    "if !matches!(self.text.as_bytes().get(before),Some({pattern})) {{break;}}"
                )
                .unwrap();
            }
        }
        for d in &p.effective_delimiter_set {
            s.push_str("{let start=out.position::<MATCH>();let mut p=start;\n");
            match d {
                Delimiter::Lexical{expression,..}=>writeln!(s,"let _=&mut p;if let Some(end)=({}).match_at(self.text,start) {{if end>start {{out.advance::<MATCH>(end-start);continue;}}break;}}",lexical_program(expression)).unwrap(),
                Delimiter::Characters{code_points}=>writeln!(s,"while let Some((c,n))=self.input.cp_at(p) {{if !{:?}.contains(&(c as u64)) {{break;}}p+=n;}}if p>start {{out.advance::<MATCH>(p-start);continue;}}",code_points).unwrap(),
                Delimiter::LineComment{open,..}=>writeln!(s,"if self.input.starts_with(p,{open:?}) {{p+={};while let Some((c,n))=self.input.cp_at(p) {{if matches!(c,'\\n'|'\\r') {{break;}}p+=n;}}let end=if self.input.starts_with(p,\"\\r\\n\") {{p+2}} else {{self.input.cp_at(p).map_or(p,|(_,n)|p+n)}};out.advance::<MATCH>(p-start);if !MATCH {{out.matched=end;}}continue;}}",open.len()).unwrap(),
                Delimiter::BlockComment{open,close}=>writeln!(s,"if self.input.starts_with(p,{open:?}) {{let body=p+{};if let Some(n)=self.text[body..].find({close:?}) {{p=body+n+{};out.advance::<MATCH>(p-start);continue;}}}}",open.len(),close.len()).unwrap(),
            }
            s.push_str("}\n");
        }
        // u32::MAX は「1 文字も進まない」の番兵（出力 State は入力 State そのもの）。
        writeln!(s,"if out.position::<MATCH>()==before {{break;}}}}\nif self.lex_enabled {{\nif out.position::<MATCH>()==origin {{self.trivia_skip.insert({canonical},MATCH,origin,(u32::MAX,0));}}\nelse if let (Ok(dc),Ok(dm))=(u32::try_from(out.consumed.saturating_sub(origin)),u32::try_from(out.matched.saturating_sub(origin))) {{\nif dc!=u32::MAX {{self.trivia_skip.insert({canonical},MATCH,origin,(dc,dm));}}}}}}\nout}}").unwrap();
    }
    Ok(s)
}

pub(crate) fn lexical_program(e: &ubnfc_front::declarative::LexicalExpression) -> String {
    format!("lexical_program::LexicalExpression {{op:lexical_program::Op::{:?},text:{:?},min:{},max:{},children:&[{}]}}",
        e.op,e.text,e.min,e.max,e.children.iter().map(lexical_program).collect::<Vec<_>>().join(","))
}

fn option_text(text: Option<&str>) -> String {
    text.map_or_else(|| "None".into(), |text| format!("Some({text:?})"))
}
