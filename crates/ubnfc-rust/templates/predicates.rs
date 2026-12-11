
// --- host 登録の純粋な述語（#179、Classic `rust/unlaxer-runtime/src/semantic_predicates.rs` pin d3ea73e8） ---
// 入口で文法の全 requirement（宣言順）が registry にあるかを見て、規則本体の成功後に候補（原文の text と
// CP 範囲）で callback を呼ぶ。`false` は通常の候補失敗。未登録・callback の Err / panic・原文でない
// source は raised failure（name 付き）として候補の rollback・recovery を越えて入口の失敗になる。

/// 述語 1 つの名前と診断の文言（`PREDICATE_REQUIREMENTS` の要素）。
pub(crate) struct PredicateRequirement {
    pub name: &'static str,
    /// `registered predicate <name>`
    pub missing: &'static str,
    /// `predicate <name> completed normally`
    pub error: &'static str,
    /// `input-backed candidate for predicate <name>`
    pub source: &'static str,
}

impl<const DIAG: bool> Session<'_, DIAG> {
    fn predicate_reject(&mut self, kind: &'static str, message: &'static str, span: Span) {
        if self.raised.is_none() {
            self.raised = Some(Raised { label: true, message, offset: span[0], name: Some(kind), end: span[1] });
        }
    }
    /// 入口（Classic の predicate entry scope）。registry が無いか、宣言順で最初の未登録の名前があれば
    /// 本体を解析せずに入口の位置で失敗する。
    pub fn predicate_entry(&mut self, state: State) -> Option<Step> {
        let at = state.consumed;
        let missing = {
            let registry = self.scanner.predicates();
            PREDICATE_REQUIREMENTS.iter().find(|r| !registry.is_some_and(|p| p.contains(r.name)))
        };
        let message = missing?.missing;
        self.predicate_reject("predicate_missing", message, [at, at]);
        Some(self.fail(state, at, message))
    }
    /// 部分木が返した原文でない source（Rule・Capture・Values と空との Join は透過）の論理範囲と生成か。
    fn predicate_source(&self, mut root: EventId) -> Option<(Span, bool)> {
        loop {
            match self.ev(root) {
                Event::Rule { child, .. } | Event::Capture { child, .. } | Event::Values { child, .. } => root = child,
                Event::Join(a, b) => match (self.ev(a), self.ev(b)) {
                    (Event::Empty, _) => root = b,
                    (_, Event::Empty) => root = a,
                    _ => return None,
                },
                Event::Source { logical, generated, .. } => return Some((logical, generated)),
                _ => return None,
            }
        }
    }
    /// 規則本体の成功後の述語。0 は成功、1 は raised failure（入口の失敗）、2 は `false`（通常失敗）。
    /// `returned` は choice が返した先読み token の範囲（Classic の返却 Parsed、byte）。無ければ
    /// `[start, end)` の消費範囲が候補。
    pub fn semantic_predicate(&mut self, root: EventId, start: usize, end: usize, index: usize, returned: Option<Span>) -> u8 {
        let requirement = &PREDICATE_REQUIREMENTS[index];
        if !self.sources.is_empty() {
            if let Some((logical, generated)) = self.predicate_source(root) {
                // 投影・生成 source は原文の範囲を持たない。生成か空は子の開始に置く（Classic と同じ）。
                let at = if !generated && logical[0] != logical[1] { logical[0] } else { start };
                self.predicate_reject("predicate_source", requirement.source, [at, at]);
                return 1;
            }
        }
        let span = returned.unwrap_or([start, end]);
        let callback = self.scanner.predicates().and_then(|p| p.callback(requirement.name)).cloned();
        let Some(callback) = callback else {
            self.predicate_reject("predicate_missing", requirement.missing, span);
            return 1;
        };
        let text: &str = self.text;
        let candidate = PredicateCandidate { text: &text[span[0]..span[1]], span: self.span(span) };
        // callback 自身の unwind だけを捕まえる（`panic = "abort"` では捕まえられない）。
        let verdict = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback(&candidate)));
        match verdict {
            Ok(Ok(true)) => 0,
            Ok(Ok(false)) => 2,
            Ok(Err(PredicateError)) | Err(_) => {
                self.predicate_reject("predicate_error", requirement.error, span);
                1
            }
        }
    }
}
