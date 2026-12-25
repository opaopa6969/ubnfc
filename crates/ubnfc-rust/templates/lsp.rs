//! std のみの全文同期 LSP。JSON 数値 ID は字句を保持する。
use super::editor_json::{Json, ToJson};
use super::messages::{self, Locale, Message};
#[path = "lsp_extensions.rs"]
mod extensions;
#[path = "lsp_navigation.rs"]
mod navigation;
#[path = "lsp_presentation.rs"]
mod presentation;
pub use extensions::*;
#[path = "lsp_catalog.rs"]
mod catalog;
#[path = "lsp_validation.rs"]
mod validation;
#[path = "lsp_regions.rs"]
mod regions;
pub use regions::{
    sections, serve_regions, serve_regions_stdio, Language, Region, RegionProvider, RegionServer,
};
#[path = "lsp_schedule.rs"]
mod schedule;
pub use schedule::DEFAULT_DIAGNOSTICS_DELAY;
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Duration;

pub use super::protocol_stdio::{read_frame, write_frame};

pub use super::editor_support::{position, range};
use super::editor_support::Positions;

/// 解析する文書の長さの上限の既定（code point）。
pub const DEFAULT_MAX_DOCUMENT_CHARS: usize = 4 * 1024 * 1024;
/// LSP の 1 通の上限（byte）。文書の長さの上限を超えた文書も、読んで「確かめられませんでした」と答えられるようにする。
const MAX_MESSAGE: usize = 256 * 1024 * 1024;
fn read_message(input: &mut impl BufRead) -> io::Result<Option<Json>> {
    super::protocol_stdio::read_frame_within(input, MAX_MESSAGE)
}

/// 確かめられなかった（誤りが無いのではない）ことを、文書の先頭に示す診断（#280）。Java の `Diagnostics.unchecked` と同じ。
fn unchecked(locale: Locale, reason: &Message, args: &[&str]) -> Json {
    let reason = reason.format(locale, args);
    let start = || Json::object([("line", 0usize.to_json()), ("character", 0usize.to_json())]);
    Json::object([
        ("range", Json::object([("start", start()), ("end", start())])),
        ("severity", 1usize.to_json()),
        ("code", "unchecked".to_json()),
        ("source", "ubnfc".to_json()),
        ("message", messages::UNCHECKED.format(locale, &[&reason]).to_json()),
    ])
}

pub fn diagnostics(text: &str, uri: &str) -> Json {
    diagnostics_in(text, uri, Locale::default())
}
/// 文の言語を選ぶ版。文法デバッガ（DAP）が `initialize` の `locale` で解析の失敗を報告するときに使う（#297）。
pub(crate) fn diagnostics_in(text: &str, uri: &str, locale: Locale) -> Json {
    Json::Array(diagnostics_with_id(
        text,
        &Positions::new(text),
        uri,
        None,
        locale,
    ))
}
fn diagnostics_with_id(
    text: &str,
    positions: &Positions,
    uri: &str,
    diagnostic_id: Option<&str>,
    locale: Locale,
) -> Vec<Json> {
    let result = super::parse_with_options(
        text,
        super::ParseOptions {
            build_ast: false,
            expected_terminals: true,
            ..Default::default()
        },
    );
    let Json::Array(editor_rows) =
        super::editor::Editor::default().diagnostics_at(text, positions, &result, locale)
    else {
        unreachable!()
    };
    let prefix = if result.ok {
        None
    } else {
        let farthest = result
            .diagnostics
            .first()
            .map_or(text.chars().count(), |d| d.offset_cp.max(d.farthest_cp));
        let limit = farthest.min(text.chars().count().saturating_sub(1));
        (1..=limit).rev().find_map(|cut| {
            let head: String = text.chars().take(cut).collect();
            let parsed = super::parse_with_options(
                &head,
                super::ParseOptions {
                    build_ast: false,
                    ..Default::default()
                },
            );
            parsed.ok.then_some((cut, parsed))
        })
    };
    let mut out = Vec::new();
    if !result.ok {
        if let Some(d) = result.diagnostics.first() {
            let trailing = d.kind == super::DiagnosticKind::TrailingInput;
            let offset = if trailing { d.farthest_cp } else { d.offset_cp };
            let message = expected_message(&written(d), trailing, locale);
            let r = positions.range(offset, offset + d.length_cp);
            let mut row = BTreeMap::from([
                ("range".into(), r.clone()),
                ("message".into(), message.to_json()),
                ("severity".into(), 1usize.to_json()),
                ("source".into(), "ubnfc".to_json()),
                (
                    "code".into(),
                    d.deepest_rule
                        .map(rule_name)
                        .unwrap_or(if trailing { "trailing_input" } else { "syntax" })
                        .to_json(),
                ),
            ]);
            if let Some(rule) = d.deepest_rule {
                row.insert(
                    "relatedInformation".into(),
                    Json::Array(vec![Json::object([
                        (
                            "location",
                            Json::object([("uri", uri.to_json()), ("range", r)]),
                        ),
                        (
                            "message",
                            messages::DEEPEST_RULE.format(locale, &[rule_name(rule)]).to_json(),
                        ),
                    ])]),
                );
            }
            if let Some((cut, _)) = &prefix {
                row.insert(
                    "message".into(),
                    messages::PREFIX_INDEXED
                        .format(locale, &[row["message"].string().unwrap()])
                        .to_json(),
                );
                row.insert(
                    "data".into(),
                    Json::object([
                        ("analysis", "prefix".to_json()),
                        ("indexedThroughCp", cut.to_json()),
                    ]),
                );
            }
            if let Some(id) = diagnostic_id {
                let data = row
                    .entry("data".into())
                    .or_insert_with(|| Json::Object(BTreeMap::new()));
                if let Json::Object(data) = data {
                    data.insert("quickFixDiagnosticId".into(), id.to_json());
                }
            }
            out.push(Json::Object(row));
        }
    }
    // 回復の番号で引けるようにしておく。回復ごとに一覧を探すと、誤りの数の 2 乗になる（#280）。
    let recovered = editor_rows
        .iter()
        .filter(|row| row.get("recoveryId").is_some());
    let mut recovery_diagnostics = vec![None; result.recoveries.len()];
    for d in &result.diagnostics {
        if let Some(slot) = d.recovery_id.and_then(|id| recovery_diagnostics.get_mut(id)) {
            slot.get_or_insert(d);
        }
    }
    // editor の行は、回復の番号の順に並ぶ。
    for ((recovery, editor), diagnostic) in
        result.recoveries.iter().zip(recovered).zip(recovery_diagnostics)
    {
        let expected = diagnostic.map(written).unwrap_or_default();
        let message = expected_message(&expected, false, locale);
        let r = editor.get("range").unwrap().clone();
        out.push(Json::object([
            ("range", r.clone()),
            ("message", messages::RECOVERED.format(locale, &[&message]).to_json()),
            ("severity", 1usize.to_json()),
            ("source", "ubnfc".to_json()),
            ("code", "recovery".to_json()),
            (
                "data",
                Json::object([
                    ("origin", "recovery".to_json()),
                    ("ruleId", recovery.rule_id.to_json()),
                    ("mode", recovery.mode.to_json()),
                    ("expected", expected.as_slice().to_json()),
                    ("skippedRange", editor.get("skippedRange").unwrap().clone()),
                ]),
            ),
            (
                "relatedInformation",
                Json::Array(vec![Json::object([
                    (
                        "location",
                        Json::object([("uri", uri.to_json()), ("range", r)]),
                    ),
                    (
                        "message",
                        messages::RECOVERY_RULE
                            .format(locale, &[recovery.rule_id])
                            .to_json(),
                    ),
                ])]),
            ),
        ]));
    }
    let scoped = prefix
        .as_ref()
        .map(|(_, p)| p)
        .or(result.ok.then_some(&result));
    if let Some(scoped) = scoped {
        let Json::Array(rows) =
            super::editor::Editor::default().diagnostics_at(text, positions, scoped, locale)
        else {
            unreachable!()
        };
        for row in rows
            .iter()
            .filter(|r| r.get("kind").and_then(|j| j.string().ok()) == Some("scope"))
        {
            let message = row.get("message").unwrap().string().unwrap();
            out.push(Json::object([
                ("range", row.get("range").unwrap().clone()),
                (
                    "message",
                    if prefix.is_some() {
                        messages::BEFORE_ERROR.format(locale, &[message])
                    } else {
                        message.into()
                    }
                    .to_json(),
                ),
                ("severity", row.get("severity").unwrap().clone()),
                ("source", "ubnfc".to_json()),
                (
                    "code",
                    if prefix.is_some() {
                        "scope-prefix"
                    } else {
                        "scope"
                    }
                    .to_json(),
                ),
            ]));
        }
    }
    out
}
fn expected_message(expected: &[&str], trailing: bool, locale: Locale) -> String {
    if expected.is_empty() {
        return if trailing {
            messages::SYNTAX_END
        } else {
            messages::SYNTAX_HERE
        }
        .text(locale)
        .into();
    }
    let (shown, rest) = expected.split_at(expected.len().min(8));
    let shown = shown.join(" | ");
    if rest.is_empty() {
        let message = if trailing {
            messages::TRAILING_EXPECTED
        } else {
            messages::SYNTAX_EXPECTED
        };
        return message.format(locale, &[&shown]);
    }
    let message = if trailing {
        messages::TRAILING_EXPECTED_MORE
    } else {
        messages::SYNTAX_EXPECTED_MORE
    };
    message.format(locale, &[&shown, &rest.len().to_string()])
}

#[derive(Default)]
pub struct Server {
    documents: BTreeMap<String, String>,
    versions: BTreeMap<String, Json>,
    revisions: BTreeMap<String, u64>,
    revision: u64,
    quick_fix: Option<Box<dyn SyntaxQuickFix>>,
    versioned_edits: bool,
    /// 編集者に見せる文の言語（`initialize` の `locale`、#272）。
    locale: Locale,
    validator: Option<std::path::PathBuf>,
    catalogs: catalog::Catalogs,
    shutdown: bool,
    max_document: Option<usize>,
    diagnostics_delay: Option<Duration>,
    signatures: Option<Box<dyn SignatureHelpProvider>>,
    formatter: Option<Box<dyn DocumentFormatter>>,
    semantic_validator: Option<Box<dyn Validator>>,
    completion_provider: Option<Box<dyn CompletionProvider>>,
    hover_provider: Option<Box<dyn HoverProvider>>,
    semantic_quick_fix: Option<Box<dyn SemanticQuickFix>>,
    pub exit_code: Option<i32>,
}
impl Server {
    pub fn with_providers(
        signatures: Option<Box<dyn SignatureHelpProvider>>,
        formatter: Option<Box<dyn DocumentFormatter>>,
    ) -> Self {
        Self {
            signatures,
            formatter,
            ..Default::default()
        }
    }
    pub fn with_quick_fix(mut self, provider: Box<dyn SyntaxQuickFix>) -> Self {
        self.quick_fix = Some(provider);
        self
    }
    /// 意味の診断の口（#268）。`Editor` と同じ `Validator`。
    pub fn with_semantic_validator(mut self, validator: Box<dyn Validator>) -> Self {
        self.semantic_validator = Some(validator);
        self
    }
    /// 補完の候補の口（#268）。
    pub fn with_completion_provider(mut self, provider: Box<dyn CompletionProvider>) -> Self {
        self.completion_provider = Some(provider);
        self
    }
    /// hover の口（#268）。
    pub fn with_hover_provider(mut self, provider: Box<dyn HoverProvider>) -> Self {
        self.hover_provider = Some(provider);
        self
    }
    /// 意味の直し方の口（#268）。意味の診断の口と組で使う。
    pub fn with_semantic_quick_fix(mut self, fix: Box<dyn SemanticQuickFix>) -> Self {
        self.semantic_quick_fix = Some(fix);
        self
    }
    /// `serve_stdio` で、`didChange` が止まってから解析して診断を送るまでの待ち時間（#280）。0 なら変更ごとにすぐ送る。
    pub fn with_diagnostics_delay(mut self, delay: Duration) -> Self {
        self.diagnostics_delay = Some(delay);
        self
    }
    /// 解析する文書の長さの上限（code point、#280）。超えた文書は解析せず、その旨の診断だけを出す。要求には空の結果を返す。
    pub fn with_max_document_chars(mut self, chars: usize) -> Self {
        self.max_document = Some(chars);
        self
    }
    fn max_document(&self) -> usize {
        self.max_document.unwrap_or(DEFAULT_MAX_DOCUMENT_CHARS)
    }
    fn too_large(&self, text: &str) -> bool {
        text.len() > self.max_document() && text.chars().count() > self.max_document()
    }
    /// 開いている文書の本文。開いていない・大きすぎて解析しない文書なら None。
    fn opened(&self, uri: &str) -> Option<&str> {
        self.documents
            .get(uri)
            .map(String::as_str)
            .filter(|text| !self.too_large(text))
    }
    /// 変わった本文（全文同期の最後の変更）を覚える。解析はしない。
    fn store_change(&mut self, params: &Json) -> bool {
        let document = params.get("textDocument").unwrap_or(&Json::Null);
        let uri = document
            .get("uri")
            .and_then(|j| j.string().ok())
            .unwrap_or("");
        let Some(Json::Array(changes)) = params.get("contentChanges") else {
            return false;
        };
        let Some(text) = changes
            .last()
            .and_then(|j| j.get("text"))
            .and_then(|j| j.string().ok())
        else {
            return false;
        };
        self.documents.insert(uri.into(), text.into());
        self.store_version(uri, document);
        true
    }
    /// 版付きの文書なら、直し方の照合に使う版の識別子。
    fn fix_id(&self, uri: &str) -> Option<String> {
        if matches!(self.versions.get(uri), Some(Json::Number(_))) {
            self.revisions.get(uri).map(|n| n.to_string())
        } else {
            None
        }
    }
    pub fn with_validator(mut self, executable: std::path::PathBuf) -> io::Result<Self> {
        if !UBNF_SERVER || !executable.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "--validator は UBNF サーバに実行ファイルの絶対パスを指定してください",
            ));
        }
        self.validator = Some(executable);
        Ok(self)
    }
    fn store_version(&mut self, uri: &str, document: &Json) {
        self.revision += 1;
        self.revisions.insert(uri.into(), self.revision);
        self.versions.insert(
            uri.into(),
            document.get("version").cloned().unwrap_or(Json::Null),
        );
    }
    /// 今の版の診断。どこで失敗しても、誤りが無いようには見せず「確かめられませんでした」を返す（#280）。
    fn document_diagnostics(&self, uri: &str) -> Option<Json> {
        let text = self.documents.get(uri)?;
        if self.too_large(text) {
            let sizes = [text.chars().count(), self.max_document()].map(|n| n.to_string());
            return Some(Json::Array(vec![unchecked(
                self.locale,
                &messages::TOO_LARGE,
                &[&sizes[0], &sizes[1]],
            )]));
        }
        let rows = catch_unwind(AssertUnwindSafe(|| {
            let positions = Positions::new(text);
            let id = self.quick_fix.as_ref().and(self.fix_id(uri));
            let mut rows = diagnostics_with_id(text, &positions, uri, id.as_deref(), self.locale);
            if let Some(executable) = &self.validator {
                rows.extend(validation::diagnostics(text, uri, executable, self.locale));
            }
            rows.extend(self.catalogs.diagnostics(text, &positions, self.locale));
            if let Some(validator) = &self.semantic_validator {
                let id = self.semantic_quick_fix.as_ref().and(self.fix_id(uri));
                // 意味の口だけが失敗したら、構文の診断は残す。
                match catch_unwind(AssertUnwindSafe(|| semantic_rows(validator.as_ref(), text))) {
                    Ok(found) => rows.extend(found.iter().enumerate().map(|(index, row)| {
                        semantic_diagnostic(&positions, row, index, id.as_deref())
                    })),
                    Err(_) => rows.push(unchecked(self.locale, &messages::SEMANTIC_FAILED, &[])),
                }
            }
            rows
        }));
        Some(Json::Array(
            rows.unwrap_or_else(|_| vec![unchecked(self.locale, &messages::INTERNAL, &[])]),
        ))
    }
    fn capabilities(&self) -> Json {
        let mut caps = BTreeMap::from([(
            "textDocumentSync".into(),
            Json::object([
                ("openClose", Json::Bool(true)),
                ("change", 1usize.to_json()),
                ("save", Json::object([("includeText", Json::Bool(false))])),
            ]),
        )]);
        for key in [
            "definitionProvider",
            "referencesProvider",
            "renameProvider",
            "documentSymbolProvider",
            "hoverProvider",
        ] {
            caps.insert(key.into(), Json::Bool(true));
        }
        caps.insert(
            "completionProvider".into(),
            Json::object([("resolveProvider", Json::Bool(false))]),
        );
        caps.insert("foldingRangeProvider".into(), Json::Bool(true));
        caps.insert(
            "semanticTokensProvider".into(),
            presentation::semantic_capability(),
        );
        if super::editor_support::HAS_INLAY {
            caps.insert("inlayHintProvider".into(), Json::Bool(true));
        }
        if let Some(provider) = &self.signatures {
            caps.insert(
                "signatureHelpProvider".into(),
                Json::object([(
                    "triggerCharacters",
                    provider.trigger_characters().as_slice().to_json(),
                )]),
            );
        } else if super::editor_support::HAS_CAPTURE_DOCS {
            // #269: 言語側の口が無くても、capture の説明を書いた文法では組み込みの signature help を出す。
            caps.insert(
                "signatureHelpProvider".into(),
                Json::object([("triggerCharacters", Json::Array(vec![" ".to_json()]))]),
            );
        }
        if self.formatter.is_some() {
            caps.insert("documentFormattingProvider".into(), Json::Bool(true));
        }
        if self.quick_fix.is_some() || self.semantic_quick_fix.is_some() {
            caps.insert(
                "codeActionProvider".into(),
                Json::object([("codeActionKinds", Json::Array(vec!["quickfix".to_json()]))]),
            );
        }
        Json::Object(caps)
    }

    /// JSON-RPC の 1 通（要求か通知）を処理し、出す通（応答と、診断などの通知）を JSON の文字列で返す（#275）。
    /// stdio を使わずに、`RegionServer` が子のサーバーとして呼ぶ。`exit` と、`method` の無い通は何もしない。
    pub fn exchange(&mut self, message: &str) -> Vec<String> {
        let request = match super::editor_json::read(message) {
            Ok(request) => request,
            Err(error) => {
                let mut text = String::new();
                Json::object([
                    ("jsonrpc", "2.0".to_json()),
                    ("id", Json::Null),
                    (
                        "error",
                        Json::object([
                            ("code", Json::Number("-32700".into())),
                            ("message", error.to_json()),
                        ]),
                    ),
                ])
                .write(&mut text);
                return vec![text];
            }
        };
        match request.get("method").and_then(|m| m.string().ok()) {
            None => return Vec::new(),
            Some("exit") if request.get("id").is_none() => return Vec::new(),
            _ => {}
        }
        self.handle(&request)
            .iter()
            .map(|message| {
                let mut text = String::new();
                message.write(&mut text);
                text
            })
            .collect()
    }

    /// 1 メッセージから生じる応答・通知。順序は決定的。要求の処理が panic したら `-32603` を返す（Java と同じ）。
    pub fn handle(&mut self, request: &Json) -> Vec<Json> {
        catch_unwind(AssertUnwindSafe(|| self.respond(request))).unwrap_or_else(|_| {
            request
                .get("id")
                .map(|id| {
                    Json::object([
                        ("jsonrpc", "2.0".to_json()),
                        ("id", id.clone()),
                        (
                            "error",
                            Json::object([
                                ("code", Json::Number("-32603".into())),
                                ("message", "Internal error.".to_json()),
                            ]),
                        ),
                    ])
                })
                .into_iter()
                .collect()
        })
    }
    fn respond(&mut self, request: &Json) -> Vec<Json> {
        let method = request
            .get("method")
            .and_then(|j| j.string().ok())
            .unwrap_or("");
        let params = request.get("params").unwrap_or(&Json::Null);
        let document = params.get("textDocument").unwrap_or(&Json::Null);
        let uri = document
            .get("uri")
            .and_then(|j| j.string().ok())
            .unwrap_or("");
        let mut notification = None;
        let result = match method {
            "initialize" => {
                self.locale = Locale::from_json(params.get("locale"));
                self.catalogs
                    .configure(params.get("initializationOptions").unwrap_or(&Json::Null));
                self.versioned_edits = params
                    .get("capabilities")
                    .and_then(|j| j.get("workspace"))
                    .and_then(|j| j.get("workspaceEdit"))
                    .and_then(|j| j.get("documentChanges"))
                    == Some(&Json::Bool(true));
                Json::object([("capabilities", self.capabilities())])
            }
            "workspace/didChangeWatchedFiles" | "workspace/didChangeConfiguration" => {
                if method == "workspace/didChangeConfiguration" {
                    self.catalogs
                        .configure(params.get("settings").unwrap_or(&Json::Null));
                }
                return self
                    .documents
                    .keys()
                    .filter_map(|uri| {
                        self.document_diagnostics(uri)
                            .map(|rows| publish(uri, rows))
                    })
                    .collect();
            }
            // 構文の直し方を先に、意味の直し方を診断の順に並べる。
            "textDocument/codeAction" => match (self.opened(uri), self.versions.get(uri)) {
                (Some(text), Some(version @ Json::Number(_)))
                    if self.versioned_edits
                        && (self.quick_fix.is_some() || self.semantic_quick_fix.is_some()) =>
                {
                    let analysis = Analysis::new(uri, text);
                    let mut actions = Vec::new();
                    if let Some(provider) = &self.quick_fix {
                        if let Json::Array(rows) = code_actions(
                            provider.as_ref(),
                            &analysis,
                            version,
                            &self.document_diagnostics(uri).unwrap(),
                            params,
                        ) {
                            actions.extend(rows);
                        }
                    }
                    if let (Some(fix), Some(validator), Some(id)) = (
                        &self.semantic_quick_fix,
                        &self.semantic_validator,
                        self.fix_id(uri),
                    ) {
                        actions.extend(semantic_actions(
                            validator.as_ref(),
                            fix.as_ref(),
                            &analysis,
                            version,
                            &id,
                            params,
                        ));
                    }
                    Json::Array(actions)
                }
                _ => Json::Array(vec![]),
            },
            "textDocument/signatureHelp" => match (&self.signatures, self.opened(uri)) {
                (Some(provider), Some(text)) => signature_help(
                    provider.as_ref(),
                    &Analysis::new(uri, text),
                    params.get("position").unwrap_or(&Json::Null),
                ),
                (None, Some(text)) => {
                    capture_signature_help(text, params.get("position").unwrap_or(&Json::Null))
                }
                _ => Json::Null,
            },
            "textDocument/formatting" => match (&self.formatter, self.opened(uri)) {
                (Some(provider), Some(text)) => {
                    formatting(provider.as_ref(), &Analysis::new(uri, text))
                }
                _ => Json::Array(vec![]),
            },
            "textDocument/definition"
            | "textDocument/references"
            | "textDocument/rename"
            | "textDocument/documentSymbol"
            | "textDocument/hover"
            | "textDocument/completion" => {
                let text = self.opened(uri);
                let result = navigation::request(method, uri, text, params, self.locale);
                let position = params.get("position").unwrap_or(&Json::Null);
                match (method, text) {
                    ("textDocument/completion", Some(text)) => match &self.completion_provider {
                        Some(provider) => {
                            provided_completions(
                                provider.as_ref(),
                                text,
                                position,
                                result,
                                self.locale,
                            )
                        }
                        None => result,
                    },
                    ("textDocument/hover", Some(text)) => {
                        let result = capture_hover(text, result);
                        match &self.hover_provider {
                            Some(provider) => provided_hover(provider.as_ref(), text, position, result),
                            None => result,
                        }
                    }
                    _ => result,
                }
            }
            "textDocument/foldingRange"
            | "textDocument/semanticTokens/full"
            | "textDocument/inlayHint" => {
                presentation::request(method, self.opened(uri), params)
            }
            "shutdown" => {
                self.shutdown = true;
                Json::Null
            }
            "exit" => {
                self.exit_code = Some(if self.shutdown { 0 } else { 1 });
                Json::Null
            }
            "textDocument/didOpen" => {
                if let Some(text) = document.get("text").and_then(|j| j.string().ok()) {
                    self.documents.insert(uri.into(), text.into());
                    self.store_version(uri, document);
                    notification = self.document_diagnostics(uri);
                }
                Json::Null
            }
            "textDocument/didChange" => {
                if self.store_change(params) {
                    notification = self.document_diagnostics(uri);
                }
                Json::Null
            }
            "textDocument/didSave" => {
                notification = self.document_diagnostics(uri);
                Json::Null
            }
            "textDocument/didClose" => {
                self.documents.remove(uri);
                self.versions.remove(uri);
                self.revisions.remove(uri);
                notification = Some(Json::Array(vec![]));
                Json::Null
            }
            "initialized" | "$/cancelRequest" => Json::Null,
            _ => {
                return request
                    .get("id")
                    .map(|id| {
                        vec![Json::object([
                            ("jsonrpc", "2.0".to_json()),
                            ("id", id.clone()),
                            (
                                "error",
                                Json::object([
                                    ("code", Json::Number("-32601".into())),
                                    ("message", "Method not found".to_json()),
                                ]),
                            ),
                        ])]
                    })
                    .unwrap_or_default();
            }
        };
        let mut out = Vec::new();
        if let Some(id) = request.get("id") {
            out.push(Json::object([
                ("jsonrpc", "2.0".to_json()),
                ("id", id.clone()),
                ("result", result),
            ]));
        }
        if let Some(diags) = notification {
            out.push(publish(uri, diags));
        }
        out
    }
}
impl schedule::Service for Server {
    fn handle(&mut self, request: &Json) -> Vec<Json> {
        Server::handle(self, request)
    }
    fn change(&mut self, params: &Json) {
        self.store_change(params);
    }
    fn settle(&mut self, uri: &str) -> Vec<Json> {
        self.document_diagnostics(uri)
            .map(|rows| publish(uri, rows))
            .into_iter()
            .collect()
    }
    fn exit_code(&self) -> Option<i32> {
        self.exit_code
    }
    fn end_code(&self) -> i32 {
        if self.shutdown {
            0
        } else {
            1
        }
    }
}
pub fn serve(input: impl BufRead, output: impl Write) -> io::Result<i32> {
    serve_with(Server::default(), input, output)
}
/// provider を注入したサーバーも、既定サーバーと同じ stdio ループを使う。
/// 変更ごとにすぐ解析して診断を送る。打鍵が続くあいだ待つのは `serve_stdio`（#280）。
pub fn serve_with(
    mut server: Server,
    input: impl BufRead,
    output: impl Write,
) -> io::Result<i32> {
    schedule::immediate(&mut server, input, output)
}
/// 標準入出力で動かす。変更が続くあいだは待ち、最後の版だけを解析して診断を送る（#280）。
pub fn serve_stdio(mut server: Server) -> io::Result<i32> {
    let delay = server
        .diagnostics_delay
        .unwrap_or(DEFAULT_DIAGNOSTICS_DELAY);
    stdio(&mut server, delay)
}
fn stdio(service: &mut impl schedule::Service, delay: Duration) -> io::Result<i32> {
    if delay.is_zero() {
        return schedule::immediate(service, io::stdin().lock(), io::stdout().lock());
    }
    // 読み取りのスレッドへ渡せるように、lock でなく自分の buffer で読む。
    let input = io::BufReader::new(io::stdin());
    schedule::debounced(service, input, io::stdout().lock(), delay)
}

fn publish(uri: &str, diagnostics: Json) -> Json {
    Json::object([
        ("jsonrpc", "2.0".to_json()),
        ("method", "textDocument/publishDiagnostics".to_json()),
        (
            "params",
            Json::object([("uri", uri.to_json()), ("diagnostics", diagnostics)]),
        ),
    ])
}
/// 生成 stdio バイナリの明示設定。
pub fn main_stdio() -> io::Result<i32> {
    let mut server = Server::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        // vscode-languageclient は TransportKind.stdio のとき必ずこれを足す。転送は常に stdio。
        if arg == "--stdio" {
            continue;
        }
        let invalid = |message: &str| io::Error::new(io::ErrorKind::InvalidInput, message);
        let mut number = |message: &str| {
            args.next()
                .and_then(|value| value.parse::<u32>().ok())
                .ok_or_else(|| invalid(message))
        };
        match arg.as_str() {
            "--diagnostics-delay-ms" => {
                let millis = number("--diagnostics-delay-ms の値（0 以上の整数）が必要です")?;
                server = server.with_diagnostics_delay(Duration::from_millis(millis.into()));
            }
            "--max-document-chars" => {
                let chars = number("--max-document-chars の値（0 以上の整数）が必要です")?;
                server = server.with_max_document_chars(chars as usize);
            }
            "--validator" => {
                let path = args
                    .next()
                    .ok_or_else(|| invalid("--validator の絶対パスが必要です"))?;
                server = server.with_validator(path.into())?;
            }
            _ => return Err(invalid("不明な LSP オプション")),
        }
    }
    serve_stdio(server)
}
