/// 読み取り専用の入力。位置の単位は Unicode code point。
pub struct TokenAdapterContext<'a> {
    pub(crate) source: &'a str,
    pub(crate) remaining: &'a str,
    pub(crate) position: usize,
    pub(crate) matched_position: usize,
}
impl<'a> TokenAdapterContext<'a> {
    pub fn source(&self) -> &'a str { self.source }
    pub fn remaining(&self) -> &'a str { self.remaining }
    pub fn position(&self) -> usize { self.position }
    pub fn matched_position(&self) -> usize { self.matched_position }
}

/// 入口からの code point 数。失敗時の offset は診断位置を表す。
pub enum TokenAdapterResult {
    Match(usize),
    Mismatch { offset: usize, expected: &'static str },
}
