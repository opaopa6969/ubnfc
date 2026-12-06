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
