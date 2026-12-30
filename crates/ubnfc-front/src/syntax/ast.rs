//! 名前解決・意味解析前の構文木。すべての範囲は元ソースの byte offset。

use serde::Serialize;

/// 半開区間 `[start, end)`。空の構文は `start == end`。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UbnfFile {
    pub grammars: Vec<GrammarDecl>,
    pub span: Span,
}

/// 設計文書でいう GrammarAst はファイル全体の構文木。
pub type GrammarAst = UbnfFile;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrammarDecl {
    pub name: String,
    pub imports: Vec<ImportDecl>,
    pub settings: Vec<GlobalSetting>,
    pub tokens: Vec<TokenDecl>,
    /// パラメータ化ルール（D-043）。`desugar` が展開して**空にする**ので、
    /// resolve 以降は常に空である。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<TemplateDecl>,
    pub rules: Vec<RuleDecl>,
    pub span: Span,
}

/// `Name<P1, P2> ::= body ;`。規則ではなく**規則本体の雛形**であり、
/// 展開後は何も残らない（新しい規則も新しい名前も作らない）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TemplateDecl {
    /// 雛形に注釈は置けない（`desugar` が `E-TEMPLATE-ANNOTATION` で拒否する）。
    pub annotations: Vec<Annotation>,
    pub name: String,
    pub params: Vec<String>,
    /// Classic の綴り `Name(p, =q) ::=`（unlaxer-parser #701 / #704）で書いた雛形か。
    /// `<...>` の雛形（D-043）は `false`。Classic の検査（`E-PARAM-*`）はこちらだけに当てる。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub classic: bool,
    /// 値渡しの引数（`=q`）の印。`params` と同じ長さ。`<...>` の雛形では常に全部 `false`。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub by_value: Vec<bool>,
    pub body: RuleBody,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportDecl {
    pub alias: String,
    pub path: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum GlobalSetting {
    String {
        key: String,
        value: String,
        span: Span,
    },
    Block {
        key: String,
        entries: Vec<KeyValuePair>,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyValuePair {
    pub key: String,
    pub value: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TokenDecl {
    pub name: String,
    pub value: TokenValue,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum TokenValue {
    Declarative {
        expression: crate::declarative::LexicalExpression,
        span: Span,
    },
    Until {
        terminator: String,
        span: Span,
    },
    Negation {
        chars: String,
        /// 引用符の内側の原文。v2 の `\uXXXX` / `\u{X…}` 展開（D-063）は
        /// `chars` ではなくこちらを走査する（`\\u0041` と `\u0041` は `chars` では
        /// 区別できないため。`crate::escape`）。
        chars_raw: String,
        span: Span,
    },
    Lookahead {
        pattern: String,
        span: Span,
    },
    NegativeLookahead {
        pattern: String,
        span: Span,
    },
    /// 境界の文字数・順序の検証は意味解析の責務。
    CharRange {
        min: String,
        max: String,
        /// 引用符の内側の原文（D-063、`crate::escape`）。
        min_raw: String,
        /// 引用符の内側の原文（D-063、`crate::escape`）。
        max_raw: String,
        span: Span,
    },
    CaseInsensitive {
        word: String,
        span: Span,
    },
    Regex {
        pattern: String,
        span: Span,
    },
    Any {
        span: Span,
    },
    Eof {
        span: Span,
    },
    Empty {
        span: Span,
    },
    /// v1 の綴り: host 言語のクラス名（FQN または既知パッケージの単純名）。
    ClassRef {
        dotted: String,
        span: Span,
    },
    /// 言語中立な組込み語彙（`token NUMBER = NUMBER`）。名前は
    /// [`crate::vocabulary::BUILTIN_VOCABULARY`] の中立名（D-041）。
    Builtin {
        name: String,
        span: Span,
    },
    /// Classic の版付き token adapter（`ADAPTER('tinyexpression.string', version=1)`）。
    Adapter {
        id: String,
        version: u64,
        span: Span,
    },
    /// host 実装の明示宣言（`token CODE = extern 'CodeStartParser'`）。
    /// 名前は scanner registry が解決する ID で、FQN でなくてよい（D-041）。
    Extern {
        name: String,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleDecl {
    pub annotations: Vec<Annotation>,
    pub name: String,
    pub body: RuleBody,
    pub span: Span,
}

/// `@backref` を意味ごとに割った v2 の綴り（D-046）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum BackrefMode {
    /// `@symbolRef(name=X)`: scope store の検索。未定義は WARNING。
    Symbol,
    /// `@sameText(name=X)`: 同一 rule 内のテキスト一致。不一致は ERROR。
    SameText,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Annotation {
    Root {
        span: Span,
    },
    Mapping {
        class_name: String,
        params: Vec<String>,
        span: Span,
    },
    Eval {
        entries: Vec<KeyValuePair>,
        span: Span,
    },
    Whitespace {
        style: Option<String>,
        span: Span,
    },
    Interleave {
        profile: String,
        span: Span,
    },
    Backref {
        name: String,
        /// v2 の明示綴り。`None` は旧 `@backref`（文法中に `@scopeTree` があるかで意味が決まる）。
        mode: Option<BackrefMode>,
        span: Span,
    },
    ScopeTree {
        mode: String,
        span: Span,
    },
    Declares {
        symbol: String,
        description: Option<String>,
        span: Span,
    },
    Catalog {
        context: String,
        span: Span,
    },
    LeftAssoc {
        span: Span,
    },
    RightAssoc {
        span: Span,
    },
    LongestChoice {
        span: Span,
    },
    PredictiveChoice {
        span: Span,
    },
    /// `@uniqueLongestChoice`。全候補を同じ位置から試し、唯一の非空最長だけを選ぶ（D-129）。
    UniqueLongestChoice {
        span: Span,
    },
    Precedence {
        level: u64,
        span: Span,
    },
    Doc {
        text: String,
        span: Span,
    },
    /// 構文上は mode と sync のどちらか一方だけが Some。
    Recovery {
        mode: Option<String>,
        sync: Option<String>,
        span: Span,
    },
    Skip {
        span: Span,
    },
    CommonField {
        fields: Vec<String>,
        span: Span,
    },
    Enum {
        span: Span,
    },
    Simple {
        name: String,
        span: Span,
    },
    /// `@namePredicate(snapshot='id', version='v', name='capture', kind='type')`（#180）。
    /// 引数はこの順序の single-quoted 値。意味の検査は lower 後（`names::validate`）。
    NamePredicate {
        snapshot: String,
        version: String,
        name: String,
        kind: String,
        span: Span,
    },
    /// `@predicate('name')`（#179）。名前は host が登録する純粋な述語。綴りの検査は
    /// `predicates::validate_syntax`。
    Predicate {
        name: String,
        span: Span,
    },
    /// `@lexicalContext(tokens=[...], literals=[...])`（#178）。規則の実行中だけ有効な terminal の
    /// 集合（goal）。検査は `lexical_contexts`。
    LexicalContext {
        tokens: Vec<String>,
        literals: Vec<String>,
        span: Span,
    },
}

/// Choice と Sequence 自体にも span を付けるため名前付きフィールドを使う。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum RuleBody {
    Choice {
        alternatives: Vec<Sequence>,
        span: Span,
    },
}

impl RuleBody {
    pub fn alternatives(&self) -> &[Sequence] {
        let Self::Choice { alternatives, .. } = self;
        alternatives
    }

    pub fn span(&self) -> Span {
        let Self::Choice { span, .. } = self;
        *span
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sequence {
    /// UBNF v2 の候補先頭注釈（`@leftAssoc` / `@rightAssoc`）。v1 では常に空。
    /// 候補の結合性は左再帰ルールの脱糖だけが読む（`desugar`）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<Annotation>,
    pub elements: Vec<Element>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Element {
    pub typeof_constraint: Option<String>,
    pub atom: Atom,
    pub quantifier: Option<Quantifier>,
    /// 自己記述文法は `A+{2,3}` も許す。両方ある場合、quantifier に
    /// 外側の Bounded、このフィールドに先行する Plus/Question/Star を保持する。
    /// 量化子が一つだけなら quantifier に格納し、ここは None。
    pub postfix_quantifier: Option<Quantifier>,
    pub separator: Option<Atom>,
    pub capture: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Quantifier {
    Plus {
        span: Span,
    },
    Question {
        span: Span,
    },
    Star {
        span: Span,
    },
    /// `{n}` は max=Some(n)、`{n,}` は max=None。
    Bounded {
        min: u64,
        max: Option<u64>,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Atom {
    Group {
        body: RuleBody,
        span: Span,
    },
    Optional {
        body: RuleBody,
        span: Span,
    },
    Repeat {
        body: RuleBody,
        span: Span,
    },
    Error {
        message: String,
        span: Span,
    },
    /// raw は引用符を含むソースそのもの、value はエスケープ解決済み。
    Literal {
        value: String,
        raw: String,
        span: Span,
    },
    Ref {
        namespace: Option<String>,
        name: String,
        span: Span,
    },
    /// `Name<A, B>`。`desugar::templates` が展開して消すので resolve 以降は現れない。
    /// Classic の呼び出し `Name(a, b)` もここに入る（`classic = true`）。
    Instantiate {
        name: String,
        args: Vec<Atom>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        classic: bool,
        span: Span,
    },
    /// Classic の規則中の関数形式（unlaxer-parser `docs/general-owned-capture-syntax.md`、
    /// `docs/cut-and-labeled-failures.md`）。名前と `(` が隣接するときだけこの形になる。
    /// 一般の owned capture（`CAPTURE` / `SAME_AS` / `CAPTURE_SCOPE`）は IR の `ownedCapture` /
    /// `replay` / `captureScope`、`COMMIT` / `LABEL` / `CATCH` は `commit` / `label` / `catch` に落とす
    /// （#165 / #168 / #169）。値渡し引数の展開（#167）も同じ `ownedCapture` / `replay` / `captureScope` になる。
    Builtin {
        call: BuiltinCall,
        span: Span,
    },
}

/// 規則の中の Classic の関数形式。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum BuiltinCall {
    /// `CAPTURE(name, body)`
    Capture { name: String, body: RuleBody },
    /// `SAME_AS(name)`
    SameAs { name: String },
    /// `CAPTURE_SCOPE(body)`
    CaptureScope { body: RuleBody },
    /// `COMMIT(body[, 'message'])`
    Commit {
        body: RuleBody,
        message: Option<String>,
    },
    /// `LABEL(label, body)`
    Label { label: String, body: RuleBody },
    /// `CATCH(body, alternative {, label})`。label の無い形は Classic の validator が拒否する。
    Catch {
        body: RuleBody,
        alternative: RuleBody,
        labels: Vec<String>,
    },
}

impl BuiltinCall {
    /// 綴り（`CAPTURE` など）。
    pub fn keyword(&self) -> &'static str {
        match self {
            Self::Capture { .. } => "CAPTURE",
            Self::SameAs { .. } => "SAME_AS",
            Self::CaptureScope { .. } => "CAPTURE_SCOPE",
            Self::Commit { .. } => "COMMIT",
            Self::Label { .. } => "LABEL",
            Self::Catch { .. } => "CATCH",
        }
    }

    /// 中に書いた規則本体（走査用）。
    pub fn bodies(&self) -> Vec<&RuleBody> {
        match self {
            Self::Capture { body, .. }
            | Self::CaptureScope { body }
            | Self::Commit { body, .. }
            | Self::Label { body, .. } => vec![body],
            Self::Catch {
                body, alternative, ..
            } => vec![body, alternative],
            Self::SameAs { .. } => vec![],
        }
    }

    pub fn bodies_mut(&mut self) -> Vec<&mut RuleBody> {
        match self {
            Self::Capture { body, .. }
            | Self::CaptureScope { body }
            | Self::Commit { body, .. }
            | Self::Label { body, .. } => vec![body],
            Self::Catch {
                body, alternative, ..
            } => vec![body, alternative],
            Self::SameAs { .. } => vec![],
        }
    }
}

// enum の利用側でも共通の範囲取得を行えるようにする。
macro_rules! impl_span {
    ($name:ident: $($variant:ident),+ $(,)?) => {
        impl $name {
            pub fn span(&self) -> Span {
                match self {
                    $(Self::$variant { span, .. })|+ => *span,
                }
            }
        }
    };
}

impl_span!(GlobalSetting: String, Block);
impl_span!(TokenValue: Declarative, Until, Negation, Lookahead, NegativeLookahead, CharRange,
    CaseInsensitive, Regex, Any, Eof, Empty, ClassRef, Builtin, Extern, Adapter);
impl_span!(Annotation: Root, Mapping, Eval, Whitespace, Interleave, Backref, ScopeTree,
    Declares, Catalog, LeftAssoc, RightAssoc, LongestChoice, PredictiveChoice, UniqueLongestChoice,
    Precedence, Doc, Recovery, Skip, CommonField, Enum, NamePredicate, Predicate, Simple, LexicalContext);
impl_span!(Quantifier: Plus, Question, Star, Bounded);
impl_span!(Atom: Group, Optional, Repeat, Error, Literal, Ref, Instantiate, Builtin);
