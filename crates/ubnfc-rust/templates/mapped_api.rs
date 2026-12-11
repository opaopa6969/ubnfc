/// 写像された候補の snapshot を作れなかった段（#189）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MappedStage {
    /// 文法・入口の名前が無い。
    Entry,
    /// 構文の失敗（入力の残りを含む）。
    Parse,
    /// 構文は成功したが、回復した領域がある。
    Recovery,
    /// 候補が 1 つも無い、または候補のどれかを AST にできない。
    Map,
    /// 候補数・写像の作業量・深さ・解析の資源上限。
    Limit,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MappedError {
    pub stage: MappedStage,
    pub message: String,
    /// 構文の失敗・回復のときの、通常の解析の診断。
    pub diagnostics: Vec<Diagnostic>,
}
impl MappedError {
    #[doc(hidden)]
    pub fn new(stage: MappedStage, message: impl Into<String>) -> Self {
        Self {
            stage,
            message: message.into(),
            diagnostics: Vec::new(),
        }
    }
}
impl std::fmt::Display for MappedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.stage, self.message)
    }
}
impl std::error::Error for MappedError {}
/// 候補の写像の上限。`projection_work` は、候補ごとの部分木の規則の出現数の和。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MappingLimits {
    pub candidates: usize,
    pub projection_work: usize,
}
impl Default for MappingLimits {
    fn default() -> Self {
        Self {
            candidates: 4096,
            projection_work: 1_000_000,
        }
    }
}
/// 写像された候補 1 つ。`span` は原文の CP の半開区間。
#[derive(Clone, Debug, PartialEq)]
pub struct MappingCandidate {
    name: String,
    rule_id: &'static str,
    depth: usize,
    span: Span,
    ast: Ast,
}
impl MappingCandidate {
    #[doc(hidden)]
    pub fn new(name: String, rule_id: &'static str, depth: usize, span: Span, ast: Ast) -> Self {
        Self {
            name,
            rule_id,
            depth,
            span,
            ast,
        }
    }
    /// 選択に使う AST の単純名。
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn rule_id(&self) -> &'static str {
        self.rule_id
    }
    /// 原文の形から数えた深さ（Classic の token tree の深さ）。
    pub fn depth(&self) -> usize {
        self.depth
    }
    pub fn span(&self) -> Span {
        self.span
    }
    pub fn ast(&self) -> &Ast {
        &self.ast
    }
}
/// 1 回の解析に現れた、写像された候補の snapshot（#189、D-150）。原文・位置・AST を所有するので、
/// ほかの解析の影響を受けない。
#[derive(Clone, Debug, PartialEq)]
pub struct MappedTree {
    source: String,
    /// CP ごとの byte 位置（末尾を含む）。
    boundaries: Vec<usize>,
    candidates: Vec<MappingCandidate>,
}
impl MappedTree {
    #[doc(hidden)]
    pub fn new(source: &str, candidates: Vec<MappingCandidate>) -> Self {
        let mut boundaries: Vec<usize> = source.char_indices().map(|(at, _)| at).collect();
        boundaries.push(source.len());
        Self {
            source: source.to_owned(),
            boundaries,
            candidates,
        }
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    /// 候補。木の preorder。
    pub fn candidates(&self) -> &[MappingCandidate] {
        &self.candidates
    }
    /// 名前を指定しない選択。
    pub fn select_default(&self) -> &MappingCandidate {
        self.select(None)
    }
    /// 単純名の一致、浅さ、開始位置の大きさ、preorder の後ろの順に優先して選ぶ。名前が無い・空白だけ・
    /// 一致する候補が無いときは、名前を見ない。
    pub fn select(&self, name: Option<&str>) -> &MappingCandidate {
        let name = name.filter(|name| !name.chars().all(java_whitespace));
        self.candidates
            .iter()
            .max_by_key(|c| {
                (
                    name == Some(c.name.as_str()),
                    std::cmp::Reverse(c.depth),
                    c.span[0],
                )
            })
            .expect("snapshot has a candidate")
    }
    /// 原文の CP の半開区間。範囲の外は `None`。
    pub fn source_text(&self, span: Span) -> Option<&str> {
        let start = *self.boundaries.get(span[0])?;
        let end = *self.boundaries.get(span[1])?;
        self.source.get(start..end)
    }
}
/// Java の `Character.isWhitespace`。
fn java_whitespace(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
}
