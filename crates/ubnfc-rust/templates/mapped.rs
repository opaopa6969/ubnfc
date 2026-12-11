/// 候補 snapshot（#189）の規則ごとの性質。
pub(crate) struct MappedRule {
    candidate: bool,
    skip: bool,
    /// AST の節点を作る規則か。候補の範囲は節点の範囲になる（作らない規則は規則の範囲）。
    node: bool,
    /// 規則の回復の包みの深さ。
    recovery: u64,
    /// 規則の中の呼出しが 1 つだけのときに、その深さから引く数（右結合の規則の左側）。
    sole: u64,
    /// 候補の単純名。`None` は AST の型の単純名。
    name: Option<&'static str>,
}
impl<const DIAG: bool> Session<'_, DIAG> {
    /// 呼出し位置（#189）。`id` の下の規則の出現（規則の中には入らない）を、深さを足した写しにする。
    /// event は memo で共有されるので書き換えない。snapshot の解析でなければ何もしない。
    #[inline]
    pub fn site(&mut self, id: EventId, depth: u32) -> EventId {
        if self.snapshot {
            self.site_copy(id, depth)
        } else {
            id
        }
    }
    fn site_copy(&mut self, root: EventId, depth: u32) -> EventId {
        let mut stack = vec![(root, false)];
        let mut copies: Vec<EventId> = Vec::new();
        while let Some((id, done)) = stack.pop() {
            let mut packed = self.arena[id.0];
            let child = match packed.tag {
                EV_RULE => {
                    packed.w[6] = packed.w[6].saturating_add(depth);
                    copies.push(self.record_event(packed));
                    continue;
                }
                EV_JOIN if !done => {
                    stack.push((id, true));
                    stack.push((EventId(packed.w[1] as usize), false));
                    stack.push((EventId(packed.w[0] as usize), false));
                    continue;
                }
                EV_JOIN => {
                    let (b, a) = (
                        copies.pop().unwrap_or_default(),
                        copies.pop().unwrap_or_default(),
                    );
                    packed.w[..2].copy_from_slice(&[w32(a.0), w32(b.0)]);
                    copies.push(self.record_event(packed));
                    continue;
                }
                EV_VALUES | EV_NEST => 2,
                EV_CAPTURE => 3,
                _ => {
                    copies.push(id);
                    continue;
                }
            };
            if done {
                packed.w[child] = w32(copies.pop().unwrap_or_default().0);
                copies.push(self.record_event(packed));
            } else {
                stack.push((id, true));
                stack.push((EventId(packed.w[child] as usize), false));
            }
        }
        copies.pop().unwrap_or_default()
    }
    /// `root` の下の規則の出現を順に集める。規則の中には入らない。
    fn mapped_calls(&self, root: EventId, out: &mut Vec<EventId>) {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let packed = &self.arena[id.0];
            match packed.tag {
                EV_RULE => out.push(id),
                EV_JOIN => {
                    stack.push(EventId(packed.w[1] as usize));
                    stack.push(EventId(packed.w[0] as usize));
                }
                EV_VALUES | EV_NEST => stack.push(EventId(packed.w[2] as usize)),
                EV_CAPTURE => stack.push(EventId(packed.w[3] as usize)),
                _ => {}
            }
        }
    }
    /// 解析の結果から候補の snapshot を作る。構文の失敗・入力の残り・回復・資源上限は `None`
    /// （呼出し側が通常の解析で段を決める）。
    pub(crate) fn mapped_tree(
        mut self,
        step: Step,
        limits: MappingLimits,
    ) -> Option<Result<MappedTree, MappedError>> {
        let complete = !self.options.require_eof || step.state.consumed == self.text.len();
        let parsed = step.ok
            && complete
            && self.depth_failure.is_none()
            && self.resource_failure.is_none()
            && !(HAS_RECOVERY && self.has_recovery(step.events));
        let result = parsed.then(|| {
            self.mapped_candidates(step.events, limits)
                .map(|candidates| MappedTree::new(self.text, candidates))
        });
        self.recycle();
        result
    }
    fn mapped_candidates(
        &mut self,
        root: EventId,
        limits: MappingLimits,
    ) -> Result<Vec<MappingCandidate>, MappedError> {
        let limit = |what: &str| {
            Err(MappedError::new(
                MappedStage::Limit,
                format!("{what} exceeded"),
            ))
        };
        self.occurrences::<false>(root);
        let mut calls = Vec::new();
        self.mapped_calls(root, &mut calls);
        // (規則の出現, 深さ, 自分より上の候補の数)
        let mut stack: Vec<(EventId, u64, usize)> = Vec::new();
        for &id in calls.iter().rev() {
            stack.push((id, MAPPED_RULES[self.arena[id.0].w[0] as usize].recovery, 0));
        }
        let mut found = Vec::new();
        let mut work = 0usize;
        while let Some((id, depth, above)) = stack.pop() {
            let packed = self.arena[id.0];
            let rule = packed.w[0] as usize;
            let info = &MAPPED_RULES[rule];
            if info.skip {
                continue;
            }
            if depth > MAPPED_DEPTH {
                return limit("candidate depth");
            }
            let above = above + usize::from(info.candidate);
            work = work.saturating_add(above);
            if work > limits.projection_work {
                return limit("candidate projection work");
            }
            if info.candidate {
                if found.len() >= limits.candidates {
                    return limit("candidate count");
                }
                found.push((id, rule, depth));
            }
            calls.clear();
            self.mapped_calls(EventId(packed.w[3] as usize), &mut calls);
            let sole = if calls.len() == 1 { info.sole } else { 0 };
            for &id in calls.iter().rev() {
                let call = self.arena[id.0];
                // 呼出し位置を持たない出現は、trivia の規則。
                if call.w[6] != 0 {
                    let recovery = MAPPED_RULES[call.w[0] as usize].recovery;
                    stack.push((
                        id,
                        depth + u64::from(call.w[6]).saturating_sub(sole) + recovery,
                        above,
                    ));
                }
            }
        }
        if found.is_empty() {
            return Err(MappedError::new(
                MappedStage::Map,
                "no mapped AST candidate",
            ));
        }
        let mut candidates = Vec::with_capacity(found.len());
        for (id, rule, depth) in found {
            self.value_region = 0;
            let values = self
                .build_values(id)
                .map_err(|failure| MappedError::new(MappedStage::Map, failure.message))?;
            let value = match values.as_slice() {
                &[value] if self.tree.kind(value) > tree::KIND_NULL => value,
                _ => {
                    return Err(MappedError::new(
                        MappedStage::Map,
                        format!("candidate {} did not produce one AST value", RULES[rule]),
                    ))
                }
            };
            let name = MAPPED_RULES[rule].name.unwrap_or_else(|| {
                self.tree
                    .type_name_of(value)
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
            });
            let node = if MAPPED_RULES[rule].node {
                self.tree.node(value).and_then(|n| n.span())
            } else {
                None
            };
            let span = node.unwrap_or_else(|| self.span(self.arena[id.0].span_at(1)));
            let ast = self.tree.project(self.text, value);
            candidates.push(MappingCandidate::new(
                name.to_owned(),
                RULES[rule],
                depth as usize,
                span,
                ast,
            ));
        }
        Ok(candidates)
    }
}
