use crate::{EmitError, EmitOptions, GeneratedCrate};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};
use ubnfc_front::ir::*;

pub(crate) struct Generator<'a> {
    pub ir: &'a GrammarIr,
    pub display: crate::diagnostics::Plan,
    pub expr: BTreeMap<&'a str, usize>,
    pub rules: BTreeMap<&'a str, usize>,
    pub tokens: BTreeMap<&'a str, usize>,
    pub sites: BTreeMap<&'a str, usize>,
    pub modes: BTreeSet<(usize, bool)>,
    /// rule 本体の expression index。memo・診断 frame は本体と共有 expression にだけ置く（expressions.rs 参照）。
    pub bodies: BTreeSet<usize>,
    pub owned: BTreeSet<&'a ExprId>,
    /// COMMIT / LABEL を評価し得る式（D-127）。予測の候補除外と共通接頭辞の共有を行わない。
    pub raising: BTreeSet<&'a ExprId>,
    /// 字句 goal（#178）。
    pub goals: crate::token_stream::Goals,
    /// 複数の親（expression の子、または rule 本体）から参照される expression。同一 rule の評価中に
    /// 同じ状態で再訪され得るので、plan が許せば memo を置く。
    pub shared: BTreeSet<usize>,
    /// 選択の候補除外（§3.4）に使う先頭文字集合と再生可能性（predict.rs）。
    pub prediction: crate::predict::Prediction,
    /// 生成する失敗再生関数 `guard_e{i}_{mode}` の集合。
    pub guards: BTreeSet<(usize, bool)>,
    /// 統合 DFA に入れる literal 終端と、その id（lexical.rs）。
    pub lexicon: crate::lexical::Lexicon,
    /// D-072: 観測を残さない終端領域の走査計画と、その走査関数の生成結果。
    pub scans: crate::scan::Scans,
    pub scan_source: String,
    pub ll1_roots: BTreeMap<usize, usize>,
    pub ll1_proven: bool,
    /// D-078: 意味値を持つ選択（`M+ | '='`）の、意味値を持たない候補。その候補が採用されたら
    /// 一致範囲の字句を 1 つの意味値にする（旧実装の `#semantic:text`、Java `SemanticShape`）。
    pub text_alternatives: BTreeSet<usize>,
    /// D-155: 規則の意味値の個数（`expressions::rule_shapes`）。
    pub rule_shapes: Vec<Option<Cardinality>>,
    /// #172: `@nestedCaptures` の capture boundary（式の添字 → `tree::CELL_*`）。
    pub nested: BTreeMap<usize, u8>,
    /// #189: 候補 snapshot の呼出し位置の深さ（式の id → 深さ）。
    pub call_depths: BTreeMap<&'a str, u64>,
    /// D-168: 一致範囲を 1 つの字句値に畳んでよい連接・群（`expressions::value_boundaries`）。
    pub value_boundaries: BTreeSet<usize>,
}
impl<'a> Generator<'a> {
    pub fn new(ir: &'a GrammarIr) -> Self {
        let mut g = Self {
            ir,
            display: crate::diagnostics::Plan::new(ir),
            expr: ir
                .semantics
                .expressions
                .iter()
                .enumerate()
                .map(|(i, e)| (e.id.as_str(), i))
                .collect(),
            rules: ir
                .semantics
                .rules
                .iter()
                .enumerate()
                .map(|(i, r)| (r.symbol_id.as_str(), i))
                .collect(),
            tokens: ir
                .semantics
                .tokens
                .iter()
                .enumerate()
                .map(|(i, t)| (t.symbol_id.as_str(), i))
                .collect(),
            sites: ir
                .semantics
                .captures
                .iter()
                .enumerate()
                .map(|(i, c)| (c.site_id.as_str(), i))
                .collect(),
            modes: BTreeSet::new(),
            bodies: BTreeSet::new(),
            owned: ir.semantics.owned_capture_dependencies(),
            raising: ir.semantics.raising_dependencies(),
            goals: crate::token_stream::Goals::new(ir),
            shared: BTreeSet::new(),
            prediction: crate::predict::Prediction {
                starts: Vec::new(),
                templatable: Vec::new(),
                sizes: Vec::new(),
            },
            guards: BTreeSet::new(),
            lexicon: crate::lexical::Lexicon::new(ir),
            scans: crate::scan::Scans::empty(),
            scan_source: String::new(),
            ll1_roots: BTreeMap::new(),
            ll1_proven: crate::ll1::validate(ir).is_ok(),
            text_alternatives: BTreeSet::new(),
            rule_shapes: Vec::new(),
            nested: BTreeMap::new(),
            call_depths: crate::mapped::call_depths(ir),
            value_boundaries: BTreeSet::new(),
        };
        g.rule_shapes = crate::expressions::rule_shapes(&g);
        g.text_alternatives = crate::expressions::text_alternatives(&g);
        for capture in ir
            .semantics
            .captures
            .iter()
            .filter(|c| c.value_type.is_nested())
        {
            use ubnfc_front::ir::nested::{BoundaryKind, LeafKind};
            let mixed = matches!(capture.value_type.leaf(), ValueType::Mixed { .. });
            for (i, kind) in
                ubnfc_front::ir::nested::boundaries(&ir.semantics, capture).unwrap_or_default()
            {
                g.nested.insert(
                    i,
                    match kind {
                        BoundaryKind::Value => 0,
                        BoundaryKind::Optional => 1,
                        BoundaryKind::List => 2,
                    },
                );
                // #173: mixed の葉は、成功した選択の候補を種類つきの印（3 + 葉の種類）で記録する。
                if mixed && kind == BoundaryKind::Value {
                    for (alternative, leaf) in
                        ubnfc_front::ir::nested::mixed_alternatives(&ir.semantics, i)
                    {
                        g.nested.entry(alternative).or_insert(match leaf {
                            LeafKind::Text => 3,
                            LeafKind::Integer => 4,
                            LeafKind::Node => 5,
                        });
                    }
                }
            }
        }
        // #174: nested の `@typeof` が比べる scalar の mixed の capture も、成功した選択の候補を
        // 印で記録する（葉の型を決めるため。値は flat のまま、D-135）。
        for constraint in &ir.semantics.typeof_constraints {
            if constraint.comparison_kind != ubnfc_front::ir::TypeofComparisonKind::NestedOuterType
            {
                continue;
            }
            use ubnfc_front::ir::nested::LeafKind;
            for site in [&constraint.own_capture, &constraint.referenced_capture] {
                let Some(capture) = ir.semantics.captures.iter().find(|c| &c.site_id == site)
                else {
                    continue;
                };
                if !matches!(capture.value_type, ValueType::Mixed { .. }) {
                    continue;
                }
                let Some(&expr) = g.expr.get(capture.expr_id.as_str()) else {
                    continue;
                };
                for (alternative, leaf) in
                    ubnfc_front::ir::nested::mixed_alternatives(&ir.semantics, expr)
                {
                    g.nested.entry(alternative).or_insert(match leaf {
                        LeafKind::Text => 3,
                        LeafKind::Integer => 4,
                        LeafKind::Node => 5,
                    });
                }
            }
        }
        g.bodies = ir
            .semantics
            .rules
            .iter()
            .map(|r| g.expr[r.body.as_str()])
            .collect();
        g.value_boundaries = crate::expressions::value_boundaries(&g);
        let mut incoming = vec![0usize; ir.semantics.expressions.len()];
        for rule in &ir.semantics.rules {
            incoming[g.expr[rule.body.as_str()]] += 1;
        }
        for expr in &ir.semantics.expressions {
            for child in expr.node.children() {
                incoming[g.expr[child.as_str()]] += 1;
            }
        }
        g.shared = incoming
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 1)
            .map(|(i, _)| i)
            .collect();
        for rule in &ir.semantics.rules {
            g.visit(g.expr[rule.body.as_str()], false);
        }
        g.prediction = crate::predict::Prediction::new(&g);
        let mut pending = Vec::new();
        for &(i, mode) in &g.modes {
            let expr = &ir.semantics.expressions[i];
            if let ExprNode::Choice {
                alternatives,
                selection,
                ..
            } = &expr.node
            {
                let child_mode = match expr.execution.child_mode {
                    ExecutionChildMode::Inherit => mode,
                    ExecutionChildMode::MatchOnly => true,
                    ExecutionChildMode::CalleeDefault => false,
                };
                let plan = ir.plan.choices.iter().find(|p| p.expr_id == expr.id);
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
                let order = plan
                    .map(|p| &p.candidate_order)
                    .filter(|o| !o.is_empty())
                    .unwrap_or(alternatives);
                let (guarded, _) = crate::predict::guarded_alternatives(&g, order, longest);
                pending.extend(guarded.iter().map(|x| (x.expr, child_mode)));
                // 因数分解した群は共有先頭要素に対して候補除外を行う（factor.rs）。
                if !longest {
                    if let Some(plan) = crate::factor::plan(&g, order, &guarded) {
                        for &(start, _) in &plan.groups {
                            if guarded.iter().any(|x| x.index == start) {
                                if let ExprNode::Seq { items } =
                                    &ir.semantics.expressions[g.expr[order[start].as_str()]].node
                                {
                                    let elem = g.expr[items[0].as_str()];
                                    if g.prediction.templatable[elem] {
                                        pending.push((elem, child_mode));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        g.guards = pending.into_iter().collect();
        let mut scans = crate::scan::Scans::new(&g);
        g.scan_source = crate::scan::generate(&g, &mut scans);
        g.scans = scans;
        g.ll1_roots = crate::ll1::roots(&g);
        g
    }
    fn visit(&mut self, i: usize, mode: bool) {
        let mut pending = vec![(i, mode)];
        while let Some((i, mode)) = pending.pop() {
            if !self.modes.insert((i, mode)) {
                continue;
            }
            let expr = &self.ir.semantics.expressions[i];
            let mode = match expr.execution.child_mode {
                ExecutionChildMode::Inherit => mode,
                ExecutionChildMode::MatchOnly => true,
                ExecutionChildMode::CalleeDefault => false,
            };
            let mode = mode
                || matches!(
                    expr.node,
                    ExprNode::Lookahead { .. } | ExprNode::NegativeLookahead { .. }
                );
            for child in expr.node.children() {
                let m = if matches!(&expr.node,ExprNode::Repeat{terminator:Some(t),..} if t==child)
                {
                    false
                } else {
                    mode
                };
                pending.push((self.expr[child.as_str()], m));
            }
            if let ExprNode::RuleRef { symbol_id } = &expr.node {
                let r = &self.ir.semantics.rules[self.rules[symbol_id.as_str()]];
                pending.push((self.expr[r.body.as_str()], mode));
            }
        }
    }

    pub fn call(&self, id: &ExprId, mode: bool, state: &str) -> String {
        format!("self.e{}_{}({state})", self.expr[id.as_str()], suffix(mode))
    }
    pub fn trivia(&self, id: &ExprId, at: BoundaryAt, index: Option<u64>, mode: bool) -> String {
        self.trivia_with(id, at, index, mode, "out")
    }
    /// 境界 `at` の trivia を Step 変数 `var` に対して読み飛ばす文。
    pub fn trivia_with(
        &self,
        id: &ExprId,
        at: BoundaryAt,
        index: Option<u64>,
        mode: bool,
        var: &str,
    ) -> String {
        let mut s = String::new();
        for insertion in &self.ir.semantics.trivia.insertion_plan {
            if insertion.boundary.owner_expr_id == *id
                && insertion.boundary.at == at
                && insertion.boundary.child_index == index
            {
                let p = self
                    .ir
                    .semantics
                    .trivia
                    .policies
                    .iter()
                    .position(|p| p.id == insertion.policy_id)
                    .unwrap();
                writeln!(
                    s,
                    "let trivia=self.trivia_{p}::<{mode}>({var}.state);{var}=self.combine({var},trivia);"
                )
                .unwrap();
            }
        }
        s
    }
}
pub(crate) fn suffix(mode: bool) -> &'static str {
    if mode {
        "m"
    } else {
        "c"
    }
}
/// custom ADAPTER を持つ文法か（#164 の bindings 入口を出す条件）。
pub(crate) fn custom_adapters(ir: &GrammarIr) -> bool {
    ir.semantics.tokens.iter().any(|t| {
        matches!(
            t.spec,
            TokenSpec::Adapter {
                binding: TokenAdapter::Custom { .. },
                ..
            }
        )
    })
}

/// `@namePredicate` を持つ文法か（#180）。
pub(crate) fn name_predicates(ir: &GrammarIr) -> bool {
    ir.required_features
        .contains(&RequiredFeature::NamePredicates)
}
/// `@predicate` を持つ文法か（#179）。
pub(crate) fn semantic_predicates(ir: &GrammarIr) -> bool {
    ir.required_features
        .contains(&RequiredFeature::SemanticPredicates)
}
/// parse bindings の入口（`parse_entry_with_bindings`）を出すか。custom ADAPTER の context（#164）と
/// 名前 snapshot（#180）が bindings を読む。述語（#179）の入口も bindings を受け取る。
pub(crate) fn bindings_entry(ir: &GrammarIr) -> bool {
    custom_adapters(ir) || name_predicates(ir) || semantic_predicates(ir)
}
/// 述語の規則本体の choice が先読み token の候補を選んだとき、その候補の範囲（byte 長）を記録する
/// （Classic は choice が返した token を候補にする）。choice ごとに、候補（IR の順）の先読みの長さ。
pub(crate) fn returned_lookaheads(ir: &GrammarIr, choice: &ExprId) -> Option<Vec<Option<usize>>> {
    let rule = ir
        .semantics
        .rules
        .iter()
        .find(|r| r.body == *choice && r.annotations.iter().any(|a| a.name == "predicate"))?;
    let ExprNode::Choice { alternatives, .. } = &ir
        .semantics
        .expressions
        .iter()
        .find(|e| e.id == rule.body)?
        .node
    else {
        return None;
    };
    let lengths: Vec<Option<usize>> = alternatives
        .iter()
        .map(|alt| {
            let ExprNode::TokenRef { symbol_id } =
                &ir.semantics.expressions.iter().find(|e| e.id == *alt)?.node
            else {
                return None;
            };
            let token = ir
                .semantics
                .tokens
                .iter()
                .find(|t| t.symbol_id == *symbol_id)?;
            match &token.spec {
                TokenSpec::Lookahead { pattern } => Some(pattern.len()),
                _ => None,
            }
        })
        .collect();
    lengths.iter().any(Option::is_some).then_some(lengths)
}
/// 文法の名前 snapshot の requirement（id, version）を初出順に。
pub(crate) fn name_requirements(ir: &GrammarIr) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for rule in &ir.semantics.rules {
        for p in rule
            .annotations
            .iter()
            .filter_map(ubnfc_front::names::NamePredicate::from_annotation)
        {
            if !out.iter().any(|(id, _)| *id == p.snapshot) {
                out.push((p.snapshot, p.version));
            }
        }
    }
    out
}
/// 入口の規則を呼ぶ式。名前 snapshot を要求する文法では、先に入口で requirement を検証する（#180）。
fn entry_call(ir: &GrammarIr, rule: usize) -> String {
    if semantic_predicates(ir) {
        // #179: 述語の registry に文法の全 requirement があるかを先に入口で確かめる。
        format!("match parser.predicate_entry(State::default()) {{Some(step)=>step,None=>parser.r{rule}_c(State::default())}}")
    } else if name_predicates(ir) {
        format!("match parser.name_entry(State::default()) {{Some(step)=>step,None=>parser.r{rule}_c(State::default())}}")
    } else {
        format!("parser.r{rule}_c(State::default())")
    }
}

const BINDINGS_ENTRY: &str = "/// 解析前に固定した parse bindings を custom ADAPTER の context から読めるようにして解析する（#164）。\n\
/// bindings は解析中に変わらない。診断付きの再解析・深さの再試行も同じ snapshot を使う。\n\
pub fn parse_entry_with_bindings(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions,bindings:&ParseBindings)->Result<ParseResult,&'static str> {\n\
let mut base=RejectExtern;\n\
let mut scanner=BindingScanner{inner:&mut base,bindings};\n\
let (result,stack_exhausted)=parse_entry_budget(grammar,entry,text,options,&mut scanner,NATIVE_STACK_SENTINEL_BYTES)?;\n\
if result.ok || !stack_exhausted {return Ok(result);}\n\
#[cfg(not(target_arch = \"wasm32\"))]\n\
{\n\
let budget=escalated_stack_budget(options.max_depth);\n\
let stack_bytes=escalated_thread_stack_bytes(options.max_depth);\n\
std::thread::scope(|scope| {\n\
std::thread::Builder::new().stack_size(stack_bytes)\n\
.spawn_scoped(scope, move || {\n\
let mut base=RejectExtern;\n\
let mut scanner=BindingScanner{inner:&mut base,bindings};\n\
parse_entry_budget(grammar,entry,text,options,&mut scanner,budget)\n\
})\n\
.expect(\"spawn escalated parser thread\")\n\
.join()\n\
.unwrap_or_else(|payload| std::panic::resume_unwind(payload))\n\
}).map(|(result,_)| result)\n\
}\n\
#[cfg(target_arch = \"wasm32\")]\n\
Ok(result)\n\
}\n";

/// #270: `support_module` のとき、文法の `mod.rs` で `pub mod rt;` の代わりに置く。共通部分の `rt` を使い、
/// 版の印をコンパイル時に照合する（別の版の ubnfc の共通部分と混ざったら、ここで止まる）。
const SUPPORT_CHECK: &str = r#"pub use __PATH__::rt;
// #270: 共有する共通部分の版の印を、コンパイル時に照合する（別の版の ubnfc の共通部分と混ざったら、ここで止まる）。
const _: () = assert!(
    ubnfc_support_matches(__PATH__::UBNFC_SUPPORT_FINGERPRINT),
    "ubnfc の共通部分の版が合いません: このパーサーは指紋 __FINGERPRINT__ の共通部分で生成されました。同じ版の ubnfc で、共通部分と全部の文法を生成し直してください。"
);
const fn ubnfc_support_matches(found: &str) -> bool {
    let (found, expected) = (found.as_bytes(), "__FINGERPRINT__".as_bytes());
    if found.len() != expected.len() {
        return false;
    }
    let mut i = 0;
    while i < found.len() {
        if found[i] != expected[i] {
            return false;
        }
        i += 1;
    }
    true
}
"#;

/// 文法によらない実行時の部品（`rt/*.rs`）。文法ごとの出力と、共有する共通部分（#270）の両方が使う。
fn rt_files() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert(
        "rt/mod.rs".into(),
        "pub mod cursor;\npub mod input;\npub mod memo;\npub mod diag;\npub mod lexcache;\npub mod scope;\n".into(),
    );
    for (name, text) in [
        ("cursor", include_str!("../templates/cursor.rs")),
        ("input", include_str!("../templates/input.rs")),
        ("memo", include_str!("../templates/memo.rs")),
        ("diag", include_str!("../templates/diag.rs")),
        ("lexcache", include_str!("../templates/lexcache.rs")),
        ("scope", include_str!("../templates/scope.rs")),
    ] {
        files.insert(format!("rt/{name}.rs"), text.into());
    }
    files
}

/// #270: 共通部分の指紋。`rt/*.rs` の相対パスと内容の FNV-1a 64 bit の 16 進（依存を足さないため暗号学的な hash は
/// 使わない。目的は別の版の取り違えの検出）。
pub(crate) fn support_fingerprint() -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for (name, text) in rt_files() {
        for byte in name.bytes().chain([0]).chain(text.bytes()).chain([0]) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

/// #270: 複数の文法が共有する共通部分。`mod.rs`（`rt` と版の印）と `rt/*.rs`。
pub(crate) fn support() -> GeneratedCrate {
    let mut files = rt_files();
    files.insert(
        "mod.rs".into(),
        format!(
            "// Generated by ubnfc-rust; 複数の文法が共有する共通部分（#270）。\n\
#![forbid(unsafe_code)]\n\
// 共有する文法の組み合わせによっては、使わない部品がある。\n\
#![allow(dead_code)]\n\
pub mod rt;\n\
/// 共通部分の版の印（`rt` のソースの指紋）。`support_module` で生成した各文法の `mod.rs` が、コンパイル時に照合する。\n\
pub const UBNFC_SUPPORT_FINGERPRINT: &str = \"{}\";\n",
            support_fingerprint()
        ),
    );
    GeneratedCrate { files }
}

/// `support_module` の path（`crate::a::b` など）を確かめる。
fn support_module_path(path: &str) -> Result<(), EmitError> {
    let valid = !path.is_empty()
        && path.split("::").enumerate().all(|(i, segment)| {
            let mut chars = segment.chars();
            let identifier = chars
                .next()
                .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
                && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
                && segment != "_";
            let keyword = matches!(
                segment,
                "as" | "async"
                    | "await"
                    | "break"
                    | "const"
                    | "continue"
                    | "dyn"
                    | "else"
                    | "enum"
                    | "extern"
                    | "false"
                    | "fn"
                    | "for"
                    | "if"
                    | "impl"
                    | "in"
                    | "let"
                    | "loop"
                    | "match"
                    | "mod"
                    | "move"
                    | "mut"
                    | "pub"
                    | "ref"
                    | "return"
                    | "static"
                    | "struct"
                    | "trait"
                    | "true"
                    | "type"
                    | "unsafe"
                    | "use"
                    | "where"
                    | "while"
                    | "abstract"
                    | "become"
                    | "box"
                    | "do"
                    | "final"
                    | "gen"
                    | "macro"
                    | "override"
                    | "priv"
                    | "try"
                    | "typeof"
                    | "unsized"
                    | "virtual"
                    | "yield"
                    | "Self"
            );
            let prefix = matches!(segment, "crate" | "self") && i == 0 || segment == "super";
            identifier && (!keyword && !matches!(segment, "crate" | "self" | "super") || prefix)
        });
    if valid {
        Ok(())
    } else {
        Err(EmitError::InvalidOption(format!(
            "support_module must be a Rust module path (e.g. crate::ubnfc_support): {path:?}"
        )))
    }
}

pub(crate) fn generate(ir: &GrammarIr, options: &EmitOptions) -> Result<GeneratedCrate, EmitError> {
    if let Some(path) = &options.support_module {
        support_module_path(path)?;
    }
    let options = EmitOptions {
        emit_lsp: options.emit_lsp || options.emit_dap,
        ..options.clone()
    };
    crate::editor::declaration_contexts(ir, &options)?;
    let g = Generator::new(ir);
    let mut files = BTreeMap::new();
    let mut root=String::from("// Generated by ubnfc-rust; deterministic Grammar IR v1.\n#![forbid(unsafe_code)]\npub mod api;\npub mod ast;\npub mod metadata;\npub mod evaluator;\npub mod rt;\nmod parser;\n#[allow(dead_code)]\nmod runtime;\n#[allow(unused_imports)]\npub use api::*;\n#[allow(unused_imports)]\npub use ast::Ast;\n#[allow(unused_imports)]\npub use ast::tree::AstTree;\n#[allow(unused_imports)]\npub use parser::{parse,parse_with_options,parse_with_scanner,parse_entry_with_options};\n#[allow(unused_imports)]\npub use parser::{cursor_contexts,cursor_contexts_entry};\n");
    if ir.semantics.lexing.iter().any(|p| !p.scannerless) {
        root.push_str("pub fn parse_with_lexing(text:&str,mode:LexingMode)->ParseResult {parse_with_options(text,ParseOptions{lexing_mode:mode,collect_lexemes:true,..Default::default()})}\n");
    }
    if let Some(documentation) = &options.documentation {
        for line in documentation.lines() {
            writeln!(root, "// {line}").unwrap();
        }
    }
    if options.emit_lsp {
        root.push_str("mod protocol_stdio;\npub mod lsp;\n");
    }
    if options.emit_dap {
        root.push_str("pub mod dap;\n");
    }
    if options.emit_lsp || options.emit_editor {
        root.push_str(
            "#[allow(dead_code)] pub mod editor_json;\n#[allow(dead_code)] mod editor_support;\n#[allow(dead_code)] mod messages;\n",
        );
    }
    if options.emit_editor || options.emit_lsp {
        root.push_str("pub mod editor;\n");
    }
    if options.emit_editor_cst || options.emit_driver {
        // #186: 意味規則の入力にするエディタ用の CST（`editor_cst.rs`）。
        root.push_str("pub mod editor_cst;\n");
        files.insert("editor_cst.rs".into(), editor_cst_module(ir));
    }
    let adapters = ir
        .required_features
        .contains(&RequiredFeature::TokenAdapters);
    let mut api = include_str!("../templates/api.rs").to_owned();
    if adapters {
        root.push_str("mod adapter_fence;\n");
        files.insert(
            "adapter_fence.rs".into(),
            include_str!("../templates/adapter_fence.rs").into(),
        );
        api.push_str(include_str!("../templates/token_adapter_api.rs"));
    }
    if bindings_entry(ir) {
        root.push_str("#[allow(unused_imports)]\npub use parser::parse_entry_with_bindings;\n");
        api.push_str(include_str!("../templates/binding_scanner.rs"));
    }
    if semantic_predicates(ir) {
        // #179: 述語の registry は scanner が運ぶ（parse bindings と同じく解析中に変わらない）。
        root.push_str("#[allow(unused_imports)]\npub use parser::parse_entry_with_predicates;\n");
        api = api.replacen(
            "    fn bindings(&self) -> Option<&ParseBindings> {\n        None\n    }\n}",
            "    fn bindings(&self) -> Option<&ParseBindings> {\n        None\n    }\n    /// `@predicate` の registry（#179）。既定は無し（入口で `predicate_missing`）。\n    fn predicates(&self) -> Option<&SemanticPredicates> {\n        None\n    }\n}",
            1,
        );
        api.push_str(include_str!("../templates/predicates_api.rs"));
    }
    if let Some(embedding) = ubnfc_front::embedding::from_ir(ir)
        .map_err(|e| EmitError::InvalidIr(format!("embedding: {e}")))?
    {
        // #183: bounded 子文法 provider と領域の木（`embedded.rs`）。
        root.push_str(
            "pub mod embedded;\n#[allow(unused_imports)]\npub use embedded::embedded_grammar;\n",
        );
        let mut module = embedded_module(&embedding);
        if adapters {
            // #184: shared-input 呼出しを既存の custom ADAPTER の provider から使う口。
            module.push_str(include_str!("../templates/shared_calls_adapter.rs"));
        }
        files.insert("embedded.rs".into(), module);
    }
    if ir.semantics.source_projection.is_some() {
        root.push_str("#[allow(unused_imports)]\npub use parser::{parse_mapped_entry, parse_mapped_tree, parse_mapped_with_scanner};\n");
        api.push_str(include_str!("../templates/mapped_api.rs"));
    }
    files.insert("mod.rs".into(), root);
    files.insert("api.rs".into(), api);
    files.insert("ast.rs".into(), crate::ast::generate(ir)?);
    files.insert("metadata.rs".into(), crate::metadata::generate(ir));
    files.insert("evaluator.rs".into(), crate::evaluator::generate(ir)?);
    let mut runtime = include_str!("../templates/runtime.rs").to_owned();
    if ir
        .semantics
        .tokens
        .iter()
        .any(|t| matches!(t.spec, TokenSpec::Declarative { .. }))
        || ir.semantics.trivia.policies.iter().any(|p| {
            p.effective_delimiter_set
                .iter()
                .any(|d| matches!(d, Delimiter::Lexical { .. }))
        })
    {
        runtime.push_str("\npub mod lexical_program {\n");
        runtime.push_str(include_str!("../templates/declarative.rs").trim_start_matches("//! Atomic lexical programs generated from UBNF. Matching has no host-context side effects.\n"));
        runtime.push_str("\n}\n");
    }
    if adapters {
        runtime.push_str("\nuse super::adapter_fence;\n");
        runtime.push_str(include_str!("../templates/token_adapter.rs"));
    }
    if name_predicates(ir) {
        runtime.push_str(include_str!("../templates/names.rs"));
        runtime.push_str("pub(crate) const NAME_REQUIREMENTS: &[NameRequirement] = &[\n");
        for (id, version) in name_requirements(ir) {
            writeln!(
                runtime,
                "NameRequirement {{ id: {id:?}, version: {version:?}, missing: {:?}, invalid: {:?}, unresolved: {:?} }},",
                format!("name snapshot {id}@{version}"),
                format!("valid immutable name snapshot {id}"),
                format!("resolved name in snapshot {id}@{version}"),
            )
            .unwrap();
        }
        runtime.push_str("];\n");
    }
    if semantic_predicates(ir) {
        runtime.push_str(include_str!("../templates/predicates.rs"));
        runtime.push_str("pub(crate) const PREDICATE_REQUIREMENTS: &[PredicateRequirement] = &[\n");
        for name in ubnfc_front::predicates::requirements(&ir.semantics) {
            writeln!(
                runtime,
                "PredicateRequirement {{ name: {name:?}, missing: {:?}, error: {:?}, source: {:?} }},",
                format!("registered predicate {name}"),
                format!("predicate {name} completed normally"),
                format!("input-backed candidate for predicate {name}"),
            )
            .unwrap();
        }
        runtime.push_str("];\n");
    }
    runtime.push_str(&crate::ll1::generate(&g));
    runtime.push_str(&crate::lexical::generate(&g));
    runtime.push_str(&crate::mapping::generate(&g)?);
    if let Some(projection) = &ir.semantics.source_projection {
        crate::mapped::runtime(&g, projection, &mut runtime);
    }
    files.insert("runtime.rs".into(), runtime);
    if options.support_module.is_none() {
        files.extend(rt_files());
    }
    let mut manifest = crate::driver::MANIFEST.to_owned();
    if options.emit_driver {
        manifest.push_str(crate::driver::BIN);
        files.insert("src/bin/driver.rs".into(), crate::driver::generate(ir));
        files.insert(
            "src/bin/driver_json.rs".into(),
            include_str!("../templates/driver_json.rs").into(),
        );
    }
    if options.emit_lsp {
        manifest.push_str("\n[[bin]]\nname = \"lsp\"\npath = \"src/bin/lsp.rs\"\n");
        files.insert(
            "protocol_stdio.rs".into(),
            include_str!("../templates/protocol_stdio.rs").into(),
        );
        let mut lsp = include_str!("../templates/lsp.rs").to_owned();
        lsp.push_str("\nuse super::editor_support::{rule_name, written};\n");
        let ubnf = ir
            .grammar_units
            .iter()
            .any(|g| g.id == ir.entry.grammar_id && g.name == "UBNF");
        writeln!(lsp, "const UBNF_SERVER: bool = {ubnf};").unwrap();
        files.insert(
            "lsp_validation.rs".into(),
            include_str!("../templates/lsp_validation.rs").into(),
        );
        files.insert(
            "lsp_catalog.rs".into(),
            include_str!("../templates/lsp_catalog.rs").into(),
        );
        files.insert("lsp.rs".into(), lsp);
        files.insert(
            "lsp_extensions.rs".into(),
            include_str!("../templates/lsp_extensions.rs").into(),
        );
        files.insert(
            "lsp_schedule.rs".into(),
            include_str!("../templates/lsp_schedule.rs").into(),
        );
        files.insert(
            "lsp_regions.rs".into(),
            include_str!("../templates/lsp_regions.rs").into(),
        );
        files.insert(
            "editor_json.rs".into(),
            include_str!("../templates/driver_json.rs").into(),
        );
        files.insert("src/bin/lsp.rs".into(), "fn main() -> std::io::Result<()> { let code=ubnfc_generated::lsp::main_stdio()?; std::process::exit(code) }\n".into());
    }
    if options.emit_dap {
        crate::dap::generate(ir, &mut files, &mut manifest);
    }
    crate::editor::generate(ir, &options, &mut files, &mut manifest);
    files.insert("Cargo.toml".into(), manifest);
    if let Some(path) = &options.support_module {
        // #270: 共通部分（rt）は別のモジュールを使う。出力はモジュールとして取り込むので、crate として使うための
        // Cargo.toml と bin（crate 名 `ubnfc_generated` を前提にする）は出さない。
        files.retain(|name, _| name != "Cargo.toml" && !name.starts_with("src/bin/"));
        let fingerprint = support_fingerprint();
        let root = files.get_mut("mod.rs").expect("root module");
        assert!(root.contains("pub mod rt;\n"), "root module declares rt");
        *root = root.replacen(
            "pub mod rt;\n",
            &SUPPORT_CHECK
                .replace("__PATH__", path)
                .replace("__FINGERPRINT__", &fingerprint),
            1,
        );
    }
    let mut p = String::from(
        "//! IR の expression/rule ごとの静的関数。c=consumed, m=matchOnly。\n\
#![allow(dead_code, unused_mut)]\n\
use super::api::*;\n\
use super::runtime::*;\n\
#[allow(unused_imports)]\n\
use super::rt::{diag::Diag,memo::Key};\n\
pub fn parse(text:&str)->ParseResult {parse_with_options(text,ParseOptions::default())}\n\
// issue #35 / D-070: 既定呼出しは呼出し元 thread の上で保守的な native stack 番兵\n\
// （NATIVE_STACK_SENTINEL_BYTES、呼出し元が明示的に小さい stack で呼んでも安全な値）の\n\
// まま解析する。番兵に max_depth より先に当たった（＝呼出し元の stack が小さいだけで、\n\
// 論理上限にはまだ余裕がある）ときだけ、max_depth から見積もった十分な stack を持つ\n\
// 専用 thread で 1 度だけ解析し直す。外部 TokenScanner を受け取る parse_with_scanner は\n\
// 任意の状態を持つ scanner を thread 境界へ渡せないためこの対象外（既知の制約）。\n\
pub fn parse_with_options(text:&str,options:ParseOptions)->ParseResult {\n\
let (result,stack_exhausted)=parse_with_options_budget(text,options,NATIVE_STACK_SENTINEL_BYTES);\n\
if result.ok || !stack_exhausted {return result;}\n\
parse_with_options_escalated(text,options)\n\
}\n\
/// #269: カーソルの位置で書いている規則と capture（既定の入口）。\n\
pub fn cursor_contexts(text:&str,cursor_cp:usize)->Vec<CursorContext> {\n\
CursorContext::at(text,cursor_cp,|head| parse_with_options(head,CursorContext::options(ParseOptions::default())))\n\
}\n\
/// #269: 同じ。入口と解析の方針を選ぶ。\n\
pub fn cursor_contexts_entry(grammar:&str,entry:Option<&str>,text:&str,cursor_cp:usize,options:ParseOptions)->Result<Vec<CursorContext>,&'static str> {\n\
let head=CursorContext::head(text,cursor_cp);\n\
Ok(CursorContext::of(head,&parse_entry_with_options(grammar,entry,head,CursorContext::options(options))?))\n\
}\n\
// issue #65 / D-070 wasm: wasm32 には OS スレッドの stack size 制御が無く\n\
// （`wasm32-unknown-unknown` は既定で `std::thread` 自体を欠く）、この escalation は\n\
// コンパイルできない。生成物は依存ゼロ・std のみのままにするため wasm32 では\n\
// escalation を丸ごとコンパイル対象から外し、番兵budget（NATIVE_STACK_SENTINEL_BYTES）\n\
// の結果、つまり既に \"maximum parse depth exceeded\" が入った診断へそのまま fallback する\n\
// （crash しない。D-070 の契約どおり）。\n\
#[cfg(not(target_arch = \"wasm32\"))]\n\
fn parse_with_options_escalated(text:&str,options:ParseOptions)->ParseResult {\n\
let budget=escalated_stack_budget(options.max_depth);\n\
let stack_bytes=escalated_thread_stack_bytes(options.max_depth);\n\
std::thread::scope(|scope| {\n\
std::thread::Builder::new().stack_size(stack_bytes)\n\
.spawn_scoped(scope, move || parse_with_options_budget(text,options,budget).0)\n\
.expect(\"spawn escalated parser thread\")\n\
.join()\n\
.unwrap_or_else(|payload| std::panic::resume_unwind(payload))\n\
})\n\
}\n\
#[cfg(target_arch = \"wasm32\")]\n\
fn parse_with_options_escalated(text:&str,options:ParseOptions)->ParseResult {\n\
parse_with_options_budget(text,options,NATIVE_STACK_SENTINEL_BYTES).0\n\
}\n\
fn parse_with_options_budget(text:&str,options:ParseOptions,budget:usize)->(ParseResult,bool) {\n\
parse_with_scanner_budget(text,options,&mut RejectExtern,budget)\n\
}\n\
pub fn parse_with_scanner(text:&str,options:ParseOptions,scanner:&mut dyn TokenScanner)->ParseResult {\n\
parse_with_scanner_budget(text,options,scanner,NATIVE_STACK_SENTINEL_BYTES).0\n\
}\n\
fn parse_with_scanner_budget(text:&str,options:ParseOptions,scanner:&mut dyn TokenScanner,budget:usize)->(ParseResult,bool) {\n",
    );
    // fast mode（診断を記録しない）で解析し、診断が要る結果なら同じ入力を診断モードで解析し直す。
    writeln!(
        p,
        "// 診断は const DIAG で単相化する（D-036）。要求されていれば診断 session で 1 度だけ走り、\n// そうでなければ fast session で走って、診断が要る結果のときだけ診断 session で解析し直す（D-023）。\nif options.diagnostics {{\nlet mut parser=Session::<true>::new(text,options,scanner,budget);\nlet step={entry};\nlet stack_exhausted=parser.stack_sentinel_tripped();\nreturn (parser.finish(step),stack_exhausted);\n}}\nlet mut parser=Session::<false>::new(text,options,&mut *scanner,budget);\nlet step={entry};\nlet stack_exhausted=parser.stack_sentinel_tripped();\nlet (result,escalate)=parser.finish_checked(step);\nif !escalate {{return (result,stack_exhausted);}}\nlet diag_options=ParseOptions{{diagnostics:true,..options}};\nlet mut parser=Session::<true>::new(text,diag_options,scanner,budget);\nlet step={entry};\nlet stack_exhausted=stack_exhausted || parser.stack_sentinel_tripped();\n(parser.finish(step),stack_exhausted)\n}}",
        entry = entry_call(ir, g.rules[ir.entry.rule_id.as_str()])
    )
    .unwrap();
    if bindings_entry(ir) {
        // #164: 解析前に固定した parse bindings を custom ADAPTER の context・名前 snapshot へ渡す入口。
        // driver の scanner_hook が切り出す範囲（parse_entry_with_options から Session impl まで）の外に置く。
        p.push_str(BINDINGS_ENTRY);
    }
    if ir.semantics.source_projection.is_some() {
        p.push_str(&crate::mapped::entries(ir));
    }
    if semantic_predicates(ir) {
        // #179: 同じ入口に、解析前に固定した述語の registry を足したもの。
        p.push_str(
            &BINDINGS_ENTRY
                .replacen("/// 解析前に固定した parse bindings を custom ADAPTER の context から読めるようにして解析する（#164）。", "/// 解析前に固定した parse bindings と `@predicate` の registry（#179）で解析する。None は未登録（入口で `predicate_missing`）。", 1)
                .replacen("pub fn parse_entry_with_bindings(", "pub fn parse_entry_with_predicates(", 1)
                .replacen("bindings:&ParseBindings)", "bindings:&ParseBindings,predicates:Option<&SemanticPredicates>)", 1)
                .replace(
                    "let mut scanner=BindingScanner{inner:&mut base,bindings};",
                    "let mut binding=BindingScanner{inner:&mut base,bindings};\nlet mut scanner=PredicateScanner{inner:&mut binding,predicates};",
                ),
        );
    }
    p.push_str("fn entry_step<const DIAG: bool>(parser:&mut Session<'_,DIAG>,grammar:&str,entry:Option<&str>)->Result<Step,&'static str> {\nOk(match (grammar,entry) {\n");
    for unit in &ir.grammar_units {
        let roots = ir
            .semantics
            .rules
            .iter()
            .filter(|rule| {
                rule.annotations.iter().any(|a| a.name == "root")
                    && ir
                        .semantics
                        .symbols
                        .iter()
                        .any(|s| s.id == rule.symbol_id && s.grammar_id == unit.id)
            })
            .collect::<Vec<_>>();
        let root = match roots.as_slice() {
            [rule] => Some(rule.symbol_id.as_str()),
            [] if unit.id == ir.entry.grammar_id => Some(ir.entry.rule_id.as_str()),
            _ => None,
        };
        if let Some(root) = root {
            writeln!(
                p,
                "({:?},None)=>{},",
                unit.name,
                entry_call(ir, g.rules[root])
            )
            .unwrap();
        }
    }
    for (i, rule) in ir.semantics.rules.iter().enumerate() {
        let symbol = ir
            .semantics
            .symbols
            .iter()
            .find(|s| s.id == rule.symbol_id)
            .expect("rule symbol");
        let unit = ir
            .grammar_units
            .iter()
            .find(|g| g.id == symbol.grammar_id)
            .expect("rule grammar");
        writeln!(
            p,
            "({:?},Some({:?}))=>{},",
            unit.name,
            symbol.name,
            entry_call(ir, i)
        )
        .unwrap();
    }
    p.push_str(
        "_=>return Err(\"unsupported grammar or entry\"),})}\n\
// D-070: `parse_entry_budget` / `parse_entry_escalated` は `parse_entry_with_options` より\n\
// 前に置く。driver.rs の scanner_hook / examples/p4-rust の build.rs はこの関数を\n\
// テキストごと切り出して `parse_entry_with_scanner` へ改名するので、その範囲に\n\
// この 2 つを含めない（含めると全文を丸ごと差し込む方の写しと二重定義になる）。\n\
fn parse_entry_budget(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions,scanner:&mut dyn TokenScanner,budget:usize)->Result<(ParseResult,bool),&'static str> {\n\
if options.diagnostics {\n\
let mut parser=Session::<true>::new(text,options,scanner,budget);\n\
let step=entry_step(&mut parser,grammar,entry)?;\n\
let stack_exhausted=parser.stack_sentinel_tripped();\n\
return Ok((parser.finish(step),stack_exhausted));\n\
}\n\
let mut parser=Session::<false>::new(text,options,scanner,budget);\n\
let step=entry_step(&mut parser,grammar,entry)?;\n\
let stack_exhausted=parser.stack_sentinel_tripped();\n\
let (result,escalate)=parser.finish_checked(step);\n\
if !escalate {return Ok((result,stack_exhausted));}\n\
let diag_options=ParseOptions{diagnostics:true,..options};\n\
let mut parser=Session::<true>::new(text,diag_options,scanner,budget);\n\
let step=entry_step(&mut parser,grammar,entry)?;\n\
let stack_exhausted=stack_exhausted || parser.stack_sentinel_tripped();\n\
Ok((parser.finish(step),stack_exhausted))\n\
}\n\
// issue #35 / D-070: native stack 番兵に max_depth より先へ当たった（＝呼出し元 thread の\n\
// stack が小さいだけ）ときだけ、max_depth から見積もった十分な stack を持つ専用 thread で\n\
// 1 度だけ解析し直す。RejectExtern は状態を持たないので thread をまたいで再構築してよい。\n\
#[cfg(not(target_arch = \"wasm32\"))]\n\
fn parse_entry_escalated(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions)->Result<ParseResult,&'static str> {\n\
let budget=escalated_stack_budget(options.max_depth);\n\
let stack_bytes=escalated_thread_stack_bytes(options.max_depth);\n\
std::thread::scope(|scope| {\n\
std::thread::Builder::new().stack_size(stack_bytes)\n\
.spawn_scoped(scope, move || {\n\
let mut scanner=RejectExtern;\n\
parse_entry_budget(grammar,entry,text,options,&mut scanner,budget)\n\
})\n\
.expect(\"spawn escalated parser thread\")\n\
.join()\n\
.unwrap_or_else(|payload| std::panic::resume_unwind(payload))\n\
}).map(|(result,_)| result)\n\
}\n\
// issue #65 / D-070 wasm: wasm32 では escalation を丸ごとコンパイル対象から外し、番兵\n\
// budget（NATIVE_STACK_SENTINEL_BYTES）での再解析結果、つまり既に \"maximum parse depth\n\
// exceeded\" が入った診断へそのまま fallback する（crash しない。D-070 の契約どおり）。\n\
#[cfg(target_arch = \"wasm32\")]\n\
fn parse_entry_escalated(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions)->Result<ParseResult,&'static str> {\n\
let mut scanner=RejectExtern;\n\
parse_entry_budget(grammar,entry,text,options,&mut scanner,NATIVE_STACK_SENTINEL_BYTES).map(|(result,_)| result)\n\
}\n\
pub fn parse_entry_with_options(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions)->Result<ParseResult,&'static str> {\n\
let mut scanner=RejectExtern;\n\
let (result,stack_exhausted)=parse_entry_budget(grammar,entry,text,options,&mut scanner,NATIVE_STACK_SENTINEL_BYTES)?;\n\
if result.ok || !stack_exhausted {return Ok(result);}\n\
/*STACK_ESCALATION*/parse_entry_escalated(grammar,entry,text,options)/*STACK_ESCALATION*/\n\
}\n\
impl<const DIAG: bool> Session<'_, DIAG> {\n",
    );
    p.push_str(&g.scan_source);
    p.push_str(&crate::ll1::scanners(&g));
    for (i, rule) in ir.semantics.rules.iter().enumerate() {
        for mode in [false, true] {
            if !g.modes.contains(&(g.expr[rule.body.as_str()], mode)) {
                continue;
            }
            let recovery = ir
                .semantics
                .recovery
                .iter()
                .find(|r| r.rule_id == rule.symbol_id);
            writeln!(p,"fn r{i}_{}(&mut self,state:State)->Step {{ if let Some(limit)=self.enter_rule(state) {{return limit;}}self.statistics.rule_evaluations+=1;let mark=self.mark();",suffix(mode)).unwrap();
            if !ir.semantics.lexing.is_empty() {
                let profile =
                    ir.semantics.lexing.iter().position(|profile| {
                        !profile.scannerless
                            && ir.semantics.symbols.iter().any(|s| {
                                s.id == rule.symbol_id && s.grammar_id == profile.grammar_id
                            })
                    });
                writeln!(p,"if self.depth==1 {{self.token_stream_profile={};self.stream_profile={profile:?};if self.options.lexing_mode==LexingMode::TokensEager {{if let Some(profile)=self.stream_profile {{self.stream_at(profile,self.text.len());}}}}}}",profile.is_some()).unwrap();
            }
            if recovery.is_some() {
                // D-027: 回復診断の公開候補は「この規則の解析」に属するものだけなので、
                // 本体を表示診断の frame で囲む（Java `Session.recover` の enterExpression /
                // leaveRule と同じ範囲）。回復つきの規則は fast mode の対象外なので、
                // 診断を記録しない解析では `display_enter` / `display_leave` とも空になる。
                p.push_str("self.display_enter(state.consumed.max(state.matched));\n");
            }
            p.push_str(&crate::expressions::scope_events(
                &g,
                i,
                ScopeEffectEventsWhen::Entry,
                "EventId(0)",
                "state",
            ));
            // #178: 規則の本体の間だけ goal を切り替え、成功・失敗のどちらでも caller の goal に戻す。
            let goal = g.goals.rules.get(&rule.symbol_id);
            if let Some(goal) = goal {
                writeln!(
                    p,
                    "let goal=std::mem::replace(&mut self.lexical_goal,{goal});"
                )
                .unwrap();
            }
            writeln!(p, "let mut out={};", g.call(&rule.body, mode, "state")).unwrap();
            if goal.is_some() {
                p.push_str("self.lexical_goal=goal;\n");
            }
            if let Some(predicate) = rule
                .annotations
                .iter()
                .find_map(ubnfc_front::names::NamePredicate::from_annotation)
            {
                // #180: 本体の成功後に名前を引く。1 は raised failure（入口の失敗）、2 は既知の別種で
                // 現在位置の通常失敗（Classic `name_predicate`）。
                let sites: Vec<usize> = ir
                    .semantics
                    .captures
                    .iter()
                    .filter(|c| c.rule_id == rule.symbol_id && c.name == predicate.name && !c.skip)
                    .map(|c| g.sites[c.site_id.as_str()])
                    .collect();
                let requirement = name_requirements(ir)
                    .iter()
                    .position(|(id, _)| *id == predicate.snapshot)
                    .expect("name requirement");
                let kind = match predicate.kind.as_str() {
                    "type" => 0,
                    "value" => 1,
                    _ => 2,
                };
                let label = format!(
                    "{} name in snapshot {}@{}",
                    predicate.kind, predicate.snapshot, predicate.version
                );
                writeln!(
                    p,
                    "if out.ok {{match self.name_predicate(out.events,&{sites:?},state.position::<{mode}>(),{requirement},{kind}) {{0=>{{}},1=>{{self.restore(mark);out=self.fail(state,state.position::<{mode}>(),{label:?});}},_=>{{let pos=out.state.position::<{mode}>();self.restore(mark);self.display_fail(pos,{label:?});out=self.fail(state,pos,{label:?});}}}}}}"
                )
                .unwrap();
            }
            if let Some(name) = rule
                .annotations
                .iter()
                .find_map(ubnfc_front::predicates::name_of)
            {
                // #179: 本体の成功後に候補で述語を呼ぶ。1 は raised failure（入口の失敗）、2 は `false` で
                // 現在位置の通常失敗（Classic `semantic_predicate`）。choice が先読み token を返したときは
                // その範囲が候補になる。
                let index = ubnfc_front::predicates::requirements(&ir.semantics)
                    .iter()
                    .position(|n| n == name)
                    .expect("predicate requirement");
                let label = format!("predicate {name}");
                let returned = if returned_lookaheads(ir, &rule.body).is_some() {
                    format!("self.returned.take().map(|n|[state.position::<{mode}>(),state.position::<{mode}>()+n])")
                } else {
                    "None".to_owned()
                };
                writeln!(
                    p,
                    "if out.ok {{let returned={returned};match self.semantic_predicate(out.events,state.position::<{mode}>(),out.state.position::<{mode}>(),{index},returned) {{0=>{{}},1=>{{self.restore(mark);out=self.fail(state,state.position::<{mode}>(),{label:?});}},_=>{{let pos=out.state.position::<{mode}>();self.restore(mark);self.display_fail(pos,{label:?});out=self.fail(state,pos,{label:?});}}}}}}"
                )
                .unwrap();
            }
            p.push_str("if out.ok {\n");
            for when in [
                ScopeEffectEventsWhen::SuccessBeforeLeave,
                ScopeEffectEventsWhen::SuccessAfterLeave,
                ScopeEffectEventsWhen::AfterDeclarations,
            ] {
                p.push_str(&crate::expressions::scope_events(
                    &g,
                    i,
                    when,
                    "out.events",
                    "out.state",
                ));
            }
            if rule.annotations.iter().any(|a| a.name == "rightAssoc")
                && rule
                    .annotations
                    .iter()
                    .any(|a| matches!(a.name.as_str(), "interleave" | "whitespace" | "comment"))
            {
                p.push_str("let end=if self.depth>1 {self.significant_end(out.events).unwrap_or(out.state.consumed)} else {out.state.consumed};\n");
            } else {
                p.push_str("let end=out.state.consumed;\n");
            }
            writeln!(p,"out.events=self.event(Event::Rule {{rule:{i},span:[state.consumed,end],child:out.events,caps:(0,0)}});\n}} else {{ self.restore(mark); }}").unwrap();
            if let Some(recovery) = recovery {
                // 回復つき規則が自分の開始位置で失敗したときは、同期文字列も「そこで
                // 受け付けられたはずの候補」として載せる（Java `Session.rule` の
                // recoveryHints。旧実装の観測を `corpus/oracle/recovery-auto.json` が固定）。
                let sync: Vec<String> = recovery
                    .resolved_sync_patterns
                    .iter()
                    .map(|pattern| format!("'{pattern}'"))
                    .collect();
                if !sync.is_empty() {
                    writeln!(
                        p,
                        "if !out.ok && self.display_local_far()==Some(state.consumed.max(state.matched)) {{self.display_failures(state.consumed.max(state.matched),&{sync:?});}}"
                    )
                    .unwrap();
                }
            }
            writeln!(
                p,
                "if !out.ok {{self.display_failures(state.consumed.max(state.matched),&{:?});}}",
                g.display.rule(rule.symbol_id.as_str())
            )
            .unwrap();
            if let Some(recovery) = recovery {
                let mode_name = match recovery.mode {
                    RecoveryMode::Sync => "SYNC",
                    RecoveryMode::Auto => "AUTO",
                    RecoveryMode::Skip => "SKIP",
                };
                // recovery は葉を通らずに位置を進めるので、rule の出口で到達位置を記録する。
                // 同期文字列を消費するか・未検出時にどうするかは IR が正本（design §3.10）。
                let no_sync = match recovery.no_sync_action {
                    RecoveryNoSyncAction::Fail => "fail",
                    RecoveryNoSyncAction::ConsumeToEof => "consumeToEof",
                    RecoveryNoSyncAction::Succeed => "succeed",
                };
                writeln!(
                    p,
                    "if !out.ok {{out=self.recover::<{mode}>(state,out,{i},{mode_name:?},&{:?},{},{no_sync:?});}}self.display_leave();self.display_reach(out.state.consumed.max(out.state.matched));",
                    recovery.resolved_sync_patterns, recovery.consume_sync
                )
                .unwrap();
            }
            writeln!(
                p,
                "self.depth-=1;if !out.ok {{out.diag=self.diag_frame(state,out.diag);}}out.diag=self.diag_rule({i},out.diag);out\n}}"
            )
            .unwrap();
        }
    }
    for &(i, mode) in &g.modes {
        p.push_str(&crate::expressions::generate(&g, i, mode)?);
    }
    for &(i, mode) in &g.guards {
        p.push_str(&crate::predict::guard_function(&g, i, mode));
    }
    p.push_str(&crate::tokens::generate(&g)?);
    p.push_str(&crate::token_stream::generate(&g));
    p.push_str("}\n");
    files.insert("parser.rs".into(), p);
    for source in files.values_mut() {
        *source = source
            .replace("} if", "}\nif")
            .replace("}if", "}\nif")
            .replace("if out.ok {\n}\n", "");
    }
    Ok(GeneratedCrate { files })
}

/// エディタ用の CST の `editor_cst.rs`（#186）。runtime のひな形に、規則の名前の表と、再実行して
/// よい文法か（Extern の scanner を持たないか）を足す。
fn editor_cst_module(ir: &GrammarIr) -> String {
    let mut s = include_str!("../templates/editor_cst.rs").to_owned();
    s.push_str("const RULE_NAMES: &[(&str, &str)] = &[\n");
    for rule in &ir.semantics.rules {
        let symbol = ir
            .semantics
            .symbols
            .iter()
            .find(|symbol| symbol.id == rule.symbol_id);
        let name = symbol.map_or(rule.symbol_id.as_str(), |symbol| symbol.name.as_str());
        writeln!(s, "({:?}, {name:?}),", rule.symbol_id.as_str()).unwrap();
    }
    s.push_str("];\n");
    let external = ir
        .semantics
        .tokens
        .iter()
        .any(|t| matches!(t.spec, TokenSpec::Extern { .. }));
    writeln!(s, "const REPLAYABLE: bool = {};", !external).unwrap();
    s
}

/// `@embedded` / `@embedding` の文法の `embedded.rs`（#183）。runtime のひな形に、文法名・公開の入口・
/// 境界規則の束縛（symbol id、body の site id、language identity）を足す。
fn embedded_module(embedding: &ubnfc_front::embedding::IrEmbedding) -> String {
    let mut s = include_str!("../templates/embedded.rs").to_owned();
    writeln!(
        s,
        "\nconst EMBEDDED_GRAMMAR: &str = {:?};",
        embedding.grammar
    )
    .unwrap();
    writeln!(
        s,
        "const EMBEDDED_ENTRIES: &[&str] = &{:?};",
        embedding.entries
    )
    .unwrap();
    s.push_str("/// 境界規則の symbol id、body capture の site id、language / package / version / grammar / entry。\n");
    s.push_str("const EMBEDDED_BINDINGS: &[(&str, &str, [&str; 5])] = &[\n");
    for b in &embedding.bindings {
        writeln!(
            s,
            "    ({:?}, {:?}, {:?}),",
            b.rule_id, b.site_id, b.language
        )
        .unwrap();
    }
    s.push_str("];\n");
    s
}
