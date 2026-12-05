//! std のみの全文同期 LSP。JSON 数値 ID は字句を保持する。
use super::editor_json::{self, Json, ToJson};
#[path = "lsp_extensions.rs"]
mod extensions;
#[path = "lsp_navigation.rs"]
mod navigation;
#[path = "lsp_presentation.rs"]
mod presentation;
pub use extensions::*;
#[path = "lsp_validation.rs"]
mod validation;
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};

/// Content-Length は UTF-8 byte 数。過大フレームは確保前に拒否する。
pub fn read_frame(input: &mut impl BufRead) -> io::Result<Option<Json>> {
    let mut length = None;
    let mut header_bytes = 0;
    loop {
        let mut line = String::new();
        let n = std::io::Read::take(&mut *input, 8193).read_line(&mut line)?;
        if n == 0 && header_bytes == 0 {
            return Ok(None);
        }
        header_bytes += n;
        if n == 0 || header_bytes > 8192 {
            return Err(invalid("不正なヘッダー"));
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| invalid("不正なヘッダー"))?;
        if name.eq_ignore_ascii_case("Content-Length") {
            if length.is_some() {
                return Err(invalid("Content-Length の重複"));
            }
            length = Some(
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| invalid("不正な Content-Length"))?,
            );
        }
    }
    let length = length
        .filter(|n| *n <= 16 * 1024 * 1024)
        .ok_or_else(|| invalid("Content-Length の欠落または上限超過"))?;
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| invalid("不正な UTF-8"))?;
    editor_json::read(text).map(Some).map_err(invalid)
}
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
pub fn write_frame(output: &mut impl Write, message: &Json) -> io::Result<()> {
    let mut text = String::new();
    message.write(&mut text);
    write!(output, "Content-Length: {}\r\n\r\n{}", text.len(), text)?;
    output.flush()
}

pub use super::editor_support::{position, range};

pub fn diagnostics(text: &str, uri: &str) -> Json {
    diagnostics_with_id(text, uri, None)
}
fn diagnostics_with_id(text: &str, uri: &str, diagnostic_id: Option<&str>) -> Json {
    let result = super::parse_with_options(
        text,
        super::ParseOptions {
            build_ast: false,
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
            let expected = if trailing {
                &d.farthest_expected
            } else {
                &d.expected
            };
            let message = expected_message(
                &expected.iter().map(|s| display(s)).collect::<Vec<_>>(),
                trailing,
            );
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
            .map(|d| d.expected.iter().map(|s| display(s)).collect::<Vec<_>>())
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
    shutdown: bool,
    signatures: Option<Box<dyn SignatureHelpProvider>>,
    formatter: Option<Box<dyn DocumentFormatter>>,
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
        let id = if self.quick_fix.is_some()
            && matches!(self.versions.get(uri), Some(Json::Number(_)))
        {
            self.revisions.get(uri).map(|n| n.to_string())
        } else {
            None
        };
        let Json::Array(mut rows) = diagnostics_with_id(text, uri, id.as_deref()) else {
            unreachable!()
        };
        if let Some(executable) = &self.validator {
            rows.extend(validation::diagnostics(text, uri, executable));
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
        }
        if self.formatter.is_some() {
            caps.insert("documentFormattingProvider".into(), Json::Bool(true));
        }
        if self.quick_fix.is_some() {
            caps.insert(
                "codeActionProvider".into(),
                Json::object([("codeActionKinds", Json::Array(vec!["quickfix".to_json()]))]),
            );
        }
        Json::Object(caps)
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
                self.versioned_edits = params
                    .get("capabilities")
                    .and_then(|j| j.get("workspace"))
                    .and_then(|j| j.get("workspaceEdit"))
                    .and_then(|j| j.get("documentChanges"))
                    == Some(&Json::Bool(true));
                Json::object([("capabilities", self.capabilities())])
            }
            "workspace/didChangeWatchedFiles" | "workspace/didChangeConfiguration" => {
                return self
                    .documents
                    .keys()
                    .filter_map(|uri| {
                        self.document_diagnostics(uri)
                            .map(|rows| publish(uri, rows))
                    })
                    .collect();
            }
            "textDocument/codeAction" => {
                match (
                    &self.quick_fix,
                    self.documents.get(uri),
                    self.versions.get(uri),
                ) {
                    (Some(provider), Some(text), Some(version @ Json::Number(_)))
                        if self.versioned_edits =>
                    {
                        code_actions(
                            provider.as_ref(),
                            &Analysis::new(uri, text),
                            version,
                            &self.document_diagnostics(uri).unwrap(),
                            params,
                        )
                    }
                    _ => Json::Array(vec![]),
                }
            }
            "textDocument/signatureHelp" => match (&self.signatures, self.documents.get(uri)) {
                (Some(provider), Some(text)) => signature_help(
                    provider.as_ref(),
                    &Analysis::new(uri, text),
                    params.get("position").unwrap_or(&Json::Null),
                ),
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
            | "textDocument/completion" => navigation::request(
                method,
                uri,
                self.documents.get(uri).map(String::as_str),
                params,
            ),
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
