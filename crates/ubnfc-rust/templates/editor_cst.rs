//! エディタ用の CST（#186）。Classic の `editor_cst`（固定 pin d3ea73e8、MIT）と同じ契約。
//!
//! 全文の解析が失敗したら、文末に補完の断片を上限つきで足して解析し直す。足した文字は原文の span・text に
//! 現れず、`synthetic` と `Missing` の欠陥だけが残る。回復した範囲は `Error` の欠陥になる。
//! 通常の解析・AST・診断には影響しない。位置は原文の Unicode コードポイントの半開区間。
use super::api::{ParseOptions, ParseResult, Span};
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Complete,
    Partial,
    Failed,
}
impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Complete => "COMPLETE",
            Self::Partial => "PARTIAL",
            Self::Failed => "FAILED",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    None,
    Repaired,
    Syntax,
    Limit,
    NoCompletion,
    Unsafe,
}
impl Reason {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Repaired => "REPAIRED",
            Self::Syntax => "SYNTAX",
            Self::Limit => "LIMIT",
            Self::NoCompletion => "NO_COMPLETION",
            Self::Unsafe => "UNSAFE",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefectKind {
    Missing,
    Error,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    pub name: &'static str,
    pub span: Span,
    pub synthetic: bool,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub rule: &'static str,
    pub span: Span,
    pub synthetic: bool,
    pub captures: Vec<Capture>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defect {
    pub kind: DefectKind,
    pub span: Span,
    pub candidate_rules: Vec<&'static str>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 足す断片の数（0 から 8）。
    pub max_fragments: usize,
    /// 解析し直す回数（0 から 4096）。
    pub max_attempts: usize,
}
impl Default for Options {
    fn default() -> Self {
        Self { max_fragments: 4, max_attempts: 256 }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorCst {
    pub source: String,
    pub status: Status,
    pub reason: Reason,
    pub nodes: Vec<Node>,
    pub defects: Vec<Defect>,
}
/// 既定の入口を解析する。
pub fn parse_editor_cst(source: &str, completions: &[&str], options: Options) -> Result<EditorCst, &'static str> {
    parse_editor_cst_with(source, completions, options, ParseOptions::default())
}
/// 同じ。memo・字句入力方式などの解析の方針を `base` で選ぶ（観測と入力の終わりの扱いは固定）。
pub fn parse_editor_cst_with(source: &str, completions: &[&str], options: Options, base: ParseOptions) -> Result<EditorCst, &'static str> {
    repair(source, completions, options, REPLAYABLE, |text| super::parse_with_options(text, observed(base)))
}
/// `repair` の `attempt` が使う解析の方針。
pub fn observed(base: ParseOptions) -> ParseOptions {
    ParseOptions { build_ast: false, ast_tree: false, value_spans: false, collect_lexemes: false, require_eof: true, lexical: true, ..base }
}
/// 別の入口・scanner・registry で解析する呼出し側の口。`attempt` は [`observed`] の方針で全文を解析する。
/// 再実行すると結果が変わり得る解析なら `replayable` を false にする（文末の補完を試さず `Unsafe`）。
pub fn repair(source: &str, completions: &[&str], options: Options, replayable: bool, mut attempt: impl FnMut(&str) -> ParseResult) -> Result<EditorCst, &'static str> {
    let length = source.chars().count();
    if length > 65536 || options.max_fragments > 8 || options.max_attempts > 4096 {
        return Err("invalid editor source or completion limit");
    }
    let farthest = |result: &ParseResult| result.diagnostics.iter().map(|d| d.farthest_cp).max().unwrap_or(0);
    let failed = |reason| EditorCst { source: source.into(), status: Status::Failed, reason, nodes: vec![], defects: vec![] };
    let original = attempt(source);
    if original.ok {
        return Ok(snapshot(source, &original, false));
    }
    if !replayable {
        return Ok(failed(Reason::Unsafe));
    }
    let mut seen = HashSet::new();
    let candidates: Vec<_> = completions.iter().copied().filter(|value| !value.is_empty() && value.chars().count() <= 64 && seen.insert(*value)).collect();
    let mut pending = VecDeque::from([(String::new(), 0)]);
    let mut attempts = 0;
    let mut depth_limit = false;
    while let Some((suffix, fragments)) = pending.pop_front() {
        if fragments >= options.max_fragments {
            depth_limit = true;
            continue;
        }
        for completion in &candidates {
            if attempts >= options.max_attempts {
                return Ok(failed(Reason::Limit));
            }
            attempts += 1;
            let suffix = format!("{suffix}{completion}");
            let completed = format!("{source}{suffix}");
            let result = attempt(&completed);
            if result.ok {
                return Ok(snapshot(source, &result, true));
            }
            if farthest(&result) >= length + suffix.chars().count() {
                pending.push_back((suffix, fragments + 1));
            }
        }
    }
    Ok(failed(if depth_limit {
        Reason::Limit
    } else if farthest(&original) < length {
        Reason::Syntax
    } else {
        Reason::NoCompletion
    }))
}
fn rule_name(id: &'static str) -> &'static str {
    RULE_NAMES.iter().find(|(rule, _)| *rule == id).map_or(id, |(_, name)| name)
}
fn candidate_rules<'a>(nodes: impl Iterator<Item = &'a Node>) -> Vec<&'static str> {
    let mut nodes: Vec<_> = nodes.map(|node| (node.span[1] - node.span[0], node.rule)).collect();
    nodes.sort();
    let mut seen = HashSet::new();
    nodes.into_iter().filter_map(|(_, rule)| seen.insert(rule).then_some(rule)).collect()
}
fn snapshot(source: &str, result: &ParseResult, repaired: bool) -> EditorCst {
    let offsets: Vec<_> = source.char_indices().map(|(offset, _)| offset).chain(std::iter::once(source.len())).collect();
    let length = offsets.len() - 1;
    let clipped = |span: Span| [span[0].min(length), span[1].min(length)];
    // 規則の完了順の番号 → 出現の行。capture は自分を持つ規則の完了順の番号を知っている。
    let mut completed: Vec<_> = (0..result.lexical.len()).collect();
    completed.sort_by_key(|row| result.lexical[*row].completion_order);
    let mut nodes: Vec<_> = result
        .lexical
        .iter()
        .map(|row| Node { rule: rule_name(row.rule_id), span: clipped(row.span), synthetic: row.span[1] > length, captures: vec![] })
        .collect();
    for capture in &result.captures {
        let Some(row) = completed.get(capture.rule_completion_order) else { continue };
        let span = clipped(capture.span);
        nodes[*row].captures.push(Capture {
            name: capture.name,
            span,
            synthetic: capture.span[1] > length,
            text: source[offsets[span[0]]..offsets[span[1]]].into(),
        });
    }
    for node in &mut nodes {
        node.captures.sort_by(|a, b| (a.span, a.name).cmp(&(b.span, b.name)));
    }
    // 回復した規則は本体を採用していないので規則の出現が無い。囲む最も内側の node の次に足す。
    for recovery in &result.recoveries {
        let span = clipped(recovery.span);
        let at = nodes.iter().rposition(|node| node.span[0] <= span[0] && span[1] <= node.span[1]).map_or(0, |at| at + 1);
        nodes.insert(at, Node { rule: rule_name(recovery.rule_id), span, synthetic: recovery.span[1] > length, captures: vec![] });
    }
    let mut defects = Vec::new();
    for recovery in result.recoveries.iter().filter(|recovery| recovery.span[0] < length) {
        let span = clipped(recovery.span);
        let candidate_rules = candidate_rules(nodes.iter().filter(|node| node.span[0] <= span[0] && span[1] <= node.span[1]));
        defects.push(Defect { kind: DefectKind::Error, span, candidate_rules });
    }
    if repaired {
        let candidate_rules = candidate_rules(nodes.iter().filter(|node| node.synthetic));
        defects.push(Defect { kind: DefectKind::Missing, span: [length, length], candidate_rules });
    }
    EditorCst {
        source: source.into(),
        status: if defects.is_empty() { Status::Complete } else { Status::Partial },
        reason: if repaired { Reason::Repaired } else { Reason::None },
        nodes,
        defects,
    }
}
fn quoted(value: &str) -> String {
    use std::fmt::Write;
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => write!(out, "\\u{:04x}", c as u32).expect("write to String"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
impl EditorCst {
    /// Classic と同じ正準 JSON。位置と本文はすべて原文のもの。
    pub fn canonical_json(&self) -> String {
        let list = |items: Vec<String>| items.join(",");
        let nodes = list(self.nodes.iter().map(|node| {
            let captures = list(node.captures.iter().map(|capture| format!("{{\"name\":{},\"span\":[{},{}],\"synthetic\":{},\"text\":{}}}", quoted(capture.name), capture.span[0], capture.span[1], capture.synthetic, quoted(&capture.text))).collect());
            format!("{{\"rule\":{},\"span\":[{},{}],\"synthetic\":{},\"children\":[],\"captures\":[{captures}]}}", quoted(node.rule), node.span[0], node.span[1], node.synthetic)
        }).collect());
        let defects = list(self.defects.iter().map(|defect| {
            let kind = match defect.kind { DefectKind::Missing => "MISSING", DefectKind::Error => "ERROR" };
            format!("{{\"kind\":\"{kind}\",\"span\":[{},{}],\"candidateRules\":[{}]}}", defect.span[0], defect.span[1], list(defect.candidate_rules.iter().map(|rule| quoted(rule)).collect()))
        }).collect());
        format!("{{\"status\":\"{}\",\"reason\":\"{}\",\"sourceLength\":{},\"nodes\":[{nodes}],\"defects\":[{defects}]}}", self.status.name(), self.reason.name(), self.source.chars().count())
    }
}
