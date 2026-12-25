//! std のみの全文同期 LSP。JSON 数値 ID は字句を保持する。
use super::editor_json::{Json, ToJson};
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
pub use regions::{sections, serve_regions, Language, Region, RegionProvider, RegionServer};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};

pub use super::protocol_stdio::{read_frame, write_frame};

pub use super::editor_support::{position, range};

pub fn diagnostics(text: &str, uri: &str) -> Json {
    diagnostics_with_id(text, uri, None)
}
fn diagnostics_with_id(text: &str, uri: &str, diagnostic_id: Option<&str>) -> Json {
    let result = super::parse_with_options(
        text,
        super::ParseOptions {
            build_ast: false,
            expected_terminals: true,
            ..Default::default()
        },
    );
    let Json::Array(editor_rows) =
        super::editor::Editor::default().diagnostics_from_parse(text, &result)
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
            let message = expected_message(&written(d), trailing);
            let r = range(text, offset, offset + d.length_cp);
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
                            format!("最深規則: {}", rule_name(rule)).to_json(),
                        ),
                    ])]),
                );
            }
            if let Some((cut, _)) = &prefix {
                row.insert(
                    "message".into(),
                    format!(
                        "{}（正常な前半だけを索引化）",
                        row["message"].string().unwrap()
                    )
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
    for (id, recovery) in result.recoveries.iter().enumerate() {
        let editor = editor_rows
            .iter()
            .find(|row| row.get("recoveryId") == Some(&id.to_json()))
            .unwrap();
        let expected = result
            .diagnostics
            .iter()
            .find(|d| d.recovery_id == Some(id))
            .map(written)
            .unwrap_or_default();
        let message = expected_message(&expected, false);
        let r = editor.get("range").unwrap().clone();
        out.push(Json::object([
            ("range", r.clone()),
            ("message", format!("回復した領域: {}", message).to_json()),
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
                        format!("回復規則: {}", recovery.rule_id).to_json(),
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
            super::editor::Editor::default().diagnostics_from_parse(text, scoped)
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
                        format!("{}（構文エラーより前の範囲だけを見た結果）", message)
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
    Json::Array(out)
}
fn expected_message(expected: &[&str], trailing: bool) -> String {
    if expected.is_empty() {
        return if trailing {
            "構文エラー: 入力の終わりを期待しました（余分な入力）"
        } else {
            "構文エラー: ここでは解析できません"
        }
        .into();
    }
    format!(
        "{}{}{} を期待しました",
        if trailing {
            "構文エラー（余分な入力）: "
        } else {
            "構文エラー: "
        },
        expected
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join(" | "),
        if expected.len() > 8 {
            format!(" ほか {} 件", expected.len() - 8)
        } else {
            String::new()
        }
    )
}

#[derive(Default)]
pub struct Server {
    documents: BTreeMap<String, String>,
    versions: BTreeMap<String, Json>,
    revisions: BTreeMap<String, u64>,
    revision: u64,
    quick_fix: Option<Box<dyn SyntaxQuickFix>>,
    versioned_edits: bool,
    validator: Option<std::path::PathBuf>,
    catalogs: catalog::Catalogs,
    shutdown: bool,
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
    fn document_diagnostics(&self, uri: &str) -> Option<Json> {
        let text = self.documents.get(uri)?;
        let id = self.quick_fix.as_ref().and(self.fix_id(uri));
        let Json::Array(mut rows) = diagnostics_with_id(text, uri, id.as_deref()) else {
            unreachable!()
        };
        if let Some(executable) = &self.validator {
            rows.extend(validation::diagnostics(text, uri, executable));
        }
        rows.extend(self.catalogs.diagnostics(text));
        if let Some(validator) = &self.semantic_validator {
            let id = self.semantic_quick_fix.as_ref().and(self.fix_id(uri));
            for (index, row) in semantic_rows(validator.as_ref(), text).iter().enumerate() {
                rows.push(semantic_diagnostic(text, row, index, id.as_deref()));
            }
        }
        Some(Json::Array(rows))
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

    /// 1 メッセージから生じる応答・通知。順序は決定的。
    pub fn handle(&mut self, request: &Json) -> Vec<Json> {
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
            "textDocument/codeAction" => match (self.documents.get(uri), self.versions.get(uri)) {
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
            "textDocument/signatureHelp" => match (&self.signatures, self.documents.get(uri)) {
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
            "textDocument/formatting" => match (&self.formatter, self.documents.get(uri)) {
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
                let text = self.documents.get(uri).map(String::as_str);
                let result = navigation::request(method, uri, text, params);
                let position = params.get("position").unwrap_or(&Json::Null);
                match (method, text) {
                    ("textDocument/completion", Some(text)) => match &self.completion_provider {
                        Some(provider) => {
                            provided_completions(provider.as_ref(), text, position, result)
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
                presentation::request(method, self.documents.get(uri).map(String::as_str), params)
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
                if let Some(Json::Array(changes)) = params.get("contentChanges") {
                    if let Some(text) = changes
                        .last()
                        .and_then(|j| j.get("text"))
                        .and_then(|j| j.string().ok())
                    {
                        self.documents.insert(uri.into(), text.into());
                        self.store_version(uri, document);
                        notification = self.document_diagnostics(uri);
                    }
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
pub fn serve(input: impl BufRead, output: impl Write) -> io::Result<i32> {
    serve_with(Server::default(), input, output)
}
/// provider を注入したサーバーも、既定サーバーと同じ stdio ループを使う。
pub fn serve_with(
    mut server: Server,
    mut input: impl BufRead,
    mut output: impl Write,
) -> io::Result<i32> {
    while let Some(request) = read_frame(&mut input)? {
        for message in server.handle(&request) {
            write_frame(&mut output, &message)?;
        }
        if let Some(code) = server.exit_code {
            return Ok(code);
        }
    }
    Ok(if server.shutdown { 0 } else { 1 })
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
        if arg != "--validator" {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "不明な LSP オプション",
            ));
        }
        let path = args.next().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "--validator の絶対パスが必要です",
            )
        })?;
        server = server.with_validator(path.into())?;
    }
    serve_with(server, std::io::stdin().lock(), std::io::stdout().lock())
}
