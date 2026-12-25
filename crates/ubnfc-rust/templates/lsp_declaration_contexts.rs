
// #276: 宣言の補完の種別（`--declaration-context`）。指定した生成だけが、この部分を `lsp_navigation.rs` の末尾に持つ。
// Java の `Completion.expectation` と `Symbols.inContext` と同じ決まりで、補完に出す宣言を絞る。

/// 規則が仮の識別子で解析を始められるかを確かめる名前。Java の `Completion.PROBE` と同じ。
const PROBE: &str = "ubnfc_completion_probe";

/// 宣言規則の種別が、カーソルの位置で試した catalog の context のどれかに合うか（Java の `inContext`）。
/// 種別を指定していない宣言規則は、どの位置にも出ない。
fn declared_in(declared: &[&str], contexts: &[&'static str]) -> bool {
    contexts.iter().any(|context| declared.contains(context))
}

fn probe_options() -> ParseOptions {
    ParseOptions {
        build_ast: false,
        ..Default::default()
    }
}

/// 規則が名前（識別子）から始められるか。仮の識別子を規則自身で解析し、その途中か終わりまで進めば真。
fn starts_with_name(rule: &str) -> bool {
    super::super::parse_entry_with_options(DECLARATION_GRAMMAR, Some(rule), PROBE, probe_options())
        .is_ok_and(|probe| probe.ok || probe.farthest_cp > 0)
}

/// 前半 `head` を解析し、最遠の失敗位置で試した catalog 規則の context を集める（Java の `Completion.expectation`）。
/// 最遠位置の規則とその祖先、そこで書ける終端を書く規則のうち名前から始められるものを見る。
/// 直前の記号（`.` など）と仮の識別子を catalog 規則自身で解析して参照になれば、その規則の context だけにする。
fn completion_contexts(head: &str) -> Vec<&'static str> {
    let parsed = parse_with_options(
        head,
        ParseOptions {
            build_ast: false,
            diagnostics: true,
            expected_terminals: true,
            ..Default::default()
        },
    );
    let diagnostics: Vec<_> = parsed.diagnostics.iter().chain(&parsed.hints).collect();
    let farthest = diagnostics.iter().map(|d| d.farthest_cp).max().unwrap_or(0);
    let mut contexts: Vec<&'static str> = Vec::new();
    let mut add = |context: &'static str| {
        if !contexts.contains(&context) {
            contexts.push(context);
        }
    };
    for d in diagnostics.into_iter().filter(|d| d.farthest_cp == farthest) {
        for rule in d.deepest_rule.iter().chain(&d.rule_path) {
            if let Some(context) = catalog_context(rule) {
                add(context);
            }
        }
        for c in &d.expected_contexts {
            if let Some(context) = catalog_context(c.rule).filter(|_| starts_with_name(c.rule)) {
                add(context);
            }
        }
    }
    let chars: Vec<char> = head.chars().collect();
    let mut begin = chars.len();
    while begin > 0 && !chars[begin - 1].is_whitespace() && !word_char(chars[begin - 1]) {
        begin -= 1;
    }
    if begin < chars.len() {
        let candidate = format!("{}{PROBE}", chars[begin..].iter().collect::<String>());
        let mut probed = Vec::new();
        for rule in CATALOG_RULES {
            let Ok(probe) = super::super::parse_entry_with_options(
                DECLARATION_GRAMMAR,
                Some(rule),
                &candidate,
                probe_options(),
            ) else {
                continue;
            };
            if probe.ok
                && probe.recoveries.is_empty()
                && probe.references.iter().any(|r| r.name == PROBE)
            {
                if let Some(context) = catalog_context(rule).filter(|c| !probed.contains(c)) {
                    probed.push(context);
                }
            }
        }
        if !probed.is_empty() {
            contexts = probed;
        }
    }
    contexts
}

/// 識別子の一部として扱う字。Java の `Completion.identifier` と同じ。
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
