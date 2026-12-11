//! 写像された候補の snapshot（#189、D-150）。IR に `sourceProjection` があるときだけ、呼出し位置の
//! 記録（`Session::site`）と専用の入口（`parse_mapped_*`）を生成する。
use crate::emit::Generator;
use std::fmt::Write;
use ubnfc_front::ir::*;

/// 呼出し位置の深さ（式の添字 → 深さ）。
pub(crate) fn call_depths(ir: &GrammarIr) -> std::collections::BTreeMap<&str, u64> {
    ir.semantics
        .source_projection
        .iter()
        .flat_map(|p| &p.call_sites)
        .map(|site| (site.expr_id.as_str(), site.depth))
        .collect()
}

/// `runtime.rs` へ足す、規則ごとの性質の表と Session の実装。
pub(crate) fn runtime(g: &Generator<'_>, projection: &SourceProjection, runtime: &mut String) {
    for (from, to) in [
        ("    pub depth: usize,\n    stack_anchor", "    pub depth: usize,\n    /// 候補 snapshot の解析か（#189）。\n    pub snapshot: bool,\n    stack_anchor"),
        ("            depth: 0,\n            stack_anchor", "            depth: 0,\n            snapshot: false,\n            stack_anchor"),
    ] {
        assert!(runtime.contains(from), "runtime template");
        *runtime = runtime.replacen(from, to, 1);
    }
    runtime.push_str(include_str!("../templates/mapped.rs"));
    writeln!(
        runtime,
        "const MAPPED_DEPTH: u64 = {};",
        ubnfc_front::preferred::MAX_DEPTH
    )
    .unwrap();
    runtime.push_str("const MAPPED_RULES: &[MappedRule] = &[\n");
    for rule in &g.ir.semantics.rules {
        let candidate = projection
            .candidate_rules
            .iter()
            .find(|c| c.rule_id == rule.symbol_id);
        let node = g.ir.semantics.recipes.iter().any(|r| {
            r.rule_id == rule.symbol_id
                && !matches!(
                    r.kind,
                    RecipeKind::Transparent | RecipeKind::Text | RecipeKind::Skip
                )
        });
        let recovery =
            g.ir.semantics
                .recovery
                .iter()
                .any(|r| r.rule_id == rule.symbol_id);
        let sole = projection
            .call_sites
            .iter()
            .filter(|s| {
                g.ir.semantics.expressions[g.expr[s.expr_id.as_str()]].rule_id == rule.symbol_id
            })
            .find_map(|s| s.sole_depth.map(|sole| s.depth.saturating_sub(sole)))
            .unwrap_or(0);
        writeln!(
            runtime,
            "MappedRule {{ candidate: {}, skip: {}, node: {node}, recovery: {}, sole: {sole}, name: {:?} }},",
            candidate.is_some(),
            rule.skip,
            u64::from(recovery),
            candidate.and_then(|c| c.name.as_deref()),
        )
        .unwrap();
    }
    runtime.push_str("];\n");
}

/// `parser.rs` へ足す専用の入口。driver の scanner_hook が切り出す範囲の外に置く。
pub(crate) fn entries(ir: &GrammarIr) -> String {
    let grammar = &ir
        .grammar_units
        .iter()
        .find(|u| u.id == ir.entry.grammar_id)
        .expect("entry grammar")
        .name;
    include_str!("../templates/mapped_entry.rs").replacen(
        "MAPPED_GRAMMAR",
        &format!("{grammar:?}"),
        1,
    )
}

/// driver に `options.mapped` の対応を足す。
pub(crate) fn driver(ir: &GrammarIr, out: &mut String) {
    let scanner = "let mut base = ubnfc_generated::RejectExtern;\n        let mut scanner = ubnfc_generated::BindingScanner { inner: &mut base, bindings };\n        ";
    let call = "ubnfc_generated::parse_mapped_with_scanner(grammar, entry, input, parse, limits, &mut scanner)";
    let parse = if crate::emit::semantic_predicates(ir) {
        format!("DRIVER_PREDICATES.with(|p| {{\n        let registry = p.borrow();\n        {scanner}let mut scanner = ubnfc_generated::PredicateScanner {{ inner: &mut scanner, predicates: registry.as_ref() }};\n        {call}\n    }})")
    } else if crate::emit::bindings_entry(ir) {
        format!("{{\n        {scanner}{call}\n    }}")
    } else {
        "ubnfc_generated::parse_mapped_entry(grammar, entry, input, parse, limits)".to_owned()
    };
    let functions =
        include_str!("../templates/mapped_driver.rs").replacen("MAPPED_PARSE", &parse, 1);
    for (from, to) in [
        ("fn execute(", format!("{functions}fn execute(")),
        (
            "    let prefix = parse_registered(",
            "    let mapped = mapped_request(grammar, entry, input, options, ParseOptions { lexing_mode, max_depth, diagnostics, memo, ..Default::default() }, &bindings)?;\n    let prefix = parse_registered(".to_owned(),
        ),
        (
            "    // 構文成功でも、AST がなければ評価対象はない。",
            "    if let Some(mapped) = mapped {\n        fields.insert(\"mapped\".into(), mapped_json(&mapped.0, &mapped.1));\n        if let Some(previous) = RETAINED.with(|r| r.borrow_mut().replace(mapped)) {\n            fields.insert(\"mappedRetained\".into(), mapped_json(&previous.0, &previous.1));\n        }\n    }\n    // 構文成功でも、AST がなければ評価対象はない。".to_owned(),
        ),
    ] {
        assert!(out.contains(from), "driver template");
        *out = out.replacen(from, &to, 1);
    }
}
