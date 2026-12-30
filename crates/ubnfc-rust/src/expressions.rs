use crate::{
    emit::{suffix, Generator},
    EmitError,
};
use std::fmt::Write;
use ubnfc_front::ir::*;

pub(crate) fn generate(g: &Generator<'_>, i: usize, mode: bool) -> Result<String, EmitError> {
    let expr = &g.ir.semantics.expressions[i];
    let suf = suffix(mode);
    let child_mode = match expr.execution.child_mode {
        ExecutionChildMode::Inherit => mode,
        ExecutionChildMode::MatchOnly => true,
        ExecutionChildMode::CalleeDefault => false,
    };
    let analysis =
        g.ir.analysis
            .expressions
            .iter()
            .find(|a| a.expr_id == expr.id)
            .unwrap();
    // memo は plan が許す expression のうち、rule 本体と共有 expression（複数の親を持つ）にだけ置く
    // （packrat の rule 単位 memo）。単一の親しか持たない expression は、その親の 1 回の評価で
    // 高々 1 回、しかも互いに異なる位置でしか実行されず、同じ状態での再訪は最寄りの memo
    // （rule 本体か共有 expression）が吸収する。本体が memo されない rule（Extern 閉包）では
    // plan どおり内側の expression を memo する。
    // stack 検査（limit）は rule 入口で行う。局所診断 frame と mark は memo の保存に必要な
    // 箇所にだけ置き、失敗時の rollback は choice / repeat / optional / separated /
    // lookahead / rule の各構造が自前で行う。
    let (success, failure) = memo_flags(g, i);
    let memoized = success || failure;
    // 到達位置（display の reached）は葉（literal / token / any / eof / empty / error）の出口、
    // trivia、memo frame の入口、memo hit の再生で記録すれば十分で、複合式と rule の入口・出口の
    // 位置はいずれもそれらの位置のどれか（子の出口か自身の入口）に一致する。
    let leaf = matches!(
        expr.node,
        ExprNode::Literal { .. }
            | ExprNode::TokenRef { .. }
            | ExprNode::Any {}
            | ExprNode::Eof {}
            | ExprNode::Empty {}
            | ExprNode::Error { .. }
            | ExprNode::Replay { .. }
    );
    let mut s = format!("fn e{i}_{suf}(&mut self,state:State)->Step {{\n");
    // #269: 終端は、書いた規則と自身の capture の文脈も渡す。capture を持つほかの式は、終端を頼んだ解析で
    // だけ文脈を積む。文脈は `\u{1}規則\u{1}capture` か `\u{1}規則`（先頭の U+0001 でほかの label と分ける）。
    let rule_name =
        g.ir.semantics
            .symbols
            .iter()
            .find(|symbol| symbol.id == expr.rule_id)
            .map_or(expr.rule_id.as_str(), |symbol| symbol.name.as_str());
    let own = expr.capture_site_ids.first().and_then(|site| {
        g.ir.semantics
            .captures
            .iter()
            .find(|c| &c.site_id == site)
            .map(|c| format!("\u{1}{rule_name}\u{1}{}", c.name))
    });
    if let Some(terminal) = g.display.written_terminal(expr.id.as_str()) {
        // D-171: 頼まれたときだけ、失敗した終端を書ける終端として残す。
        let rule = format!("\u{1}{rule_name}");
        let own = own.unwrap_or_default();
        writeln!(s, "if self.wants_terminals() {{return self.terminal(state,{terminal:?},{rule:?},{own:?},Self::e{i}_{suf});}}").unwrap();
    } else if let Some(own) = own {
        writeln!(
            s,
            "if self.frames() {{return self.frame(state,{own:?},Self::e{i}_{suf});}}"
        )
        .unwrap();
    }
    let owned = g.owned.contains(&expr.id);
    let raising = g.raising.contains(&expr.id);
    if owned {
        s.push_str("let owned=self.owned;\n");
    }
    if let Some(fast) = crate::ll1::fast_path(g, i, mode) {
        s.push_str(&fast);
    }
    if memoized {
        s.push_str("let mark=self.mark();\n");
        // scope を読み書きしない（effects が空の）expression は stateVersion に依存しない。
        let version = if analysis.effects.is_empty() {
            "0".to_owned()
        } else {
            "self.scope.state_version()".to_owned()
        };
        writeln!(s,"let key=self.memo_key(Key {{expression:{i},state,matched_mode:{mode},version:{version}}});if let Some(hit)=self.lookup(key.as_ref()) {{return hit;}}").unwrap();
        writeln!(s, "self.display_enter(state.consumed.max(state.matched));let mut out=self.b{i}_{suf}(state);self.display_reach(out.state.consumed.max(out.state.matched));\nif out.ok {{").unwrap();
    } else if leaf {
        writeln!(s, "let mut out=self.b{i}_{suf}(state);self.display_reach(out.state.consumed.max(out.state.matched));\nif out.ok {{").unwrap();
    } else {
        writeln!(s, "let mut out=self.b{i}_{suf}(state);\nif out.ok {{").unwrap();
    }
    if matches!(
        expr.node,
        ExprNode::Literal { .. }
            | ExprNode::TokenRef { .. }
            | ExprNode::Any {}
            | ExprNode::Replay { .. }
    ) {
        let rule = g.rules[expr.rule_id.as_str()];
        writeln!(s, "out.events=self.relabel_token(out.events,{i},{rule});").unwrap();
    }
    // #189: 候補 snapshot の呼出し位置。
    if let Some(depth) = g.call_depths.get(expr.id.as_str()) {
        writeln!(s, "out.events=self.site(out.events,{depth});").unwrap();
    }
    if matches!(
        expr.node,
        ExprNode::Seq { .. }
            | ExprNode::Group { .. }
            | ExprNode::Optional { .. }
            | ExprNode::Repeat { .. }
    ) {
        if let Some(count) = semantic_shape_of(g, &expr.id) {
            // The lowered separator/element pair is plumbing, not a source
            // group whose delimiters belong to a scalar text value.
            // D-168: Classic の `CaptureBindingPlan.markSemanticValues` と同じく、一致範囲を
            // 字句値に畳む連接・群は値の境界（capture site・規則の本体・省略や反復の項目）だけ。
            let boundary = matches!(
                expr.node,
                ExprNode::Optional { .. } | ExprNode::Repeat { .. }
            ) || g.value_boundaries.contains(&i);
            let wrap = count != Cardinality::List
                && !expr.id.as_str().ends_with("/lower/separated/2")
                && boundary;
            writeln!(s,"out.events=self.event(Event::Values{{span:[state.consumed,out.state.consumed],child:out.events,wrap:{wrap},text:false}});").unwrap();
        } else if g.text_alternatives.contains(&i) {
            s.push_str(TEXT_ALTERNATIVE_VALUES);
        }
    } else if g.text_alternatives.contains(&i) {
        s.push_str(TEXT_ALTERNATIVE_VALUES);
    }
    // #172: nested capture の境界。子の event を包むので、mapper は境界の木を辿れる。
    if let Some(kind) = g.nested.get(&i) {
        writeln!(s,"out.events=self.event(Event::Nest{{kind:{kind},span:[state.consumed,out.state.consumed],child:out.events}});").unwrap();
    }
    if !matches!(
        expr.node,
        ExprNode::Optional { .. } | ExprNode::Repeat { .. }
    ) {
        // #166: nested capture（#172）の値の境界は、葉ごとに原文でない source を拒む。Classic は
        // 葉の値を capture するときに失敗するので、外の省略・反復は「無い」側へ進める。
        let guard = noninput_guard(g, expr)
            || (g.nested.get(&i) == Some(&0) && crate::emit::custom_adapters(g.ir));
        if guard {
            let restore = if memoized {
                "self.restore(mark);"
            } else if owned {
                "self.owned=owned;"
            } else {
                ""
            };
            writeln!(s, "if let Some(at)=self.noninput_source(out.events) {{{restore}self.display_fail(at,\"original input source\");out=self.fail(state,at,\"original input source\");}} else {{").unwrap();
        }
        s.push_str(&capture_events(g, expr, "state", "out"));
        if guard {
            s.push_str("}\n");
        }
    } else {
        s.push_str(&capture_events_of(g, expr, "state", "out", Some(true)));
    }
    writeln!(
        s,
        "}} else {{{}self.display_failures(state.consumed.max(state.matched),&{:?});}}",
        if memoized {
            "self.restore(mark);"
        } else if owned {
            "self.owned=owned;"
        } else {
            ""
        },
        g.display.expression(expr.id.as_str())
    )
    .unwrap();
    if memoized {
        writeln!(
            s,
            "if (out.ok && {success}) || (!out.ok && {failure}) {{self.store(key.as_ref(),out,mark);}}self.display_leave();"
        )
        .unwrap();
    }
    writeln!(
        s,
        "out\n}}\nfn b{i}_{suf}(&mut self,mut state:State)->Step {{"
    )
    .unwrap();
    // 上限ゼロは begin・trivia・子・terminator より前に成功する。
    if matches!(
        expr.node,
        ExprNode::Repeat {
            min: 0,
            max: Some(0),
            ..
        }
    ) {
        s.push_str("Step::yes(state)\n}\n");
        return Ok(s);
    }
    if expr.execution.entry_flag == ExecutionEntryFlag::SetFalse {
        s.push_str("state.reset=false;\n");
    }
    let label = label_of(g, expr);
    let transaction = matches!(
        expr.execution.transaction,
        ExecutionTransaction::Once | ExecutionTransaction::Occurs
    );
    s.push_str("let mut out=Step::yes(state);\n");
    if transaction {
        s.push_str("out.state=state.begin();\n");
    }
    s.push_str(&g.trivia(&expr.id, BoundaryAt::Entry, None, mode));
    s.push_str(&g.trivia(&expr.id, BoundaryAt::HelperEntry, None, mode));
    // D-072: 観測を残さない終端領域は 1 本の走査へ畳む（scan.rs）。参照経路は
    // `options.scan` が偽のとき・診断 session・出現表の要求時にそのまま残る。
    let fast = crate::scan::fast_path(g, &g.scans, i, mode);
    if let Some(fast) = &fast {
        s.push_str(fast);
    }
    match &expr.node {
        ExprNode::Seq { items } => {
            for (index, child) in items.iter().enumerate() {
                writeln!(s,"let child={};out=self.combine(out,child);if !out.ok {{out.state=state;return out;}}",g.call(child,child_mode,"out.state")).unwrap();
                s.push_str(&g.trivia(&expr.id, BoundaryAt::AfterChild, Some(index as u64), mode));
            }
        }
        ExprNode::Choice {
            alternatives,
            selection,
            ..
        } => {
            let plan = g.ir.plan.choices.iter().find(|p| p.expr_id == expr.id);
            let longest = plan.map_or(
                matches!(
                    selection,
                    ChoiceSelection::Longest | ChoiceSelection::UniqueLongest
                ),
                |p| {
                    matches!(
                        p.strategy,
                        ChoicePlanStrategy::Longest | ChoicePlanStrategy::UniqueLongest
                    )
                },
            );
            let predict = plan.map_or(*selection == ChoiceSelection::Predictive, |p| {
                p.strategy == ChoicePlanStrategy::Predict
            });
            let order = plan
                .map(|p| &p.candidate_order)
                .filter(|o| !o.is_empty())
                .unwrap_or(alternatives);
            // D-129: unique-longest は longest と同じく全候補を試し、最長の同率数を数える。
            let unique = plan.map_or(*selection == ChoiceSelection::UniqueLongest, |p| {
                p.strategy == ChoicePlanStrategy::UniqueLongest
            });
            if owned && longest {
                s.push_str("out='choice: {let mark=self.mark();let mut diagnostic=Diag::NONE;let mut best:Option<(Step,[usize;2],usize)>=None;\n");
            } else {
                s.push_str("out='choice: {let mark=self.mark();let mut diagnostic=Diag::NONE;let mut best:Option<(Step,[usize;2])>=None;\n");
            }
            if unique {
                s.push_str("let mut ties=0usize;\n");
            }
            // 予測が外れたときに候補を 1 つも試さずに失敗できるのは、plan が
            // 「fallback 無しの Predict」＝ exclusiveCandidates を証明したときだけ。
            let exclusive = plan.is_some_and(|p| {
                p.strategy == ChoicePlanStrategy::Predict && p.fallback == ChoicePlanFallback::None
            });
            // D-162: `@predictiveChoice` は Classic の PredictiveChoice と同じく、まず先頭文字で
            // 外れない候補だけを宣言順に試し（外した候補は呼ばず、診断にも残さない）、それが全滅して
            // fallback を許すなら全候補を宣言順に試し直す。外す条件は Java の `eligible` と同じ
            // （IR の mayStart、`JavaEmitter.usesFirstFilter`）。
            if *selection == ChoiceSelection::Predictive && !longest {
                s.push_str(&predictive_first_pass(
                    g, expr, order, child_mode, plan, raising,
                ));
            }
            if predict && !longest {
                s.push_str(&predict_literals(g, order, child_mode, exclusive));
            }
            // §3.4: 先頭文字で失敗を証明できる候補は呼ばず、失敗経路の再生関数を呼ぶ（predict.rs）。
            // raised failure（D-127）は候補を飛ばすと失われるので、状態に依存する choice は全候補を順に試す。
            let stateful = owned || raising;
            let (guarded, policy) = if stateful {
                (Vec::new(), None)
            } else {
                crate::predict::guarded_alternatives(g, order, longest)
            };
            if guarded.iter().any(|x| !x.known.direct.is_empty()) {
                writeln!(s,"let c0=self.input.cp_at(out.state.begin().position::<{child_mode}>()).map(|(c,_)|c);").unwrap();
            }
            if guarded.iter().any(|x| !x.known.skipped.is_empty()) {
                writeln!(s,"let ct=self.input.cp_at(self.skip_{}::<{child_mode}>(out.state.begin()).position::<{child_mode}>()).map(|(c,_)|c);",policy.expect("policy of skipped chars")).unwrap();
            }
            let candidate = |index: usize| -> String {
                let alt = &order[index];
                if let Some(x) = guarded.iter().find(|x| x.index == index) {
                    format!("self.restore(mark);let mut child=if {} {{self.guard_e{}_{}(out.state.begin())}} else {{{}}};diagnostic=self.diag_join(diagnostic,child.diag);\n",crate::predict::skip_condition(&x.known),x.expr,suffix(child_mode),g.call(alt,child_mode,"out.state.begin()"))
                } else {
                    format!("self.restore(mark);let mut child={};diagnostic=self.diag_join(diagnostic,child.diag);\n",g.call(alt,child_mode,"out.state.begin()"))
                }
            };
            // 共通接頭辞を持つ連続候補は共有要素を 1 回だけ評価する（factor.rs）。参照経路は
            // `options.factor` が偽のときのために残す。
            if !longest && !stateful {
                if let Some(plan) = crate::factor::plan(g, order, &guarded) {
                    s.push_str(&crate::factor::emit(
                        g, order, child_mode, &plan, &guarded, &candidate,
                    ));
                }
            }
            for index in 0..order.len() {
                s.push_str(&candidate(index));
                if raising {
                    // 後の候補の raised failure は、先に成功した候補があっても choice を中断する。
                    s.push_str("if !child.ok && self.raised.is_some() {self.restore(mark);out.ok=false;out.diag=diagnostic;break 'choice out;}\n");
                }
                if unique {
                    s.push_str("if child.ok && best.as_ref().is_some_and(|b|b.0.state.consumed==child.state.consumed) {ties+=1;}\n");
                }
                let reset_ties = if unique { "ties=1;" } else { "" };
                if longest && owned {
                    writeln!(s, "if child.ok && best.as_ref().is_none_or(|(b,_,_)|child.state.consumed>b.state.consumed) {{{reset_ties}child.state=out.state.commit(child.state);let effects=self.save_effects(mark);best=Some((child,effects,self.owned));}}").unwrap();
                } else if longest {
                    writeln!(s, "if child.ok && best.as_ref().is_none_or(|(b,_)|child.state.consumed>b.state.consumed) {{{reset_ties}child.state=out.state.commit(child.state);let effects=self.save_effects(mark);best=Some((child,effects));}}").unwrap();
                } else {
                    // #179: 述語の規則本体の choice は、選んだ候補が先読み token ならその長さを残す。
                    let returned = crate::emit::returned_lookaheads(g.ir, &expr.id).map_or(
                        String::new(),
                        |lengths| {
                            let at = alternatives
                                .iter()
                                .position(|a| *a == order[index])
                                .expect("choice alternative");
                            match lengths[at] {
                                Some(n) => format!("self.returned=Some({n});"),
                                None => "self.returned=None;".to_owned(),
                            }
                        },
                    );
                    writeln!(s, "if child.ok {{{returned}child.state=out.state.commit(child.state);child.diag=diagnostic;break 'choice child;}}").unwrap();
                }
            }
            if unique {
                // 最長が空一致か同率なら選ばずに失敗し、その位置に profile の期待値を残す（Classic と同じ）。
                writeln!(s, "if let Some(b)=&best {{let empty=b.0.state.consumed==out.state.consumed;if empty||ties>1 {{self.unique_failed=true;let d=self.diag_fail(b.0.state.consumed,if empty {{\"nonempty unique longest alternative\"}} else {{\"unique longest alternative\"}});diagnostic=self.diag_join(diagnostic,d);best=None;}}}}").unwrap();
            }
            if longest && owned {
                s.push_str("self.restore(mark);break 'choice if let Some((mut child,effects,owned))=best {self.replay_effects(effects);self.owned=owned;child.diag=diagnostic;child} else {out.ok=false;out.diag=diagnostic;out};\n};\n");
            } else {
                s.push_str("self.restore(mark);break 'choice if let Some((mut child,effects))=best {self.replay_effects(effects);child.diag=diagnostic;child} else {out.ok=false;out.diag=diagnostic;out};\n};\n");
            }
        }
        ExprNode::Optional { child } | ExprNode::Repeat { child, .. } => {
            let (min, max, terminator) = match &expr.node {
                ExprNode::Repeat {
                    min,
                    max,
                    terminator,
                    ..
                } => (*min, *max, terminator.as_ref()),
                _ => (0, Some(1), None),
            };
            if raising {
                s.push_str("let mut raised=false;\n");
            }
            s.push_str("let mut count=0usize;loop {let mark=self.mark();let before=out.state;\n");
            if let Some(t) = terminator {
                writeln!(
                    s,
                    "let end={};out.diag=self.diag_join(out.diag,end.diag);{}if end.ok {{",
                    g.call(t, false, "out.state.begin()"),
                    if raising { "if !end.ok && self.raised.is_some() {self.restore(mark);raised=true;break;}" } else { "" }
                )
                .unwrap();
                if !mode {
                    s.push_str("out.state=out.state.commit(end.state);out.events=self.join(out.events,end.events);\n");
                } else {
                    s.push_str("self.restore(mark);\n");
                }
                s.push_str("break;}self.restore(mark);\n");
            }
            writeln!(s,"let mut child={};out.diag=self.diag_join(out.diag,child.diag);out.state=child.state;if !child.ok {{self.restore(mark);{}break;}}",g.call(child,child_mode,"out.state"),if raising {"if self.raised.is_some() {raised=true;}"} else {""}).unwrap();
            if noninput_guard(g, expr) {
                // #164: 原文でない source を拾った field は、その反復要素の失敗にする。
                s.push_str("if let Some(at)=self.noninput_source(child.events) {self.restore(mark);out.state=before;self.display_fail(at,\"original input source\");let d=self.diag_fail(at,\"original input source\");out.diag=self.diag_join(out.diag,d);break;}\n");
            }
            s.push_str(&capture_events_of(g, expr, "before", "child", Some(false)));
            writeln!(s,"out.events=self.join(out.events,child.events);count+=1;\nif before.position::<{mode}>()==out.state.position::<{mode}>() {{break;}}").unwrap();
            if let Some(max) = max {
                writeln!(s, "if count>={} {{break;}}", max).unwrap();
            }
            s.push_str("}\n");
            s.push_str("let _=count;\n");
            let bound = match (min, max) {
                (0, None) => "false".to_owned(),
                (0, Some(max)) => format!("count>{max}"),
                (min, None) => format!("count<{min}"),
                (min, Some(max)) => format!("!({min}..={max}).contains(&count)"),
            };
            writeln!(s,"if {bound} {{out.ok=false;out.state=state;let d=self.diag_fail(state.position::<{mode}>(),{label:?});out.diag=self.diag_join(out.diag,d);}}").unwrap();
            if raising {
                s.push_str("if raised {out.ok=false;out.state=state;}\n");
            }
        }
        ExprNode::Separated {
            element,
            separator,
            min,
            ..
        } => {
            s.push_str("let mark=self.mark();\n");
            writeln!(s,"let first={};out.diag=self.diag_join(out.diag,first.diag);let mut count=0usize;if first.ok {{out=self.combine(out,first);count+=1;loop {{let pair=self.mark();let before=out;",g.call(element,child_mode,"out.state.begin()")).unwrap();
            writeln!(s,"let sep={};out.diag=self.diag_join(out.diag,sep.diag);if !sep.ok {{self.restore(pair);break;}}let item={};out.diag=self.diag_join(out.diag,item.diag);if !item.ok {{self.restore(pair);break;}}let joined=self.combine(sep,item);out=self.combine(out,joined);count+=1;if before.state.position::<{mode}>()==out.state.position::<{mode}>() {{break;}}}}}} else {{self.restore(mark);}}",g.call(separator,child_mode,"out.state.begin()"),g.call(element,child_mode,"sep.state")).unwrap();
            if *min > 0 {
                writeln!(s, "if count<{min} {{out.ok=false;out.state=state;}}").unwrap();
            } else {
                s.push_str("let _=count;\n");
            }
            if raising {
                s.push_str(
                    "if self.raised.is_some() {self.restore(mark);out.ok=false;out.state=state;}\n",
                );
            }
        }
        ExprNode::OwnedCapture { name, child } => {
            let span = owned_result_span(g, child);
            writeln!(s, "let start=out.state.position::<{mode}>();out={};if out.ok {{self.bind_owned::<{mode}>({name:?},start,out.state,out.events,{span});}}", g.call(child, child_mode, "out.state")).unwrap();
        }
        ExprNode::CaptureScope { child } => {
            writeln!(
                s,
                "let owned=self.owned;out={};self.owned=owned;",
                g.call(child, child_mode, "out.state")
            )
            .unwrap();
        }
        ExprNode::Commit { child, message } => {
            writeln!(s, "let start=out.state.position::<{mode}>();out={};if !out.ok {{self.raise(false,{message:?},start);}}", g.call(child, child_mode, "out.state")).unwrap();
        }
        ExprNode::Label { child, label: name } => {
            writeln!(s, "let start=out.state.position::<{mode}>();out={};if !out.ok {{self.raise(true,{name:?},start);}}", g.call(child, child_mode, "out.state")).unwrap();
        }
        ExprNode::Catch {
            child,
            alternative,
            labels,
        } => {
            // 本体が列挙した label で失敗したときだけ、開始状態に戻して代わりを試す（D-128）。
            let caught = labels
                .iter()
                .map(|l| format!("{l:?}"))
                .collect::<Vec<_>>()
                .join("|");
            // 状態の扱いは 2 候補の choice と同じ（候補ごとに begin、成功は commit、失敗は印へ戻す）。
            writeln!(s, "let mark=self.mark();let mut child={};if !child.ok && self.raised.is_some_and(|r|r.label&&matches!(r.message,{caught})) {{self.raised=None;self.restore(mark);let caught=child.diag;child={};child.diag=self.diag_join(caught,child.diag);}}\nif child.ok {{child.state=out.state.commit(child.state);out=child;}} else {{self.restore(mark);out.ok=false;out.diag=child.diag;}}", g.call(child, child_mode, "out.state.begin()"), g.call(alternative, child_mode, "out.state.begin()")).unwrap();
        }
        ExprNode::Replay { name } => {
            writeln!(
                s,
                "out=self.replay_owned::<{mode}>(out.state,{name:?},{label:?});"
            )
            .unwrap();
        }
        ExprNode::Group { child } => {
            writeln!(s, "out={};", g.call(child, child_mode, "out.state")).unwrap();
        }
        ExprNode::RuleRef { symbol_id } => {
            writeln!(
                s,
                "out=self.r{}_{}(out.state);",
                g.rules[symbol_id.as_str()],
                suffix(child_mode)
            )
            .unwrap();
        }
        ExprNode::TokenRef { symbol_id } => {
            let goal = crate::token_stream::goal_site(
                g,
                expr,
                child_mode,
                label,
                Some(&g.display.token_label(expr.id.as_str())),
            );
            let stream = crate::token_stream::terminal(g, expr);
            if let Some(goal) = &goal {
                s.push_str(goal);
            } else if let Some((profile, terminal)) = stream {
                writeln!(s, "if self.options.lexing_mode.is_tokens() {{out=self.stream_terminal::<{child_mode}>(out.state,{profile},{terminal},{label:?});}} else {{").unwrap();
            }
            if crate::token_stream::enabled(g, expr)
                && matches!(
                    g.ir.semantics.tokens[g.tokens[symbol_id.as_str()]].spec,
                    TokenSpec::Empty {}
                )
            {
                s.push_str("out=Step::yes(out.state);\n");
            } else {
                writeln!(
                    s,
                    "out=self.token_{}::<{child_mode}>(out.state,{label:?},{:?});",
                    g.tokens[symbol_id.as_str()],
                    g.display.token_label(expr.id.as_str())
                )
                .unwrap();
            }
            if goal.is_some() || stream.is_some() {
                s.push_str("}\n");
            }
        }
        ExprNode::Literal {
            value,
            case_sensitive,
            word_boundary,
        } => {
            let goal = crate::token_stream::goal_site(g, expr, mode, label, None);
            let stream = crate::token_stream::terminal(g, expr);
            if let Some(goal) = &goal {
                s.push_str(goal);
            } else if let Some((profile, terminal)) = stream {
                writeln!(s, "if self.options.lexing_mode.is_tokens() {{out=self.stream_terminal::<{mode}>(out.state,{profile},{terminal},{label:?});}} else {{").unwrap();
            }
            if value.is_empty() && crate::token_stream::enabled(g, expr) {
                writeln!(
                    s,
                    "out=self.primitive::<{mode}>(out.state,Some(0),{label:?});"
                )
                .unwrap();
            } else if value.is_empty() {
                // 空 literal は常に失敗する（Classic の `WordParser("")`。Java の `Session.literal` も同じ、#190）。
                writeln!(s, "out=self.primitive::<{mode}>(out.state,None,{label:?});").unwrap();
            } else {
                writeln!(
                s,
                "out=self.literal::<{mode}>(out.state,{value:?},{case_sensitive},{},{word_boundary},{label:?});",
                g.lexicon.id(value, *case_sensitive)
            )
            .unwrap();
            }
            if goal.is_some() || stream.is_some() {
                s.push_str("}\n");
            }
            if crate::token_stream::enabled(g, expr)
                && value.len() >= 2
                && value.starts_with('\'')
                && value.ends_with('\'')
            {
                s.push_str("if out.ok {let mut event=self.ev(out.events);if let Event::Token {span,text_span,content_span,..}=&mut event {*text_span=Some(*span);*content_span=Some([span[0]+1,span[1]-1]);self.set_ev(out.events,event);}}\n");
            }
        }
        ExprNode::Any {} => {
            writeln!(s, "out=self.any::<{mode}>(out.state,{label:?});").unwrap();
        }
        ExprNode::Empty {} if crate::token_stream::enabled(g, expr) => {
            s.push_str("out=Step::yes(out.state);\n")
        }
        ExprNode::Empty {} => s.push_str("out=self.empty(out.state);\n"),
        ExprNode::Eof {} => {
            writeln!(s, "out=self.eof::<{mode}>(out.state,{label:?});").unwrap();
        }
        ExprNode::Error { message } => {
            writeln!(
                s,
                "out=self.fail(out.state,out.state.position::<{mode}>(),{message:?});"
            )
            .unwrap();
        }
        ExprNode::Lookahead { child } | ExprNode::NegativeLookahead { child } => {
            let not = matches!(expr.node, ExprNode::NegativeLookahead { .. });
            writeln!(
                s,
                "let mark=self.mark();self.display_{}(state.consumed.max(state.matched));",
                if not { "enter_guard" } else { "enter" }
            )
            .unwrap();
            writeln!(
                s,
                "let child={};self.restore(mark);",
                g.call(child, true, "out.state")
            )
            .unwrap();
            if matches!(expr.node, ExprNode::NegativeLookahead { .. }) {
                if raising {
                    // 否定 lookahead も raised failure を成功に変えない（肯定側は失敗をそのまま返す）。
                    s.push_str("if !child.ok && self.raised.is_some() {self.display_discard();out.ok=false;out.state=state;out.diag=child.diag;} else {\n");
                }
                writeln!(s,"out=if child.ok {{self.display_leave_guard();let mut failed=self.fail(state,state.position::<{mode}>(),{label:?});failed.diag=self.diag_join(child.diag,failed.diag);failed}} else {{self.display_discard();Step::yes(state.commit(out.state))}};").unwrap();
                if raising {
                    s.push_str("}\n");
                }
            } else {
                s.push_str("self.display_leave();out.ok=child.ok;out.diag=child.diag;out.events=EventId(0);out.state=if child.ok {state.commit(child.state)} else {state};\n");
            }
        }
    }
    if fast.is_some() {
        s.push_str("}\n");
    }
    if matches!(
        expr.node,
        ExprNode::Literal { .. } | ExprNode::Any {} | ExprNode::Eof {} | ExprNode::Error { .. }
    ) {
        let display = g.display.token_label(expr.id.as_str());
        writeln!(
            s,
            "if !out.ok {{self.display_fail(state.consumed.max(state.matched),{display:?});}}"
        )
        .unwrap();
    }
    s.push_str("if out.ok {\n");
    s.push_str(&g.trivia(&expr.id, BoundaryAt::Exit, None, mode));
    s.push_str(&g.trivia(&expr.id, BoundaryAt::HelperExit, None, mode));
    s.push_str("}\n");
    if transaction {
        s.push_str("out.state=if out.ok {state.commit(out.state)} else {state};\n");
    }
    s.push_str("out\n}\n");
    Ok(s)
}

/// 主診断 DAG に記録する expected label（expected_display > diagnosticLabel > 既定）。
pub(crate) fn label_of<'a>(g: &'a Generator<'_>, expr: &'a Expr) -> &'a str {
    g.ir.semantics
        .diagnostics
        .expected_display
        .iter()
        .find(|d| d.expr_id == expr.id)
        .map(|d| d.rust.as_str())
        .or(expr.diagnostic_label.as_deref())
        .unwrap_or_else(|| match &expr.node {
            ExprNode::Literal { value, .. } => value,
            ExprNode::Error { message } => message,
            ExprNode::TokenRef { symbol_id } => {
                g.ir.semantics
                    .symbols
                    .iter()
                    .find(|symbol| symbol.id == *symbol_id)
                    .map_or(symbol_id.as_str(), |symbol| symbol.name.as_str())
            }
            _ => "expression",
        })
}

/// expression `i` の wrapper が置く memo（成功, 失敗）。rule 本体・共有 expression・
/// 本体が memo されない rule の内側だけ（上記の方針）。
pub(crate) fn memo_flags(g: &Generator<'_>, i: usize) -> (bool, bool) {
    let expr = &g.ir.semantics.expressions[i];
    let (success, failure) = cacheable(g, i);
    let rule_body = g.expr[g.ir.semantics.rules[g.rules[expr.rule_id.as_str()]]
        .body
        .as_str()];
    if g.bodies.contains(&i) || g.shared.contains(&i) || cacheable(g, rule_body) == (false, false) {
        (success, failure)
    } else {
        (false, false)
    }
}
pub(crate) fn memoized(g: &Generator<'_>, i: usize) -> bool {
    let (success, failure) = memo_flags(g, i);
    success || failure
}

/// plan.memo（無ければ analysis.memoSafety）が許す成功・失敗の memo。
fn cacheable(g: &Generator<'_>, i: usize) -> (bool, bool) {
    let expr = &g.ir.semantics.expressions[i];
    let analysis =
        g.ir.analysis
            .expressions
            .iter()
            .find(|a| a.expr_id == expr.id)
            .unwrap();
    g.ir.plan
        .memo
        .entries
        .iter()
        .find(|p| p.expr_id == expr.id)
        .map_or(
            (analysis.memo_safety.success, analysis.memo_safety.failure),
            |p| (p.cache_success, p.cache_failure),
        )
}

pub(crate) fn scope_events(
    g: &Generator<'_>,
    rule: usize,
    when: ScopeEffectEventsWhen,
    events: &str,
    state: &str,
) -> String {
    let mut s = String::new();
    for effect in
        g.ir.semantics
            .scope
            .effects
            .iter()
            .filter(|e| e.rule_id == g.ir.semantics.rules[rule].symbol_id)
    {
        let mode = match effect.mode {
            ScopeEffectMode::Lexical => "lexical",
            ScopeEffectMode::Dynamic => "dynamic",
            ScopeEffectMode::SameRuleText => "sameRuleText",
        };
        let selected: Vec<_> = effect
            .events
            .iter()
            .filter(|e| {
                e.when == when
                    && !(effect.mode == ScopeEffectMode::SameRuleText
                        && e.action == ScopeEffectEventsAction::Declare)
            })
            .collect();
        let sites: Vec<_> = selected
            .iter()
            .filter_map(|e| e.capture_site_id.as_ref())
            .map(|id| g.sites[id.as_str()])
            .collect();
        // One traversal for all sites preserves completion order across repeats,
        // alternatives and nested captures. Action order at the same site is IR order.
        if !sites.is_empty() {
            // name を 1 回だけ使う（Declare / Use が 1 件）なら複製せず移動する。
            let name_uses = if effect.mode == ScopeEffectMode::SameRuleText {
                usize::MAX
            } else {
                selected
                    .iter()
                    .filter(|e| {
                        e.capture_site_id.is_some()
                            && matches!(
                                e.action,
                                ScopeEffectEventsAction::Declare | ScopeEffectEventsAction::Use
                            )
                    })
                    .count()
            };
            let name_expr = if name_uses == 1 {
                "name"
            } else {
                "name:name.clone()"
            };
            // D-029: 空の記号名は記録しない。同一規則の値の照合では空も値なので比べる（D-156）。
            let skip_empty = if effect.mode == ScopeEffectMode::SameRuleText {
                ""
            } else {
                "if name.is_empty() {continue;}"
            };
            writeln!(s, "let mut scope_sites=self.take_scope();self.scope_captures({events},&{sites:?},&mut scope_sites);for &(site,span) in &scope_sites {{ let name=self.text(span);{skip_empty}let offset_cp=self.cp(span[0]);let len_cp=self.cp(span[1])-offset_cp;").unwrap();
            for event in selected.iter().filter(|e| e.capture_site_id.is_some()) {
                let site = g.sites[event.capture_site_id.as_ref().unwrap().as_str()];
                if effect.mode != ScopeEffectMode::SameRuleText {
                    writeln!(s, "if site=={site} {{").unwrap();
                }
                if effect.mode == ScopeEffectMode::SameRuleText {
                    if event.action == ScopeEffectEventsAction::Use {
                        let targets: Vec<_> =
                            g.ir.semantics
                                .captures
                                .iter()
                                .filter(|c| {
                                    c.rule_id == effect.rule_id
                                        && Some(c.name.as_str()) == event.name.as_deref()
                                })
                                .map(|c| g.sites[c.site_id.as_str()])
                                .chain(
                                    effect
                                        .events
                                        .iter()
                                        .filter(|e| {
                                            e.action == ScopeEffectEventsAction::Declare
                                                && e.name == event.name
                                        })
                                        .filter_map(|e| e.capture_site_id.as_ref())
                                        .map(|id| g.sites[id.as_str()]),
                                )
                                .collect();
                        writeln!(s, "if site=={site} {{let mut targets=self.take_scope();self.scope_captures({events},&{targets:?},&mut targets);if let Some((_,target))=targets.first() {{let expected=self.text(*target);if expected!=name {{self.effect(ScanEffect::Diagnostic{{message:format!(\"back-reference mismatch: expected '{{expected}}' but got '{{name}}'\"),offset_cp,len_cp,severity:Severity::Error}});}}}}self.give_scope(targets);}}").unwrap();
                    }
                } else {
                    match event.action {
                        ScopeEffectEventsAction::Declare => writeln!(s,"self.effect_at(ScanEffect::Declare{{{name_expr},offset_cp}},{mode:?},offset_cp,len_cp);").unwrap(),
                        ScopeEffectEventsAction::Use => writeln!(s,"self.effect_at(ScanEffect::Use{{{name_expr},offset_cp,len_cp}},{mode:?},offset_cp,len_cp);").unwrap(),
                        _ => {}
                    }
                }
                if effect.mode != ScopeEffectMode::SameRuleText {
                    s.push_str("}\n");
                }
            }
            if name_uses == 1 {
                s.push_str("let _=(offset_cp,len_cp); }\nself.give_scope(scope_sites);\n");
            } else {
                s.push_str("let _=(&name,offset_cp,len_cp); }\nself.give_scope(scope_sites);\n");
            }
        }
        for event in selected.iter().filter(|e| e.capture_site_id.is_none()) {
            let action = match event.action {
                ScopeEffectEventsAction::Enter => "ScanEffect::Enter".to_owned(),
                ScopeEffectEventsAction::Leave => "ScanEffect::Leave".to_owned(),
                ScopeEffectEventsAction::Clear => "ScanEffect::Clear".to_owned(),
                ScopeEffectEventsAction::Declare => format!("ScanEffect::Declare{{name:{:?}.into(),offset_cp:self.cp({state}.consumed)}}",event.name.as_deref().unwrap_or("")),
                ScopeEffectEventsAction::Use => format!("ScanEffect::Use{{name:{:?}.into(),offset_cp:self.cp({state}.consumed),len_cp:0}}",event.name.as_deref().unwrap_or("")),
            };
            // D-029: enter / leave / clear は scope を持つ規則名を伴う。
            match (event.action, event.name.as_deref()) {
                (
                    ScopeEffectEventsAction::Enter
                    | ScopeEffectEventsAction::Leave
                    | ScopeEffectEventsAction::Clear,
                    Some(name),
                ) => writeln!(
                    s,
                    "self.effect_scope_at({action},{mode:?},self.cp({state}.consumed),0,{name:?});"
                )
                .unwrap(),
                _ => writeln!(
                    s,
                    "self.effect_at({action},{mode:?},self.cp({state}.consumed),0);"
                )
                .unwrap(),
            }
        }
    }
    s
}

// 失敗位置と効果が静的に確定する literal Choice を分岐する。
// 複合候補は診断を失わない保守経路。共通接頭辞は full fallback。
/// 候補が先頭文字で外れないことの条件（`p0` は選択の入口の code point、入力の終わりは -1）。
/// 外さない候補は `None`。`JavaEmitter.usesFirstFilter` と同じ条件で、mayStart が確かで、
/// trivia を含み、空で一致せず、各範囲が 256 文字以下のときだけ外す。
fn first_filter(g: &Generator<'_>, id: &ExprId) -> Option<String> {
    let start = &g
        .ir
        .analysis
        .expressions
        .iter()
        .find(|a| a.expr_id == *id)?
        .may_start;
    if start.certainty == MayStartCertainty::Unknown
        || !start.includes_trivia
        || start.zero_consume_condition != MayStartZeroConsumeCondition::Never
        || start.ranges.iter().any(|r| r.end - r.start > 256)
    {
        return None;
    }
    let mut points: Vec<String> = start
        .ranges
        .iter()
        .map(|r| {
            if r.start == r.end {
                r.start.to_string()
            } else {
                format!("{}..={}", r.start, r.end)
            }
        })
        .collect();
    if start.eof {
        points.push("-1".to_owned());
    }
    Some(if points.is_empty() {
        "false".to_owned()
    } else {
        format!("matches!(p0,{})", points.join("|"))
    })
}

/// D-162: `@predictiveChoice` の最初の段（Classic の `PredictiveChoiceInterface` の fast path）。
/// 外れない候補だけを宣言順に試し、成功すればそれを採る。外す候補が無い選択では何も出さない
/// （後の通常の段がそのまま全候補を試す）。fallback の無い plan では、この段の全滅で選択が失敗する。
fn predictive_first_pass(
    g: &Generator<'_>,
    expr: &Expr,
    order: &[ExprId],
    mode: bool,
    plan: Option<&ChoicePlan>,
    raising: bool,
) -> String {
    let filters: Vec<Option<String>> = order.iter().map(|id| first_filter(g, id)).collect();
    if filters.iter().all(Option::is_none) {
        return String::new();
    }
    let fallback = plan.is_none_or(|p| p.fallback == ChoicePlanFallback::FullChoice);
    let lookaheads = crate::emit::returned_lookaheads(g.ir, &expr.id);
    let alternatives = match &expr.node {
        ExprNode::Choice { alternatives, .. } => alternatives,
        _ => unreachable!("predictive first pass on a choice"),
    };
    let mut s = format!("{{#[allow(unused_variables)] let p0=self.input.cp_at(out.state.begin().position::<{mode}>()).map_or(-1i64,|(c,_)|i64::from(u32::from(c)));\n");
    for (index, filter) in filters.iter().enumerate() {
        let returned = lookaheads.as_ref().map_or(String::new(), |lengths| {
            let at = alternatives
                .iter()
                .position(|a| *a == order[index])
                .expect("choice alternative");
            match lengths[at] {
                Some(n) => format!("self.returned=Some({n});"),
                None => "self.returned=None;".to_owned(),
            }
        });
        let raise = if raising {
            "if !child.ok && self.raised.is_some() {self.restore(mark);out.ok=false;out.diag=diagnostic;break 'choice out;}"
        } else {
            ""
        };
        let body = format!(
            "self.restore(mark);let mut child={};diagnostic=self.diag_join(diagnostic,child.diag);{raise}if child.ok {{{returned}child.state=out.state.commit(child.state);child.diag=diagnostic;break 'choice child;}}",
            g.call(&order[index], mode, "out.state.begin()")
        );
        match filter {
            Some(condition) => writeln!(s, "if {condition} {{{body}}}").unwrap(),
            None => writeln!(s, "{body}").unwrap(),
        }
    }
    if !fallback {
        s.push_str("self.restore(mark);out.ok=false;out.diag=diagnostic;break 'choice out;\n");
    }
    s.push_str("}\n");
    s
}

fn predict_literals(g: &Generator<'_>, order: &[ExprId], mode: bool, exclusive: bool) -> String {
    let mut literals = Vec::new();
    let mut firsts = std::collections::BTreeSet::new();
    for id in order {
        let expr = &g.ir.semantics.expressions[g.expr[id.as_str()]];
        let ExprNode::Literal {
            value,
            case_sensitive: true,
            ..
        } = &expr.node
        else {
            return String::new();
        };
        let Some(first) = value.chars().next() else {
            return String::new();
        };
        if !firsts.insert(first) {
            return String::new();
        }
        if g.ir
            .semantics
            .trivia
            .insertion_plan
            .iter()
            .any(|p| p.boundary.owner_expr_id == *id)
        {
            return String::new();
        }
        let label =
            g.ir.semantics
                .diagnostics
                .expected_display
                .iter()
                .find(|d| d.expr_id == expr.id)
                .map(|d| d.rust.as_str())
                .or(expr.diagnostic_label.as_deref())
                .unwrap_or(value);
        literals.push((id, first, label));
    }
    let mut s=format!("if !out.state.invert {{let predicted=match self.input.cp_at(out.state.begin().position::<{mode}>()).map(|(c,_)|c) {{\n");
    for (i, (_, c, _)) in literals.iter().enumerate() {
        writeln!(s, "Some({c:?})=>{i}usize,").unwrap();
    }
    s.push_str("_=>usize::MAX,};let candidate=match predicted {\n");
    for (i, (id, _, _)) in literals.iter().enumerate() {
        writeln!(s, "{i}=>Some({}),", g.call(id, mode, "out.state.begin()")).unwrap();
    }
    s.push_str("_=>None,};\n");
    if exclusive {
        // 候補はすべて 1 文字の case-sensitive literal で先頭文字が互いに素（front の
        // `exclusiveCandidates`）。予測が外れた＝この位置の文字はどの候補の先頭でもない
        // ので、元順で全候補を試しても入口で失敗して選択全体が失敗する。fast mode
        // （D-023、`Session::<false>`）は display も主診断 DAG も記録しないため、その
        // 走行が残す観測は無く、失敗そのものだけが結果に効く。だから候補を 1 つも
        // 呼ばずに同じ失敗を返せる。診断モードは従来どおり元順で全候補を走らせる
        // （観測は構成上 byte 一致）。`options.predict` で参照経路へ戻せる。
        s.push_str("if !DIAG && self.options.predict && predicted==usize::MAX {self.restore(mark);out.ok=false;out.diag=diagnostic;break 'choice out;}\n");
    }
    s.push_str("if let Some(mut child)=candidate {if child.ok {\n");
    for (i, (_, _, label)) in literals.iter().enumerate() {
        writeln!(s,"if predicted>{i} {{let d=self.diag_fail(out.state.begin().position::<{mode}>(),{label:?});diagnostic=self.diag_join(diagnostic,d);}}").unwrap();
    }
    s.push_str("child.state=out.state.commit(child.state);child.diag=self.diag_join(diagnostic,child.diag);break 'choice child;}}self.restore(mark); }\n");
    s
}

/// #164: custom ADAPTER のある文法で、AST field の site を持つ式か。
/// Classic は field の値に入力由来の source を要求し、投影・生成 source なら capture の時点で失敗する。
pub(crate) fn noninput_guard(g: &Generator<'_>, expr: &Expr) -> bool {
    // nested の capture（#172）は区切りを値に入れないので、capture 全体ではなく値の葉ごとに検査する
    // （`expressions.rs` の値の境界、Java の `Session.capture` / `nest` と同じ）。
    expr.capture_site_ids.iter().any(|site| {
        let capture = &g.ir.semantics.captures[g.sites[site.as_str()]];
        !capture.skip && !capture.value_type.is_nested()
    }) && crate::emit::custom_adapters(g.ir)
}

pub(crate) fn capture_events(g: &Generator<'_>, expr: &Expr, state: &str, out: &str) -> String {
    capture_events_of(g, expr, state, out, None)
}

/// `nested` が `Some(b)` なら、値の形が nested（#172）かどうかが `b` の site だけを記録する。
/// 反復・省略の flat な capture は反復ごとの出現、nested な capture は式全体で 1 出現になる。
pub(crate) fn capture_events_of(
    g: &Generator<'_>,
    expr: &Expr,
    state: &str,
    out: &str,
    nested: Option<bool>,
) -> String {
    let mut s = String::new();
    for site in &expr.capture_site_ids {
        let index = g.sites[site.as_str()];
        let capture = &g.ir.semantics.captures[index];
        // `@skip` 規則の site は公開しない。scope 効果が読むものだけ event に残す（D-156）。
        if capture.skip && !g.ir.semantics.scope_site(site)
            || nested.is_some_and(|b| capture.value_type.is_nested() != b)
        {
            continue;
        }
        let token_extent = match &expr.node {
            ExprNode::Optional { child } | ExprNode::Repeat { child, .. } => direct_token(g, child),
            _ => false,
        };
        let span = match capture.span_rule {
            CaptureSpanRule::MatchedExtent => "[state.matched,out.state.matched]",
            CaptureSpanRule::SelectedChildExtent => {
                "self.selected_extent(out.events,[state.consumed,out.state.consumed])"
            }
            _ => "[state.consumed,out.state.consumed]",
        };
        writeln!(
            s,
            "out.events=self.event(Event::Capture {{site:{index},span:{span},child:out.events,token_extent:{token_extent}}});"
        )
        .unwrap();
    }
    s.replace("out.", &format!("{out}."))
        .replace("[state.", &format!("[{state}."))
}

/// D-078: 意味値を持たない選択候補が採用されたときの値。一致範囲の字句 1 つ（空の一致でも）。
pub(crate) const TEXT_ALTERNATIVE_VALUES: &str = "out.events=self.event(Event::Values{span:[state.consumed,out.state.consumed],child:out.events,wrap:false,text:true});\n";

/// D-078: 意味値を持つ選択の、意味値を持たない候補の index。旧実装は mixed な選択の
/// text だけの候補に `#semantic:text` を束縛し、その字句を意味値にした
/// （`CaptureBindingPlan.markSemanticValues`）。Rust の `semantic_shape` は text を数えないので、
/// ここで補う。`@skip` 規則への参照も text の候補に数える（D-156）。Java は
/// `JavaEmitter.textAlternatives`（同じ規則）。
pub(crate) fn text_alternatives(g: &Generator<'_>) -> std::collections::BTreeSet<usize> {
    let mut out = std::collections::BTreeSet::new();
    for expr in &g.ir.semantics.expressions {
        let ExprNode::Choice { alternatives, .. } = &expr.node else {
            continue;
        };
        if semantic_shape_of(g, &expr.id).is_none() {
            continue;
        }
        for alt in alternatives {
            if semantic_shape_of(g, alt).is_none() {
                out.insert(g.expr[alt.as_str()]);
            }
        }
    }
    out
}

/// D-168（#252）: 意味値が 1 つの字句なら一致範囲全体を値にする連接・群。Classic の
/// `CaptureBindingPlan.markSemanticValues` は capture site と、省略・反復・区切り列の項目の本体
/// （BOUNDARY_BINDING）だけに一致範囲の値を作る。site を持たない規則の参照も、規則の本体の一致範囲を
/// 値にする。list の field の内側で選択の候補になった連接（`('x' 'y' | R1) '界'`）は境界でないので、
/// 候補の値（`xy`）だけが残る。項目・本体からは 1 要素の連接と群をたどる。
pub(crate) fn value_boundaries(g: &Generator<'_>) -> std::collections::BTreeSet<usize> {
    let mut roots: Vec<&ExprId> = g.ir.semantics.rules.iter().map(|r| &r.body).collect();
    for expr in &g.ir.semantics.expressions {
        if !expr.capture_site_ids.is_empty() {
            roots.push(&expr.id);
        }
        match &expr.node {
            ExprNode::Optional { child } | ExprNode::Repeat { child, .. } => roots.push(child),
            ExprNode::Separated { element, .. } => roots.push(element),
            ExprNode::Seq { items } if expr.id.as_str().ends_with("/lower/separated/2") => {
                roots.extend(items.get(1))
            }
            _ => {}
        }
    }
    let mut out = std::collections::BTreeSet::new();
    for root in roots {
        let mut id = root;
        loop {
            let index = g.expr[id.as_str()];
            if !out.insert(index) {
                break;
            }
            match &g.ir.semantics.expressions[index].node {
                ExprNode::Seq { items } if items.len() == 1 => id = &items[0],
                ExprNode::Group { child } => id = child,
                _ => break,
            }
        }
    }
    out
}

/// 規則の意味値の個数（規則の添字順）。再帰する規則も含めた全体の最小の固定点（D-155）。
/// 個数は「無し < 1 つ < 省略可 < 列」の順にしか動かないので、規則ごとに高々 3 回で止まる。
pub(crate) fn rule_shapes(g: &Generator<'_>) -> Vec<Option<Cardinality>> {
    let rules = &g.ir.semantics.rules;
    let mut shapes = vec![None; rules.len()];
    loop {
        let next: Vec<_> = rules
            .iter()
            .map(|rule| {
                if rule.skip {
                    None
                } else if rule.mapping_type_id.is_some() {
                    Some(Cardinality::Scalar)
                } else {
                    semantic_shape(g, &rule.body, &shapes)
                }
            })
            .collect();
        if next == shapes {
            return shapes;
        }
        shapes = next;
    }
}
// Text-only syntax supplies one lexeme. Only references that can produce mapped
// values participate in semantic cardinality; delimiters do not become values.
pub(crate) fn semantic_shape_of(g: &Generator<'_>, id: &ExprId) -> Option<Cardinality> {
    semantic_shape(g, id, &g.rule_shapes)
}
fn semantic_shape(
    g: &Generator<'_>,
    id: &ExprId,
    rules: &[Option<Cardinality>],
) -> Option<Cardinality> {
    let expr_node = &g.ir.semantics.expressions[g.expr[id.as_str()]].node;
    match expr_node {
        ExprNode::RuleRef { symbol_id } => rules[g.rules[symbol_id.as_str()]],
        ExprNode::Seq { items } => {
            let values: Vec<_> = items
                .iter()
                .filter_map(|id| semantic_shape(g, id, rules))
                .collect();
            match values.as_slice() {
                [] => None,
                [one] => Some(*one),
                _ => Some(Cardinality::List),
            }
        }
        ExprNode::Choice { .. } | ExprNode::Catch { .. } => match expr_node {
            ExprNode::Choice { alternatives, .. } => alternatives.iter().collect::<Vec<_>>(),
            ExprNode::Catch {
                child, alternative, ..
            } => vec![child, alternative],
            _ => unreachable!(),
        }
        .into_iter()
        .filter_map(|id| semantic_shape(g, id, rules))
        .reduce(|a, b| {
            if a == Cardinality::List || b == Cardinality::List {
                Cardinality::List
            } else if a == Cardinality::Optional || b == Cardinality::Optional {
                Cardinality::Optional
            } else {
                Cardinality::Scalar
            }
        }),
        ExprNode::Group { child }
        | ExprNode::OwnedCapture { child, .. }
        | ExprNode::CaptureScope { child }
        | ExprNode::Commit { child, .. }
        | ExprNode::Label { child, .. } => semantic_shape(g, child, rules),
        ExprNode::Optional { child } => semantic_shape(g, child, rules).map(|n| {
            if n == Cardinality::List {
                n
            } else {
                Cardinality::Optional
            }
        }),
        ExprNode::Repeat { child, .. } | ExprNode::Separated { element: child, .. } => {
            semantic_shape(g, child, rules).map(|_| Cardinality::List)
        }
        _ => None,
    }
}

fn direct_token(g: &Generator<'_>, id: &ExprId) -> bool {
    direct_token_inner(g, id, false)
}
fn direct_token_inner(g: &Generator<'_>, id: &ExprId, grouped: bool) -> bool {
    match &g.ir.semantics.expressions[g.expr[id.as_str()]].node {
        ExprNode::Seq { items } if items.len() == 1 => direct_token_inner(g, &items[0], grouped),
        ExprNode::Group { child } if !grouped => direct_token_inner(g, child, true),
        ExprNode::Choice { alternatives, .. } => alternatives
            .iter()
            .all(|id| direct_token_inner(g, id, grouped)),
        ExprNode::Literal { .. } | ExprNode::TokenRef { .. } | ExprNode::Any {} => true,
        _ => false,
    }
}

/// D-164（#248）: owned capture の子が消費せずに成功したとき、値を先読みした原文（matched の範囲）に
/// するか。Classic は子が返した結果の root の原文を値にする（`docs/owned-capture-replay.md`）。結果の
/// root が正の LOOKAHEAD token になるのは、CAPTURE の引数そのもの・括弧なしの choice の候補・本体が
/// 括弧なしの choice の規則の参照をたどって LOOKAHEAD token に届くときだけ。連接（規則本体の単一要素を
/// 含む）・明示の群・Optional・反復・回復・`@f`・LABEL・CATCH・入れ子の CAPTURE は consumed の原文を
/// 返すので、先読みした原文は値に入らない（EMPTY・UNTIL の先読みも入らない）。choice は採った候補を
/// 静的に区別しないので、どれか 1 つの候補が届けば先読みの原文にする。Java の
/// `JavaEmitter.ownedResultSpan` と同じ判定。
pub(crate) fn owned_result_span(g: &Generator<'_>, child: &ExprId) -> bool {
    fn walk(
        g: &Generator<'_>,
        id: &ExprId,
        top: bool,
        seen: &mut std::collections::BTreeSet<usize>,
    ) -> bool {
        let expr = &g.ir.semantics.expressions[g.expr[id.as_str()]];
        if !expr.capture_site_ids.is_empty() {
            return false;
        }
        match &expr.node {
            ExprNode::Seq { items } if top && items.len() == 1 => walk(g, &items[0], false, seen),
            ExprNode::Choice { alternatives, .. } => alternatives
                .iter()
                .any(|alternative| walk(g, alternative, false, seen)),
            ExprNode::TokenRef { symbol_id } => {
                g.tokens.get(symbol_id.as_str()).is_some_and(|&token| {
                    matches!(
                        g.ir.semantics.tokens[token].spec,
                        TokenSpec::Lookahead { .. }
                    )
                })
            }
            ExprNode::RuleRef { symbol_id } => {
                if g.ir
                    .semantics
                    .recovery
                    .iter()
                    .any(|r| r.application_sites.contains(id))
                {
                    return false;
                }
                let body = &g.ir.semantics.rules[g.rules[symbol_id.as_str()]].body;
                let index = g.expr[body.as_str()];
                matches!(
                    g.ir.semantics.expressions[index].node,
                    ExprNode::Choice { .. }
                ) && seen.insert(index)
                    && walk(g, body, false, seen)
            }
            _ => false,
        }
    }
    walk(g, child, true, &mut std::collections::BTreeSet::new())
}
