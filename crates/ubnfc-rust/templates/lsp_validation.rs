//! D-101: 明示された front の JSON CLI で未保存文書を検査する。
use super::super::editor_json;
use super::super::messages::{self, Locale};
use super::{range, Json, ToJson};
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Work(PathBuf);
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn work() -> io::Result<Work> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "ubnfc-validation-{}-{stamp}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&path)?;
    Ok(Work(path))
}
fn problem(text: &str, code: &str, message: &str, severity: usize) -> Json {
    Json::object([
        ("range", range(text, 0, 0)),
        ("source", "ubnfc-front".to_json()),
        ("severity", severity.to_json()),
        ("code", code.to_json()),
        ("message", message.to_json()),
    ])
}
pub fn diagnostics(text: &str, uri: &str, executable: &Path, locale: Locale) -> Vec<Json> {
    match run(text, uri, executable, locale) {
        Ok(rows) => rows,
        Err(_) => vec![problem(
            text,
            "front-unavailable",
            messages::FRONT_UNAVAILABLE.text(locale),
            1,
        )],
    }
}
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "不正な front 応答または URI")
}
fn scalar(value: Option<&Json>) -> io::Result<String> {
    match value {
        Some(Json::String(s) | Json::Number(s)) => Ok(s.clone()),
        Some(Json::Bool(v)) => Ok(v.to_string()),
        _ => Err(invalid()),
    }
}
fn run(text: &str, uri: &str, executable: &Path, locale: Locale) -> io::Result<Vec<Json>> {
    let work = work()?;
    let source = work.0.join("document.ubnf");
    fs::write(&source, snapshot(text, uri)?)?;
    let report = work.0.join("report.json");
    let output = fs::File::create(&report)?;
    let mut child = Command::new(executable)
        .args(["validate", "--grammar"])
        .arg(&source)
        .args(["--format", "json"])
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(Stdio::null())
        .spawn()?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(10))
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                if let Err(error) = result {
                    return Err(error);
                }
                return Ok(vec![problem(
                    text,
                    "front-timeout",
                    messages::FRONT_TIMEOUT.text(locale),
                    1,
                )]);
            }
        }
    };
    if !matches!(status.code(), Some(0 | 1)) || fs::metadata(&report)?.len() > 1_048_576 {
        return Ok(vec![problem(
            text,
            "front-failed",
            messages::FRONT_FAILED.text(locale),
            1,
        )]);
    }
    let report = editor_json::read(&fs::read_to_string(report)?).map_err(|_| invalid())?;
    let Some(Json::Array(issues)) = report.get("issues") else {
        return Err(invalid());
    };
    let mut rows = Vec::new();
    for issue in issues {
        let mut message = scalar(issue.get("message"))?;
        let hint = scalar(issue.get("hint"))?;
        if !super::java_blank(&hint) {
            message = messages::FRONT_HINT.format(locale, &[&message, &hint]);
        }
        rows.push(problem(
            text,
            &scalar(issue.get("code"))?,
            &message,
            if scalar(issue.get("severity"))? == "WARNING" {
                2
            } else {
                1
            },
        ));
    }
    Ok(rows)
}
pub(crate) fn file_path(uri: &str) -> io::Result<Option<PathBuf>> {
    if !uri.starts_with("file:") {
        return if uri.chars().any(char::is_whitespace) {
            Err(invalid())
        } else {
            Ok(None)
        };
    }
    let value = uri
        .strip_prefix("file://")
        .or_else(|| uri.strip_prefix("file:"))
        .unwrap();
    if !value.starts_with('/') || value.contains(['?', '#']) {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    let raw = value.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = std::str::from_utf8(raw.get(i + 1..i + 3).ok_or_else(invalid)?)
                .map_err(|_| invalid())?;
            bytes.push(u8::from_str_radix(hex, 16).map_err(|_| invalid())?);
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    Ok(Some(PathBuf::from(
        String::from_utf8(bytes).map_err(|_| invalid())?,
    )))
}
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}
fn unquote(token: &str) -> io::Result<String> {
    if token.starts_with('"') {
        return scalar(Some(&editor_json::read(token).map_err(|_| invalid())?));
    }
    let inner = token
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .ok_or_else(invalid)?;
    let mut json = String::from("\"");
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => json.push_str("\\\""),
            '\\' => {
                let next = chars.next().ok_or_else(invalid)?;
                if next == '\'' {
                    json.push('\'');
                } else {
                    json.push('\\');
                    json.push(next);
                }
            }
            _ => json.push(c),
        }
    }
    json.push('"');
    scalar(Some(&editor_json::read(&json).map_err(|_| invalid())?))
}
fn snapshot(text: &str, uri: &str) -> io::Result<String> {
    let Some(path) = file_path(uri)? else {
        return Ok(text.into());
    };
    let parent = path.parent().ok_or_else(invalid)?;
    let index = super::navigation::Index::new(text);
    if !index.parsed.ok {
        return Ok(text.into());
    }
    let chars: Vec<_> = text.chars().collect();
    let mut edits = Vec::new();
    for item in &index.parsed.tokens {
        if item.rule_id != "UBNF::ImportDecl" {
            continue;
        }
        let token = chars[item.span[0]..item.span[1]].iter().collect::<String>();
        if !token.starts_with(['\'', '"']) {
            continue;
        }
        let path = unquote(&token)?;
        let absolute = if let Some(id) = path.strip_prefix("pkg:") {
            if id
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == ".." || p.contains(['\\', ':']))
            {
                continue;
            }
            parent.join(".ubnf-packages").join(id)
        } else if Path::new(&path).is_absolute() {
            continue;
        } else {
            normalize(&parent.join(path))
        };
        let quoted = format!(
            "'{}'",
            absolute
                .to_string_lossy()
                .replace('\\', "\\\\")
                .replace('\'', "\\'")
        );
        edits.push((item.span, quoted));
    }
    edits.sort_by_key(|(span, _)| std::cmp::Reverse(span[0]));
    let mut out = text.to_owned();
    let offsets: Vec<_> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();
    for (span, quoted) in edits {
        out.replace_range(offsets[span[0]]..offsets[span[1]], &quoted);
    }
    Ok(out)
}
