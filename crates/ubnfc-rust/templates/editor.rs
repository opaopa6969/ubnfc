//! 言語に依らないエディタ関数。カーソルと rangeCp は code point、range は UTF-16。
use super::{
    api::*,
    editor_json::{self, Json, ToJson},
    editor_support::*,
    messages::{self, Locale},
};
use std::collections::BTreeMap;

pub const TOKEN_TYPES: [&str; 5] = ["keyword", "operator", "string", "number", "variable"];
/// 意味診断。範囲は半開区間、severity は LSP の 1..=4。
#[derive(Clone, Debug)]
pub struct SemanticDiagnostic {
    pub start_cp: usize,
    pub end_cp: usize,
    pub message: String,
    pub severity: usize,
}
pub trait Validator {
    fn validate(&self, text: &str, parsed: &ParseResult) -> Vec<SemanticDiagnostic>;
}
pub trait CompletionProvider {
    fn identifiers(&self, text: &str, cursor_cp: usize) -> Vec<String>;
}
pub trait HoverProvider {
    fn documentation(&self, text: &str, cursor_cp: usize) -> Option<String>;
}
#[derive(Default)]
pub struct Editor<'a> {
    pub validator: Option<&'a dyn Validator>,
    pub completion_provider: Option<&'a dyn CompletionProvider>,
    pub hover_provider: Option<&'a dyn HoverProvider>,
}
pub fn diagnostics(text: &str) -> Json {
    Editor::default().diagnostics(text)
}
pub fn completions(text: &str, cursor_cp: usize) -> Json {
    Editor::default().completions(text, cursor_cp)
}
pub fn hover(text: &str, cursor_cp: usize) -> Json {
    Editor::default().hover(text, cursor_cp)
}
fn span(positions: &Positions, start: usize, end: usize) -> (Json, Json) {
    let len = positions.len();
    let start = start.min(len);
    let end = end.max(start).min(len);
    (
        vec![start, end].as_slice().to_json(),
        positions.range(start, end),
    )
}
fn diagnostic(
    positions: &Positions,
    start: usize,
    end: usize,
    kind: &str,
    message: &str,
    severity: usize,
) -> BTreeMap<String, Json> {
    let (cp, utf16) = span(positions, start, end);
    BTreeMap::from([
        ("rangeCp".into(), cp),
        ("range".into(), utf16),
        ("kind".into(), kind.to_json()),
        ("message".into(), message.to_json()),
        ("severity".into(), severity.to_json()),
    ])
}
impl Editor<'_> {
    pub fn diagnostics(&self, text: &str) -> Json {
        self.diagnostics_in(text, Locale::default())
    }
    fn diagnostics_in(&self, text: &str, locale: Locale) -> Json {
        let parsed = super::parse_with_options(
            text,
            ParseOptions {
                build_ast: self.validator.is_some(),
                expected_terminals: true,
                ..Default::default()
            },
        );
        self.diagnostics_at(text, &Positions::new(text), &parsed, locale)
    }
    /// 既存の解析結果を使う。LSP でも診断の座標・回復範囲を共用する。
    /// 期待値は `ParseOptions::expected_terminals` を頼んだ解析でだけ付く（D-171）。
    pub fn diagnostics_from_parse(&self, text: &str, parsed: &ParseResult) -> Json {
        self.diagnostics_at(text, &Positions::new(text), parsed, Locale::default())
    }
    pub(crate) fn diagnostics_at(
        &self,
        text: &str,
        positions: &Positions,
        parsed: &ParseResult,
        locale: Locale,
    ) -> Json {
        let mut rows = Vec::new();
        for d in parsed
            .diagnostics
            .iter()
            .filter(|d| d.kind != DiagnosticKind::Recovery)
        {
            let trailing = d.kind == DiagnosticKind::TrailingInput;
            let start = if trailing { d.farthest_cp } else { d.offset_cp };
            let expected = written(d);
            let kind = match d.kind {
                DiagnosticKind::Syntax => "syntax",
                DiagnosticKind::TrailingInput => "trailing_input",
                DiagnosticKind::Mapping => "mapping",
                DiagnosticKind::Resource => "resource",
                DiagnosticKind::Commit => "commit",
                DiagnosticKind::Label => "label",
                DiagnosticKind::Ambiguity => "ambiguity",
                DiagnosticKind::EmptyChoice => "empty_choice",
                DiagnosticKind::Name(kind) => kind,
                DiagnosticKind::Recovery => "recovery",
            };
            let message = d.message.clone().unwrap_or_else(|| {
                if expected.is_empty() {
                    messages::SYNTAX_HERE.text(locale).into()
                } else {
                    messages::SYNTAX_EXPECTED.format(locale, &[&expected.join(" | ")])
                }
            });
            let mut row = diagnostic(
                positions,
                start,
                start.saturating_add(d.length_cp),
                kind,
                &message,
                1,
            );
            row.insert(
                "expected".into(),
                expected.as_slice().to_json(),
            );
            rows.push(Json::Object(row));
        }
        for (id, r) in parsed.recoveries.iter().enumerate() {
            let mut row = diagnostic(
                positions,
                r.span[0],
                r.span[1],
                "recovery",
                messages::EDITOR_RECOVERED.text(locale),
                1,
            );
            row.insert("recoveryId".into(), id.to_json());
            row.insert("mode".into(), r.mode.to_json());
            let end = if r.mode != "SKIP" {
                r.sync_span
                    .map_or(r.span[1], |s| s[0].max(r.span[0]).min(r.span[1]))
            } else {
                r.span[1]
            };
            let (cp, utf16) = span(positions, r.span[0], end);
            row.insert("skippedRangeCp".into(), cp);
            row.insert("skippedRange".into(), utf16);
            if let Some(s) = r.sync_span {
                let (cp, utf16) = span(positions, s[0], s[1]);
                row.insert("syncRangeCp".into(), cp);
                row.insert("syncRange".into(), utf16);
            }
            rows.push(Json::Object(row));
        }
        for d in &parsed.scope_diagnostics {
            let severity = match d.severity {
                Severity::Error => 1,
                Severity::Warning => 2,
                Severity::Info => 3,
                Severity::Hint => 4,
            };
            rows.push(Json::Object(diagnostic(
                positions,
                d.offset,
                d.offset.saturating_add(d.len),
                "scope",
                &messages::scope(locale, &d.msg),
                severity,
            )));
        }
        if let Some(validator) = self.validator {
            for d in validator.validate(text, parsed) {
                rows.push(Json::Object(diagnostic(
                    positions,
                    d.start_cp,
                    d.end_cp,
                    "semantic",
                    &d.message,
                    d.severity.clamp(1, 4),
                )));
            }
        }
        Json::Array(rows)
    }
    pub fn completions(&self, text: &str, cursor_cp: usize) -> Json {
        self.completions_in(text, cursor_cp, Locale::default())
    }
    pub(crate) fn completions_in(&self, text: &str, cursor_cp: usize, locale: Locale) -> Json {
        let chars: Vec<_> = text.chars().collect();
        let cursor = cursor_cp.min(chars.len());
        let start = word_start(&chars, cursor);
        let prefix: String = chars[start..cursor].iter().collect();
        let head: String = chars[..start].iter().collect();
        let parsed = super::parse_with_options(
            &head,
            ParseOptions {
                build_ast: false,
                diagnostics: true,
                expected_terminals: true,
                ..Default::default()
            },
        );
        let diagnostics: Vec<_> = parsed.diagnostics.iter().chain(&parsed.hints).collect();
        let farthest = diagnostics.iter().map(|d| d.farthest_cp).max().unwrap_or(0);
        let mut items = BTreeMap::new();
        // 前半がカーソル下の語の始まりまで届かなければ、載るのは手前の位置の終端なので出さない（#284）。
        let reaches = reached(&parsed, start);
        for d in diagnostics
            .into_iter()
            .filter(|d| reaches && d.farthest_cp == farthest)
        {
            // 引用符付きは綴り、ほかは token の名前。名前は書く字ではないので候補にしない。
            for terminal in &d.expected_terminals {
                if let Some(value) = terminal
                    .strip_prefix('\'')
                    .and_then(|s| s.strip_suffix('\''))
                {
                    // 綴りで絞ってから、語の始まりに書けるものだけを残す（#284）。
                    if !value.trim().is_empty()
                        && !trivia_literal(value)
                        && prefix_matches(value, &prefix)
                        && fits(&head, value)
                    {
                        items.insert(
                            value.to_owned(),
                            (
                                if keyword_literal(value) { 14 } else { 24 },
                                messages::COMPLETION_TERMINAL.text(locale),
                            ),
                        );
                    }
                }
            }
        }
        if let Some(provider) = self.completion_provider {
            for name in provider.identifiers(text, cursor) {
                items.entry(name).or_insert((6, messages::COMPLETION_IDENTIFIER.text(locale)));
            }
        }
        let mut items: Vec<_> = items
            .into_iter()
            .filter(|(name, _)| prefix_matches(name, &prefix))
            .collect();
        items.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
        Json::Array(
            items
                .into_iter()
                .map(|(name, (kind, detail))| {
                    Json::object([
                        ("label", name.to_json()),
                        ("kind", (kind as usize).to_json()),
                        ("detail", detail.to_json()),
                    ])
                })
                .collect(),
        )
    }
    pub fn hover(&self, text: &str, cursor_cp: usize) -> Json {
        self.hover_in(text, cursor_cp, Locale::default())
    }
    pub(crate) fn hover_in(&self, text: &str, cursor_cp: usize, locale: Locale) -> Json {
        let parsed = lexical(text);
        let terminal = parsed
            .tokens
            .iter()
            .filter(|t| t.span[0] <= cursor_cp && cursor_cp < t.span[1])
            .min_by_key(|t| t.span[1] - t.span[0]);
        let mut lines = Vec::new();
        let (start, end) = if let Some(t) = terminal {
            lines.push(format!(
                "`{}`",
                text.chars()
                    .skip(t.span[0])
                    .take(t.span[1] - t.span[0])
                    .collect::<String>()
            ));
            lines.push(messages::HOVER_RULE.format(locale, &[rule_name(t.rule_id)]));
            if let Some(doc) = rule_doc(t.rule_id) {
                if !doc.trim().is_empty() {
                    lines.push(doc.into());
                }
            }
            (t.span[0], t.span[1])
        } else {
            (cursor_cp, cursor_cp)
        };
        if let Some(provider) = self.hover_provider {
            if let Some(doc) = provider.documentation(text, cursor_cp) {
                lines.push(doc);
            }
        }
        if lines.is_empty() {
            return Json::Null;
        }
        let (cp, utf16) = span(&Positions::new(text), start, end);
        Json::object([
            (
                "contents",
                Json::object([
                    ("kind", "markdown".to_json()),
                    ("value", lines.join("\n\n").to_json()),
                ]),
            ),
            ("rangeCp", cp),
            ("range", utf16),
        ])
    }
}
/// 前半 `head` の直後に `label` を書いたとき、解析がその終わりまで進むか（#268・#284）。
/// 成功するか、失敗しても最遠位置が `label` の終わり以降なら真。
/// 直前の語とくっついて別の語になる候補や、その位置に書けない候補はここで落ちる。
/// 回復が `label` を読み飛ばすか同期の印に使ったときは、回復する前の解析が `label` を読み終えていなければ偽。
/// `head` の中で済んだ回復（手前の文の誤り）は問わない。
/// `Editor::completions` の終端の候補と、LSP の言語側の候補をこれで確かめる。
pub fn fits(head: &str, label: &str) -> bool {
    let start = head.chars().count();
    let end = start + label.chars().count();
    let parsed = super::parse_with_options(
        &format!("{head}{label}"),
        ParseOptions {
            build_ast: false,
            ..Default::default()
        },
    );
    let touched = parsed
        .recoveries
        .iter()
        .any(|r| r.span[1].max(r.sync_span.map_or(0, |s| s[1])) > start);
    let read = parsed
        .diagnostics
        .iter()
        .any(|d| d.kind == DiagnosticKind::Recovery && d.farthest_cp >= end);
    (read || !touched) && reached(&parsed, end)
}
/// 解析が `end`（code point）まで進んだか。
fn reached(parsed: &ParseResult, end: usize) -> bool {
    parsed.ok
        || parsed.farthest_cp >= end
        || parsed.diagnostics.iter().any(|d| {
            d.kind != DiagnosticKind::Recovery && d.offset_cp.max(d.farthest_cp) >= end
        })
}
pub(crate) fn word_start(chars: &[char], cursor: usize) -> usize {
    let mut start = cursor.min(chars.len());
    while start > 0 && word(chars[start - 1]) {
        start -= 1;
    }
    start
}
pub(crate) fn prefix_matches(name: &str, prefix: &str) -> bool {
    name.to_lowercase().starts_with(&prefix.to_lowercase())
}
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn lexical(text: &str) -> ParseResult {
    let options = ParseOptions {
        build_ast: false,
        lexical: true,
        ..Default::default()
    };
    let parsed = super::parse_with_options(text, options);
    if parsed.ok {
        return parsed;
    }
    let chars: Vec<_> = text.chars().collect();
    let farthest = parsed
        .diagnostics
        .iter()
        .map(|d| d.offset_cp.max(d.farthest_cp))
        .max()
        .unwrap_or(chars.len());
    for cut in (1..=chars.len().saturating_sub(1).min(farthest)).rev() {
        let prefix = super::parse_with_options(&chars[..cut].iter().collect::<String>(), options);
        if prefix.ok {
            return prefix;
        }
    }
    let mut parsed = parsed;
    parsed.tokens.clear();
    parsed
}
pub fn semantic_tokens(text: &str) -> Json {
    let positions = Positions::new(text);
    let mut parsed = lexical(text);
    parsed.tokens.sort_by_key(|t| (t.span[0], t.span[1]));
    let chars: Vec<_> = text.chars().collect();
    let mut data = Vec::new();
    let (mut previous_end, mut previous_line, mut previous_column) = (0, 0, 0);
    for t in parsed.tokens {
        let Some(kind) = token_type(t.expr_id) else {
            continue;
        };
        let [start, end] = t.span;
        if end <= start || start < previous_end || end > chars.len() {
            continue;
        }
        previous_end = end;
        let (first_line, first_column) = positions.at(start);
        let (last_line, last_column) = positions.at(end);
        for line in first_line..=last_line {
            let column = if line == first_line { first_column } else { 0 };
            let width = if line == last_line {
                last_column.saturating_sub(column)
            } else {
                positions.width(line).saturating_sub(column)
            };
            if width == 0 {
                continue;
            }
            data.extend([
                line - previous_line,
                if line == previous_line {
                    column - previous_column
                } else {
                    column
                },
                width,
                kind,
                0,
            ]);
            previous_line = line;
            previous_column = column;
        }
    }
    Json::object([
        ("tokenTypes", TOKEN_TYPES.as_slice().to_json()),
        ("data", data.as_slice().to_json()),
    ])
}
fn number(value: Option<&Json>) -> Option<usize> {
    match value {
        Some(Json::Number(s)) => s.parse().ok(),
        _ => None,
    }
}
/// JSON 境界。method は diagnostics/completions/semantic_tokens/hover、cursor は code point。
/// 任意の locale（`en`・`en-US` など）で説明の文を英語にする。無い・知らない言語なら日本語（#272）。
pub fn request(input: &str) -> String {
    Editor::default().request(input)
}
impl Editor<'_> {
    /// 口を注入した Editor の JSON 境界（#268）。wasm の利用者は、この関数を自分の ABI から呼ぶ。
    pub fn request(&self, input: &str) -> String {
        let result = (|| -> Result<Json, &str> {
            let json = editor_json::read(input).map_err(|_| "JSON が不正です")?;
            let method = json
                .get("method")
                .ok_or("method が必要です")?
                .string()
                .map_err(|_| "method は文字列です")?;
            let text = json
                .get("text")
                .ok_or("text が必要です")?
                .string()
                .map_err(|_| "text は文字列です")?;
            let locale = Locale::from_json(json.get("locale"));
            match method {
                "diagnostics" => Ok(self.diagnostics_in(text, locale)),
                "semantic_tokens" => Ok(semantic_tokens(text)),
                "completions" | "hover" => {
                    let cursor = number(json.get("cursor")).ok_or("cursor は非負整数です")?;
                    Ok(if method == "hover" {
                        self.hover_in(text, cursor, locale)
                    } else {
                        self.completions_in(text, cursor, locale)
                    })
                }
                _ => Err("未知の method です"),
            }
        })()
        .unwrap_or_else(|e| Json::object([("error", e.to_json())]));
        let mut out = String::new();
        result.write(&mut out);
        out
    }
}
