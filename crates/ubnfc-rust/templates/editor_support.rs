use super::editor_json::{Json, ToJson};
/// Java Positions と同じ CR/LF/CRLF とサロゲートペア境界。
/// semantic tokens は一度作った座標表を共有して各終端を O(1) で写す。
pub struct Positions {
    coordinates: Vec<(usize, usize)>,
    widths: Vec<usize>,
}
impl Positions {
    pub fn new(text: &str) -> Self {
        let mut positions = vec![(0, 0)];
        let mut widths = Vec::new();
        let mut previous_cr = false;
        let (mut line, mut column) = (0, 0);
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\r' || (c == '\n' && !previous_cr) {
                widths.push(column);
            }
            if c == '\n' || (c == '\r' && chars.peek() != Some(&'\n')) {
                line += 1;
                column = 0;
            } else {
                column += c.len_utf16();
            }
            positions.push((line, column));
            previous_cr = c == '\r';
        }
        widths.push(column);
        Self {
            coordinates: positions,
            widths,
        }
    }
    pub fn width(&self, line: usize) -> usize {
        self.widths[line]
    }
    pub fn at(&self, offset: usize) -> (usize, usize) {
        self.coordinates[offset.min(self.coordinates.len() - 1)]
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
