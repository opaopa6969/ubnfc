//! #308: typed AST のために読む event だけを記録するための、IR からの静的な解析。
//!
//! 値（字句・節点）は、capture の中か、写像を持たない規則の本体からしか読まれない。写像を持つ規則
//! （record / enum）の本体で capture に入らない部分（区切り・空白・呼び捨ての規則）の event は、
//! 記録しても誰も読まない。ここで式ごとに「event を読む側がいるか」を決め、生成する parser は、
//! 公開の出現表を求められていない解析（`Session::slim`）で、読まれない event を記録しない。
//!
//! capture の event 自体は常に残す。読む側の一覧（`Session` の次の関数）と、それぞれが要求するもの:
//! - `build_values_into` / `has_value_group`: capture の中と、写像の無い規則の本体のすべて。
//! - `semantic_text`: 1 本の枝を Token まで降り、原文と違う値の範囲（`text_span`）があれば使う。その範囲を
//!   持つ token（引用符つき・Extern・ADAPTER・token stream）に届かない部分は、event があってもなくても
//!   一致範囲そのものが値になる。
//! - `selected_extent`: `token_extent` と `SelectedChildExtent` の capture の中。
//! - `scope_captures`: 規則の中の capture だけ。
//! - 回復・投影 source・名前と意味の述語・候補 snapshot・`significant_end` は部分木の全 event を読むので、
//!   それらを持つ文法では何も省かない。
use crate::{ast::text_type, emit::Generator};
use std::collections::BTreeSet;
use ubnfc_front::ir::*;

#[derive(Default)]
pub(crate) struct Demand {
    /// 省ける event があり得る文法か。偽なら生成物は従来の経路だけを持つ。
    pub enabled: bool,
    /// 式の event（自身の値の event と子の event）を読む側がいるか。
    keep: Vec<bool>,
    /// 評価の間だけ event の記録を止める式。読まれない部分のうち最も外側。
    pub mute: BTreeSet<usize>,
    /// 記録は止められない（中に memo か scope 効果がある）が、結果の event は捨ててよい式。
    pub drop: BTreeSet<usize>,
}

impl Demand {
    pub fn keeps(&self, i: usize) -> bool {
        !self.enabled || self.keep[i]
    }

    pub fn new(g: &Generator<'_>) -> Self {
        let semantics = &g.ir.semantics;
        let reads_everything = !semantics.recovery.is_empty()
            || semantics.source_projection.is_some()
            || crate::emit::custom_adapters(g.ir)
            || crate::emit::name_predicates(g.ir)
            || crate::emit::semantic_predicates(g.ir)
            || semantics.rules.iter().any(crate::emit::ends_at_significant_token);
        if reads_everything {
            return Self::default();
        }
        let n = semantics.expressions.len();
        let spanned = spanned(g);
        let read_as_text = read_as_text(g, &spanned);
        let mut keep = vec![false; n];
        let mut pending = Vec::new();
        for (index, rule) in semantics.rules.iter().enumerate() {
            let body = g.expr[rule.body.as_str()];
            if reads_body(g, index, body, &spanned, &read_as_text) {
                pending.push(body);
            }
        }
        for site in 0..semantics.captures.len() {
            let owner = g.expr[semantics.captures[site].expr_id.as_str()];
            if reads_site(g, site, owner, &spanned) {
                pending.push(owner);
            }
        }
        pending.extend(g.nested.keys().copied());
        let shared = shared_positions(g);
        while let Some(i) = pending.pop() {
            if std::mem::replace(&mut keep[i], true) {
                continue;
            }
            pending.extend(shared[i].iter().copied());
            let node = &semantics.expressions[i].node;
            if !matches!(node, ExprNode::Lookahead { .. } | ExprNode::NegativeLookahead { .. }) {
                pending.extend(node.children().iter().map(|c| g.expr[c.as_str()]));
            }
        }
        let mut demand = Self {
            enabled: keep.iter().any(|k| !k),
            keep,
            ..Self::default()
        };
        demand.plan(g);
        demand
    }

    /// 読まれず、capture も中に無い式のうち、最も外側のものを `mute` / `drop` に分ける。
    fn plan(&mut self, g: &Generator<'_>) {
        let expressions = &g.ir.semantics.expressions;
        let dead: Vec<bool> = (0..expressions.len())
            .map(|i| !self.keep[i] && !captures_inside(g, i))
            .collect();
        // 止めてよいのは、中に memo（別の文脈から引かれ得る）と、capture を読む scope 効果が無いとき。
        let mutable: Vec<bool> = (0..expressions.len())
            .map(|i| dead[i] && closed(g, i))
            .collect();
        let mut covered = vec![true; expressions.len()];
        for rule in &g.ir.semantics.rules {
            covered[g.expr[rule.body.as_str()]] = false;
        }
        for (i, expr) in expressions.iter().enumerate() {
            if !mutable[i] {
                for child in expr.node.children() {
                    covered[g.expr[child.as_str()]] = false;
                }
            }
        }
        for i in 0..expressions.len() {
            if mutable[i] && !covered[i] {
                self.mute.insert(i);
            } else if dead[i] && !mutable[i] && matches!(expressions[i].node, ExprNode::RuleRef { .. }) {
                self.drop.insert(i);
            }
        }
    }
}

/// 規則の値を組むときに、本体の event（capture の外も）を読むか。
fn reads_body(
    g: &Generator<'_>,
    index: usize,
    body: usize,
    spanned: &[bool],
    read_as_text: &[bool],
) -> bool {
    let rule = &g.ir.semantics.rules[index];
    let recipe = g.ir.semantics.recipes.iter().find(|r| r.rule_id == rule.symbol_id);
    if rule.skip {
        // 値は作らないが、外側の `has_value_group` と `semantic_text` が中を通る。
        return true;
    }
    match recipe.map(|r| r.kind) {
        Some(RecipeKind::Skip | RecipeKind::Transparent) => true,
        Some(RecipeKind::Text) => spanned[body],
        // record / enum は capture と範囲だけを読む。字句として読まれる規則は Token まで降りられる。
        Some(_) => read_as_text[index] && spanned[body],
        // 写像の無い規則。中に規則の参照も値の範囲を持つ token も無ければ、値は一致範囲の字句に決まる。
        None => {
            spanned[body]
                || crate::expressions::semantic_shape_of(g, &rule.body).is_some()
                || reaches(g, body, |e| matches!(e.node, ExprNode::RuleRef { .. }))
        }
    }
}

/// capture の中の event を読むか。
fn reads_site(g: &Generator<'_>, site: usize, owner: usize, spanned: &[bool]) -> bool {
    let semantics = &g.ir.semantics;
    let capture = &semantics.captures[site];
    if capture.value_type.is_nested()
        || capture.span_rule == CaptureSpanRule::SelectedChildExtent
        || crate::expressions::token_extent(g, &semantics.expressions[owner])
        || semantics
            .typeof_constraints
            .iter()
            .any(|t| [&t.own_capture, &t.referenced_capture].contains(&&capture.site_id))
    {
        return true;
    }
    semantics.recipes.iter().any(|recipe| {
        recipe.fields.iter().any(|field| {
            field.site_ids.contains(&capture.site_id)
                && (spanned[owner] || !reads_text(g, recipe, field))
        })
    })
}

/// field の値が、出現ごとの字句（`text_values`）か。
fn reads_text(g: &Generator<'_>, recipe: &Recipe, field: &RecipeField) -> bool {
    matches!(field.conversion, Conversion::Text | Conversion::Number)
        || g.ir.semantics.ast_types.iter().any(|ty| {
            recipe.result_type_id.as_deref() == Some(ty.id())
                && matches!(ty, AstType::Record { fields, .. }
                    if fields.iter().any(|f| f.name == field.field && text_type(&f.value_type)))
        })
}

/// 原文の範囲と違う値の範囲を持つ token に、規則の参照も含めて届く式。
pub(crate) fn spanned(g: &Generator<'_>) -> Vec<bool> {
    let expressions = &g.ir.semantics.expressions;
    fixpoint(
        g,
        expressions
            .iter()
            .map(|expr| match &expr.node {
                ExprNode::TokenRef { symbol_id } => {
                    crate::token_stream::enabled(g, expr)
                        || matches!(
                            g.ir.semantics.tokens[g.tokens[symbol_id.as_str()]].spec,
                            TokenSpec::Extern { .. }
                                | TokenSpec::Adapter { .. }
                                | TokenSpec::Builtin {
                                    which: BuiltinToken::SingleQuoted | BuiltinToken::Quoted,
                                    ..
                                }
                        )
                }
                ExprNode::Literal { .. } => crate::token_stream::enabled(g, expr),
                _ => false,
            })
            .collect(),
    )
}

/// 子と、参照した規則の本体から、印を親へ伝える。
fn fixpoint(g: &Generator<'_>, mut marks: Vec<bool>) -> Vec<bool> {
    loop {
        let mut changed = false;
        for i in (0..marks.len()).rev() {
            if !marks[i] && successors(g, i).into_iter().any(|c| marks[c]) {
                marks[i] = true;
                changed = true;
            }
        }
        if !changed {
            return marks;
        }
    }
}

fn successors(g: &Generator<'_>, i: usize) -> Vec<usize> {
    let node = &g.ir.semantics.expressions[i].node;
    let mut out: Vec<usize> = node.children().iter().map(|c| g.expr[c.as_str()]).collect();
    if let ExprNode::RuleRef { symbol_id } = node {
        let rule = &g.ir.semantics.rules[g.rules[symbol_id.as_str()]];
        out.push(g.expr[rule.body.as_str()]);
    }
    out
}

/// 字句として読む capture・規則から、規則の参照をたどって届く規則（`semantic_text` が中へ降り得る）。
fn read_as_text(g: &Generator<'_>, spanned: &[bool]) -> Vec<bool> {
    let semantics = &g.ir.semantics;
    let mut out = vec![false; semantics.rules.len()];
    let mut seen = vec![false; semantics.expressions.len()];
    let mut pending = Vec::new();
    for recipe in &semantics.recipes {
        if recipe.kind == RecipeKind::Text {
            pending.push(g.expr[semantics.rules[g.rules[recipe.rule_id.as_str()]].body.as_str()]);
        }
        for field in recipe.fields.iter().filter(|f| reads_text(g, recipe, f)) {
            for site in &field.site_ids {
                let capture = &semantics.captures[g.sites[site.as_str()]];
                pending.push(g.expr[capture.expr_id.as_str()]);
            }
        }
    }
    while let Some(i) = pending.pop() {
        if !spanned[i] || std::mem::replace(&mut seen[i], true) {
            continue;
        }
        if let ExprNode::RuleRef { symbol_id } = &semantics.expressions[i].node {
            out[g.rules[symbol_id.as_str()]] = true;
        }
        pending.extend(successors(g, i));
    }
    out
}

/// 左因数分解（factor.rs）は、並んだ候補の同じ位置の要素を先頭の候補の関数で評価する。どの候補が
/// 採用されても足りるように、選択の候補の同じ位置の要素は、読む側を合わせる。
fn shared_positions(g: &Generator<'_>) -> Vec<Vec<usize>> {
    let expressions = &g.ir.semantics.expressions;
    let mut out = vec![Vec::new(); expressions.len()];
    for expr in expressions {
        let ExprNode::Choice { alternatives, .. } = &expr.node else {
            continue;
        };
        let rows: Vec<Vec<usize>> = alternatives
            .iter()
            .filter_map(|a| match &expressions[g.expr[a.as_str()]].node {
                ExprNode::Seq { items } => Some(items.iter().map(|c| g.expr[c.as_str()]).collect()),
                _ => None,
            })
            .collect();
        for position in 0..rows.iter().map(Vec::len).max().unwrap_or(0) {
            let column: Vec<usize> = rows.iter().filter_map(|r| r.get(position).copied()).collect();
            for &i in &column {
                let same = |&&j: &&usize| j != i && expressions[j].node == expressions[i].node;
                out[i].extend(column.iter().filter(same));
            }
        }
    }
    out
}

/// 式の評価（自身の出口の capture は除く）が、この規則の capture の event を作り得るか。
fn captures_inside(g: &Generator<'_>, i: usize) -> bool {
    let expr = &g.ir.semantics.expressions[i];
    // 省略・反復の capture は、反復のたびに中で作る。
    matches!(expr.node, ExprNode::Optional { .. } | ExprNode::Repeat { .. })
        && !expr.capture_site_ids.is_empty()
        || expr
            .node
            .children()
            .iter()
            .any(|c| reaches(g, g.expr[c.as_str()], |e| !e.capture_site_ids.is_empty()))
}

/// 同じ規則の中で、条件に合う式に届くか。
fn reaches(g: &Generator<'_>, from: usize, hit: impl Fn(&Expr) -> bool) -> bool {
    let mut seen = BTreeSet::new();
    let mut pending = vec![from];
    while let Some(i) = pending.pop() {
        if !seen.insert(i) {
            continue;
        }
        let expr = &g.ir.semantics.expressions[i];
        if hit(expr) {
            return true;
        }
        pending.extend(expr.node.children().iter().map(|c| g.expr[c.as_str()]));
    }
    false
}

/// 式 `i` の評価が、memo を置く式と scope 効果を持つ規則を呼ばないか（`i` 自身の memo は数えない）。
fn closed(g: &Generator<'_>, i: usize) -> bool {
    let mut seen = BTreeSet::from([i]);
    let mut pending = vec![i];
    while let Some(i) = pending.pop() {
        if let ExprNode::RuleRef { symbol_id } = &g.ir.semantics.expressions[i].node {
            if g.ir.semantics.scope.effects.iter().any(|e| e.rule_id == *symbol_id) {
                return false;
            }
        }
        for next in successors(g, i) {
            if crate::expressions::memoized(g, next) {
                return false;
            }
            if seen.insert(next) {
                pending.push(next);
            }
        }
    }
    true
}
