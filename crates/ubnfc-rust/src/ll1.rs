//! front の認識表を、状態ごとの関数へ開く。一括走査の根に着いたら、既存の走査関数を呼ぶ。
use crate::emit::Generator;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use ubnfc_front::ir::*;

pub(crate) fn targets(op: &Ll1Operation) -> Vec<u64> {
    match op {
        Ll1Operation::Repeat {
            min: 0,
            max: Some(0),
            ..
        } => vec![],
        Ll1Operation::Sequence { targets } => targets.clone(),
        Ll1Operation::Choice { transitions } => transitions.iter().map(|t| t.target).collect(),
        Ll1Operation::Optional { target }
        | Ll1Operation::Repeat { target, .. }
        | Ll1Operation::Call { target } => vec![*target],
        _ => vec![],
    }
}

/// memo の容量制限を変えないよう、memo 対象を含む閉包は実行しない。
pub(crate) fn roots(g: &Generator<'_>) -> BTreeMap<usize, usize> {
    // 現実装は Session が事象を全く記録しない文法に限定する。
    // 効果を持つ別規則の capture が子孫の事象を読む場合も保守的に除外する。
    if !g.ll1_proven
        || !g.ir.semantics.scope.effects.is_empty()
        || !g.ir.semantics.recovery.is_empty()
    {
        return BTreeMap::new();
    }
    let table = &g.ir.plan.ll1;
    table
        .iter()
        .enumerate()
        .filter(|(_, s)| s.root)
        .filter_map(|(root, state)| {
            let mut seen = BTreeSet::new();
            let mut pending = vec![root];
            while let Some(i) = pending.pop() {
                if !seen.insert(i) {
                    continue;
                }
                let state = table.get(i)?;
                let &expr = g.expr.get(state.expr_id.as_str())?;
                if crate::expressions::memoized(g, expr) {
                    return None;
                }
                // 空 literal は常に失敗する（#190）。byte 列の照合は空一致を成功にするので使わない。
                if matches!(&state.operation, Ll1Operation::Literal { value, .. } if value.is_empty())
                {
                    return None;
                }
                pending.extend(targets(&state.operation).into_iter().map(|n| n as usize));
            }
            // 単発の葉を関数にしても機構の回数は減らない。一括走査の根は走査関数だけで済む。
            if scanned(g, root)
                || seen.len() < 3
                || !seen.iter().any(|&i| {
                    matches!(
                        table[i].operation,
                        Ll1Operation::Choice { .. } | Ll1Operation::Repeat { .. }
                    )
                })
            {
                return None;
            }
            Some((g.expr[state.expr_id.as_str()], root))
        })
        .collect()
}

/// 走査関数で済む状態か。その先の状態には関数を作らない。
pub(crate) fn scanned(g: &Generator<'_>, state: usize) -> bool {
    let id = g.ir.plan.ll1[state].expr_id.as_str();
    g.scans.roots.contains(&g.expr[id])
}

/// 根から、関数を作る状態（走査関数へ渡す状態を含む）。
pub(crate) fn region(g: &Generator<'_>, roots: impl IntoIterator<Item = usize>) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut pending: Vec<_> = roots.into_iter().collect();
    while let Some(i) = pending.pop() {
        if seen.insert(i) && !scanned(g, i) {
            pending.extend(
                targets(&g.ir.plan.ll1[i].operation)
                    .into_iter()
                    .map(|n| n as usize),
            );
        }
    }
    seen
}

/// 1 つの規則の中で重なる関数の段数。式は木なので、Call をまたがなければ閉路は無い。
fn height(g: &Generator<'_>, i: usize) -> usize {
    let op = &g.ir.plan.ll1[i].operation;
    if scanned(g, i) || matches!(op, Ll1Operation::Call { .. }) {
        return 1;
    }
    1 + targets(op)
        .into_iter()
        .map(|n| height(g, n as usize))
        .max()
        .unwrap_or(0)
}

/// 生成した関数が使う native stack を一定に保つ。呼出しは 32 段まで、関数の段数の合計は約 256 まで。
pub(crate) fn call_limit(g: &Generator<'_>, root: usize) -> usize {
    let tallest = region(g, [root])
        .into_iter()
        .map(|i| height(g, i))
        .max()
        .unwrap_or(1);
    (256 / tallest).clamp(1, 32)
}

/// 残りの段数 `d` を受け取る状態（規則の呼出しに届くもの）。
pub(crate) fn calls(g: &Generator<'_>, region: &BTreeSet<usize>) -> BTreeSet<usize> {
    let mut result = BTreeSet::new();
    loop {
        let size = result.len();
        for &i in region {
            let op = &g.ir.plan.ll1[i].operation;
            if !scanned(g, i)
                && (matches!(op, Ll1Operation::Call { .. })
                    || targets(op).iter().any(|&n| result.contains(&(n as usize))))
            {
                result.insert(i);
            }
        }
        if result.len() == size {
            return result;
        }
    }
}

pub(crate) fn generate(g: &Generator<'_>) -> &'static str {
    if g.ll1_roots.is_empty() {
        ""
    } else {
        include_str!("../templates/ll1.rs")
    }
}

pub(crate) fn fast_path(g: &Generator<'_>, i: usize, mode: bool) -> Option<String> {
    if mode {
        return None;
    }
    let root = *g.ll1_roots.get(&i)?;
    let reset = if sets_false(g, i, &mut BTreeSet::new()) {
        "next.reset=false;"
    } else {
        ""
    };
    let budget = if calls(g, &region(g, [root])).contains(&root) {
        format!(
            ",self.options.max_depth.saturating_sub(self.depth).min({})",
            call_limit(g, root)
        )
    } else {
        String::new()
    };
    Some(format!("if self.options.ll1 && !DIAG && state.consumed>=self.ll1_resume && self.can_replay(0) && !self.options.wants_ast() && !self.options.lexical && !self.options.occurrences && !state.invert && state.matched==state.consumed {{\nlet end=self.l{i}(state.consumed{budget});\nif let Some(end)=self.ll1_end(state.consumed,end) {{let mut next=state;{reset}if end>state.consumed {{next.advance::<false>(end-state.consumed);}}return Step::yes(next);}}\n}}\n"))
}

pub(crate) fn pattern(rs: &[CharRange]) -> String {
    rs.iter()
        .map(|r| match (r.start as u32, r.end as u32) {
            (lo, hi) if lo == hi => format!("{lo}"),
            (lo, hi) => format!("{lo}..={hi}"),
        })
        .collect::<Vec<_>>()
        .join("|")
}

pub(crate) fn ascii(rs: &[CharRange]) -> bool {
    rs.iter().all(|r| (r.end as u32) < 0x80)
}

/// 選択の状態の振り分け。先頭の文字で候補を 1 つに決め、どれにも当たらなければ `fail`。
/// `arm` は候補の状態の番号から、その候補を評価する式を作る（#305 の直接の構築も使う）。
pub(crate) fn dispatch(
    transitions: &[Ll1Transition],
    arm: impl Fn(u64) -> String,
    fail: &str,
) -> String {
    // 候補の先頭が ASCII だけなら byte で分かれる。非 ASCII の先頭 byte は 0x80 以上。
    let bytes = transitions.iter().all(|t| ascii(&t.ranges));
    let mut body = String::from(if bytes {
        "match self.text.as_bytes().get(p).copied() {\n"
    } else {
        "match self.input.cp_at(p).map(|(c,_)|c as u32) {\n"
    });
    for t in transitions.iter().filter(|t| !t.ranges.is_empty()) {
        writeln!(body, "Some({})=>{},", pattern(&t.ranges), arm(t.target)).unwrap();
    }
    writeln!(body, "_=>{fail},").unwrap();
    body.push('}');
    body
}

/// 状態ごとの関数。名前は式の番号で、`l{i}` は式 `i` を位置 `p` から認識した終わりの位置を返す。
///
/// Session は読むだけで、途中の結果を残さない。規則の入口は Call の行き先の関数、出口はその戻り値。
pub(crate) fn functions(g: &Generator<'_>) -> String {
    let members = region(g, g.ll1_roots.values().copied());
    let calls = calls(g, &members);
    let table = &g.ir.plan.ll1;
    let expr = |i: usize| g.expr[table[i].expr_id.as_str()];
    let call = |target: u64, budget: &str| {
        let i = target as usize;
        if calls.contains(&i) {
            format!("self.l{}(p,{budget})", expr(i))
        } else {
            format!("self.l{}(p)", expr(i))
        }
    };
    let bodies: BTreeMap<usize, &str> =
        g.ir.semantics
            .rules
            .iter()
            .map(|r| (g.expr[r.body.as_str()], r.symbol_id.as_str()))
            .collect();
    let mut s = String::new();
    // 表の並びに依らず、式の順に出す。
    let mut ordered: Vec<_> = members.iter().copied().collect();
    ordered.sort_by_key(|&i| expr(i));
    for i in ordered {
        let mut body = String::new();
        if scanned(g, i) {
            write!(
                body,
                "match self.s{}(p) {{Some(n)=>p+n,None=>LL1_FAIL}}",
                expr(i)
            )
            .unwrap();
        } else {
            match &table[i].operation {
                Ll1Operation::Sequence { targets } => {
                    let (last, rest) = match targets.split_last() {
                        Some((last, rest)) => (call(*last, "d"), rest),
                        None => ("p".into(), &[][..]),
                    };
                    for &target in rest {
                        writeln!(
                            body,
                            "let p={};if p>=LL1_BAIL {{return p;}}",
                            call(target, "d")
                        )
                        .unwrap();
                    }
                    body.push_str(&last);
                }
                Ll1Operation::Empty {} => body.push('p'),
                Ll1Operation::Choice { transitions } => {
                    body.push_str(&dispatch(transitions, |t| call(t, "d"), "LL1_FAIL"))
                }
                Ll1Operation::Optional { target } => write!(
                    body,
                    "let end={};if end==LL1_FAIL {{p}} else {{end}}",
                    call(*target, "d")
                )
                .unwrap(),
                Ll1Operation::Repeat {
                    max: Some(0), min, ..
                } => body.push_str(if *min == 0 { "p" } else { "let _=p;LL1_FAIL" }),
                Ll1Operation::Repeat { target, min, max } => {
                    let counted = *min > 0 || max.is_some();
                    body.push_str("let mut p=p;\n");
                    if counted {
                        body.push_str("let mut count=0u64;\n");
                    }
                    body.push_str("loop {\n");
                    if let Some(max) = max {
                        writeln!(body, "if count=={max} {{break;}}").unwrap();
                    }
                    writeln!(body, "let end={};", call(*target, "d")).unwrap();
                    body.push_str("if end>=LL1_BAIL {if end==LL1_FAIL {break;}return end;}\nif end==p {return LL1_BAIL|p;}\np=end;\n");
                    if counted {
                        body.push_str("count+=1;\n");
                    }
                    body.push_str("}\n");
                    if *min > 0 {
                        write!(body, "if count<{min} {{LL1_FAIL}} else {{p}}").unwrap();
                    } else {
                        body.push('p');
                    }
                }
                Ll1Operation::Call { target } => write!(
                    body,
                    "if d==0 {{LL1_BAIL|p}} else {{{}}}",
                    call(*target, "d-1")
                )
                .unwrap(),
                Ll1Operation::Literal {
                    value,
                    word_boundary,
                } => {
                    // p は常に文字境界なので、byte 列の比較だけで足りる。
                    let test = match value.as_bytes() {
                        [byte] => format!("self.text.as_bytes().get(p)==Some(&{byte})"),
                        _ => format!("self.text.as_bytes().get(p..).is_some_and(|t|t.starts_with({value:?}.as_bytes()))"),
                    };
                    let boundary = if *word_boundary {
                        format!(" && !self.input.identifier_byte_at(p+{})", value.len())
                    } else {
                        String::new()
                    };
                    write!(
                        body,
                        "if {test}{boundary} {{p+{}}} else {{LL1_FAIL}}",
                        value.len()
                    )
                    .unwrap();
                }
                Ll1Operation::Class { ranges } if ranges.is_empty() => {
                    body.push_str("let _=p;LL1_FAIL")
                }
                Ll1Operation::Class { ranges } if ascii(ranges) => write!(
                    body,
                    "match self.text.as_bytes().get(p) {{Some({})=>p+1,_=>LL1_FAIL}}",
                    pattern(ranges)
                )
                .unwrap(),
                Ll1Operation::Class { ranges } => write!(
                    body,
                    "match self.input.cp_at(p) {{Some((c,n)) if matches!(c as u32,{})=>p+n,_=>LL1_FAIL}}",
                    pattern(ranges)
                )
                .unwrap(),
                Ll1Operation::Eof {} => {
                    body.push_str("if p==self.text.len() {p} else {LL1_FAIL}")
                }
            }
        }
        if let Some(rule) = bodies.get(&expr(i)) {
            writeln!(s, "/// LL(1): 規則 `{rule}` の入口。").unwrap();
        }
        let budget = if calls.contains(&i) { ",d:usize" } else { "" };
        writeln!(
            s,
            "fn l{}(&self,p:usize{budget})->usize {{\n{body}\n}}",
            expr(i)
        )
        .unwrap();
    }
    s
}

/// consumed と matched が等しい閉領域では途中の flag は位置に作用しないが、
/// Delegate（Group / RuleRef）の出口 flag は後続の lookahead に渡るので再現する。
pub(crate) fn sets_false(g: &Generator<'_>, i: usize, seen: &mut BTreeSet<usize>) -> bool {
    if !seen.insert(i) {
        return false;
    }
    let e = &g.ir.semantics.expressions[i];
    if matches!(
        e.node,
        ExprNode::Repeat {
            min: 0,
            max: Some(0),
            ..
        }
    ) {
        return false;
    }
    if e.execution.entry_flag == ExecutionEntryFlag::SetFalse {
        return true;
    }
    match &e.node {
        ExprNode::Group { child } => sets_false(g, g.expr[child.as_str()], seen),
        ExprNode::RuleRef { symbol_id } => sets_false(
            g,
            g.expr[g.ir.semantics.rules[g.rules[symbol_id.as_str()]]
                .body
                .as_str()],
            seen,
        ),
        _ => false,
    }
}

/// 式 ID で照合し、保守的な部分表・配列の並べ替えも受け付ける。
/// lowering の履歴を省いても、実行する式と命令が同じなら証明は失われない。
/// 意味論を加工した IR では古い計画が残り得る。不一致の表は IR 自体を拒否せず、
/// 生成・実行を無効にして参照経路へ戻す。既存の意味論の検証と診断を優先する。
pub(crate) fn validate(ir: &GrammarIr) -> Result<(), crate::EmitError> {
    if ir.plan.ll1.is_empty() {
        return Ok(());
    }
    let invalid = || {
        crate::EmitError::InvalidIr(
            "LL(1) 表の命令または参照先が意味論からの証明と一致しません".into(),
        )
    };
    let (_, fresh) = ubnfc_front::analysis::analyze(&ir.semantics)
        .map_err(|e| crate::EmitError::InvalidIr(format!("LL(1) 表の再検証: {e:?}")))?;
    let by_expr: BTreeMap<_, _> = fresh
        .ll1
        .iter()
        .enumerate()
        .map(|(i, s)| (&s.expr_id, i as u64))
        .collect();
    let mut seen = BTreeSet::new();
    let mut mapping = Vec::new();
    for state in &ir.plan.ll1 {
        if !seen.insert(&state.expr_id) {
            return Err(invalid());
        }
        mapping.push(*by_expr.get(&state.expr_id).ok_or_else(invalid)?);
    }
    for (i, state) in ir.plan.ll1.iter().enumerate() {
        let mut op = state.operation.clone();
        let remap = |target: &mut u64| -> Result<(), crate::EmitError> {
            let index = usize::try_from(*target).map_err(|_| invalid())?;
            *target = *mapping.get(index).ok_or_else(invalid)?;
            Ok(())
        };
        match &mut op {
            Ll1Operation::Sequence { targets } => {
                for target in targets {
                    remap(target)?;
                }
            }
            Ll1Operation::Choice { transitions } => {
                for row in transitions {
                    remap(&mut row.target)?;
                }
            }
            Ll1Operation::Optional { target }
            | Ll1Operation::Repeat { target, .. }
            | Ll1Operation::Call { target } => remap(target)?,
            _ => {}
        }
        if op != fresh.ll1[mapping[i] as usize].operation {
            return Err(invalid());
        }
    }
    Ok(())
}
