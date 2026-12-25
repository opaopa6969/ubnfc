use super::editor_json::{self, Json};
use std::io::{self, BufRead, Write};

/// Content-Length は UTF-8 byte 数。過大フレームは確保前に拒否する。
pub fn read_frame(input: &mut impl BufRead) -> io::Result<Option<Json>> {
    read_frame_within(input, 16 * 1024 * 1024)
}
/// 本文の上限（byte）を指定して 1 フレームを読む。
#[allow(dead_code)]
pub fn read_frame_within(input: &mut impl BufRead, limit: usize) -> io::Result<Option<Json>> {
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
        .filter(|n| *n <= limit)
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
