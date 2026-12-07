
// --- 版付き名前 snapshot（#180、Classic `rust/unlaxer-runtime/src/names.rs` pin d3ea73e8） ---
// snapshot は parse bindings の `ubnf.name.<id>.version`（ちょうど 1 つ）・`.type`・`.value` で渡す。
// 入口で文法の全 requirement を検証し、規則本体の成功後に capture の名前を引く。
// UNKNOWN・snapshot の不在・不正・版違い・capture の空は raised failure（name 付き）として候補の
// rollback・recovery を越えて入口の失敗になる。既知の別種は通常の候補失敗。

/// 文法が要求する snapshot（初出順）。文言は診断の expected（Classic と同じ）。
pub(crate) struct NameRequirement {
    pub id: &'static str,
    pub version: &'static str,
    /// `name snapshot <id>@<version>`
    pub missing: &'static str,
    /// `valid immutable name snapshot <id>`
    pub invalid: &'static str,
    /// `resolved name in snapshot <id>@<version>`
    pub unresolved: &'static str,
}

const NAME_SNAPSHOT_LIMIT: &str = "at most 64 snapshots and 4096 names";
const NAME_CAPTURE: &str = "single nonempty name capture";

/// 名前の綴り（Classic `validate_name`）。
fn valid_snapshot_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 256
        && !name.chars().any(|c| c <= '\u{20}' || ('\u{7f}'..='\u{9f}').contains(&c))
}

/// 版の綴り（Classic `validate_version`）。
fn valid_snapshot_version(version: &str) -> bool {
    !version.is_empty() && version.len() <= 128 && version.bytes().all(|c| (33..=126).contains(&c))
}

/// 1 つの snapshot を bindings から読む。`Ok(None)` は 3 つの key がどれも無いとき。
fn snapshot_table(
    bindings: Option<&ParseBindings>,
    id: &str,
) -> Result<Option<(String, std::collections::HashMap<String, bool>)>, ()> {
    let values = |suffix: &str| -> &[String] {
        bindings.map_or(&[], |b| b.values(&format!("ubnf.name.{id}.{suffix}")))
    };
    let (version, types, names) = (values("version"), values("type"), values("value"));
    if version.is_empty() && types.is_empty() && names.is_empty() {
        return Ok(None);
    }
    if version.len() != 1 || types.len() + names.len() > 4096 || !valid_snapshot_version(&version[0]) {
        return Err(());
    }
    let mut table = std::collections::HashMap::new();
    for (list, is_type) in [(types, true), (names, false)] {
        for name in list {
            if !valid_snapshot_name(name) || table.insert(name.clone(), is_type).is_some() {
                return Err(());
            }
        }
    }
    Ok(Some((version[0].clone(), table)))
}

impl<const DIAG: bool> Session<'_, DIAG> {
    fn name_reject(&mut self, kind: &'static str, message: &'static str, span: Span) {
        if self.raised.is_none() {
            self.raised = Some(Raised { label: true, message, offset: span[0], name: Some(kind), end: span[1] });
        }
    }
    /// 入口（Classic の root name scope）。全 requirement を宣言順に検証し、失敗なら本体を
    /// 解析せずに入口の位置で失敗する。
    pub fn name_entry(&mut self, state: State) -> Option<Step> {
        let at = state.consumed;
        let mut tables = Vec::with_capacity(NAME_REQUIREMENTS.len());
        let mut failure: Option<(&'static str, &'static str)> = None;
        let mut total = 0usize;
        {
            let bindings = self.scanner.bindings();
            for requirement in NAME_REQUIREMENTS {
                match snapshot_table(bindings, requirement.id) {
                    Ok(Some((version, table))) => {
                        if tables.len() >= 64 || total + table.len() > 4096 {
                            failure = Some(("name_snapshot_limit", NAME_SNAPSHOT_LIMIT));
                            break;
                        }
                        total += table.len();
                        if version != requirement.version {
                            failure.get_or_insert(("name_snapshot_version", requirement.missing));
                        }
                        tables.push(table);
                    }
                    Ok(None) => {
                        failure.get_or_insert(("name_snapshot_missing", requirement.missing));
                        tables.push(Default::default());
                    }
                    Err(()) => {
                        failure.get_or_insert(("name_snapshot_invalid", requirement.invalid));
                        tables.push(Default::default());
                    }
                }
            }
        }
        self.name_tables = tables;
        let (kind, message) = failure?;
        self.name_reject(kind, message, [at, at]);
        Some(self.fail(state, at, message))
    }
    /// 規則本体の成功後の名前の照会。0 は成功、1 は raised failure（入口の失敗）、2 は既知の別種
    /// （通常失敗）。`sites` はこの規則の名前 capture の site。
    pub fn name_predicate(&mut self, root: EventId, sites: &[usize], start: usize, requirement: usize, kind: u8) -> u8 {
        let mut found = self.take_scope();
        self.scope_captures(root, sites, &mut found);
        let capture = match found.as_slice() {
            [(_, span)] => Some(*span),
            _ => None,
        };
        self.give_scope(found);
        let Some(span) = capture else {
            self.name_reject("name_capture", NAME_CAPTURE, [start, start]);
            return 1;
        };
        if span[0] == span[1] {
            self.name_reject("name_capture", NAME_CAPTURE, span);
            return 1;
        }
        let class = self.name_tables.get(requirement).and_then(|t| t.get(&self.text[span[0]..span[1]]).copied());
        match (class, kind) {
            (None, _) => {
                self.name_reject("unresolved_name", NAME_REQUIREMENTS[requirement].unresolved, span);
                1
            }
            (Some(_), 2) | (Some(true), 0) | (Some(false), 1) => 0,
            _ => 2,
        }
    }
}
