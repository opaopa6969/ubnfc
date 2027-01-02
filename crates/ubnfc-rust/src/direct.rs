//! #305: LL(1) の閉領域では、event を経ずに typed AST の arena を直接組む。
//!
//! typed AST は、解析の間に event を記録し、解析の後に `build_values`（mapping.rs）で event の木を
//! たどって組んでいた。入口の規則の本体が LL(1) の根（ll1.rs）なら、解析の全体が状態ごとの関数で
//! 決まるので、その関数に値の組み立てを足した関数で、解析しながら arena へ直接積む。
//!
//! 作る木は、event の経路と節点の並び・slot・span まで同じにする。そのため、生成する関数は
//! `build_values` が event の木に対してすることを、式ごとに静的に開いたものになっている。
//!
//! - `t{x}(p,d,vr)`: 式 `x` の event の値（`build_values_into` が積む値）を `dv` に積み、終わりの位置と
//!   「値の event（`Values`）を含むか」（`has_value_group`）を返す。`vr` は値の領域（`value_region`）の
//!   中か。capture は値を素通しする。
//! - `c{x}(p,d,f)`: 写像する規則の本体で、capture を持つ式。capture の値を出現の順に `dv` に積み、
//!   field `n` の最後の値の位置を `f[n]` に書く。
//! - `v{k}(p,d,vr)`: 規則 `k` の event（`Event::Rule`）の値（`build_rule`）。
//!
//! 読まれない部分（写像する規則の本体で capture の外、値の領域の中の字句だけの規則）は、認識の関数
//! `l{x}` で読み、値を作らない。event の経路もそこでは何も作らない。
//!
//! 失敗して戻る（省略・反復の中の失敗）ときは、arena と `dv` の長さを戻す。深さの上限・写像の失敗・
//! 空の反復では、何も残さずに従来の経路（event を記録する経路）で解析し直す。写像の失敗の診断は
//! 従来の経路が作る。
//!
//! 対象は、次を満たす入口だけにする（満たさなければ従来の経路のまま）。
//! - 文法: 回復・scope・投影 source・custom ADAPTER・述語・`@nestedCaptures`・候補 snapshot・`@typeof`・
//!   `@skip` で隠した入口・値の範囲を持つ token（引用符つき・Extern・token stream）が無い。
//! - 領域の規則: 写像が無いか、record を作る写像（`construct`。leaf fallback と nested field は除く）。
//! - 領域の式: memo・COMMIT / LABEL・owned capture・因数分解・最長一致の選択が無い。capture は 1 つの式に
//!   1 つで、省略・反復に付かず、capture の中に同じ規則の capture が無い。写像の field の順は、
//!   原文の中の capture の順と同じ（同じ反復の中で別の field の capture が交互に現れない）。
use crate::{
    ast::{nullable, text_type},
    emit::Generator,
    expressions::ValuesEvent,
    ll1,
    tree::{kind_const, Repr},
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use ubnfc_front::ir::*;

#[derive(Default)]
pub(crate) struct Direct {
    /// 直接組む入口。規則の本体の式 → (規則, 根の状態, 写像の入れ子の見積り)。
    entries: BTreeMap<usize, (usize, usize, usize)>,
    /// `t{x}` を作る状態。
    values: BTreeSet<usize>,
    /// `c{x}` を作る状態。
    captures: BTreeSet<usize>,
    /// `v{k}` を作る規則。
    rules: BTreeSet<usize>,
}

/// capture の値の取り方（mapping.rs の `rule_mapping` と同じ区別）。
#[derive(Clone, Copy)]
enum Site {
    /// `text_values` / `text_nodes`: 出現ごとに一致範囲の字句 1 つ。
    Text,
    /// `node_values`。`text`: 中身が字句だけの site（#89）、`empty`: 空の一致も字句にする（D-163）。
    Node { text: bool, empty: bool },
}

/// 写像する規則の field の値の位置（`f` の添字）と取り方。
struct Record<'a> {
    ty: &'a AstType,
    fields: &'a [AstField],
    /// capture site → (field の番号, 取り方)。
    sites: BTreeMap<usize, (usize, Site)>,
}

fn op<'a>(g: &Generator<'a>, i: usize) -> &'a Ll1Operation {
    &g.ir.plan.ll1[i].operation
}

fn expr(g: &Generator<'_>, i: usize) -> usize {
    g.expr[g.ir.plan.ll1[i].expr_id.as_str()]
}

fn recipe<'a>(g: &Generator<'a>, rule: usize) -> Option<&'a Recipe> {
    let id = &g.ir.semantics.rules[rule].symbol_id;
    g.ir.semantics.recipes.iter().find(|r| &r.rule_id == id)
}

/// 写像が record を作る規則なら、その record。
fn record<'a>(g: &Generator<'a>, rule: usize) -> Option<Record<'a>> {
    let recipe = recipe(g, rule)?;
    if recipe.kind != RecipeKind::Construct || recipe.leaf_fallback.is_some() {
        return None;
    }
    let type_id = recipe.result_type_id.as_deref()?;
    let ty = g.ir.semantics.ast_types.iter().find(|t| t.id() == type_id)?;
    let AstType::Record { fields, .. } = ty else {
        return None;
    };
    if recipe.fields.len() != fields.len() {
        return None;
    }
    let mut sites = BTreeMap::new();
    for (n, f) in fields.iter().enumerate() {
        let rf = recipe.fields.iter().find(|r| r.field == f.name)?;
        // 字句の型で null を許す scalar は、mapping.rs でも組めない形（値と slot の型が合わない）。
        if Repr::of(f) == Repr::Nested
            || (text_type(&f.value_type)
                && f.cardinality == Cardinality::Scalar
                && nullable(&f.value_type))
            || rf.cardinality != f.cardinality
            || (text_type(&f.value_type)
                && !matches!(rf.conversion, Conversion::Text | Conversion::Number))
        {
            return None;
        }
        for id in &rf.site_ids {
            let site = *g.sites.get(id.as_str())?;
            let kind = if text_type(&f.value_type)
                || matches!(rf.conversion, Conversion::Text | Conversion::Number)
            {
                Site::Text
            } else {
                let text = crate::mapping::text_only_site(g, site);
                Site::Node {
                    text,
                    empty: text && !crate::mapping::optional_occurrence(g, site),
                }
            };
            // 1 つの site を 2 つの field が読むなら、値を 2 回作る（対象外）。
            if sites.insert(site, (n, kind)).is_some() {
                return None;
            }
        }
    }
    Some(Record { ty, fields, sites })
}

/// event を作る capture site（`capture_events_of` が書くもの）。
fn emitted(g: &Generator<'_>, x: usize) -> Vec<usize> {
    let semantics = &g.ir.semantics;
    semantics.expressions[x]
        .capture_site_ids
        .iter()
        .map(|site| g.sites[site.as_str()])
        .filter(|&site| {
            let capture = &semantics.captures[site];
            !(capture.skip && !semantics.scope_site(&capture.site_id))
        })
        .collect()
}

/// 値を持たない終端の式。認識の関数だけで評価する。
fn terminal(g: &Generator<'_>, x: usize) -> bool {
    matches!(
        g.ir.semantics.expressions[x].node,
        ExprNode::Literal { .. }
            | ExprNode::TokenRef { .. }
            | ExprNode::Eof {}
            | ExprNode::Empty {}
            | ExprNode::Any {}
    )
}

/// 値の event を記録する式（slim な解析で記録されるもの）。
fn wrapper(g: &Generator<'_>, x: usize) -> Option<ValuesEvent> {
    crate::expressions::values_event(g, x).filter(|_| g.demand.keeps(x))
}

/// 文法が対象か（対象外の機能を 1 つも使わない）。
fn supported_grammar(g: &Generator<'_>) -> bool {
    let semantics = &g.ir.semantics;
    g.ll1_proven
        && semantics.recovery.is_empty()
        && semantics.scope.effects.is_empty()
        && semantics.source_projection.is_none()
        && semantics.typeof_constraints.is_empty()
        && semantics.hidden_entries().is_empty()
        && !crate::emit::custom_adapters(g.ir)
        && !crate::emit::name_predicates(g.ir)
        && !crate::emit::semantic_predicates(g.ir)
        && !semantics
            .rules
            .iter()
            .any(crate::emit::ends_at_significant_token)
        && g.nested.is_empty()
        && g.call_depths.is_empty()
        && !crate::demand::spanned(g).into_iter().any(|s| s)
}

/// 選択が、先頭の候補の関数で共有要素を評価する形（factor.rs）か、最長一致か。
fn reordered_choice(g: &Generator<'_>, x: usize) -> bool {
    let expr = &g.ir.semantics.expressions[x];
    let ExprNode::Choice {
        alternatives,
        selection,
        ..
    } = &expr.node
    else {
        return false;
    };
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
    if longest {
        return true;
    }
    let order = plan
        .map(|p| &p.candidate_order)
        .filter(|o| !o.is_empty())
        .unwrap_or(alternatives);
    let (guarded, _) = crate::predict::guarded_alternatives(g, order, false);
    crate::factor::plan(g, order, &guarded).is_some()
}

/// 規則の本体の式の木（規則の参照はたどらない）を先行順に並べ、式ごとに (順番, 外側の反復) を返す。
fn preorder(g: &Generator<'_>, body: usize) -> BTreeMap<usize, (usize, Vec<usize>)> {
    let mut out = BTreeMap::new();
    let mut pending = vec![(body, Vec::new())];
    while let Some((x, repeats)) = pending.pop() {
        let node = &g.ir.semantics.expressions[x].node;
        let mut inner = repeats.clone();
        if matches!(node, ExprNode::Repeat { .. }) {
            inner.push(x);
        }
        out.insert(x, (out.len(), repeats));
        for child in node.children().iter().rev() {
            pending.push((g.expr[child.as_str()], inner.clone()));
        }
    }
    out
}

/// 式の木の高さ（規則の参照はたどらない）。
fn height(g: &Generator<'_>, x: usize) -> usize {
    1 + g.ir.semantics.expressions[x]
        .node
        .children()
        .iter()
        .map(|c| height(g, g.expr[c.as_str()]))
        .max()
        .unwrap_or(0)
}

struct Plan {
    rules: BTreeSet<usize>,
    bound: usize,
}

/// 規則 `rule` の本体（状態 `root`）から直接組めるか。
fn plan(g: &Generator<'_>, rule: usize, root: usize) -> Option<Plan> {
    let semantics = &g.ir.semantics;
    let table = &g.ir.plan.ll1;
    let members = ll1::region(g, [root]);
    let state: BTreeMap<usize, usize> = (0..table.len()).map(|i| (expr(g, i), i)).collect();
    let body_rule: BTreeMap<usize, usize> = semantics
        .rules
        .iter()
        .enumerate()
        .map(|(k, r)| (g.expr[r.body.as_str()], k))
        .collect();
    let mut rules = BTreeSet::from([rule]);
    for &i in &members {
        let x = expr(g, i);
        let e = &semantics.expressions[x];
        if g.owned.contains(&e.id)
            || g.raising.contains(&e.id)
            || crate::expressions::memoized(g, x)
        {
            return None;
        }
        let sites = emitted(g, x);
        if sites.len() > 1 {
            return None;
        }
        for &site in &sites {
            let capture = &semantics.captures[site];
            if capture.span_rule == CaptureSpanRule::SelectedChildExtent
                || capture.value_type.is_nested()
                || matches!(e.node, ExprNode::Optional { .. } | ExprNode::Repeat { .. })
            {
                return None;
            }
        }
        if ll1::scanned(g, i) || terminal(g, x) {
            continue;
        }
        let children: Vec<usize> = e
            .node
            .children()
            .iter()
            .map(|c| state.get(&g.expr[c.as_str()]).copied())
            .collect::<Option<_>>()?;
        let same = |targets: &[u64]| targets.iter().map(|&t| t as usize).eq(children.iter().copied());
        let fits = match (&e.node, op(g, i)) {
            (ExprNode::Seq { .. } | ExprNode::Group { .. }, Ll1Operation::Sequence { targets }) => {
                same(targets)
            }
            (ExprNode::Choice { .. }, Ll1Operation::Choice { transitions }) => {
                !reordered_choice(g, x)
                    && transitions
                        .iter()
                        .all(|t| children.contains(&(t.target as usize)))
            }
            (ExprNode::Optional { .. }, Ll1Operation::Optional { target })
            | (ExprNode::Repeat { .. }, Ll1Operation::Repeat { target, .. }) => same(&[*target]),
            (ExprNode::RuleRef { symbol_id }, Ll1Operation::Call { target }) => {
                let callee = g.rules[symbol_id.as_str()];
                let body = g.expr[semantics.rules[callee].body.as_str()];
                rules.insert(callee);
                state.get(&body) == Some(&(*target as usize))
                    && body_rule.get(&body) == Some(&callee)
            }
            _ => false,
        };
        if !fits {
            return None;
        }
    }
    let mut tallest = 0;
    for &k in &rules {
        let r = &semantics.rules[k];
        if r.skip {
            return None;
        }
        let body = g.expr[r.body.as_str()];
        tallest = tallest.max(height(g, body));
        let record = match recipe(g, k) {
            None => None,
            Some(_) => Some(record(g, k)?),
        };
        // capture の持ち主が領域の状態にあり、capture の中に同じ規則の capture が無いこと。
        let order = preorder(g, body);
        let mut owners = BTreeMap::new();
        for (&x, _) in &order {
            for site in emitted(g, x) {
                owners.insert(site, x);
            }
        }
        for &x in owners.values() {
            if !state.get(&x).is_some_and(|i| members.contains(i)) {
                return None;
            }
            let inner = preorder(g, x);
            if inner.keys().any(|&y| y != x && !emitted(g, y).is_empty()) {
                return None;
            }
        }
        if let Some(record) = record {
            // field の順に値を作る（mapping.rs）。原文の順に積んでも同じ並びになること。
            let mut by_field: Vec<Vec<usize>> = vec![Vec::new(); record.fields.len()];
            for (&site, &(n, _)) in &record.sites {
                let &owner = owners.get(&site)?;
                by_field[n].push(owner);
            }
            for (n, earlier) in by_field.iter().enumerate() {
                for later in &by_field[n + 1..] {
                    for a in earlier {
                        for b in later {
                            let (pa, ra) = &order[a];
                            let (pb, rb) = &order[b];
                            if pa >= pb || ra.iter().any(|r| rb.contains(r)) {
                                return None;
                            }
                        }
                    }
                }
            }
        }
    }
    // `build_values_into` の入れ子は、規則 1 段につき式の木の高さ + 2 を超えない。従来の経路が
    // 写像の深さの上限に当たる解析は、上限が見積りより大きいときだけ直接組む（`direct_ready`）。
    // 見積りが大きい文法は、native stack の 256 KiB の検査に当たり得るので対象にしない。
    let bound = (ll1::call_limit(g, root) + 1) * (tallest + 2) + 2;
    if bound > 400 {
        return None;
    }
    Some(Plan { rules, bound })
}

impl Direct {
    pub fn new(g: &Generator<'_>) -> Self {
        let mut direct = Self::default();
        if !supported_grammar(g) {
            return direct;
        }
        let semantics = &g.ir.semantics;
        for (k, rule) in semantics.rules.iter().enumerate() {
            let body = g.expr[rule.body.as_str()];
            let Some(&root) = g.ll1_roots.get(&body) else {
                continue;
            };
            let Some(plan) = plan(g, k, root) else {
                continue;
            };
            direct.entries.insert(body, (k, root, plan.bound));
            direct.rules.extend(&plan.rules);
            // 呼ばれる関数だけを作る。値の関数は、写像の無い規則の本体と、node の field の capture の
            // 持ち主から、規則の参照の手前までたどる。capture を集める関数は、record の本体からたどる。
            let state: BTreeMap<usize, usize> =
                (0..g.ir.plan.ll1.len()).map(|i| (expr(g, i), i)).collect();
            let mut memo = BTreeMap::new();
            let mut values = Vec::new();
            let mut captures = Vec::new();
            for &k in &plan.rules {
                let body = state[&g.expr[semantics.rules[k].body.as_str()]];
                match record(g, k) {
                    None => values.push(body),
                    Some(record) => {
                        captures.push(body);
                        for (&site, &(_, kind)) in &record.sites {
                            if matches!(kind, Site::Node { .. }) {
                                let owner = g.expr[semantics.captures[site].expr_id.as_str()];
                                values.push(state[&owner]);
                            }
                        }
                    }
                }
            }
            while let Some(i) = values.pop() {
                if !needs_values(g, i, &mut memo) || !direct.values.insert(i) {
                    continue;
                }
                if !ll1::scanned(g, i)
                    && !terminal(g, expr(g, i))
                    && !matches!(op(g, i), Ll1Operation::Call { .. })
                {
                    values.extend(ll1::targets(op(g, i)).into_iter().map(|j| j as usize));
                }
            }
            while let Some(i) = captures.pop() {
                let x = expr(g, i);
                let rule = g.rules[semantics.expressions[x].rule_id.as_str()];
                let record = record(g, rule).expect("record の本体");
                if !needs_captures(g, i, &record) || !direct.captures.insert(i) {
                    continue;
                }
                if !emitted(g, x).iter().any(|s| record.sites.contains_key(s)) {
                    captures.extend(ll1::targets(op(g, i)).into_iter().map(|j| j as usize));
                }
            }
        }
        direct
    }
}

/// `t{x}` が要るか（値を作り得るか）。要らない式は `l{x}` で読み、値は空、値の event も無い。
fn needs_values(g: &Generator<'_>, i: usize, memo: &mut BTreeMap<usize, bool>) -> bool {
    if let Some(&v) = memo.get(&i) {
        return v;
    }
    let x = expr(g, i);
    let v = if g.demand.mute.contains(&x) || g.demand.drop.contains(&x) {
        // 記録を止めた式の event は空。
        false
    } else if wrapper(g, x).is_some() {
        true
    } else if ll1::scanned(g, i) || terminal(g, x) {
        false
    } else if matches!(op(g, i), Ll1Operation::Call { .. }) {
        true
    } else {
        ll1::targets(op(g, i))
            .into_iter()
            .any(|j| needs_values(g, j as usize, memo))
    };
    memo.insert(i, v);
    v
}

/// `c{x}` が要るか（field の capture を中に持つか）。規則の参照はたどらない。
fn needs_captures(g: &Generator<'_>, i: usize, record: &Record<'_>) -> bool {
    let x = expr(g, i);
    if emitted(g, x).iter().any(|s| record.sites.contains_key(s)) {
        return true;
    }
    if ll1::scanned(g, i) || terminal(g, x) || matches!(op(g, i), Ll1Operation::Call { .. }) {
        return false;
    }
    ll1::targets(op(g, i))
        .into_iter()
        .any(|j| needs_captures(g, j as usize, record))
}

/// 入口の規則の本体 `e{i}` の先頭に置く分岐。
pub(crate) fn fast_path(g: &Generator<'_>, i: usize, mode: bool) -> Option<String> {
    if mode {
        return None;
    }
    let &(rule, root, bound) = g.direct.entries.get(&i)?;
    let reset = if ll1::sets_false(g, i, &mut BTreeSet::new()) {
        "next.reset=false;"
    } else {
        ""
    };
    let budget = if ll1::calls(g, &ll1::region(g, [root])).contains(&root) {
        format!(
            "self.options.max_depth.saturating_sub(self.depth).min({})",
            ll1::call_limit(g, root)
        )
    } else {
        "0".into()
    };
    // 従来の経路は、失敗する候補の規則に入っただけでも深さの上限で解析全体を失敗にする。候補の規則の
    // 連なりは規則の数を超えない（LL(1) の文法は左再帰を持たない）ので、関数の段数にその分を足した
    // 余裕が深さの上限にあるときだけ直接組む。
    let room = ll1::call_limit(g, root) + g.ir.semantics.rules.len() + 2;
    Some(format!("if self.options.ll1 && !DIAG && self.direct_ready(state,{bound},{room}) {{\nlet end=self.v{rule}(state.consumed,{budget},false).0;\nif end<LL1_BAIL {{self.direct=true;let mut next=state;{reset}if end>state.consumed {{next.advance::<false>(end-state.consumed);}}return Step::yes(next);}}\nself.direct_clear();\n}}\n"))
}

const TREE: &str = "super::ast::tree::";

struct Emitter<'g, 'a> {
    g: &'g Generator<'a>,
    /// 残りの段数 `d` を受け取る認識の関数（ll1.rs と同じ集合）。
    calls: BTreeSet<usize>,
    body_rule: BTreeMap<usize, usize>,
}

impl Emitter<'_, '_> {
    fn expr(&self, i: usize) -> usize {
        expr(self.g, i)
    }
    /// 認識の関数の呼出し（`usize`）。
    fn l(&self, i: usize) -> String {
        if self.calls.contains(&i) {
            format!("self.l{}(p,d)", self.expr(i))
        } else {
            format!("self.l{}(p)", self.expr(i))
        }
    }
    /// 値の関数の呼出し（`(usize,bool)`）。
    fn t(&self, i: usize, vr: &str) -> String {
        if self.g.direct.values.contains(&i) {
            format!("self.t{}(p,d,{vr})", self.expr(i))
        } else {
            format!("({},false)", self.l(i))
        }
    }
    /// capture を集める関数の呼出し（`usize`）。
    fn c(&self, i: usize) -> String {
        if self.g.direct.captures.contains(&i) {
            format!("self.c{}(p,d,f)", self.expr(i))
        } else {
            self.l(i)
        }
    }
    fn callee(&self, target: u64) -> usize {
        self.body_rule[&self.expr(target as usize)]
    }

    fn values(&self, i: usize) -> String {
        let g = self.g;
        let x = self.expr(i);
        let wrap = wrapper(g, x);
        // 値の領域（`Values{text:false}`）の中では、字句だけの規則は値を作らない（#86）。
        let vr = match wrap {
            Some(ValuesEvent::Values { .. }) => "true",
            _ => "vr",
        };
        let body = if ll1::scanned(g, i) || terminal(g, x) {
            format!("({},false)", self.l(i))
        } else {
            match op(g, i) {
                Ll1Operation::Sequence { targets } => {
                    let mut b = String::from("let mut h=false;\n");
                    for &j in targets {
                        writeln!(
                            b,
                            "let (p,x)={};if p>=LL1_BAIL {{return (p,false);}}h|=x;",
                            self.t(j as usize, vr)
                        )
                        .unwrap();
                    }
                    b.push_str("(p,h)");
                    b
                }
                Ll1Operation::Empty {} => "(p,false)".into(),
                Ll1Operation::Choice { transitions } => {
                    ll1::dispatch(transitions, |t| self.t(t as usize, vr), "(LL1_FAIL,false)")
                }
                Ll1Operation::Optional { target } => format!(
                    "let m=self.direct_mark();let (end,h)={};if end==LL1_FAIL {{self.direct_reset(m);(p,false)}} else {{(end,h)}}",
                    self.t(*target as usize, vr)
                ),
                Ll1Operation::Repeat {
                    max: Some(0), min, ..
                } => if *min == 0 { "(p,false)" } else { "(LL1_FAIL,false)" }.into(),
                Ll1Operation::Repeat { target, min, max } => {
                    let mut b = String::from("let mut p=p;let mut h=false;let mut count=0u64;\nloop {\n");
                    if let Some(max) = max {
                        writeln!(b, "if count=={max} {{break;}}").unwrap();
                    }
                    writeln!(b, "let m=self.direct_mark();let (end,x)={};", self.t(*target as usize, vr)).unwrap();
                    b.push_str("if end>=LL1_BAIL {if end==LL1_FAIL {self.direct_reset(m);break;}return (end,false);}\nif end==p {return (LL1_BAIL|p,false);}\np=end;h|=x;count+=1;\n}\n");
                    if *min > 0 {
                        write!(b, "if count<{min} {{(LL1_FAIL,false)}} else {{(p,h)}}").unwrap();
                    } else {
                        b.push_str("let _=count;(p,h)");
                    }
                    b
                }
                Ll1Operation::Call { target } => format!(
                    "if d==0 {{(LL1_BAIL|p,false)}} else {{self.v{}(p,d-1,{vr})}}",
                    self.callee(*target)
                ),
                _ => format!("({},false)", self.l(i)),
            }
        };
        let text = format!("{TREE}KIND_TEXT");
        let tail = match wrap {
            None => return format!("#[allow(unused_variables)]\nfn t{x}(&mut self,p:usize,d:usize,vr:bool)->(usize,bool) {{\n{body}\n}}\n"),
            // D-078: 意味値を持たない候補の値は、一致範囲の字句 1 つ。
            Some(ValuesEvent::Text) => "let t=self.direct_text([p,end]);self.dv.truncate(start);self.dv.push(t);(end,true)".to_owned(),
            // D-168: 値の境界は、値が字句 1 つか、値が無く空でない一致なら、一致範囲の字句 1 つにする。
            Some(ValuesEvent::Values { wrap: true }) => format!("if (self.dv.len()==start+1 && self.tree.kind(self.dv[start])=={text}) || (self.dv.len()==start && p!=end && !h) {{let t=self.direct_text([p,end]);self.dv.truncate(start);self.dv.push(t);}}(end,true)"),
            Some(ValuesEvent::Values { wrap: false }) => "let _=start;(end,true)".to_owned(),
        };
        format!("#[allow(unused_variables)]\nfn t{x}(&mut self,p:usize,d:usize,vr:bool)->(usize,bool) {{\nlet start=self.dv.len();\nlet (end,h)={{\n{body}\n}};\nif end>=LL1_BAIL {{return (end,false);}}\n{tail}\n}}\n")
    }

    fn captures(&self, i: usize, record: &Record<'_>) -> String {
        let g = self.g;
        let x = self.expr(i);
        let n = record.fields.len();
        let own = emitted(g, x)
            .into_iter()
            .find_map(|site| record.sites.get(&site).copied());
        let body = if let Some((field, site)) = own {
            match site {
                Site::Text => format!(
                    "let end={};if end>=LL1_BAIL {{return end;}}self.direct_text([p,end]);f[{field}]=self.dv.len();end",
                    self.l(i)
                ),
                Site::Node { text: true, empty } => {
                    let empty = if empty {
                        "self.direct_text([p,end]);".to_owned()
                    } else {
                        // 空の一致は、出現の値（`build_values_into`）をそのまま使う。
                        format!(
                            "if p!=end {{self.direct_text([p,end]);}} else {{let (e,_)={};if e>=LL1_BAIL {{return e;}}}}",
                            self.t(i, "false")
                        )
                    };
                    format!(
                        "let end={};if end>=LL1_BAIL {{return end;}}{empty}f[{field}]=self.dv.len();end",
                        self.l(i)
                    )
                }
                Site::Node { text: false, .. } => format!(
                    "let start=self.dv.len();let (end,h)={};if end>=LL1_BAIL {{return end;}}if self.dv.len()==start && p!=end && !h {{self.direct_text([p,end]);}}f[{field}]=self.dv.len();end",
                    self.t(i, "false")
                ),
            }
        } else {
            let reset = "self.direct_reset(m);for x in f.iter_mut() {*x=(*x).min(m.0);}";
            match op(g, i) {
                Ll1Operation::Sequence { targets } => {
                    let mut b = String::new();
                    for &j in targets {
                        writeln!(b, "let p={};if p>=LL1_BAIL {{return p;}}", self.c(j as usize)).unwrap();
                    }
                    b.push('p');
                    b
                }
                Ll1Operation::Choice { transitions } => {
                    ll1::dispatch(transitions, |t| self.c(t as usize), "LL1_FAIL")
                }
                Ll1Operation::Optional { target } => format!(
                    "let m=self.direct_mark();let end={};if end==LL1_FAIL {{{reset}p}} else {{end}}",
                    self.c(*target as usize)
                ),
                Ll1Operation::Repeat { target, min, max } => {
                    let mut b = String::from("let mut p=p;let mut count=0u64;\nloop {\n");
                    if let Some(max) = max {
                        writeln!(b, "if count=={max} {{break;}}").unwrap();
                    }
                    writeln!(b, "let m=self.direct_mark();let end={};", self.c(*target as usize)).unwrap();
                    writeln!(b, "if end>=LL1_BAIL {{if end==LL1_FAIL {{{reset}break;}}return end;}}\nif end==p {{return LL1_BAIL|p;}}\np=end;count+=1;\n}}").unwrap();
                    if *min > 0 {
                        write!(b, "if count<{min} {{LL1_FAIL}} else {{p}}").unwrap();
                    } else {
                        b.push_str("let _=count;p");
                    }
                    b
                }
                _ => unreachable!("capture を集める状態の命令"),
            }
        };
        format!("#[allow(unused_variables)]\nfn c{x}(&mut self,p:usize,d:usize,f:&mut [usize;{n}])->usize {{\n{body}\n}}\n")
    }

    fn rule(&self, k: usize) -> String {
        let g = self.g;
        let rule = &g.ir.semantics.rules[k];
        let body = g.ir.plan.ll1.iter().position(|s| s.expr_id == rule.body).unwrap();
        let head = format!("#[allow(unused_variables,unused_mut)]\nfn v{k}(&mut self,p:usize,d:usize,vr:bool)->(usize,bool) {{\n");
        let text = format!("{TREE}KIND_TEXT");
        let Some(record) = record(g, k) else {
            // 写像の無い規則（mapping.rs の `rule_mapping`）。
            if crate::mapping::text_only_rule(g, rule) {
                return format!("{head}if vr {{return ({},false);}}\nlet start=self.dv.len();let (end,h)={};if end>=LL1_BAIL {{return (end,false);}}\nif self.dv.len()==start && !h {{self.direct_text([p,end]);}}\n(end,h)\n}}\n", self.l(body), self.t(body, "false"));
            }
            let fold = if g.rule_shapes[k] == Some(Cardinality::List) {
                String::new()
            } else {
                format!("else if self.dv.len()==start+1 && self.tree.kind(self.dv[start])=={text} {{let t=self.direct_text([p,end]);self.dv.truncate(start);self.dv.push(t);}}")
            };
            return format!("{head}let start=self.dv.len();let (end,h)={};if end>=LL1_BAIL {{return (end,false);}}\nif self.dv.len()==start && !h {{self.direct_text([p,end]);}}{fold}\n(end,h)\n}}\n", self.t(body, "vr"));
        };
        let n = record.fields.len();
        let mut s = head;
        writeln!(s, "let base=self.dv.len();let mut f=[base;{n}];").unwrap();
        let body = self.c(body).replace(",f)", ",&mut f)");
        writeln!(s, "let end={body};if end>=LL1_BAIL {{return (end,false);}}").unwrap();
        // 写像の失敗は従来の経路で解析し直して診断を作る。
        let fail = "return (LL1_BAIL|p,false);";
        let mut start = "base".to_owned();
        let mut slots = Vec::new();
        let mut lists = String::new();
        for (m, f) in record.fields.iter().enumerate() {
            writeln!(s, "let s{m}={start};let e{m}=f[{m}].max(s{m});").unwrap();
            start = format!("e{m}");
            let repr = Repr::of(f);
            if !text_type(&f.value_type) {
                let check = crate::mapping::accepts(g, &f.value_type, "value")
                    .replace("tree::", TREE);
                writeln!(s, "if !self.dv[s{m}..e{m}].iter().all(|value|{check}) {{{fail}}}").unwrap();
            }
            let optional = f.cardinality == Cardinality::Optional
                || (f.cardinality == Cardinality::Scalar
                    && !text_type(&f.value_type)
                    && nullable(&f.value_type));
            match f.cardinality {
                Cardinality::List => writeln!(s, "let f{m}=[s{m},e{m}];").unwrap(),
                _ if optional => writeln!(s, "if e{m}>s{m}+1 {{{fail}}}let f{m}=if e{m}>s{m} {{Some(self.dv[s{m}])}} else {{None}};").unwrap(),
                _ => writeln!(s, "if e{m}!=s{m}+1 {{{fail}}}let f{m}=self.dv[s{m}];").unwrap(),
            }
            match repr {
                Repr::Text | Repr::Node | Repr::Nested => slots.push(format!("f{m}")),
                Repr::OptText | Repr::OptNode => slots.push(format!("f{m}.unwrap_or({TREE}NONE)")),
                Repr::TextList | Repr::NodeList => {
                    write!(lists, "let l{m}=self.tree.list(&self.dv[f{m}[0]..f{m}[1]]);").unwrap();
                    slots.push(format!("l{m}[0]"));
                    slots.push(format!("l{m}[1]"));
                }
            }
        }
        writeln!(
            s,
            "let span=self.span([p,end]);{lists}let node=self.tree.record({TREE}{},{k},span,&[{}]);self.dv.truncate(base);self.dv.push(node);(end,true)\n}}",
            kind_const(record.ty),
            slots.join(",")
        )
        .unwrap();
        s
    }
}

/// 直接組む関数（`t{x}`・`c{x}`・`v{k}`）。対象の入口が無ければ空。
pub(crate) fn functions(g: &Generator<'_>) -> String {
    let direct = &g.direct;
    if direct.entries.is_empty() {
        return String::new();
    }
    let members = ll1::region(g, g.ll1_roots.values().copied());
    let emitter = Emitter {
        g,
        calls: ll1::calls(g, &members),
        body_rule: g
            .ir
            .semantics
            .rules
            .iter()
            .enumerate()
            .map(|(k, r)| (g.expr[r.body.as_str()], k))
            .collect(),
    };
    let mut s = String::from("// #305: typed AST を直接組む関数（direct.rs）。\n");
    for &k in &direct.rules {
        s.push_str(&emitter.rule(k));
    }
    let mut values: Vec<_> = direct.values.iter().copied().collect();
    values.sort_by_key(|&i| expr(g, i));
    for i in values {
        s.push_str(&emitter.values(i));
    }
    let mut captures: Vec<_> = direct.captures.iter().copied().collect();
    captures.sort_by_key(|&i| expr(g, i));
    for i in captures {
        let x = expr(g, i);
        let rule = g.rules[g.ir.semantics.expressions[x].rule_id.as_str()];
        let record = record(g, rule).expect("capture を集める規則は record");
        s.push_str(&emitter.captures(i, &record));
    }
    s
}
