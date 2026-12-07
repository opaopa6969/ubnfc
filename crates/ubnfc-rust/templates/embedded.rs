//! `@embedded` / `@embedding` の bounded 子文法 provider と言語領域の木（#183）。
//!
//! Classic `unlaxer-runtime::embedded`（pin d3ea73e8）の strict API を写す。位置はすべて原文の
//! Unicode code point の半開区間。子は親の確定した解析の境界規則と、その直接の scalar body capture
//! から作り、本文は同じ原文の正確な切片として子文法の入口に全入力で渡す。生成 crate は文法ごとに
//! 独立しているので、別の文法の provider は std の型だけの [`Foreign`] で受け渡す。
use std::collections::HashMap;

/// code point の半開区間 `[start, end]`。
pub type Span = [usize; 2];

/// 文法 identity（language / package / version / grammar / entry の全体で照合する）。
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Language {
    pub id: String,
    pub package_id: String,
    pub version: String,
    pub grammar: String,
    pub entry: String,
}
impl Language {
    pub fn new(id: &str, package_id: &str, version: &str, grammar: &str, entry: &str) -> Self {
        Self {
            id: id.into(),
            package_id: package_id.into(),
            version: version.into(),
            grammar: grammar.into(),
            entry: entry.into(),
        }
    }
    fn has_empty(&self) -> bool {
        [&self.id, &self.package_id, &self.version, &self.grammar, &self.entry].iter().any(|v| v.is_empty())
    }
}

/// 解析する文書の不変の snapshot。`version` は host と子で同じ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub uri: String,
    pub version: u64,
    pub text: String,
}
impl Snapshot {
    pub fn new(uri: impl Into<String>, version: u64, text: impl Into<String>) -> Self {
        Self { uri: uri.into(), version, text: text.into() }
    }
    /// code point の数。
    pub fn len(&self) -> usize {
        self.text.chars().count()
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
    pub fn check(&self, span: Span) -> Result<(), &'static str> {
        if span[0] <= span[1] && span[1] <= self.len() {
            Ok(())
        } else {
            Err("span outside snapshot")
        }
    }
    /// code point の範囲の正確な切片。
    pub fn slice(&self, span: Span) -> Result<String, &'static str> {
        self.check(span)?;
        Ok(self.text.chars().skip(span[0]).take(span[1] - span[0]).collect())
    }
}

/// 領域の解析状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// strict な全入力解析が回復なしで成功した。
    Complete,
    /// 回復して成功した（正常な AST とは扱わない）。
    Partial,
    /// strict な全入力解析が失敗した。
    Failed,
    /// provider が登録されていない。
    Unavailable,
    /// 入口が存在しない。
    Unsupported,
}
impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Complete => "COMPLETE",
            Self::Partial => "PARTIAL",
            Self::Failed => "FAILED",
            Self::Unavailable => "UNAVAILABLE",
            Self::Unsupported => "UNSUPPORTED",
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Complete, Self::Partial, Self::Failed, Self::Unavailable, Self::Unsupported]
            .into_iter()
            .find(|state| state.name() == name)
    }
}

/// provider が見つけた子の領域（親の入力の code point 範囲）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    pub language: Language,
    pub full: Span,
    pub body: Span,
}

/// provider の 1 回の解析の結果。`snapshot` は渡された snapshot と同じでなければならない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub snapshot: Snapshot,
    pub state: State,
    pub children: Vec<Child>,
}

/// std の型だけで表した子（language, package, version, grammar, entry, full, body）。
pub type PlainChild = (String, String, String, String, String, Span, Span);

impl Parsed {
    /// std の型だけの形（状態の名前と子）。別の生成 crate の [`Foreign`] に渡す。
    pub fn plain(&self) -> (String, Vec<PlainChild>) {
        let children = self
            .children
            .iter()
            .map(|c| {
                let l = &c.language;
                (l.id.clone(), l.package_id.clone(), l.version.clone(), l.grammar.clone(), l.entry.clone(), c.full, c.body)
            })
            .collect();
        (self.state.name().to_owned(), children)
    }
}

/// 子文法の provider。登録は呼出し側が明示的に行う。
pub trait Grammar {
    fn name(&self) -> &str;
    fn parse(&self, entry: &str, snapshot: &Snapshot) -> Result<Parsed, &'static str>;
}

/// 別の生成 crate の provider を std の型だけで包む（`parse(entry, text)` は状態の名前と子を返す）。
pub struct Foreign<F> {
    name: String,
    parse: F,
}
impl<F> Foreign<F>
where
    F: Fn(&str, &str) -> Result<(String, Vec<PlainChild>), &'static str>,
{
    pub fn new(name: impl Into<String>, parse: F) -> Self {
        Self { name: name.into(), parse }
    }
}
impl<F> Grammar for Foreign<F>
where
    F: Fn(&str, &str) -> Result<(String, Vec<PlainChild>), &'static str>,
{
    fn name(&self) -> &str {
        &self.name
    }
    fn parse(&self, entry: &str, snapshot: &Snapshot) -> Result<Parsed, &'static str> {
        let (state, children) = (self.parse)(entry, &snapshot.text)?;
        Ok(Parsed {
            snapshot: snapshot.clone(),
            state: State::from_name(&state).ok_or("unknown parse state")?,
            children: children
                .into_iter()
                .map(|(id, package, version, grammar, entry, full, body)| Child {
                    language: Language { id, package_id: package, version, grammar, entry },
                    full,
                    body,
                })
                .collect(),
        })
    }
}

/// 言語領域。`full` / `body` は host の code point 範囲、`source` は本文の仮想 snapshot
/// （`<host uri>#embedded/<id>`、version は host と同じ）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub id: String,
    pub parent: Option<String>,
    pub language: Language,
    pub full: Span,
    pub body: Span,
    pub state: State,
    pub source: Snapshot,
}
impl Region {
    /// 本文の source map（原文の COPY）。仮想 snapshot の範囲を host の範囲へ写す。
    pub fn to_host(&self, span: Span) -> Result<Span, &'static str> {
        self.source.check(span)?;
        Ok([self.body[0] + span[0], self.body[0] + span[1]])
    }
    /// host の位置を仮想 snapshot の位置へ写す（本文の外は `None`）。
    pub fn from_host(&self, point: usize) -> Option<usize> {
        (self.body[0] <= point && point <= self.body[1]).then(|| point - self.body[0])
    }
}

/// 解析の結果。`regions` は root を含む全領域を深さ優先で持つ。ID は `root`、`root/0`、
/// `root/0/0` のように同じ snapshot と同じ解析で決定的（永続の identity には使わない）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub snapshot: Snapshot,
    pub regions: Vec<Region>,
}
impl Output {
    /// 位置 `point` の本文を持つ最も深い領域。同じ深さで重なれば誤り。
    pub fn at(&self, point: usize) -> Result<Option<&Region>, &'static str> {
        self.snapshot.check([point, point])?;
        let depth = |region: &Region| region.id.matches('/').count();
        let mut selected: Option<&Region> = None;
        let mut ambiguous = false;
        for region in &self.regions {
            if !(region.body[0] <= point && point < region.body[1]) {
                continue;
            }
            match selected {
                Some(current) if depth(current) > depth(region) => {}
                Some(current) if depth(current) == depth(region) => ambiguous = true,
                _ => {
                    selected = Some(region);
                    ambiguous = false;
                }
            }
        }
        if ambiguous {
            return Err("ambiguous region");
        }
        Ok(selected)
    }
    /// Java と同じ正規の JSON（version は 64 bit を丸めないよう十進の文字列）。
    pub fn canonical_json(&self) -> String {
        let regions: Vec<String> = self
            .regions
            .iter()
            .map(|r| {
                format!(
                    "{{\"id\":{},\"parent\":{},\"language\":{},\"grammar\":{},\"entry\":{},\"state\":{},\"openEnd\":false,\"full\":[{},{}],\"body\":[{},{}]}}",
                    quote(&r.id),
                    r.parent.as_deref().map_or_else(|| "null".to_owned(), quote),
                    quote(&r.language.id),
                    quote(&r.language.grammar),
                    quote(&r.language.entry),
                    quote(r.state.name()),
                    r.full[0],
                    r.full[1],
                    r.body[0],
                    r.body[1]
                )
            })
            .collect();
        format!(
            "{{\"uri\":{},\"version\":{},\"regions\":[{}]}}",
            quote(&self.snapshot.uri),
            quote(&self.snapshot.version.to_string()),
            regions.join(",")
        )
    }
}

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// root の言語から子文法を再帰的に解析し、領域の木を作る。深さ（1〜64）と総領域数（1〜10000）の
/// 上限を超えると全結果を拒否する。未登録の provider は `UNAVAILABLE` の領域になる。
pub fn parse(
    snapshot: &Snapshot,
    language: &Language,
    providers: &HashMap<Language, &dyn Grammar>,
    maximum_depth: usize,
    maximum_regions: usize,
) -> Result<Output, &'static str> {
    if !(1..=64).contains(&maximum_depth) || !(1..=10000).contains(&maximum_regions) {
        return Err("invalid embedding budget");
    }
    let mut output = Output { snapshot: snapshot.clone(), regions: Vec::new() };
    let span = [0, snapshot.len()];
    let mut traversal = Traversal { host: snapshot, providers, maximum_depth, maximum_regions, regions: &mut output.regions };
    traversal.visit(snapshot, language, "root".into(), None, span, span, 1)?;
    Ok(output)
}

struct Traversal<'a> {
    host: &'a Snapshot,
    providers: &'a HashMap<Language, &'a dyn Grammar>,
    maximum_depth: usize,
    maximum_regions: usize,
    regions: &'a mut Vec<Region>,
}
impl Traversal<'_> {
    #[allow(clippy::too_many_arguments)]
    fn visit(
        &mut self,
        input: &Snapshot,
        language: &Language,
        id: String,
        parent: Option<String>,
        full: Span,
        body: Span,
        depth: usize,
    ) -> Result<(), &'static str> {
        if depth > self.maximum_depth || self.regions.len() >= self.maximum_regions {
            return Err("embedding budget exceeded");
        }
        if language.has_empty() {
            return Err("empty language identity");
        }
        let parsed = match self.providers.get(language) {
            Some(grammar) => {
                if grammar.name() != language.grammar {
                    return Err("grammar identity mismatch");
                }
                grammar.parse(&language.entry, input)?
            }
            None => Parsed { snapshot: input.clone(), state: State::Unavailable, children: Vec::new() },
        };
        if &parsed.snapshot != input {
            return Err("stale grammar response");
        }
        if !matches!(parsed.state, State::Complete | State::Partial) && !parsed.children.is_empty() {
            return Err("failed parse cannot provide child regions");
        }
        for (index, child) in parsed.children.iter().enumerate() {
            input.check(child.full)?;
            input.check(child.body)?;
            if child.full[0] > child.body[0] || child.body[1] > child.full[1] {
                return Err("body outside embedding");
            }
            if parsed.children[..index].iter().any(|other| child.full[0] < other.full[1] && other.full[0] < child.full[1]) {
                return Err("overlapping embedded siblings");
            }
        }
        self.regions.push(Region {
            id: id.clone(),
            parent,
            language: language.clone(),
            full,
            body,
            state: parsed.state,
            source: input.clone(),
        });
        for (index, child) in parsed.children.iter().enumerate() {
            let child_id = format!("{id}/{index}");
            let snapshot =
                Snapshot::new(format!("{}#embedded/{child_id}", self.host.uri), self.host.version, input.slice(child.body)?);
            let shift = |span: Span| [body[0] + span[0], body[0] + span[1]];
            self.visit(&snapshot, &child.language, child_id, Some(id.clone()), shift(child.full), shift(child.body), depth + 1)?;
        }
        Ok(())
    }
}

/// 生成した文法の provider。入口の表と境界規則の束縛は生成時に固定し、解析は生成 parser の
/// strict な全入力解析（`require_eof`）を使う。原文は解析し直さない。
#[derive(Clone, Copy, Debug, Default)]
pub struct EmbeddedGrammar;

/// この文法の provider（`@embedding: enabled` か `@embedded` を宣言した文法だけに生成する）。
pub fn embedded_grammar() -> EmbeddedGrammar {
    EmbeddedGrammar
}

impl Grammar for EmbeddedGrammar {
    fn name(&self) -> &str {
        EMBEDDED_GRAMMAR
    }
    fn parse(&self, entry: &str, snapshot: &Snapshot) -> Result<Parsed, &'static str> {
        let state = |state| Parsed { snapshot: snapshot.clone(), state, children: Vec::new() };
        if !EMBEDDED_ENTRIES.contains(&entry) {
            return Ok(state(State::Unsupported));
        }
        let options = super::api::ParseOptions {
            build_ast: false,
            require_eof: true,
            lexical: true,
            occurrences: true,
            ..Default::default()
        };
        let Ok(result) = super::parse_entry_with_options(EMBEDDED_GRAMMAR, Some(entry), &snapshot.text, options) else {
            return Ok(state(State::Unsupported));
        };
        if !result.ok {
            return Ok(state(State::Failed));
        }
        let children = discover(&result)?;
        Ok(Parsed {
            snapshot: snapshot.clone(),
            state: if result.recoveries.is_empty() { State::Complete } else { State::Partial },
            children,
        })
    }
}
impl EmbeddedGrammar {
    /// std の型だけの解析（別の生成 crate の [`Foreign`] から呼ぶ）。
    pub fn parse_plain(&self, entry: &str, text: &str) -> Result<(String, Vec<PlainChild>), &'static str> {
        Ok(self.parse(entry, &Snapshot::new("", 0, text))?.plain())
    }
    /// shared-input 呼出しの callee（#184、[`Registry::new`] に登録する）。
    pub fn callee(&self) -> PlainCallee {
        (EMBEDDED_GRAMMAR.to_owned(), EMBEDDED_ENTRIES.iter().map(|e| (*e).to_owned()).collect(), call_prefix)
    }
}

/// 確定した解析の規則の出現（前順）から、境界規則の出現ごとに子を作る。境界規則の中には
/// 降りない（その本文は子文法が解析する）。body は境界規則の出現の範囲にある body の capture の
/// うち最も外側（直接の capture）。
fn discover(result: &super::api::ParseResult) -> Result<Vec<Child>, &'static str> {
    let binding = |rule: &str| EMBEDDED_BINDINGS.iter().find(|b| b.0 == rule);
    let by_id: HashMap<usize, &super::api::LexicalOccurrence> =
        result.lexical.iter().map(|o| (o.occurrence_id, o)).collect();
    let mut children = Vec::new();
    for occurrence in &result.lexical {
        let Some((_, site, identity)) = binding(occurrence.rule_id) else {
            continue;
        };
        let mut parent = occurrence.parent_occurrence_id;
        let mut nested = false;
        while let Some(id) = parent {
            let Some(above) = by_id.get(&id) else { break };
            if binding(above.rule_id).is_some() {
                nested = true;
                break;
            }
            parent = above.parent_occurrence_id;
        }
        if nested {
            continue;
        }
        let full = occurrence.span;
        let body = result
            .captures
            .iter()
            .filter(|c| c.site_id == *site && full[0] <= c.span[0] && c.span[1] <= full[1])
            .map(|c| c.span)
            .min_by_key(|span| (span[0], std::cmp::Reverse(span[1])))
            .ok_or("embedding needs exactly one body capture")?;
        let [id, package, version, grammar, entry] = identity;
        children.push(Child { language: Language::new(id, package, version, grammar, entry), full, body });
    }
    children.sort_by_key(|c| (c.full[0], std::cmp::Reverse(c.full[1])));
    Ok(children)
}

// ---------------------------------------------------------------------------------------------
// #184: shared-input の子文法呼出し（Classic `shared_calls::Registry`、pin d3ea73e8）。
//
// 呼出し側と同じ原文の現在の code point から、登録した公開の入口を prefix 解析し、消費した範囲を
// 返す（呼出し側は残りを続けて解析する）。`@embedded` の bounded 本文とは別の API。子の解析は独立した
// session で行うので、呼出し側の capture・scope・状態・字句の方針・診断は子へ渡らず、子からも漏れない。
// 子の結果（生成 parser の `ParseResult`）の位置は呼出しの開始からの相対で、原文の位置は `span[0]` を足す。

/// 登録の上限。
pub const SHARED_MAX_REGISTRATIONS: usize = 64;
/// identity の各 field の上限（code point）。
pub const SHARED_MAX_IDENTITY: usize = 256;
/// 原文の上限（code point）。
pub const SHARED_MAX_SOURCE: usize = 1_048_576;
/// 入れ子の呼出しの上限。
pub const SHARED_MAX_DEPTH: usize = 32;

/// callee の結果: (消費した長さ, 値の長さ（末尾の trivia を除く）, 子の `ParseResult`) か (失敗の種類の名前, 診断の距離)。
/// 長さと距離は呼出しの開始からの code point 数。
pub type PlainCall = Result<(usize, usize, Box<dyn std::any::Any>), (&'static str, usize)>;
/// 別の生成 crate の callee を std の型だけで渡す（文法名・公開の入口・prefix 解析）。
pub type PlainCallee = (String, Vec<String>, fn(&str, &str, usize) -> PlainCall);

/// 型付きの失敗の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FailureKind {
    /// 未登録の identity。
    Unavailable,
    /// 子の構文の失敗。
    Syntax,
    /// 上限（原文の長さ・入れ子・空の成功）。
    Limit,
    /// 子が回復した。
    Recovery,
    /// 生成 parser が入口を受け付けない。
    Unsupported,
}
impl FailureKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unavailable => "UNAVAILABLE",
            Self::Syntax => "SYNTAX",
            Self::Limit => "LIMIT",
            Self::Recovery => "RECOVERY",
            Self::Unsupported => "UNSUPPORTED",
        }
    }
    fn from_name(name: &str) -> Self {
        match name {
            "UNAVAILABLE" => Self::Unavailable,
            "LIMIT" => Self::Limit,
            "RECOVERY" => Self::Recovery,
            "UNSUPPORTED" => Self::Unsupported,
            _ => Self::Syntax,
        }
    }
}

/// 失敗。`offset` は原文の code point（`SYNTAX` は子の診断の位置、それ以外は呼出しの開始）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    pub kind: FailureKind,
    pub offset: usize,
}

/// 成功した呼出し。`span` は消費した原文の範囲（子が読んだ trivia を含む）、`value_end` は値の終わり
/// （末尾の trivia を除く）。`result` は callee の生成 parser の `ParseResult`（位置は `span[0]` からの相対）。
pub struct Call {
    pub language: Language,
    pub span: Span,
    pub value_end: usize,
    pub result: Box<dyn std::any::Any>,
}
impl Call {
    /// 子の `ParseResult` を callee の型で読む。
    pub fn result<T: 'static>(&self) -> Option<&T> {
        self.result.downcast_ref()
    }
}
impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Call").field("language", &self.language).field("span", &self.span).field("value_end", &self.value_end).finish()
    }
}

/// 不変の登録表。identity の全体で照合し、近い版を選ばない。
pub struct Registry {
    registrations: Vec<(Language, PlainCallee)>,
}

thread_local! {
    static SHARED_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
struct DepthGuard(usize);
impl Drop for DepthGuard {
    fn drop(&mut self) {
        SHARED_DEPTH.with(|depth| depth.set(self.0));
    }
}

impl Registry {
    /// 登録を検査して作る。64 を超える登録、空か 256 code point を超える identity の field、文法名の
    /// 不一致、公開されていない入口、重複した identity は拒否する。
    pub fn new(registrations: impl IntoIterator<Item = (Language, PlainCallee)>) -> Result<Self, &'static str> {
        let mut registrations: Vec<(Language, PlainCallee)> = registrations.into_iter().collect();
        if registrations.len() > SHARED_MAX_REGISTRATIONS {
            return Err("too many shared language registrations");
        }
        for (language, (grammar, entries, _)) in &registrations {
            let fields = [&language.id, &language.package_id, &language.version, &language.grammar, &language.entry];
            if fields.iter().any(|v| v.is_empty() || v.chars().count() > SHARED_MAX_IDENTITY) {
                return Err("invalid language identity");
            }
            if *grammar != language.grammar {
                return Err("grammar identity mismatch");
            }
            if !entries.contains(&language.entry) {
                return Err("unknown public entry");
            }
        }
        registrations.sort_by(|a, b| a.0.cmp(&b.0));
        if registrations.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err("duplicate language identity");
        }
        Ok(Self { registrations })
    }

    /// `source` の code point `start` から `language` の入口を prefix 解析する。失敗しても呼出し側の
    /// 状態は変わらない（子は独立した session）。
    pub fn call(&self, source: &str, start: usize, language: &Language) -> Result<Call, Failure> {
        let fail = |kind, offset| Err(Failure { kind, offset });
        let length = source.chars().count();
        if length > SHARED_MAX_SOURCE || start > length {
            return fail(FailureKind::Limit, start);
        }
        let Some((_, (_, _, callee))) = self.registrations.iter().find(|(key, _)| key == language) else {
            return fail(FailureKind::Unavailable, start);
        };
        let depth = SHARED_DEPTH.with(std::cell::Cell::get);
        if depth >= SHARED_MAX_DEPTH {
            return fail(FailureKind::Limit, start);
        }
        let _guard = DepthGuard(depth);
        SHARED_DEPTH.with(|value| value.set(depth + 1));
        match callee(&language.entry, source, start) {
            Ok((consumed, matched, result)) => Ok(Call {
                language: language.clone(),
                span: [start, start + consumed],
                value_end: start + matched,
                result,
            }),
            Err((kind, distance)) => fail(FailureKind::from_name(kind), start + distance),
        }
    }
}

/// この文法の入口の prefix 解析（[`PlainCallee`] の関数）。
fn call_prefix(entry: &str, source: &str, start: usize) -> PlainCall {
    let Some(byte) = source.char_indices().map(|(i, _)| i).chain(std::iter::once(source.len())).nth(start) else {
        return Err(("LIMIT", 0));
    };
    let options = super::api::ParseOptions {
        build_ast: true,
        require_eof: false,
        lexical: true,
        occurrences: true,
        value_spans: true,
        // 失敗の診断を最初の解析で記録する（再解析すると入れ子の呼出しが段ごとに倍になる）。
        diagnostics: true,
        ..Default::default()
    };
    let Ok(result) = super::parse_entry_with_options(EMBEDDED_GRAMMAR, Some(entry), &source[byte..], options) else {
        return Err(("UNSUPPORTED", 0));
    };
    if !result.recoveries.is_empty() {
        return Err(("RECOVERY", 0));
    }
    if !result.ok {
        return Err(("SYNTAX", result.diagnostics.first().map_or(0, |d| d.offset_cp)));
    }
    if result.consumed_cp == 0 {
        return Err(("LIMIT", 0));
    }
    // 値は最後の token の終わりまで（子が読んだ末尾の trivia は消費に含めるが値には含めない）。
    let value = result.tokens.iter().map(|t| t.span[1]).max().unwrap_or(result.consumed_cp);
    Ok((result.consumed_cp, value, Box::new(result)))
}
