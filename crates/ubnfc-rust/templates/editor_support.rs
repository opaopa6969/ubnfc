use super::editor_json::{Json, ToJson};
/// Java Positions と同じ CR/LF/CRLF とサロゲートペア境界。
/// 一度作った座標表を共有して、診断や終端の位置を O(1) で写す（1 件ごとに先頭から数え直さない、#280）。
pub struct Positions {
    coordinates: Vec<(usize, usize)>,
    widths: Vec<usize>,
    /// 行頭の code point。
    starts: Vec<usize>,
}
impl Positions {
    pub fn new(text: &str) -> Self {
        let mut positions = vec![(0, 0)];
        let mut widths = Vec::new();
        let mut starts = vec![0];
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
                starts.push(positions.len());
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
            starts,
        }
    }
    pub fn width(&self, line: usize) -> usize {
        self.widths[line]
    }
    pub fn at(&self, offset: usize) -> (usize, usize) {
        self.coordinates[offset.min(self.coordinates.len() - 1)]
    }
    /// 行数（末尾が改行なら、空の最終行を 1 行として数える）。
    pub fn lines(&self) -> usize {
        self.starts.len()
    }
    /// 文書全体の code point 数。
    pub fn len(&self) -> usize {
        self.coordinates.len() - 1
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// 位置 → code point。サロゲートペアの途中は次の code point に、行の外の桁は次の行の頭に丸める。
    pub fn offset(&self, line: usize, character: usize) -> usize {
        let line = line.min(self.starts.len() - 1);
        let start = self.starts[line];
        let limit = self.starts.get(line + 1).copied().unwrap_or(self.len());
        // 次の行の頭（limit）は桁が 0 に戻るので、その手前までを探す。
        let within = if line + 1 < self.starts.len() { limit } else { limit + 1 };
        (start + self.coordinates[start..within].partition_point(|p| p.1 < character)).min(limit)
    }
    pub fn position(&self, offset: usize) -> Json {
        let (line, character) = self.at(offset);
        Json::object([("line", line.to_json()), ("character", character.to_json())])
    }
    pub fn range(&self, start: usize, end: usize) -> Json {
        Json::object([
            ("start", self.position(start)),
            ("end", self.position(end.max(start))),
        ])
    }
}
pub fn position(text: &str, offset: usize) -> Json {
    Positions::new(text).position(offset)
}
pub fn range(text: &str, start: usize, end: usize) -> Json {
    Positions::new(text).range(start, end)
}

/// 編集者に見せる期待値（D-171）。構文の失敗では、実際に書ける終端と、終端ではないが人向けに
/// 書かれた文を並べる。パーサーの部品の名前は出さない。COMMIT や名前の失敗などは `expected` 自体が
/// 人向けの文なので、そのまま使う。
pub fn written(d: &super::api::Diagnostic) -> Vec<&str> {
    use super::api::DiagnosticKind::{Recovery, Syntax, TrailingInput};
    let labels = match d.kind {
        Syntax | Recovery => &d.expected,
        TrailingInput => &d.farthest_expected,
        _ => return d.expected.iter().map(|s| display(s)).collect(),
    };
    let mut out: Vec<&str> = d.expected_terminals.clone();
    for label in labels.iter().map(|s| display(s)) {
        if note(label) && !out.contains(&label) {
            out.push(label);
        }
    }
    out
}
/// 終端ではないが人向けの文か（`ERROR('…')`、述語、名前の snapshot、深さの上限）。
fn note(label: &str) -> bool {
    MESSAGES.contains(&label)
        || label.starts_with("predicate ")
        || label.contains(" name in snapshot ")
        || label.starts_with("maximum parse depth exceeded")
}
