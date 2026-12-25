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

/// 言語側が主構文診断に対応付ける挿入候補。
pub struct Insertion {
    pub title: String,
    pub text: String,
}
pub trait SyntaxQuickFix {
    fn for_diagnostic(
        &self,
        document: &Analysis<'_>,
        diagnostic: &super::super::Diagnostic,
    ) -> Option<Insertion>;
}
fn point_key(value: &Json) -> Option<(usize, usize)> {
    fn number(value: &Json) -> Option<usize> {
        if let Json::Number(n) = value {
            n.parse().ok()
        } else {
            None
        }
    }
    Some((
        number(value.get("line")?)?,
        number(value.get("character")?)?,
    ))
}
pub fn code_actions(
    provider: &dyn SyntaxQuickFix,
    analysis: &Analysis<'_>,
    version: &Json,
    diagnostics: &Json,
    params: &Json,
) -> Json {
    let empty = || Json::Array(vec![]);
    if analysis.primary.ok {
        return empty();
    }
    let Some(info) = analysis.primary.diagnostics.first() else {
        return empty();
    };
    let Some(context) = params.get("context") else {
        return empty();
    };
    if let Some(Json::Array(only)) = context.get("only") {
        if !only.contains(&"quickfix".to_json()) {
            return empty();
        }
    }
    let Json::Array(current) = diagnostics else {
        return empty();
    };
    let Some(current) = current.first() else {
        return empty();
    };
    let Some(start) = current.get("range").and_then(|r| r.get("start")) else {
        return empty();
    };
    let Some(point) = point_key(start) else {
        return empty();
    };
    let requested = params.get("range");
    let bounds =
        requested.and_then(|r| Some((point_key(r.get("start")?)?, point_key(r.get("end")?)?)));
    if !bounds.is_some_and(|(low, high)| low <= point && point <= high) {
        return empty();
    }
    let id = |d: &Json| {
        d.get("data")
            .and_then(|d| d.get("quickFixDiagnosticId"))
            .cloned()
    };
    let Some(Json::String(_)) = id(current) else {
        return empty();
    };
    let Some(Json::Array(sent)) = context.get("diagnostics") else {
        return empty();
    };
    if !sent.iter().any(|d| {
        ["source", "code", "range"]
            .iter()
            .all(|k| d.get(k) == current.get(k))
            && id(d) == id(current)
    }) {
        return empty();
    }
    let Some(insertion) = provider.for_diagnostic(analysis, info) else {
        return empty();
    };
    // Java String.isBlank と同じ空白集合（NBSP / NEL は空白扱いしない）。
    let blank = java_blank(&insertion.title);
    if blank || insertion.text.is_empty() {
        return empty();
    }
    let positions = super::super::editor_support::Positions::new(analysis.text);
    if point.1 > positions.width(point.0) {
        return empty();
    }
    let cut = offset(analysis.text, start);
    let chars: Vec<_> = analysis.text.chars().collect();
    let candidate = chars[..cut].iter().collect::<String>()
        + &insertion.text
        + &chars[cut..].iter().collect::<String>();
    let parsed = parse_with_options(
        &candidate,
        ParseOptions {
            build_ast: false,
            ..Default::default()
        },
    );
    if !parsed.ok || !parsed.recoveries.is_empty() {
        return empty();
    }
    Json::Array(vec![Json::object([
        ("title", insertion.title.to_json()),
        ("kind", "quickfix".to_json()),
        ("diagnostics", Json::Array(vec![current.clone()])),
        (
            "edit",
            Json::object([(
                "documentChanges",
                Json::Array(vec![Json::object([
                    (
                        "textDocument",
                        Json::object([
                            ("uri", analysis.uri.to_json()),
                            ("version", version.clone()),
                        ]),
                    ),
                    (
                        "edits",
                        Json::Array(vec![Json::object([
                            (
                                "range",
                                Json::object([("start", start.clone()), ("end", start.clone())]),
                            ),
                            ("newText", insertion.text.to_json()),
                        ])]),
                    ),
                ])]),
            )]),
        ),
    ])])
}

pub(crate) fn java_blank(text: &str) -> bool {
    text.chars().all(java_whitespace)
}
pub(crate) fn java_whitespace(c: char) -> bool {
    matches!(c,
        '\u{9}'..='\u{d}' | '\u{1c}'..='\u{20}' | '\u{1680}' |
        '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200a}' |
        '\u{2028}'..='\u{2029}' | '\u{205f}' | '\u{3000}')
}

// ---- 意味の口（#268） ----------------------------------------------------
// 意味の診断・補完の候補・hover は editor.rs の Validator・CompletionProvider・HoverProvider を使う。
// 意味の直し方だけがここで足す trait。Java の Semantics.java と同じ規則で動く
// （共通の fixture は fixtures/lsp/semantic.json）。
pub use super::super::editor::{CompletionProvider, HoverProvider, SemanticDiagnostic, Validator};

/// code point の半開区間 `[start_cp, end_cp)` を `text` に置き換える。
pub struct Replacement {
    pub title: String,
    pub start_cp: usize,
    pub end_cp: usize,
    pub text: String,
}
/// 意味の診断 1 件に対する直し方。置き換えた全文が回復なしで解析できるときだけ出す。
pub trait SemanticQuickFix {
    fn for_diagnostic(
        &self,
        document: &Analysis<'_>,
        diagnostic: &SemanticDiagnostic,
    ) -> Option<Replacement>;
}
/// 言語側の名前の候補に付ける説明。Editor と同じ。
const IDENTIFIER_DETAIL: &str = "識別子";

/// 意味の診断の元の列。validator には AST を含む解析結果を渡す（Editor と同じ）。
pub(crate) fn semantic_rows(validator: &dyn Validator, text: &str) -> Vec<SemanticDiagnostic> {
    let parsed = parse_with_options(
        text,
        ParseOptions {
            build_ast: true,
            expected_terminals: true,
            ..Default::default()
        },
    );
    validator.validate(text, &parsed)
}
/// 範囲は文書の中へ、severity は 1..=4 へ丸める。id があれば直し方の照合用に data を付ける。
pub(crate) fn semantic_diagnostic(
    text: &str,
    row: &SemanticDiagnostic,
    index: usize,
    id: Option<&str>,
) -> Json {
    let length = text.chars().count();
    let start = row.start_cp.min(length);
    let end = row.end_cp.max(start).min(length);
    let mut object = std::collections::BTreeMap::from([
        ("range".into(), range(text, start, end)),
        ("severity".into(), row.severity.clamp(1, 4).to_json()),
        ("code".into(), "semantic".to_json()),
        ("source".into(), "ubnfc".to_json()),
        ("message".into(), row.message.to_json()),
    ]);
    if let Some(id) = id {
        object.insert(
            "data".into(),
            Json::object([
                ("quickFixDiagnosticId", id.to_json()),
                ("semanticIndex", index.to_json()),
            ]),
        );
    }
    Json::Object(object)
}
fn point_or_zero(value: Option<&Json>) -> (usize, usize) {
    let number = |key| match value.and_then(|v| v.get(key)) {
        Some(Json::Number(n)) => n.parse().unwrap_or(0),
        _ => 0,
    };
    (number("line"), number("character"))
}
/// `textDocument/codeAction` の意味の直し方。診断の順に並べる。
pub(crate) fn semantic_actions(
    validator: &dyn Validator,
    fix: &dyn SemanticQuickFix,
    analysis: &Analysis<'_>,
    version: &Json,
    id: &str,
    params: &Json,
) -> Vec<Json> {
    let context = params.get("context").unwrap_or(&Json::Null);
    if let Some(only) = context.get("only") {
        if !matches!(only, Json::Array(kinds) if kinds.contains(&"quickfix".to_json())) {
            return vec![];
        }
    }
    let requested = params.get("range");
    let low = point_or_zero(requested.and_then(|r| r.get("start")));
    let high = point_or_zero(requested.and_then(|r| r.get("end")));
    let sent = match context.get("diagnostics") {
        Some(Json::Array(sent)) => sent.as_slice(),
        _ => &[],
    };
    let text = analysis.text;
    let mut out = Vec::new();
    for (index, row) in semantic_rows(validator, text).iter().enumerate() {
        let current = semantic_diagnostic(text, row, index, Some(id));
        let current_range = current.get("range");
        let start = point_or_zero(current_range.and_then(|r| r.get("start")));
        let end = point_or_zero(current_range.and_then(|r| r.get("end")));
        if !(low <= end && start <= high) {
            continue;
        }
        let matched = sent.iter().any(|d| {
            ["source", "code", "range"]
                .iter()
                .all(|k| d.get(k).is_some() && d.get(k) == current.get(k))
                && d.get("data")
                    .is_some_and(|data| matches!(data, Json::Object(_))
                        && data.get("quickFixDiagnosticId") == Some(&id.to_json())
                        && matches!(data.get("semanticIndex"), Some(Json::Number(n)) if n.parse::<i64>().ok() == Some(index as i64)))
        });
        if !matched {
            continue;
        }
        let Some(replacement) = fix.for_diagnostic(analysis, row) else {
            continue;
        };
        let Some(edit) = semantic_edit(analysis, &replacement) else {
            continue;
        };
        out.push(Json::object([
            ("title", replacement.title.to_json()),
            ("kind", "quickfix".to_json()),
            ("diagnostics", Json::Array(vec![current])),
            (
                "edit",
                Json::object([(
                    "documentChanges",
                    Json::Array(vec![Json::object([
                        (
                            "textDocument",
                            Json::object([
                                ("uri", analysis.uri.to_json()),
                                ("version", version.clone()),
                            ]),
                        ),
                        ("edits", Json::Array(vec![edit])),
                    ])]),
                )]),
            ),
        ]));
    }
    out
}
/// 直し方を確かめて編集にする。題が空・範囲が外・何も変わらない・構文が壊れるなら None。
fn semantic_edit(analysis: &Analysis<'_>, replacement: &Replacement) -> Option<Json> {
    let chars: Vec<_> = analysis.text.chars().collect();
    let (start, end) = (replacement.start_cp, replacement.end_cp);
    if java_blank(&replacement.title) || start > end || end > chars.len() {
        return None;
    }
    if chars[start..end].iter().collect::<String>() == replacement.text {
        return None;
    }
    let candidate = chars[..start].iter().collect::<String>()
        + &replacement.text
        + &chars[end..].iter().collect::<String>();
    let parsed = parse_with_options(
        &candidate,
        ParseOptions {
            build_ast: false,
            ..Default::default()
        },
    );
    if !parsed.ok || !parsed.recoveries.is_empty() {
        return None;
    }
    Some(Json::object([
        ("range", range(analysis.text, start, end)),
        ("newText", replacement.text.to_json()),
    ]))
}
/// 生成した補完の候補に、言語側の名前を足す。綴りで絞り、重なるものを除き、
/// その場に書いて構文の誤りにならないもの（`editor::fits`）だけを足す。並びは label の UTF-16 順。
pub(crate) fn provided_completions(
    provider: &dyn CompletionProvider,
    text: &str,
    position: &Json,
    items: Json,
) -> Json {
    let Json::Array(mut items) = items else {
        return items;
    };
    let cursor = offset(text, position);
    let chars: Vec<_> = text.chars().collect();
    let start = super::super::editor::word_start(&chars, cursor);
    let prefix: String = chars[start..cursor].iter().collect();
    let head: String = chars[..start].iter().collect();
    let mut labels: std::collections::BTreeSet<String> = items
        .iter()
        .filter_map(|item| {
            item.get("label")
                .and_then(|j| j.string().ok())
                .map(str::to_owned)
        })
        .collect();
    for name in provider.identifiers(text, cursor) {
        if name.is_empty()
            || labels.contains(&name)
            || !super::super::editor::prefix_matches(&name, &prefix)
            || !super::super::editor::fits(&head, &name)
        {
            continue;
        }
        items.push(Json::object([
            ("label", name.to_json()),
            ("kind", 6usize.to_json()),
            ("detail", IDENTIFIER_DETAIL.to_json()),
        ]));
        labels.insert(name);
    }
    let label = |item: &Json| -> Vec<u16> {
        item.get("label")
            .and_then(|j| j.string().ok())
            .unwrap_or("")
            .encode_utf16()
            .collect()
    };
    items.sort_by_key(label);
    Json::Array(items)
}
/// 生成した hover に言語側の説明を段落として足す。生成した説明が無ければ範囲なしで出す。
pub(crate) fn provided_hover(
    provider: &dyn HoverProvider,
    text: &str,
    position: &Json,
    hover: Json,
) -> Json {
    let Some(documentation) = provider.documentation(text, offset(text, position)) else {
        return hover;
    };
    if java_blank(&documentation) {
        return hover;
    }
    match hover {
        Json::Object(mut object) => {
            if let Some(Json::Object(contents)) = object.get_mut("contents") {
                if let Some(Json::String(value)) = contents.get_mut("value") {
                    value.push_str("\n\n");
                    value.push_str(&documentation);
                }
            }
            Json::Object(object)
        }
        _ => Json::object([(
            "contents",
            Json::object([
                ("kind", "markdown".to_json()),
                ("value", documentation.to_json()),
            ]),
        )]),
    }
}

/// #269: カーソルの文脈のうち、説明を持つ規則の capture（説明のある capture を先に選ぶ）。Java の
/// `CaptureHelp.context` と同じ。
fn capture_context(text: &str, cursor: usize) -> Option<super::super::CursorContext> {
    use super::super::editor_support::{capture_doc, capture_params, HAS_CAPTURE_DOCS};
    if !HAS_CAPTURE_DOCS {
        return None;
    }
    // crate の `parse_with_options` を通す（scanner を結線したサーバーではその版になる）。
    let contexts = super::super::CursorContext::at(text, cursor, |head| {
        parse_with_options(head, super::super::CursorContext::options(ParseOptions::default()))
    });
    let documented = contexts
        .iter()
        .find(|c| c.capture.is_some_and(|capture| capture_doc(c.rule, capture).is_some()));
    documented
        .or_else(|| contexts.iter().find(|c| c.capture.is_some() && capture_params(c.rule).is_some()))
        .copied()
}
fn markdown(text: Option<&str>) -> Option<Json> {
    text.map(|value| Json::object([("kind", "markdown".to_json()), ("value", value.to_json())]))
}
/// #269: capture の説明を出す組み込みの signature help（言語側の口が無いとき）。Java の
/// `CaptureHelp.signatureHelp` と同じ形。引数のラベルは signature のラベルの中の UTF-16 の位置。
pub(crate) fn capture_signature_help(text: &str, position: &Json) -> Json {
    use super::super::editor_support::{capture_doc, capture_params, capture_rule_doc};
    let Some(context) = capture_context(text, offset(text, position)) else {
        return Json::Null;
    };
    let names = capture_params(context.rule).unwrap_or(&[]);
    let mut label = format!("{}(", context.rule);
    let mut parameters = Vec::new();
    let mut active = None;
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            label.push_str(", ");
        }
        let start = label.encode_utf16().count();
        label.push_str(name);
        let mut parameter = std::collections::BTreeMap::from([(
            "label".to_owned(),
            Json::Array(vec![start.to_json(), label.encode_utf16().count().to_json()]),
        )]);
        if let Some(doc) = markdown(capture_doc(context.rule, name)) {
            parameter.insert("documentation".into(), doc);
        }
        parameters.push(Json::Object(parameter));
        if Some(*name) == context.capture {
            active = Some(i);
        }
    }
    label.push(')');
    let mut signature = std::collections::BTreeMap::from([
        ("label".to_owned(), label.to_json()),
        ("parameters".to_owned(), Json::Array(parameters)),
    ]);
    if let Some(doc) = markdown(capture_rule_doc(context.rule)) {
        signature.insert("documentation".into(), doc);
    }
    let mut result = std::collections::BTreeMap::from([
        ("signatures".to_owned(), Json::Array(vec![Json::Object(signature)])),
        ("activeSignature".to_owned(), 0usize.to_json()),
    ]);
    if let Some(active) = active {
        result.insert("activeParameter".into(), active.to_json());
    }
    Json::Object(result)
}
/// #269: hover に、記号・終端の始まりで書いている capture の説明を足す。Java の `CaptureHelp.hover` と同じ。
pub(crate) fn capture_hover(text: &str, hover: Json) -> Json {
    use super::super::editor_support::capture_doc;
    let Json::Object(mut object) = hover else {
        return hover;
    };
    let Some(start) = object.get("range").and_then(|r| r.get("start")).map(|p| offset(text, p)) else {
        return Json::Object(object);
    };
    let Some(context) = capture_context(text, start) else {
        return Json::Object(object);
    };
    let Some((capture, doc)) = context.capture.and_then(|c| capture_doc(context.rule, c).map(|d| (c, d))) else {
        return Json::Object(object);
    };
    if let Some(Json::Object(contents)) = object.get_mut("contents") {
        if let Some(Json::String(value)) = contents.get_mut("value") {
            value.push_str(&format!("\n\n`{}.{capture}`: {doc}", context.rule));
        }
    }
    Json::Object(object)
}
