impl<const DIAG: bool> Session<'_, DIAG> {
    fn adapter_token<const MATCH: bool>(
        &mut self, mut state: State, end: usize, text: Span,
    ) -> Step {
        let start = state.position::<MATCH>();
        state.advance::<MATCH>(end - start);
        let mut step = Step::yes(state);
        step.events = self.event(Event::Token {
            expr: usize::MAX,
            rule: usize::MAX,
            span: [start, end],
            text_span: Some(text),
            content_span: Some(text),
        });
        step
    }

    /// 投影・生成 source の token（#164）。入力は `end` まで消費し、値の text と論理範囲は別に持つ。
    fn source_token<const MATCH: bool>(
        &mut self, mut state: State, end: usize, logical: Span, text: String, generated: bool,
    ) -> Step {
        let start = state.position::<MATCH>();
        state.advance::<MATCH>(end - start);
        let mut step = Step::yes(state);
        let index = u32::try_from(self.sources.len()).expect("source table fits u32");
        self.sources.push(text);
        step.events = self.event(Event::Source { span: [start, end], logical, text: index, generated });
        step
    }

    pub fn custom_adapter<const MATCH: bool>(
        &mut self, state: State, parse: fn(TokenAdapterContext<'_>) -> TokenAdapterResult,
        failure: Option<&str>, consumes: Option<&str>, label: &'static str,
    ) -> Step {
        let start = state.position::<MATCH>();
        if state.invert { return self.fail(state, start, label); }
        let position = self.input.byte_to_cp(start).expect("cursor at code point boundary");
        let context = TokenAdapterContext {
            source: self.text, remaining: &self.text[start..], position,
            matched_position: self.input.byte_to_cp(state.matched).expect("matched cursor at code point boundary"),
            bindings: self.scanner.bindings(),
        };
        let offset = |length| position.checked_add(length).and_then(|end| self.input.cp_to_byte(end));
        match parse(context) {
            TokenAdapterResult::Match(length)
                if (consumes != Some("always") || length > 0)
                    && (consumes != Some("never") || length == 0) => {
                if let Some(end) = offset(length) {
                    return self.adapter_token::<MATCH>(state, end, [start, end]);
                }
            }
            TokenAdapterResult::Trimmed { length, value }
                if value <= length
                    && (consumes != Some("always") || length > 0)
                    && (consumes != Some("never") || length == 0) => {
                if let (Some(end), Some(text_end)) = (offset(length), offset(value)) {
                    return self.adapter_token::<MATCH>(state, end, [start, text_end]);
                }
            }
            TokenAdapterResult::Projected { length, text, span: [from, to] }
                if (consumes != Some("always") || length > 0)
                    && (consumes != Some("never") || length == 0) && from <= to => {
                let logical = (self.input.cp_to_byte(from), self.input.cp_to_byte(to));
                if let (Some(end), (Some(from), Some(to))) = (offset(length), logical) {
                    return self.source_token::<MATCH>(state, end, [from, to], text, false);
                }
            }
            TokenAdapterResult::Generated { text } if consumes != Some("always") => {
                return self.source_token::<MATCH>(state, start, [start, start], text, true);
            }
            TokenAdapterResult::Mismatch { offset: distance, expected } => {
                if let Some(end) = offset(distance) {
                    let mut out = state;
                    if failure == Some("may-consume") && distance > 0 {
                        out.advance::<MATCH>(end - start);
                    }
                    self.display_fail(end, expected);
                    return self.fail(out, end, expected);
                }
            }
            _ => {}
        }
        self.display_fail(start, "valid ADAPTER result");
        self.fail(state, start, "valid ADAPTER result")
    }

    pub fn string_adapter<const MATCH: bool>(&mut self, state: State, label: &'static str) -> Step {
        let start = state.position::<MATCH>();
        let Some((quote @ ('\'' | '"'), _)) = self.input.cp_at(start) else {
            return self.fail(state, start, label);
        };
        let out = self.quoted::<MATCH>(state, quote, label);
        if out.ok && quote == '"' && !state.invert {
            let mut event = self.ev(out.events);
            if let Event::Token { content_span, .. } = &mut event {
                *content_span = None;
                self.set_ev(out.events, event);
            }
        }
        out
    }

    pub fn fence_adapter<const MATCH: bool>(
        &mut self, state: State, kind: u8, label: &'static str,
    ) -> Step {
        let start = state.position::<MATCH>();
        if state.invert { return self.fail(state, start, label); }
        let end = match kind {
            0 => adapter_fence::short_end(self.text, start, true),
            1 => adapter_fence::short_end(self.text, start, false),
            _ => adapter_fence::end(self.text, start),
        };
        if let Some(end) = end {
            let text_end = self.text[start..end].trim_end_matches(|ch| ch <= '\u{20}').len() + start;
            self.adapter_token::<MATCH>(state, end, [start, text_end])
        } else {
            self.fail(state, start, label)
        }
    }
}
