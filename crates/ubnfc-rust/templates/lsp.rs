//! std のみの全文同期 LSP。JSON 数値 ID は字句を保持する。
use super::editor_json::{self, Json, ToJson};
#[path = "lsp_extensions.rs"]
mod extensions;
pub use extensions::*;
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

/// Java Positions と同じ CR/LF/CRLF とサロゲートペア境界。
pub fn position(text: &str, offset: usize) -> Json {
    let chars: Vec<_> = text.chars().collect();
    let target = offset.min(chars.len());
    let (mut line, mut start, mut i) = (0usize, 0usize, 0usize);
    while i < chars.len() {
        let ch = chars[i];
        i += 1;
        if ch == '\r' && chars.get(i) == Some(&'\n') {
            i += 1;
        }
        if (ch == '\r' || ch == '\n') && i <= target {
            line += 1;
            start = i;
        }
        if i > target {
            break;
        }
    }
    let character: usize = chars[start..target].iter().map(|c| c.len_utf16()).sum();
    Json::object([("line", line.to_json()), ("character", character.to_json())])
}
pub fn range(text: &str, start: usize, end: usize) -> Json {
    Json::object([
        ("start", position(text, start)),
        ("end", position(text, end.max(start))),
    ])
}

pub fn diagnostics(text: &str, uri: &str) -> Json {
    let result = super::parse(text);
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
            let message = if expected.is_empty() {
                if trailing {
                    "構文エラー: 入力の終わりを期待しました（余分な入力）".into()
                } else {
                    "構文エラー: ここでは解析できません".into()
                }
            } else {
                let more = if expected.len() > 8 {
                    format!(" ほか {} 件", expected.len() - 8)
                } else {
                    String::new()
                };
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
                        .map(|s| display(s))
                        .collect::<Vec<_>>()
                        .join(" | "),
                    more
                )
            };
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
            out.push(Json::Object(row));
        }
    }
    Json::Array(out)
}

#[derive(Default)]
pub struct Server {
    documents: BTreeMap<String, String>,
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
    fn capabilities(&self) -> Json {
        let mut caps = BTreeMap::from([(
            "textDocumentSync".into(),
            Json::object([
                ("openClose", Json::Bool(true)),
                ("change", 1usize.to_json()),
                ("save", Json::object([("includeText", Json::Bool(false))])),
            ]),
        )]);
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
            "initialize" => Json::object([("capabilities", self.capabilities())]),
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
                    notification = Some(diagnostics(text, uri));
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
                        notification = Some(diagnostics(text, uri));
                    }
                }
                Json::Null
            }
            "textDocument/didSave" => {
                notification = self.documents.get(uri).map(|text| diagnostics(text, uri));
                Json::Null
            }
            "textDocument/didClose" => {
                self.documents.remove(uri);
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
            out.push(Json::object([
                ("jsonrpc", "2.0".to_json()),
                ("method", "textDocument/publishDiagnostics".to_json()),
                (
                    "params",
                    Json::object([("uri", uri.to_json()), ("diagnostics", diags)]),
                ),
            ]));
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
