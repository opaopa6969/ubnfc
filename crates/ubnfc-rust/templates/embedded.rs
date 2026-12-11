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
