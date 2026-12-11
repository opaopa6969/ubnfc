//! 意味規則の入力にする共通の CST（固定 Classic d3ea73e8 の editor_cst.rs の結果の型、MIT）。
//!
//! 生成 parser の `editor_cst` が出す正準 JSON（Rust・Java で同じ形）を [`EditorCst::from_json`] で読むか、
//! 同じ process の生成 parser から [`EditorCst::new`] で直接作る。位置は原文の Unicode コードポイントで、
//! 補完用に足した文字は span にも text にも現れない（`synthetic` と `Missing` の欠陥だけが残る）。
use super::Span;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefectKind {
    Missing,
    Error,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub name: String,
    pub span: Span,
    pub synthetic: bool,
    pub text: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub rule: String,
    pub span: Span,
    pub synthetic: bool,
    pub captures: Vec<Capture>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defect {
    pub kind: DefectKind,
    pub span: Span,
    pub candidate_rules: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorCst {
    source: String,
    status: Status,
    reason: Reason,
    nodes: Vec<Node>,
    defects: Vec<Defect>,
}
impl EditorCst {
    /// 生成 parser の結果から作る。`Failed` は node と欠陥を持たない。
    pub fn new(
        source: String,
        status: Status,
        reason: Reason,
        nodes: Vec<Node>,
        defects: Vec<Defect>,
    ) -> Result<Self, &'static str> {
        if status == Status::Failed && !(nodes.is_empty() && defects.is_empty()) {
            return Err("a failed editor CST has no nodes");
        }
        let spans = nodes
            .iter()
            .flat_map(|n| std::iter::once(n.span).chain(n.captures.iter().map(|c| c.span)))
            .chain(defects.iter().map(|d| d.span));
        for span in spans {
            if span.end < span.start {
                return Err("invalid editor CST span");
            }
        }
        Ok(Self {
            source,
            status,
            reason,
            nodes,
            defects,
        })
    }
    /// 生成 parser の `canonical_json`（Java は `EditorCst.canonicalJson`）を、解析した原文と合わせて読む。
    pub fn from_json(source: &str, json: &str) -> Result<Self, &'static str> {
        const INVALID: &str = "invalid editor CST JSON";
        let root: Value = serde_json::from_str(json).map_err(|_| INVALID)?;
        if root["sourceLength"].as_u64() != Some(source.chars().count() as u64) {
            return Err("editor CST belongs to another source");
        }
        let text = |value: &Value| value.as_str().map(str::to_owned).ok_or(INVALID);
        let flag = |value: &Value| value.as_bool().ok_or(INVALID);
        let list = |value: &Value| value.as_array().cloned().ok_or(INVALID);
        let span = |value: &Value| -> Result<Span, &'static str> {
            let at = |i: usize| value[i].as_u64().map(|n| n as usize).ok_or(INVALID);
            Ok(Span {
                start: at(0)?,
                end: at(1)?,
            })
        };
        let status = [Status::Complete, Status::Partial, Status::Failed]
            .into_iter()
            .find(|s| root["status"] == s.name())
            .ok_or(INVALID)?;
        let reason = [
            Reason::None,
            Reason::Repaired,
            Reason::Syntax,
            Reason::Limit,
            Reason::NoCompletion,
            Reason::Unsafe,
        ]
        .into_iter()
        .find(|r| root["reason"] == r.name())
        .ok_or(INVALID)?;
        let mut nodes = vec![];
        for node in list(&root["nodes"])? {
            let mut captures = vec![];
            for capture in list(&node["captures"])? {
                captures.push(Capture {
                    name: text(&capture["name"])?,
                    span: span(&capture["span"])?,
                    synthetic: flag(&capture["synthetic"])?,
                    text: text(&capture["text"])?,
                });
            }
            nodes.push(Node {
                rule: text(&node["rule"])?,
                span: span(&node["span"])?,
                synthetic: flag(&node["synthetic"])?,
                captures,
            });
        }
        let mut defects = vec![];
        for defect in list(&root["defects"])? {
            defects.push(Defect {
                kind: match defect["kind"].as_str() {
                    Some("MISSING") => DefectKind::Missing,
                    Some("ERROR") => DefectKind::Error,
                    _ => return Err(INVALID),
                },
                span: span(&defect["span"])?,
                candidate_rules: list(&defect["candidateRules"])?
                    .iter()
                    .map(text)
                    .collect::<Result<_, _>>()?,
            });
        }
        Self::new(source.to_owned(), status, reason, nodes, defects)
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn reason(&self) -> Reason {
        self.reason
    }
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
    pub fn defects(&self) -> &[Defect] {
        &self.defects
    }
}
