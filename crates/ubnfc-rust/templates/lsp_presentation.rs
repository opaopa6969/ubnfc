//! scope と lexical の表示。分類・semantic tokens は共通エディタ API を使う。
use super::super::{
    editor,
    editor_support::{inlay_label, Positions, COMMENT_DELIMITERS},
    ParseResult,
};
use super::{navigation::Index, offset, position, Json, ToJson};
use std::collections::BTreeSet;

type Fold = (usize, usize, usize, usize, Option<&'static str>);
fn add(
    out: &mut Vec<Fold>,
    positions: &Positions,
    start: usize,
    end: usize,
    kind: Option<&'static str>,
) {
    if end <= start {
        return;
    }
    let (line, column) = positions.at(start);
    let (mut end_line, mut end_column) = positions.at(end);
    if end_column == 0 && end_line > line {
        end_line -= 1;
        end_column = positions.width(end_line);
    }
    if end_line > line {
        out.push((line, column, end_line, end_column, kind));
    }
}
fn whitespace(c: char) -> bool {
    (c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}'))
        && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
}
fn comments(chars: &[char], positions: &Positions, start: usize, end: usize, out: &mut Vec<Fold>) {
    let delimiters: Vec<_> = COMMENT_DELIMITERS
        .iter()
        .map(|(open, close)| {
            (
                open.chars().collect::<Vec<_>>(),
                close.map(|s| s.chars().collect::<Vec<_>>()),
            )
        })
        .collect();
    let mut at = start;
    while at < end {
        if whitespace(chars[at]) {
            at += 1;
            continue;
        }
        let mut next = at;
        for (open, close) in &delimiters {
            if !chars[at..end].starts_with(open) {
                continue;
            }
            if let Some(close) = close {
                let after = at + open.len();
                let found = if close.is_empty() {
                    Some(0)
                } else {
                    chars[after..end]
                        .windows(close.len())
                        .position(|w| w == close)
                };
                let Some(found) = found else {
                    return;
                };
                next = after + found + close.len();
                add(out, positions, at, next, Some("comment"));
            } else {
                next = at + open.len();
                while next < end && !matches!(chars[next], '\r' | '\n') {
                    next += 1;
                }
            }
            break;
        }
        if next <= at {
            return;
        }
        at = next;
    }
}
fn folding(text: &str, parsed: &ParseResult) -> Json {
    let mut out = Vec::new();
    if parsed.ok {
        let positions = Positions::new(text);
        let mut stack = Vec::new();
        for e in &parsed.scope.events {
            match e.action {
                "enter" => stack.push(e.offset_cp),
                "leave" => {
                    if let Some(start) = stack.pop() {
                        add(&mut out, &positions, start, e.offset_cp, None);
                    }
                }
                _ => {}
            }
        }
        let chars: Vec<_> = text.chars().collect();
        let mut tokens: Vec<_> = parsed.tokens.iter().collect();
        tokens.sort_by_key(|t| t.span[0]);
        let mut previous = 0;
        for t in tokens {
            if t.span[0] > previous {
                comments(&chars, &positions, previous, t.span[0], &mut out);
            }
            previous = previous.max(t.span[1]);
        }
        if parsed.consumed_cp > previous {
            comments(&chars, &positions, previous, parsed.consumed_cp, &mut out);
        }
    }
    out.sort_by_key(|f| (f.0, f.1, f.2, f.3));
    let mut seen = BTreeSet::new();
    out.retain(|f| seen.insert(*f));
    Json::Array(
        out.into_iter()
            .map(|(line, column, end_line, end_column, kind)| {
                let mut row = std::collections::BTreeMap::from([
                    ("startLine".into(), line.to_json()),
                    ("startCharacter".into(), column.to_json()),
                    ("endLine".into(), end_line.to_json()),
                    ("endCharacter".into(), end_column.to_json()),
                ]);
                if let Some(kind) = kind {
                    row.insert("kind".into(), kind.to_json());
                }
                Json::Object(row)
            })
            .collect(),
    )
}
pub fn semantic_capability() -> Json {
    Json::object([
        (
            "legend",
            Json::object([
                ("tokenTypes", editor::TOKEN_TYPES.as_slice().to_json()),
                ("tokenModifiers", Json::Array(vec![])),
            ]),
        ),
        ("full", Json::Bool(true)),
        ("range", Json::Bool(false)),
    ])
}
pub fn request(method: &str, text: Option<&str>, params: &Json) -> Json {
    if method == "textDocument/semanticTokens/full" {
        let data = text
            .map(|text| editor::semantic_tokens(text).get("data").unwrap().clone())
            .unwrap_or(Json::Array(vec![]));
        return Json::object([("data", data)]);
    }
    let Some(text) = text else {
        return Json::Array(vec![]);
    };
    let index = Index::new(text);
    if method == "textDocument/foldingRange" {
        return folding(text, &index.parsed);
    }
    if !index.primary_ok || !index.parsed.recoveries.is_empty() {
        return Json::Array(vec![]);
    }
    let range = params.get("range").unwrap_or(&Json::Null);
    let start = offset(text, range.get("start").unwrap_or(&Json::Null));
    let end = offset(text, range.get("end").unwrap_or(&Json::Null));
    Json::Array(
        index
            .parsed
            .tokens
            .iter()
            .filter_map(|t| {
                let cp = t.span[0];
                if cp < start || cp >= end || t.span[1] <= cp {
                    return None;
                }
                inlay_label(t.expr_id).map(|label| {
                    Json::object([
                        ("position", position(text, cp)),
                        ("label", label.to_json()),
                        ("paddingRight", Json::Bool(true)),
                    ])
                })
            })
            .collect(),
    )
}
