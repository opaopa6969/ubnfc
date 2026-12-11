
impl Registry {
    /// custom ADAPTER の provider（`fn(TokenAdapterContext) -> TokenAdapterResult`）から呼ぶ（#184）。
    /// 成功は消費した長さの token（値は末尾の trivia を除く）、失敗は子の診断の位置の
    /// `Mismatch` になる。親の token は子の木を持たない不透明な token。
    pub fn parse(
        &self,
        context: super::api::TokenAdapterContext<'_>,
        language: &Language,
    ) -> super::api::TokenAdapterResult {
        let start = context.position();
        match self.call(context.source(), start, language) {
            Ok(call) if call.value_end == call.span[1] => super::api::TokenAdapterResult::Match(call.span[1] - start),
            Ok(call) => super::api::TokenAdapterResult::Trimmed {
                length: call.span[1] - start,
                value: call.value_end - start,
            },
            Err(failure) => super::api::TokenAdapterResult::Mismatch {
                offset: failure.offset.saturating_sub(start),
                expected: "shared language call",
            },
        }
    }
}
