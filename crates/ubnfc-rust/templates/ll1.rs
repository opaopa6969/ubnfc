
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
}
