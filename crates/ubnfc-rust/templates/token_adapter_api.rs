/// 読み取り専用の入力と parse bindings。位置の単位は Unicode code point。
/// cursor・capture・scope・診断は公開しない（Classic の format 2 accessor と同じ範囲）。
pub struct TokenAdapterContext<'a> {
    pub(crate) source: &'a str,
    pub(crate) remaining: &'a str,
    pub(crate) position: usize,
    pub(crate) matched_position: usize,
    pub(crate) bindings: Option<&'a ParseBindings>,
}
impl<'a> TokenAdapterContext<'a> {
    pub fn source(&self) -> &'a str { self.source }
    pub fn remaining(&self) -> &'a str { self.remaining }
    pub fn position(&self) -> usize { self.position }
    pub fn matched_position(&self) -> usize { self.matched_position }
    /// 解析開始前に固定した bindings の値。未登録の key は空。
    pub fn binding_values(&self, name: &str) -> &'a [String] {
        self.bindings.map_or(&[], |bindings| bindings.values(name))
    }
}

/// provider の結果。長さと offset は入口からの code point 数。
pub enum TokenAdapterResult {
    /// 入力由来の値。`length` だけ消費する。
    Match(usize),
    /// 入力を `length` だけ消費し、値は投影した `text`。`span` は値の論理範囲（入力の code point 座標）で、
    /// 消費した入力と一致しなくてよい。
    Projected { length: usize, text: String, span: [usize; 2] },
    /// 入力を消費しない生成 text。入口の位置を anchor にする。
    Generated { text: String },
    /// 失敗。`offset` は診断位置。
    Mismatch { offset: usize, expected: &'static str },
}

/// bindings を持たない scanner に parse bindings を足す（#164）。scan は内側へ渡す。
pub struct BindingScanner<'a> {
    pub inner: &'a mut dyn TokenScanner,
    pub bindings: &'a ParseBindings,
}
impl TokenScanner for BindingScanner<'_> {
    fn scan(
        &mut self,
        logical_id: &str,
        input: &str,
        state: State,
        match_only: bool,
        scope: &super::rt::scope::ScopeStore,
    ) -> ScanResult {
        self.inner.scan(logical_id, input, state, match_only, scope)
    }
    fn bindings(&self) -> Option<&ParseBindings> {
        Some(self.bindings)
    }
}
