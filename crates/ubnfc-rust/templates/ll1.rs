
/// LL(1) の関数の戻り値。`LL1_BAIL` 未満は終わりの位置、`LL1_FAIL` は不一致。
/// ほかは「ここでは決められない」で、下位の bit に止まった位置を持つ。
/// `str` の長さは `isize::MAX` 以下なので、最上位の bit は位置と重ならない。
pub(crate) const LL1_BAIL: usize = 1 << (usize::BITS - 1);
pub(crate) const LL1_FAIL: usize = usize::MAX;
impl<const DIAG: bool> Session<'_, DIAG> {
    /// 成功した終わりの位置。None なら呼出し側は参照経路で評価する。
    ///
    /// 深さの上限で止まったときは、参照経路がその位置へ進むまで LL(1) を試さない。
    /// 内側の規則が同じ範囲を試し直さないので、入れ子が深くても読む量は入力の長さに比例する。
    pub(crate) fn ll1_end(&mut self, start: usize, end: usize) -> Option<usize> {
        if end < LL1_BAIL {
            return Some(end);
        }
        if end != LL1_FAIL {
            self.ll1_resume = (end & !LL1_BAIL).max(start + 1);
        }
        None
    }
    /// #305: 入口の規則の本体で、typed AST を直接組んでよいか（direct.rs）。
    ///
    /// 解析の全体が入口の LL(1) の関数で決まるときだけ（入れ子の 1 段目で、まだ event が無い）。
    /// 出現表を求める解析・走査を止めた解析は、event の形が違うので従来の経路にする。`bound` は
    /// 写像の入れ子の見積りで、従来の経路が写像の深さの上限に当たり得るなら従来の経路にする。
    /// `room` は深さの上限に要る余裕で、従来の経路が深さの上限に当たり得るなら従来の経路にする。
    #[inline]
    pub(crate) fn direct_ready(&self, state: State, bound: usize, room: usize) -> bool {
        self.options.wants_ast()
            && self.slim
            && self.options.scan
            && self.depth == 1
            && self.arena.len() == 1
            && !self.direct
            && self.resource_failure.is_none()
            && self.options.limits.mapping_depth > bound
            && self.options.max_depth >= self.depth + room
            && state.consumed >= self.ll1_resume
            && self.can_replay(0)
            && !state.invert
            && state.matched == state.consumed
    }
    /// 一致範囲 `span` の字句の節点（`semantic_text` で、値の範囲を持つ token が無いときと同じ）。
    #[inline]
    pub(crate) fn direct_text(&mut self, span: Span) -> u32 {
        let value = self.trimmed_range(span);
        let extent = self.span(span);
        self.tree.text(extent, value)
    }
    #[inline(always)]
    pub(crate) fn direct_mark(&self) -> (usize, [u32; 3]) {
        (self.dv.len(), self.tree.mark())
    }
    #[inline(always)]
    pub(crate) fn direct_reset(&mut self, mark: (usize, [u32; 3])) {
        self.dv.truncate(mark.0);
        self.tree.rewind(mark.1);
    }
    /// 直接組むのをやめて、従来の経路で解析し直す前に、途中の木を捨てる。
    pub(crate) fn direct_clear(&mut self) {
        self.dv.clear();
        self.tree.clear();
    }
}
