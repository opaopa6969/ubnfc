//! Package-envelope compatibility with Gson, without changing raw artifact bytes.
use super::text::Text;
use super::value::{Object, Value};

pub(super) fn parse(bytes: &[u8], artifact: bool) -> Result<Value, String> {
    // Gson ignores exactly one BOM, only at byte zero. Hashing/UTF-8/size checks
    // belong to the caller and must continue to see the original bytes.
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes
        .iter()
        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
    {
        return Err(super::error("expected object: document"));
    }
    // Gson's JsonObject adapter rejects even a JSON null (unlike an empty document).
    if bytes
        .iter()
        .find(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        != Some(&b'{')
    {
        return Err(super::error("invalid JSON"));
    }
    if let Ok(value) = super::value::parse(bytes) {
        return Ok(value);
    }
    // Only unpaired UTF-16 escapes get a compatibility pass. The package reader
    // validates the entire JSON (including trailing input) before any field use.
    let invalid = || super::error("invalid JSON");
    let rewritten = rewrite(bytes).ok_or_else(invalid)?;
    let mut value = super::value::parse(&rewritten).map_err(|_| invalid())?;
    restore(&mut value, &mut Vec::new(), artifact);
    Ok(value)
}

fn unit(bytes: &[u8], start: usize) -> Option<u16> {
    let escape = bytes.get(start..start + 6)?;
    if &escape[..2] != b"\\u" {
        return None;
    }
    escape[2..].iter().try_fold(0, |value, b| {
        char::from(*b)
            .to_digit(16)
            .map(|hex| value * 16 + hex as u16)
    })
}

// This scans string escapes, not JSON structure. NUL is quoted as NUL+'0', so
// real user strings cannot forge the NUL+'s'+hex surrogate markers. Valid pairs,
// escaped backslashes/quotes, invalid escapes and all non-string bytes stay intact.
fn rewrite(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(bytes.len());
    let (mut i, mut quoted, mut changed) = (0, false, false);
    while i < bytes.len() {
        if quoted && bytes[i] == b'\\' {
            if let Some(value) = unit(bytes, i) {
                if (0xd800..=0xdbff).contains(&value)
                    && unit(bytes, i + 6).is_some_and(|low| (0xdc00..=0xdfff).contains(&low))
                {
                    output.extend_from_slice(&bytes[i..i + 12]);
                    i += 12;
                    continue;
                }
                if (0xd800..=0xdfff).contains(&value) {
                    output.extend_from_slice(format!("\\u0000s{value:04x}").as_bytes());
                    changed = true;
                    i += 6;
                    continue;
                }
                if value == 0 {
                    output.extend_from_slice(b"\\u00000");
                    i += 6;
                    continue;
                }
            }
            let end = (i + 2).min(bytes.len());
            output.extend_from_slice(&bytes[i..end]);
            i = end;
            continue;
        }
        if bytes[i] == b'"' {
            quoted = !quoted;
        }
        output.push(bytes[i]);
        i += 1;
    }
    changed.then_some(output)
}

fn text(value: &str) -> (String, bool) {
    let mut output = String::with_capacity(value.len());
    let mut surrogate = false;
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        output.push(c);
        if c == '\0' && chars.next() == Some('s') {
            // Keep an invalid-path/ASCII-validation sentinel, never a Unicode
            // replacement character that might name a real file or package.
            surrogate = true;
            for _ in 0..4 {
                chars.next();
            }
        }
    }
    (output, surrogate)
}

fn restore(value: &mut Value, path: &mut Vec<String>, artifact: bool) {
    match value {
        Value::String(s) => {
            let marked = s.as_str().expect("rewrite produces scalar strings");
            let (decoded, _) = text(marked);
            let lossless = (artifact
                && matches!(path.first().map(String::as_str), Some("entry" | "files")))
                || (path.len() == 3
                    && path[0] == "dependencies"
                    && path[2] == "source"
                    && decoded.starts_with("https:"));
            *s = if lossless {
                Text::from_marked(marked)
            } else {
                decoded.into()
            };
        }
        Value::Object(fields) => {
            let mut restored = Vec::with_capacity(fields.len());
            for (key, mut child) in std::mem::take(fields).into_entries() {
                let marked = key.as_str().expect("rewrite produces scalar keys");
                let (decoded, _) = text(marked);
                let key = if artifact && path.first().is_some_and(|p| p == "files") {
                    Text::from_marked(marked)
                } else {
                    decoded.clone().into()
                };
                path.push(decoded);
                restore(&mut child, path, artifact);
                path.pop();
                restored.push((key, child));
            }
            *fields = Object::from_entries(restored);
        }
        Value::Array(items) => {
            for child in items {
                path.push(String::new());
                restore(child, path, artifact);
                path.pop();
            }
        }
        _ => {}
    }
}
