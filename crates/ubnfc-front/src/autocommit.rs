//! FIRST 集合による cut 位置の lint と `@autoCommit` の書き換え（#170）。
//!
//! Classic（unlaxer-parser `rust/unlaxer-ubnf/src/auto_commit.rs`、`docs/auto-commit.md`、
//! pin d3ea73e8）の写し。候補は選択肢 `e1 e2 … en`（n ≥ 2）で、`e1` が nullable でなく、
//! `e1` が消費した後の通常失敗のあとに、どの再開位置（後ろの選択肢・optional・反復・区切り付き反復・
//! 列の続き・規則の参照位置）でも root の全入力解析が成功し得ないものである。模型化しない構文は
//! すべて「挿入しない」側に倒す。書き換えは後ろの要素のうち名前空間の無い規則・token の参照を
//! `COMMIT(要素)` で包む（capture は内側に残す）。
//!
//! 引数付き規則の展開の後に行う。Classic は呼出しを instance 規則（`F_<hash>`）への参照にするが、
//! ubnfc は雛形を呼出し位置の group に展開する（D-043）。そこで Classic の instance 名の表
//! （[`crate::templates::classic::instance_names`]）で、その group を instance 規則の参照として扱う
//! （包める参照に数え、中は候補にしない）。group の中を通る文脈の検査は、Classic の instance 規則の
//! 本体からその参照位置へ戻る遷移と同じ状態を作る。

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::declarative::{LexicalExpression, Op};
use crate::syntax::ast::*;

/// 規則を書き換えの対象にする Simple 注釈。
pub const ANNOTATION: &str = "autoCommit";
/// lint の報告の code。
pub const CODE: &str = "I-AUTO-COMMIT";
/// 解析を当てられない `@autoCommit` の警告の code。
pub const SKIPPED: &str = "W-AUTO-COMMIT-SKIPPED";
/// 候補ごとに調べる状態の上限。超えたら挿入しない。
pub const STATE_BUDGET: usize = 100_000;

/// lint の報告 1 件（書き換え前の文法の位置）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule: String,
    /// 後ろを確定できる選択肢（列）。
    pub span: Span,
    /// 先頭の要素 `e1`（cut はその直後）。
    pub first: Span,
    /// `@autoCommit` が包む参照の名前（instance は `F_<hash>`）と要素の位置。
    pub commits: Vec<(String, Span)>,
    /// 規則に `@autoCommit` が付いているか（挿入したか）。
    pub inserted: bool,
}

/// 解析を当てられないので何も挿入しない `@autoCommit`。`span` は注釈の位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub rule: String,
    pub span: Span,
    /// `grammar`、`comment-*`、`opaque`、`unreachable` のどれか。
    pub reason: &'static str,
}

impl Warning {
    /// Classic の `Warning::message` と同じ本文。
    pub fn message(&self) -> String {
        let why = match self.reason {
            "grammar" => "the grammar is outside the analysed subset",
            "comment-setting" => {
                "@comment requires exactly one { line: '//' } setting without javaStyle"
            }
            "comment-whitespace" => "@comment with non-built-in whitespace is not modelled",
            "comment-rule-trivia" => {
                "@comment with rule-local trivia or lexical context is not modelled"
            }
            "opaque" => "the rule has an annotation the analysis does not model",
            _ => "the rule is not reachable from the root",
        };
        format!(
            "{SKIPPED}: {}: @autoCommit inserts nothing: {why}",
            self.rule
        )
    }
}

/// 呼出しの原文の位置（byte）ごとの instance 名。
pub(crate) type Instances = BTreeMap<(usize, usize), String>;

/// 原文の各文法を、引数付き規則を展開した後・書き換えの前の形にする。
fn expanded(source: &str) -> Result<Vec<(GrammarDecl, Instances)>, crate::syntax::SyntaxError> {
    let file = crate::syntax::parse_file(source)?;
    crate::templates::classic::check(source, &file)?;
    let mut issues = Vec::new();
    Ok(file
        .grammars
        .into_iter()
        .map(|mut decl| {
            let version = crate::desugar::language_version(&decl, &mut issues);
            let instances = crate::templates::classic::instance_names(&decl);
            crate::templates::expand(&mut decl, version, &mut issues);
            (decl, instances)
        })
        .collect())
}

/// 原文のすべての文法の lint（規則の順、その中は原文の順）。
pub fn lint(source: &str) -> Result<Vec<Finding>, crate::syntax::SyntaxError> {
    Ok(expanded(source)?
        .iter()
        .flat_map(|(grammar, instances)| findings(grammar, instances))
        .collect())
}

/// 原文のすべての文法の `W-AUTO-COMMIT-SKIPPED`（規則の順）。
pub fn lint_warnings(source: &str) -> Result<Vec<Warning>, crate::syntax::SyntaxError> {
    Ok(expanded(source)?
        .iter()
        .flat_map(|(grammar, _)| warnings(grammar))
        .collect())
}

/// 展開後・書き換え前の文法の報告。
pub(crate) fn findings(grammar: &GrammarDecl, instances: &Instances) -> Vec<Finding> {
    let Some(analysis) = Analysis::new(grammar, instances) else {
        return Vec::new();
    };
    analysis
        .candidates(&|_| true)
        .into_iter()
        .map(|candidate| Finding {
            rule: grammar.rules[candidate.rule].name.clone(),
            span: candidate.span,
            first: candidate.first,
            commits: candidate.names,
            inserted: annotated(&grammar.rules[candidate.rule]),
        })
        .collect()
}

/// 注釈ごとに 1 件、解析を当てられない `@autoCommit` の警告（規則の順）。
pub(crate) fn warnings(grammar: &GrammarDecl) -> Vec<Warning> {
    let none = Instances::new();
    let analysis = Analysis::new(grammar, &none);
    let mut out = Vec::new();
    for (index, rule) in grammar.rules.iter().enumerate() {
        for annotation in &rule.annotations {
            let Annotation::Simple { name, span } = annotation else {
                continue;
            };
            if name != ANNOTATION {
                continue;
            }
            let reason = match &analysis {
                None => comment_skip_reason(grammar).unwrap_or("grammar"),
                Some(analysis) if analysis.opaque[index] => "opaque",
                Some(analysis) if !analysis.reachable[index] => "unreachable",
                Some(_) => continue,
            };
            out.push(Warning {
                rule: rule.name.clone(),
                span: *span,
                reason,
            });
        }
    }
    out
}

/// 注釈を付けた規則に COMMIT を挿入し、警告を返す。解析する文法（Classic の `analyses`）では
/// 注釈を残し、解析しない文法では取り除く。残した注釈は生成に使わず、`W-ANNOTATION-IGNORED` の
/// 本文（`excludes rule … from @autoCommit analysis`）を選ぶ印にだけ使う。
pub(crate) fn apply(grammar: &mut GrammarDecl, instances: &Instances) -> Vec<Warning> {
    if !grammar.rules.iter().any(annotated) {
        return Vec::new();
    }
    let found = warnings(grammar);
    let analysis = Analysis::new(grammar, instances);
    let analysed = analysis.is_some();
    // 文脈の検査は文法全体をたどるので、注釈を付けた規則だけを調べる。
    let plans: Vec<Plan> = match &analysis {
        Some(analysis) => analysis
            .candidates(&|rule| annotated(&grammar.rules[rule]))
            .into_iter()
            .map(|c| Plan {
                rule: c.rule,
                ordinal: c.ordinal,
                alternative: c.alternative,
                wraps: c.wraps,
            })
            .collect(),
        None => Vec::new(),
    };
    drop(analysis);
    for (index, rule) in grammar.rules.iter_mut().enumerate() {
        if !annotated(rule) {
            continue;
        }
        if !analysed {
            rule.annotations
                .retain(|a| !matches!(a, Annotation::Simple { name, .. } if name == ANNOTATION));
        }
        let wraps: Vec<&Plan> = plans.iter().filter(|p| p.rule == index).collect();
        if !wraps.is_empty() {
            rewrite_body(&mut rule.body, &mut 0, &wraps);
        }
    }
    found
}

struct Plan {
    rule: usize,
    ordinal: usize,
    alternative: usize,
    wraps: Vec<usize>,
}

fn annotated(rule: &RuleDecl) -> bool {
    rule.annotations
        .iter()
        .any(|a| matches!(a, Annotation::Simple { name, .. } if name == ANNOTATION))
}

/// [`Analysis`] の索引と同じ前順で原文の本体に番号を付ける。挿入は子を見た後に行うので、
/// 新しい COMMIT の本体には番号を付けない。
fn rewrite_body(body: &mut RuleBody, ordinal: &mut usize, plans: &[&Plan]) {
    let mine = *ordinal;
    *ordinal += 1;
    let RuleBody::Choice { alternatives, .. } = body;
    for sequence in alternatives.iter_mut() {
        for element in &mut sequence.elements {
            rewrite_atom(&mut element.atom, ordinal, plans);
            if let Some(separator) = &mut element.separator {
                rewrite_atom(separator, ordinal, plans);
            }
        }
    }
    for plan in plans.iter().filter(|p| p.ordinal == mine) {
        let sequence = &mut alternatives[plan.alternative];
        for &k in &plan.wraps {
            let inner = sequence.elements[k].clone();
            let span = inner.span;
            sequence.elements[k] = Element {
                typeof_constraint: None,
                atom: Atom::Builtin {
                    call: BuiltinCall::Commit {
                        body: RuleBody::Choice {
                            alternatives: vec![Sequence {
                                annotations: Vec::new(),
                                elements: vec![inner],
                                span,
                            }],
                            span,
                        },
                        message: None,
                    },
                    span,
                },
                quantifier: None,
                postfix_quantifier: None,
                separator: None,
                capture: None,
                span,
            };
        }
    }
}

fn rewrite_atom(atom: &mut Atom, ordinal: &mut usize, plans: &[&Plan]) {
    match atom {
        Atom::Group { body, .. } | Atom::Optional { body, .. } | Atom::Repeat { body, .. } => {
            rewrite_body(body, ordinal, plans)
        }
        Atom::Builtin { call, .. } => {
            for body in call.bodies_mut() {
                rewrite_body(body, ordinal, plans);
            }
        }
        _ => {}
    }
}

/// ASCII は正確に、それより上は 1 bit（runtime の FirstSet と同じ表現）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct Chars {
    ascii: u128,
    non_ascii: bool,
}

impl Chars {
    const NONE: Self = Self {
        ascii: 0,
        non_ascii: false,
    };
    const ANY: Self = Self {
        ascii: u128::MAX,
        non_ascii: true,
    };

    fn of(c: char) -> Self {
        Self::range(c as u32, c as u32)
    }

    fn range(min: u32, max: u32) -> Self {
        let mut chars = Self::NONE;
        let mut c = min;
        while c <= max && c < 128 {
            chars.ascii |= 1u128 << c;
            c += 1;
        }
        chars.non_ascii = max >= 128;
        chars
    }

    fn union(self, other: Self) -> Self {
        Self {
            ascii: self.ascii | other.ascii,
            non_ascii: self.non_ascii || other.non_ascii,
        }
    }

    fn meets(self, other: Self) -> bool {
        self.ascii & other.ascii != 0 || self.non_ascii && other.non_ascii
    }
}

/// 消費して成功する一致の先頭になり得る符号位置、空で成功し得るか、模型化していないか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct First {
    chars: Chars,
    nullable: bool,
    unknown: bool,
}

impl First {
    const BOTTOM: Self = Self {
        chars: Chars::NONE,
        nullable: false,
        unknown: false,
    };
    const EPSILON: Self = Self {
        chars: Chars::NONE,
        nullable: true,
        unknown: false,
    };
    const UNKNOWN: Self = Self {
        chars: Chars::ANY,
        nullable: true,
        unknown: true,
    };

    fn consuming(chars: Chars) -> Self {
        Self {
            chars,
            nullable: false,
            unknown: false,
        }
    }

    fn or_empty(self) -> Self {
        Self {
            nullable: true,
            ..self
        }
    }

    fn choice(self, other: Self) -> Self {
        if self.unknown || other.unknown {
            return Self::UNKNOWN;
        }
        Self {
            chars: self.chars.union(other.chars),
            nullable: self.nullable || other.nullable,
            unknown: false,
        }
    }

    /// この前置が先立つ構文の先頭の文字: 前置自身の先頭と、空で成功し得るなら `after`。
    fn before(self, after: Chars) -> Chars {
        if self.nullable {
            self.chars.union(after)
        } else {
            self.chars
        }
    }

    /// `chars` のどれかがある位置で必ず失敗するか。
    fn excludes(self, chars: Chars) -> bool {
        !self.unknown && !self.nullable && !self.chars.meets(chars)
    }
}

type Id = usize;

#[derive(Clone, Copy)]
enum BodyParent {
    Rule(usize),
    Elem(Id),
}

#[derive(Clone, Copy)]
enum ElemParent {
    /// 列の節点と要素の番号。
    Seq(Id, usize),
    /// 囲む要素の節点と枠（0 = 反復の項目・list の項目、1 = 区切り）。
    Elem(Id, usize),
    /// 索引の途中（親はまだ決まっていない）。
    Pending,
}

/// Classic の `ElementKind` のうち解析が区別するもの。ubnfc の `Element` の量指定子と区切りは
/// Classic と同じ入れ子（`[postfix, quantifier]` の順に包み、区切りが最後）に組み直す。
enum Kind<'a> {
    Terminal(Option<char>),
    Ref {
        namespace: bool,
        name: &'a str,
    },
    Group(Id),
    Optional(Id),
    Repeat(Id),
    OneOrMore(Id),
    Bounded {
        inner: Id,
        min: u64,
    },
    Separated {
        item: Id,
        separator: Id,
    },
    /// COMMIT / LABEL / CATCH / CAPTURE / CAPTURE_SCOPE の本体。
    Blocked(Vec<Id>),
    /// SAME_AS、ERROR など模型化しないもの。
    Other,
}

enum Node<'a> {
    Body {
        seqs: Vec<Id>,
        parent: BodyParent,
        rule: usize,
        /// 原文の本体の前順の番号。量指定子から組み立てた本体は `None`。
        ordinal: Option<usize>,
        /// 候補を探さない本体（COMMIT などの中、instance の group の中）。
        blocked: bool,
    },
    Seq {
        elems: Vec<Id>,
        body: Id,
        index: usize,
        span: Span,
    },
    Elem {
        kind: Kind<'a>,
        parent: ElemParent,
        span: Span,
        /// 列の要素として包めるときの名前（規則・token の参照、instance の group）。
        wrap: Option<String>,
    },
}

struct Candidate {
    rule: usize,
    ordinal: usize,
    alternative: usize,
    wraps: Vec<usize>,
    span: Span,
    first: Span,
    names: Vec<(String, Span)>,
}

struct Analysis<'a> {
    grammar: &'a GrammarDecl,
    instances: &'a Instances,
    rules: HashMap<&'a str, usize>,
    tokens: HashMap<&'a str, &'a TokenDecl>,
    ambiguous: HashSet<&'a str>,
    table: Vec<First>,
    opaque: Vec<bool>,
    reachable: Vec<bool>,
    nodes: Vec<Node<'a>>,
    /// 規則ごとの本体の節点。
    roots: Vec<Id>,
    /// root から届く規則の参照位置。
    sites: HashMap<&'a str, Vec<Id>>,
    /// 要素ごとの FIRST（`table` が決まった後だけ）。
    memo: RefCell<HashMap<Id, First>>,
    frozen: Cell<bool>,
    /// 文法全体の trivia の先頭になり得る符号位置（javaStyle・行コメント）。
    trivia_start: Chars,
}

fn setting_key(setting: &GlobalSetting) -> &str {
    match setting {
        GlobalSetting::String { key, .. } | GlobalSetting::Block { key, .. } => key,
    }
}

/// 解析が模型化する設定: 終端と参照の符号位置の意味を変えないものと、組み込みの javaStyle。
fn plain_setting(setting: &GlobalSetting) -> bool {
    match setting {
        GlobalSetting::String { key, value, .. } => match key.as_str() {
            "package" | "ubnf" | "memoSafeToken" | "feature" => true,
            "whitespace" => value.trim() == "none" || java_style(value),
            _ => false,
        },
        GlobalSetting::Block { .. } => false,
    }
}

fn has_java_style(grammar: &GrammarDecl) -> bool {
    grammar.settings.iter().any(|s| {
        matches!(s, GlobalSetting::String { key, value, .. } if key == "whitespace" && java_style(value))
    })
}

fn rule_trivia(grammar: &GrammarDecl) -> bool {
    grammar.rules.iter().flat_map(|r| &r.annotations).any(|a| {
        matches!(
            a,
            Annotation::Whitespace { .. }
                | Annotation::Interleave { .. }
                | Annotation::LexicalContext { .. }
        )
    })
}

/// 文法全体の comment の契約（#712）に当たらない理由。
fn comment_skip_reason(grammar: &GrammarDecl) -> Option<&'static str> {
    let comments: Vec<_> = grammar
        .settings
        .iter()
        .filter(|s| setting_key(s) == "comment")
        .collect();
    if comments.is_empty() {
        return None;
    }
    // javaStyle は不正・重複の @comment も無視する（validator は警告する）。
    if !has_java_style(grammar)
        && (comments.len() != 1
            || !matches!(comments[0], GlobalSetting::Block { entries, .. }
                if entries.len() == 1 && entries[0].key == "line" && entries[0].value == "//"))
    {
        return Some("comment-setting");
    }
    if grammar
        .settings
        .iter()
        .any(|s| setting_key(s) == "whitespace" && !plain_setting(s))
    {
        return Some("comment-whitespace");
    }
    if rule_trivia(grammar) {
        return Some("comment-rule-trivia");
    }
    None
}

/// javaStyle の trivia の空白（Java の `SpaceParser`、runtime の `skip`）。
fn trivia_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r')
}

/// 組み込みの `javaStyle`。両端の ASCII 空白を除き、ASCII の大文字小文字を区別せずに比べる。
fn java_style(style: &str) -> bool {
    let name = style.trim_matches(trivia_space);
    name.is_ascii() && name.eq_ignore_ascii_case("javaStyle")
}

/// javaStyle の trivia の先頭になり得る符号位置: 空白と、両方のコメントの `/`。
const TRIVIA_START: Chars = Chars {
    ascii: (1u128 << b' ') | (0b11111u128 << b'\t') | (1u128 << b'/'),
    non_ascii: false,
};

/// 書いたとおりの認識を変えない注釈。それ以外があれば規則は不透明。
fn transparent(annotation: &Annotation) -> bool {
    match annotation {
        Annotation::Root { .. }
        | Annotation::Mapping { .. }
        | Annotation::Doc { .. }
        | Annotation::Skip { .. } => true,
        Annotation::Simple { name, .. } => name == ANNOTATION,
        _ => false,
    }
}

impl<'a> Analysis<'a> {
    /// 文法全体が模型化の範囲外なら `None`。
    fn new(grammar: &'a GrammarDecl, instances: &'a Instances) -> Option<Self> {
        if comment_skip_reason(grammar).is_some()
            || !grammar
                .settings
                .iter()
                .all(|s| setting_key(s) == "comment" || plain_setting(s))
        {
            return None;
        }
        if rule_trivia(grammar) {
            return None;
        }
        let roots: Vec<usize> = (0..grammar.rules.len())
            .filter(|&r| {
                grammar.rules[r]
                    .annotations
                    .iter()
                    .any(|a| matches!(a, Annotation::Root { .. }))
            })
            .collect();
        let [root] = roots.as_slice() else {
            return None;
        };
        let trivia_start = if has_java_style(grammar) {
            TRIVIA_START
        } else if grammar.settings.iter().any(|s| setting_key(s) == "comment") {
            Chars::of('/')
        } else {
            Chars::NONE
        };
        let mut analysis = Self::solve(grammar, instances, trivia_start);
        // 左再帰は同じ位置で同じ規則を呼ぶかの性質なので、書いたとおりの入力の FIRST で調べる
        // （trivia の下で unknown にする '/' なども消費するものとして扱う）。
        let left_recursive = if trivia_start != Chars::NONE {
            Self::solve(grammar, instances, Chars::NONE).left_recursive()
        } else {
            analysis.left_recursive()
        };
        if left_recursive {
            return None;
        }
        analysis.reach(*root);
        analysis.index_sites();
        Some(analysis)
    }

    /// 名前の表、節点、最小不動点の FIRST の表。
    fn solve(grammar: &'a GrammarDecl, instances: &'a Instances, trivia_start: Chars) -> Self {
        let mut rules = HashMap::new();
        let mut ambiguous = HashSet::new();
        for (index, rule) in grammar.rules.iter().enumerate() {
            if rules.insert(rule.name.as_str(), index).is_some() {
                ambiguous.insert(rule.name.as_str());
            }
        }
        let mut tokens = HashMap::new();
        for token in &grammar.tokens {
            if tokens.insert(token.name.as_str(), token).is_some()
                || rules.contains_key(token.name.as_str())
            {
                ambiguous.insert(token.name.as_str());
            }
        }
        let opaque: Vec<bool> = grammar
            .rules
            .iter()
            .map(|r| !r.annotations.iter().all(transparent))
            .collect();
        let mut analysis = Analysis {
            grammar,
            instances,
            rules,
            tokens,
            ambiguous,
            table: vec![First::BOTTOM; grammar.rules.len()],
            opaque,
            reachable: vec![false; grammar.rules.len()],
            nodes: Vec::new(),
            roots: Vec::new(),
            sites: HashMap::new(),
            memo: RefCell::new(HashMap::new()),
            frozen: Cell::new(false),
            trivia_start,
        };
        for (index, rule) in grammar.rules.iter().enumerate() {
            let mut ordinal = 0;
            let id = analysis.index_body(
                &rule.body,
                BodyParent::Rule(index),
                index,
                &mut Some(&mut ordinal),
                false,
                None,
            );
            analysis.roots.push(id);
        }
        for (index, opaque) in analysis.opaque.iter().enumerate() {
            if *opaque {
                analysis.table[index] = First::UNKNOWN;
            }
        }
        loop {
            let mut changed = false;
            for index in 0..grammar.rules.len() {
                if analysis.opaque[index] {
                    continue;
                }
                let first = analysis.body(analysis.roots[index]);
                if first != analysis.table[index] {
                    analysis.table[index] = first;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        analysis.frozen.set(true);
        analysis
    }

    fn index_body(
        &mut self,
        body: &'a RuleBody,
        parent: BodyParent,
        rule: usize,
        ordinal: &mut Option<&mut usize>,
        blocked: bool,
        instance: Option<Span>,
    ) -> Id {
        let id = self.nodes.len();
        let mine = ordinal.as_deref_mut().map(|n| {
            let mine = *n;
            *n += 1;
            mine
        });
        self.nodes.push(Node::Body {
            seqs: Vec::new(),
            parent,
            rule,
            ordinal: mine,
            blocked,
        });
        let mut seqs = Vec::new();
        for (index, sequence) in body.alternatives().iter().enumerate() {
            let seq = self.nodes.len();
            self.nodes.push(Node::Seq {
                elems: Vec::new(),
                body: id,
                index,
                span: sequence.span,
            });
            let mut elems = Vec::new();
            for (k, element) in sequence.elements.iter().enumerate() {
                let elem = self.index_element(element, rule, ordinal, blocked, instance);
                self.set_parent(elem, ElemParent::Seq(seq, k));
                elems.push(elem);
            }
            if let Node::Seq { elems: slot, .. } = &mut self.nodes[seq] {
                *slot = elems;
            }
            seqs.push(seq);
        }
        if let Node::Body { seqs: slot, .. } = &mut self.nodes[id] {
            *slot = seqs;
        }
        id
    }

    fn set_parent(&mut self, id: Id, to: ElemParent) {
        if let Node::Elem { parent, .. } = &mut self.nodes[id] {
            *parent = to;
        }
    }

    fn push_elem(&mut self, kind: Kind<'a>, span: Span) -> Id {
        let id = self.nodes.len();
        self.nodes.push(Node::Elem {
            kind,
            parent: ElemParent::Pending,
            span,
            wrap: None,
        });
        id
    }

    /// 量指定子だけの本体（`e?` / `e*` の中の `[[e]]`）。原文の本体ではないので番号を付けない。
    fn synthetic_body(&mut self, inner: Id, owner_span: Span, rule: usize, blocked: bool) -> Id {
        let id = self.nodes.len();
        self.nodes.push(Node::Body {
            seqs: Vec::new(),
            parent: BodyParent::Rule(rule),
            rule,
            ordinal: None,
            blocked,
        });
        let seq = self.nodes.len();
        self.nodes.push(Node::Seq {
            elems: vec![inner],
            body: id,
            index: 0,
            span: owner_span,
        });
        self.set_parent(inner, ElemParent::Seq(seq, 0));
        if let Node::Body { seqs, .. } = &mut self.nodes[id] {
            seqs.push(seq);
        }
        id
    }

    fn set_body_parent(&mut self, body: Id, to: BodyParent) {
        if let Node::Body { parent, .. } = &mut self.nodes[body] {
            *parent = to;
        }
    }

    fn index_element(
        &mut self,
        element: &'a Element,
        rule: usize,
        ordinal: &mut Option<&mut usize>,
        blocked: bool,
        instance: Option<Span>,
    ) -> Id {
        let atom = self.index_atom(&element.atom, rule, ordinal, blocked, instance);
        let mut current = atom;
        for quantifier in [&element.postfix_quantifier, &element.quantifier]
            .into_iter()
            .flatten()
        {
            current = match quantifier {
                Quantifier::Question { .. } | Quantifier::Star { .. } => {
                    let body = self.synthetic_body(current, element.span, rule, blocked);
                    let kind = if matches!(quantifier, Quantifier::Question { .. }) {
                        Kind::Optional(body)
                    } else {
                        Kind::Repeat(body)
                    };
                    let id = self.push_elem(kind, element.span);
                    self.set_body_parent(body, BodyParent::Elem(id));
                    id
                }
                Quantifier::Plus { .. } => {
                    let id = self.push_elem(Kind::OneOrMore(current), element.span);
                    self.set_parent(current, ElemParent::Elem(id, 0));
                    id
                }
                Quantifier::Bounded { min, .. } => {
                    let id = self.push_elem(
                        Kind::Bounded {
                            inner: current,
                            min: *min,
                        },
                        element.span,
                    );
                    self.set_parent(current, ElemParent::Elem(id, 0));
                    id
                }
            };
        }
        if let Some(separator) = &element.separator {
            let sep = self.index_atom(separator, rule, ordinal, blocked, instance);
            let id = self.push_elem(
                Kind::Separated {
                    item: current,
                    separator: sep,
                },
                element.span,
            );
            self.set_parent(current, ElemParent::Elem(id, 0));
            self.set_parent(sep, ElemParent::Elem(id, 1));
            current = id;
        }
        // 包めるのは量指定子・区切り・@typeof の無い、規則・token の参照か instance の group。
        if element.typeof_constraint.is_none() && current == atom {
            let span = atom_span(&element.atom);
            let site = instance
                .is_none()
                .then(|| self.instances.get(&(span.start, span.end)).cloned())
                .flatten();
            let wrap = site.or_else(|| match &element.atom {
                Atom::Ref {
                    namespace: None,
                    name,
                    ..
                } if !self.ambiguous.contains(name.as_str())
                    && (self.rules.contains_key(name.as_str())
                        || self.tokens.contains_key(name.as_str())) =>
                {
                    Some(name.clone())
                }
                _ => None,
            });
            if let Node::Elem { wrap: slot, .. } = &mut self.nodes[current] {
                *slot = wrap;
            }
        }
        current
    }

    fn index_atom(
        &mut self,
        atom: &'a Atom,
        rule: usize,
        ordinal: &mut Option<&mut usize>,
        blocked: bool,
        instance: Option<Span>,
    ) -> Id {
        let span = atom_span(atom);
        let id = self.push_elem(Kind::Other, span);
        // 呼出し位置に展開した雛形（group、本体が 1 つの atom ならその atom）は Classic の
        // instance 規則の参照に当たる。中は候補にしない。
        let (blocked, instance) =
            if instance.is_none() && self.instances.contains_key(&(span.start, span.end)) {
                (true, Some(span))
            } else {
                (blocked, instance)
            };
        let kind = match atom {
            Atom::Literal { value, .. } => Kind::Terminal(value.chars().next()),
            Atom::Ref {
                namespace, name, ..
            } => Kind::Ref {
                namespace: namespace.is_some(),
                name,
            },
            Atom::Group { body, .. } => Kind::Group(self.index_body(
                body,
                BodyParent::Elem(id),
                rule,
                ordinal,
                blocked,
                instance,
            )),
            Atom::Optional { body, .. } => Kind::Optional(self.index_body(
                body,
                BodyParent::Elem(id),
                rule,
                ordinal,
                blocked,
                instance,
            )),
            Atom::Repeat { body, .. } => Kind::Repeat(self.index_body(
                body,
                BodyParent::Elem(id),
                rule,
                ordinal,
                blocked,
                instance,
            )),
            Atom::Builtin {
                call: BuiltinCall::SameAs { .. },
                ..
            } => Kind::Other,
            Atom::Builtin { call, .. } => Kind::Blocked(
                call.bodies()
                    .into_iter()
                    .map(|body| {
                        self.index_body(body, BodyParent::Elem(id), rule, ordinal, true, instance)
                    })
                    .collect(),
            ),
            Atom::Error { .. } | Atom::Instantiate { .. } => Kind::Other,
        };
        if let Node::Elem { kind: slot, .. } = &mut self.nodes[id] {
            *slot = kind;
        }
        id
    }

    fn rule_of(&self, name: &str) -> Option<usize> {
        if self.ambiguous.contains(name) {
            None
        } else {
            self.rules.get(name).copied()
        }
    }

    fn reference(&self, namespace: bool, name: &str) -> First {
        if namespace || self.ambiguous.contains(name) {
            return First::UNKNOWN;
        }
        if let Some(&rule) = self.rules.get(name) {
            return self.table[rule];
        }
        match self.tokens.get(name) {
            Some(token) => self.atom(self.token(token, &mut Vec::new())),
            None => First::UNKNOWN,
        }
    }

    /// 自動 trivia の下で FIRST が trivia の先頭と交わる終端・token は模型化しない。
    fn atom(&self, first: First) -> First {
        if !first.unknown && first.chars.meets(self.trivia_start) {
            First::UNKNOWN
        } else {
            first
        }
    }

    fn token(&self, token: &TokenDecl, visiting: &mut Vec<String>) -> First {
        match &token.value {
            TokenValue::Declarative { expression, .. } => {
                if visiting.contains(&token.name) {
                    return First::UNKNOWN;
                }
                visiting.push(token.name.clone());
                let first = self.lexical(expression, visiting);
                visiting.pop();
                first
            }
            TokenValue::CharRange { min, max, .. } => {
                match (min.chars().next(), max.chars().next()) {
                    (Some(min), Some(max)) => {
                        First::consuming(Chars::range(min as u32, max as u32))
                    }
                    _ => First::UNKNOWN,
                }
            }
            TokenValue::Any { .. } | TokenValue::Negation { .. } => First::consuming(Chars::ANY),
            TokenValue::Empty { .. } => First::EPSILON,
            _ => First::UNKNOWN,
        }
    }

    fn lexical(&self, expression: &LexicalExpression, visiting: &mut Vec<String>) -> First {
        match expression.op {
            Op::LITERAL => match expression.text.chars().next() {
                Some(c) => First::consuming(Chars::of(c)),
                None => First::EPSILON,
            },
            Op::ANY | Op::EXCEPT => First::consuming(Chars::ANY),
            Op::RANGE => {
                First::consuming(Chars::range(expression.min as u32, expression.max as u32))
            }
            Op::SEQUENCE => sequence(
                expression
                    .children
                    .iter()
                    .map(|child| self.lexical(child, visiting)),
            ),
            Op::CHOICE => expression
                .children
                .iter()
                .map(|child| self.lexical(child, visiting))
                .fold(First::BOTTOM, First::choice),
            Op::REPEAT => {
                let first = self.lexical(&expression.children[0], visiting);
                if expression.min == 0 {
                    first.or_empty()
                } else {
                    first
                }
            }
            Op::REF => {
                if expression.text.contains('.')
                    || self.ambiguous.contains(expression.text.as_str())
                {
                    return First::UNKNOWN;
                }
                match self.tokens.get(expression.text.as_str()) {
                    Some(token) if matches!(token.value, TokenValue::Declarative { .. }) => {
                        self.token(token, visiting)
                    }
                    // Classic の `Op::XID_IDENTIFIER`。ubnfc の構文木では名前の参照のまま残る。
                    None if expression.text == "XID_IDENTIFIER" => First::consuming(Chars::ANY),
                    _ => First::UNKNOWN,
                }
            }
            _ => First::UNKNOWN,
        }
    }

    fn seqs(&self, body: Id) -> &[Id] {
        match &self.nodes[body] {
            Node::Body { seqs, .. } => seqs,
            _ => unreachable!("body node"),
        }
    }

    fn elems(&self, seq: Id) -> &[Id] {
        match &self.nodes[seq] {
            Node::Seq { elems, .. } => elems,
            _ => unreachable!("sequence node"),
        }
    }

    fn kind(&self, elem: Id) -> &Kind<'a> {
        match &self.nodes[elem] {
            Node::Elem { kind, .. } => kind,
            _ => unreachable!("element node"),
        }
    }

    fn body(&self, body: Id) -> First {
        self.seqs(body)
            .iter()
            .map(|&seq| self.elements(self.elems(seq)))
            .fold(First::BOTTOM, First::choice)
    }

    fn elements(&self, elements: &[Id]) -> First {
        let mut acc = First::EPSILON;
        for &element in elements {
            if !acc.nullable {
                break;
            }
            let first = self.element(element);
            if first.unknown {
                return First::UNKNOWN;
            }
            acc = First {
                chars: acc.chars.union(first.chars),
                nullable: first.nullable,
                unknown: false,
            };
        }
        acc
    }

    fn element(&self, element: Id) -> First {
        if !self.frozen.get() {
            return self.compute(element);
        }
        if let Some(first) = self.memo.borrow().get(&element) {
            return *first;
        }
        let first = self.compute(element);
        self.memo.borrow_mut().insert(element, first);
        first
    }

    fn compute(&self, element: Id) -> First {
        match self.kind(element) {
            Kind::Terminal(Some(c)) => self.atom(First::consuming(Chars::of(*c))),
            Kind::Terminal(None) => First::EPSILON,
            Kind::Ref { namespace, name } => self.reference(*namespace, name),
            Kind::Group(body) => self.body(*body),
            Kind::Optional(body) | Kind::Repeat(body) => self.body(*body).or_empty(),
            Kind::OneOrMore(inner) => self.element(*inner),
            Kind::Bounded { inner, min } => {
                let first = self.element(*inner);
                if *min == 0 {
                    first.or_empty()
                } else {
                    first
                }
            }
            Kind::Separated { item, .. } => self.element(*item),
            Kind::Blocked(_) | Kind::Other => First::UNKNOWN,
        }
    }

    /// 消費せずに自分をもう一度呼べる規則があるか。
    fn left_recursive(&self) -> bool {
        let calls: Vec<Vec<usize>> = self
            .roots
            .iter()
            .map(|&body| {
                let mut out = Vec::new();
                self.left_body(body, &mut out);
                out
            })
            .collect();
        // 0 = 未訪問、1 = stack 上、2 = 済み。
        let mut state = vec![0u8; calls.len()];
        for start in 0..calls.len() {
            if state[start] != 0 {
                continue;
            }
            let mut stack = vec![(start, 0usize)];
            state[start] = 1;
            while let Some(&mut (rule, ref mut next)) = stack.last_mut() {
                if let Some(&callee) = calls[rule].get(*next) {
                    *next += 1;
                    match state[callee] {
                        0 => {
                            state[callee] = 1;
                            stack.push((callee, 0));
                        }
                        1 => return true,
                        _ => {}
                    }
                } else {
                    state[rule] = 2;
                    stack.pop();
                }
            }
        }
        false
    }

    fn left_body(&self, body: Id, out: &mut Vec<usize>) {
        for &seq in self.seqs(body) {
            for &element in self.elems(seq) {
                self.left_element(element, out);
                let first = self.element(element);
                if !first.unknown && !first.nullable {
                    break;
                }
            }
        }
    }

    fn left_element(&self, element: Id, out: &mut Vec<usize>) {
        match self.kind(element) {
            Kind::Ref {
                namespace: false,
                name,
            } => {
                if let Some(rule) = self.rule_of(name) {
                    out.push(rule);
                }
            }
            Kind::Group(body) | Kind::Optional(body) | Kind::Repeat(body) => {
                self.left_body(*body, out)
            }
            Kind::Blocked(bodies) => {
                for &body in bodies {
                    self.left_body(body, out);
                }
            }
            Kind::OneOrMore(inner) | Kind::Bounded { inner, .. } => self.left_element(*inner, out),
            Kind::Separated { item, separator } => {
                self.left_element(*item, out);
                let first = self.element(*item);
                if first.unknown || first.nullable {
                    self.left_element(*separator, out);
                }
            }
            _ => {}
        }
    }

    fn reach(&mut self, root: usize) {
        let mut work = vec![root];
        self.reachable[root] = true;
        while let Some(rule) = work.pop() {
            let mut names = Vec::new();
            self.references(self.roots[rule], &mut names);
            for name in names {
                if let Some(callee) = self.rule_of(name) {
                    if !self.reachable[callee] {
                        self.reachable[callee] = true;
                        work.push(callee);
                    }
                }
            }
        }
    }

    fn references(&self, body: Id, out: &mut Vec<&'a str>) {
        for &seq in self.seqs(body) {
            for &element in self.elems(seq) {
                self.element_references(element, out);
            }
        }
    }

    fn element_references(&self, element: Id, out: &mut Vec<&'a str>) {
        match self.kind(element) {
            Kind::Ref {
                namespace: false,
                name,
            } => out.push(name),
            Kind::Group(body) | Kind::Optional(body) | Kind::Repeat(body) => {
                self.references(*body, out)
            }
            Kind::Blocked(bodies) => {
                for &body in bodies {
                    self.references(body, out);
                }
            }
            Kind::OneOrMore(inner) | Kind::Bounded { inner, .. } => {
                self.element_references(*inner, out)
            }
            Kind::Separated { item, separator } => {
                self.element_references(*item, out);
                self.element_references(*separator, out);
            }
            _ => {}
        }
    }

    /// root から届く規則の中の、名前空間の無い参照の位置。
    fn index_sites(&mut self) {
        let mut sites: HashMap<&'a str, Vec<Id>> = HashMap::new();
        for (id, node) in self.nodes.iter().enumerate() {
            let Node::Elem {
                kind:
                    Kind::Ref {
                        namespace: false,
                        name,
                    },
                ..
            } = node
            else {
                continue;
            };
            if self.reachable[self.rule_of_node(id)] {
                sites.entry(name).or_default().push(id);
            }
        }
        self.sites = sites;
    }

    /// 節点が属する規則（索引は規則ごとに連続している）。
    fn rule_of_node(&self, id: Id) -> usize {
        match self.roots.binary_search(&id) {
            Ok(rule) => rule,
            Err(next) => next - 1,
        }
    }

    /// `only` が選ぶ規則の候補（規則の順、その中は原文の順）。
    fn candidates(&self, only: &dyn Fn(usize) -> bool) -> Vec<Candidate> {
        let mut out = Vec::new();
        for node in &self.nodes {
            let Node::Body {
                seqs,
                rule,
                ordinal: Some(ordinal),
                blocked: false,
                ..
            } = node
            else {
                continue;
            };
            if !self.reachable[*rule] || self.opaque[*rule] || !only(*rule) {
                continue;
            }
            for (alternative, &seq) in seqs.iter().enumerate() {
                let elements = self.elems(seq);
                if elements.len() < 2 {
                    continue;
                }
                let first = self.element(elements[0]);
                if first.unknown || first.nullable {
                    continue;
                }
                let wraps: Vec<usize> = (1..elements.len())
                    .filter(|&k| self.wrap(elements[k]).is_some())
                    .collect();
                if wraps.is_empty() {
                    continue;
                }
                if !self.safe(seq, first.chars) {
                    continue;
                }
                let Node::Seq { span, .. } = &self.nodes[seq] else {
                    unreachable!("sequence node")
                };
                out.push(Candidate {
                    rule: *rule,
                    ordinal: *ordinal,
                    alternative,
                    span: *span,
                    first: self.span(elements[0]),
                    names: wraps
                        .iter()
                        .map(|&k| {
                            (
                                self.wrap(elements[k]).unwrap().to_owned(),
                                self.span(elements[k]),
                            )
                        })
                        .collect(),
                    wraps,
                });
            }
        }
        out
    }

    fn wrap(&self, element: Id) -> Option<&str> {
        match &self.nodes[element] {
            Node::Elem { wrap, .. } => wrap.as_deref(),
            _ => None,
        }
    }

    fn span(&self, element: Id) -> Span {
        match &self.nodes[element] {
            Node::Elem { span, .. } => *span,
            _ => unreachable!("element node"),
        }
    }

    /// 選択肢 `seq` が `chars` のどれかがある位置で通常失敗したら、root の全入力解析が必ず失敗するか。
    fn safe(&self, seq: Id, chars: Chars) -> bool {
        let mut seen = HashSet::new();
        let mut work = vec![(false, seq, chars)];
        while let Some(state) = work.pop() {
            if !seen.insert(state) {
                continue;
            }
            if seen.len() > STATE_BUDGET || !self.step(state, &mut work) {
                return false;
            }
        }
        true
    }

    /// 遷移 1 回。`next == false`: 節点がその先頭で、`chars` のどれかを前に通常失敗した。
    /// `next == true`: 節点が成功し、次の符号位置が `chars` のどれか。
    fn step(
        &self,
        (next, node, chars): (bool, Id, Chars),
        work: &mut Vec<(bool, Id, Chars)>,
    ) -> bool {
        match &self.nodes[node] {
            Node::Body { parent, .. } => match *parent {
                BodyParent::Rule(rule) => {
                    if self.opaque[rule] {
                        return false;
                    }
                    let name = self.grammar.rules[rule].name.as_str();
                    for &site in self.sites.get(name).map(Vec::as_slice).unwrap_or_default() {
                        work.push((next, site, chars));
                    }
                    true
                }
                BodyParent::Elem(element) => {
                    match self.kind(element) {
                        Kind::Group(_) => work.push((next, element, chars)),
                        Kind::Optional(_) => work.push((true, element, chars)),
                        Kind::Repeat(_) => {
                            if next && !self.body(node).excludes(chars) {
                                return false;
                            }
                            work.push((true, element, chars));
                        }
                        _ => return false,
                    }
                    true
                }
            },
            Node::Seq { body, index, .. } => {
                if !next {
                    for &later in &self.seqs(*body)[index + 1..] {
                        if !self.elements(self.elems(later)).excludes(chars) {
                            return false;
                        }
                    }
                }
                work.push((next, *body, chars));
                true
            }
            Node::Elem { parent, .. } => match *parent {
                ElemParent::Pending => false,
                ElemParent::Seq(seq, k) => {
                    let elements = self.elems(seq);
                    if !next {
                        let prefix = self.elements(&elements[..k]);
                        if prefix.unknown {
                            return false;
                        }
                        work.push((false, seq, prefix.before(chars)));
                        return true;
                    }
                    if k + 1 < elements.len() {
                        let prefix = self.elements(&elements[..=k]);
                        if prefix.unknown {
                            return false;
                        }
                        let mut nullable = true;
                        for &later in &elements[k + 1..] {
                            let first = self.element(later);
                            if first.unknown || first.chars.meets(chars) {
                                return false;
                            }
                            if !first.nullable {
                                nullable = false;
                                break;
                            }
                        }
                        work.push((false, seq, prefix.before(chars)));
                        if !nullable {
                            return true;
                        }
                    }
                    work.push((true, seq, chars));
                    true
                }
                ElemParent::Elem(owner, slot) => match self.kind(owner) {
                    Kind::OneOrMore(inner) => self.repeat(next, owner, *inner, 1, chars, work),
                    Kind::Bounded { inner, min } => {
                        self.repeat(next, owner, *inner, *min, chars, work)
                    }
                    Kind::Separated { item, separator } => {
                        let item = *item;
                        let separator = self.element(*separator);
                        match (next, slot) {
                            (false, 0) => {
                                if separator.unknown {
                                    return false;
                                }
                                work.push((false, owner, chars));
                                work.push((true, owner, separator.before(chars)));
                            }
                            (false, _) => work.push((true, owner, chars)),
                            (true, 0) => {
                                if !separator.excludes(chars) {
                                    return false;
                                }
                                work.push((true, owner, chars));
                            }
                            (true, _) => {
                                if !self.element(item).excludes(chars) || separator.unknown {
                                    return false;
                                }
                                work.push((true, owner, separator.before(chars)));
                            }
                        }
                        true
                    }
                    _ => false,
                },
            },
        }
    }

    fn repeat(
        &self,
        next: bool,
        owner: Id,
        inner: Id,
        min: u64,
        chars: Chars,
        work: &mut Vec<(bool, Id, Chars)>,
    ) -> bool {
        let first = self.element(inner);
        if first.unknown || next && !first.excludes(chars) {
            return false;
        }
        work.push((true, owner, chars));
        // 項目が下限に届かなければ反復全体が失敗する。失敗した項目の後（`!next`）は下限未満の
        // どの数もあり得て、成功した項目の後は 1 以上。
        let below_min = if next { min >= 2 } else { min >= 1 };
        if below_min {
            work.push((false, owner, first.chars.union(chars)));
        }
        true
    }
}

fn sequence(firsts: impl Iterator<Item = First>) -> First {
    let mut acc = First::EPSILON;
    for first in firsts {
        if !acc.nullable {
            break;
        }
        if first.unknown {
            return First::UNKNOWN;
        }
        acc = First {
            chars: acc.chars.union(first.chars),
            nullable: first.nullable,
            unknown: false,
        };
    }
    acc
}

fn atom_span(atom: &Atom) -> Span {
    match atom {
        Atom::Group { span, .. }
        | Atom::Optional { span, .. }
        | Atom::Repeat { span, .. }
        | Atom::Error { span, .. }
        | Atom::Literal { span, .. }
        | Atom::Ref { span, .. }
        | Atom::Instantiate { span, .. }
        | Atom::Builtin { span, .. } => *span,
    }
}
