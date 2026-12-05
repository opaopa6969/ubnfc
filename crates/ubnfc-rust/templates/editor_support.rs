use super::editor_json::{Json, ToJson};
/// Java Positions と同じ CR/LF/CRLF とサロゲートペア境界。
/// semantic tokens は一度作った座標表を共有して各終端を O(1) で写す。
pub struct Positions(Vec<(usize, usize)>);
impl Positions {
    pub fn new(text: &str) -> Self {
        let mut positions = vec![(0, 0)];
        let (mut line, mut column) = (0, 0);
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\n' || (c == '\r' && chars.peek() != Some(&'\n')) {
                line += 1;
                column = 0;
            } else {
                column += c.len_utf16();
            }
            positions.push((line, column));
        }
        Self(positions)
    }
    pub fn at(&self, offset: usize) -> (usize, usize) {
        self.0[offset.min(self.0.len() - 1)]
    }
}
pub fn position(text: &str, offset: usize) -> Json {
    let (line, character) = Positions::new(text).at(offset);
    Json::object([("line", line.to_json()), ("character", character.to_json())])
}
pub fn range(text: &str, start: usize, end: usize) -> Json {
    Json::object([
        ("start", position(text, start)),
        ("end", position(text, end.max(start))),
    ])
}
