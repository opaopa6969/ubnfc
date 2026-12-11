
/// `@predicate` の候補（#179）。原文の text と、入力全体での半開の CP 範囲。CST ではない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PredicateCandidate<'a> {
    pub text: &'a str,
    pub span: Span,
}
/// callback の application 失敗。詳細は診断に出さない（`predicate_error`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PredicateError;
/// 登録する述語。解析順・呼び出し回数を観測してはいけない（診断の再解析・backtrack で同じ候補を
/// 再び評価する）。
pub type PredicateFn = std::sync::Arc<dyn Fn(&PredicateCandidate<'_>) -> Result<bool, PredicateError> + Send + Sync>;
/// 解析前に固定する述語の registry（Classic `semantic_predicates::Bindings`）。作成後は変わらない。
#[derive(Clone, Default)]
pub struct SemanticPredicates {
    callbacks: std::collections::BTreeMap<String, PredicateFn>,
}
impl std::fmt::Debug for SemanticPredicates {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_set().entries(self.callbacks.keys()).finish()
    }
}
impl SemanticPredicates {
    pub fn new() -> Self {
        Self::default()
    }
    /// 失敗しない述語を登録する。panic は unwind するときだけ `predicate_error` になる。
    pub fn with(
        self,
        name: &str,
        predicate: impl Fn(&PredicateCandidate<'_>) -> bool + Send + Sync + 'static,
    ) -> Result<Self, String> {
        self.with_fallible(name, move |candidate| Ok(predicate(candidate)))
    }
    /// `Err` が `predicate_error` になる述語を登録する（後の候補が隠せる `false` にはしない）。
    /// 名前は ASCII `[A-Za-z_][A-Za-z0-9_.-]*`（128 byte 以下）、64 個まで。
    pub fn with_fallible(
        mut self,
        name: &str,
        predicate: impl Fn(&PredicateCandidate<'_>) -> Result<bool, PredicateError> + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let bytes = name.as_bytes();
        if bytes.is_empty()
            || bytes.len() > 128
            || !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
            || bytes[1..].iter().any(|c| !(c.is_ascii_alphanumeric() || b"_.-".contains(c)))
        {
            return Err("invalid semantic predicate name".into());
        }
        if !self.callbacks.contains_key(name) && self.callbacks.len() >= 64 {
            return Err("at most 64 semantic predicates".into());
        }
        self.callbacks.insert(name.to_owned(), std::sync::Arc::new(predicate));
        Ok(self)
    }
    pub fn contains(&self, name: &str) -> bool {
        self.callbacks.contains_key(name)
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.callbacks.keys().map(String::as_str)
    }
    pub(crate) fn callback(&self, name: &str) -> Option<&PredicateFn> {
        self.callbacks.get(name)
    }
}
/// scanner に述語の registry を足す。scan と parse bindings は内側へ渡す。
pub struct PredicateScanner<'a> {
    pub inner: &'a mut dyn TokenScanner,
    pub predicates: Option<&'a SemanticPredicates>,
}
impl TokenScanner for PredicateScanner<'_> {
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
        self.inner.bindings()
    }
    fn predicates(&self) -> Option<&SemanticPredicates> {
        self.predicates
    }
}
