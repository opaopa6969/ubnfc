//! 言語側が注入する signature help と全文整形。
use super::super::{parse_with_options, ParseOptions, ParseResult};
use super::{range, Json, ToJson};

pub struct Analysis<'a> {
    pub uri: &'a str,
    pub text: &'a str,
    pub primary: ParseResult,
}
impl<'a> Analysis<'a> {
    pub fn new(uri: &'a str, text: &'a str) -> Self {
        Self {
            uri,
            text,
            primary: parse_with_options(
                text,
                ParseOptions {
                    lexical: true,
                    build_ast: false,
                    ..Default::default()
                },
            ),
        }
    }
    fn clean(&self) -> bool {
        self.primary.ok && self.primary.recoveries.is_empty()
    }
    fn syntax(&self) -> Vec<(&'static str, String)> {
        self.primary
            .tokens
            .iter()
            .map(|token| {
                (
                    token.expr_id,
                    self.text
                        .chars()
                        .skip(token.span[0])
                        .take(token.span[1] - token.span[0])
                        .collect(),
                )
            })
            .collect()
    }
}
/// 座標は code point、両端を含むカーソルの許容範囲。
pub struct Call {
    pub start_cp: usize,
    pub end_cp: usize,
    pub label: String,
    pub parameters: Vec<String>,
    /// 0 起点。範囲外は activeParameter を通知しない。
    pub active_parameter: i32,
}
pub trait SignatureHelpProvider {
    fn at(&self, document: &Analysis<'_>, cursor_cp: usize) -> Option<Call>;
    fn trigger_characters(&self) -> Vec<String> {
        Vec::new()
    }
}
pub trait DocumentFormatter {
    /// 適用不能なら None、変更なしなら元の全文を返す。
    fn format(&self, document: &Analysis<'_>) -> Option<String>;
}

/// Java Positions.offsetOf と同じく、サロゲートペアの途中は次の code point に丸める。
pub fn offset(text: &str, position: &Json) -> usize {
    let chars: Vec<_> = text.chars().collect();
    let mut starts = vec![0];
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        i += 1;
        if ch == '\r' && chars.get(i) == Some(&'\n') {
            i += 1;
        }
        if ch == '\r' || ch == '\n' {
            starts.push(i);
        }
    }
    let number = |key| match position.get(key) {
        Some(Json::Number(s)) => s.parse::<usize>().unwrap_or(0),
        _ => 0,
    };
    let line = number("line").min(starts.len() - 1);
    let limit = starts.get(line + 1).copied().unwrap_or(chars.len());
    let mut cp = starts[line];
    let mut units = 0;
    while cp < limit && units < number("character") {
        units += chars[cp].len_utf16();
        cp += 1;
    }
    cp
}
pub fn signature_help(
    provider: &dyn SignatureHelpProvider,
    document: &Analysis<'_>,
    position: &Json,
) -> Json {
    let cursor = offset(document.text, position);
    let Some(call) = provider.at(document, cursor) else {
        return Json::Null;
    };
    if cursor < call.start_cp || cursor > call.end_cp || call.end_cp > document.text.chars().count()
    {
        return Json::Null;
    }
    let parameters = Json::Array(
        call.parameters
            .iter()
            .map(|p| Json::object([("label", p.to_json())]))
            .collect(),
    );
    let mut result = std::collections::BTreeMap::from([
        (
            "signatures".into(),
            Json::Array(vec![Json::object([
                ("label", call.label.to_json()),
                ("parameters", parameters),
            ])]),
        ),
        ("activeSignature".into(), 0usize.to_json()),
    ]);
    if call.active_parameter >= 0 && (call.active_parameter as usize) < call.parameters.len() {
        result.insert(
            "activeParameter".into(),
            (call.active_parameter as usize).to_json(),
        );
    }
    Json::Object(result)
}
pub fn formatting(provider: &dyn DocumentFormatter, document: &Analysis<'_>) -> Json {
    let empty = || Json::Array(vec![]);
    if !document.clean() {
        return empty();
    }
    let Some(candidate) = provider.format(document) else {
        return empty();
    };
    if candidate == document.text {
        return empty();
    }
    let next = Analysis::new(document.uri, &candidate);
    if !next.clean() || next.syntax() != document.syntax() {
        return empty();
    }
    Json::Array(vec![Json::object([
        (
            "range",
            range(document.text, 0, document.text.chars().count()),
        ),
        ("newText", candidate.to_json()),
    ])])
}
