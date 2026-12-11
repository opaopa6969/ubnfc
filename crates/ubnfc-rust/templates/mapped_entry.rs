/// 文法の入口で解析し、写像された候補の snapshot を作る（#189、D-150）。通常の解析の結果は変えない。
pub fn parse_mapped_tree(text: &str) -> Result<MappedTree, MappedError> {
    parse_mapped_entry(
        MAPPED_GRAMMAR,
        None,
        text,
        ParseOptions::default(),
        MappingLimits::default(),
    )
}
/// `parse_entry_with_options` と同じ入口の指定で、候補の snapshot を作る。
pub fn parse_mapped_entry(
    grammar: &str,
    entry: Option<&str>,
    text: &str,
    options: ParseOptions,
    limits: MappingLimits,
) -> Result<MappedTree, MappedError> {
    let mut scanner = RejectExtern;
    let (result, stack_exhausted) = mapped_budget(
        grammar,
        entry,
        text,
        options,
        limits,
        &mut scanner,
        NATIVE_STACK_SENTINEL_BYTES,
    );
    if result.is_ok() || !stack_exhausted {
        return result;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let budget = escalated_stack_budget(options.max_depth);
        let stack_bytes = escalated_thread_stack_bytes(options.max_depth);
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(stack_bytes)
                .spawn_scoped(scope, move || {
                    let mut scanner = RejectExtern;
                    mapped_budget(grammar, entry, text, options, limits, &mut scanner, budget).0
                })
                .expect("spawn escalated parser thread")
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
        })
    }
    #[cfg(target_arch = "wasm32")]
    result
}
/// 外部 scanner（parse bindings・述語の registry を運ぶものを含む）を使う入口。
pub fn parse_mapped_with_scanner(
    grammar: &str,
    entry: Option<&str>,
    text: &str,
    options: ParseOptions,
    limits: MappingLimits,
    scanner: &mut dyn TokenScanner,
) -> Result<MappedTree, MappedError> {
    mapped_budget(
        grammar,
        entry,
        text,
        options,
        limits,
        scanner,
        NATIVE_STACK_SENTINEL_BYTES,
    )
    .0
}
fn mapped_budget(
    grammar: &str,
    entry: Option<&str>,
    text: &str,
    options: ParseOptions,
    limits: MappingLimits,
    scanner: &mut dyn TokenScanner,
    budget: usize,
) -> (Result<MappedTree, MappedError>, bool) {
    // 候補の深さは式ごとに数えるので、式を畳む経路を使わない。
    let snapshot = ParseOptions {
        build_ast: true,
        ast_tree: false,
        lexical: false,
        occurrences: false,
        value_spans: false,
        collect_lexemes: false,
        diagnostics: false,
        scan: false,
        ll1: false,
        factor: false,
        ..options
    };
    let mut parser = Session::<false>::new(text, snapshot, &mut *scanner, budget);
    parser.snapshot = true;
    let step = match entry_step(&mut parser, grammar, entry) {
        Ok(step) => step,
        Err(message) => return (Err(MappedError::new(MappedStage::Entry, message)), false),
    };
    let stack_exhausted = parser.stack_sentinel_tripped();
    if let Some(result) = parser.mapped_tree(step, limits) {
        return (result, stack_exhausted);
    }
    // 失敗した段と診断は、通常の解析で決める。
    let options = ParseOptions {
        build_ast: false,
        ast_tree: false,
        lexical: false,
        occurrences: false,
        value_spans: false,
        ..options
    };
    match parse_entry_budget(grammar, entry, text, options, scanner, budget) {
        Err(message) => (Err(MappedError::new(MappedStage::Entry, message)), false),
        Ok((result, exhausted)) => {
            let (stage, message) = if !result.ok {
                (MappedStage::Parse, "syntax error")
            } else if !result.recoveries.is_empty() {
                (MappedStage::Recovery, "recovered input")
            } else {
                (MappedStage::Limit, "parse resource limit exceeded")
            };
            let error = MappedError {
                diagnostics: result.diagnostics,
                ..MappedError::new(stage, message)
            };
            (Err(error), stack_exhausted || exhausted)
        }
    }
}
