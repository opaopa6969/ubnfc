use super::api::*;
use super::ast::tree::AstTree;
use super::rt::{
    diag::{Diag, Diagnostics, DisplayDiagnostics, DisplaySnapshot},
    input::Input,
    lexcache::{LexCache, SkipCache},
    memo::{Key, Memo, PreparedKey},
    scope::{Checkpoint, ScopeStore},
};

// issue #35 / D-070: ネイティブスタック番兵と、それに当たったときのエスカレーション先
// thread のサイズをここへ集める。Rust cannot recover from native stack overflow, so a
// proactive check must fire before the real stack is exhausted — but the check cannot
// know the calling thread's actual stack size. 既定呼出し（呼出し元 thread で直接走る）は
// 保守的な小さい値のままにし（呼出し元が明示的に小さい stack で呼んでも安全）、
// `max_depth` にまだ達していないのに番兵へ当たったときだけ、`max_depth` から見積もった
// 十分な stack を持つ専用 thread へ 1 度だけエスカレーションする（`parse_with_options` /
// `parse_entry_with_options` 側。外部 `TokenScanner` を受け取る `parse_with_scanner` は
// 任意の状態を持つ scanner を thread 境界へ渡せないので対象外 — 既知の制約として
// docs/reports/2026-09-24-runtime-limits.md に記録）。
//
// 実測（同報告）: JSON 入れ子（typed AST）は深さ単位（`enter_rule` 呼出し）あたり約 568 byte、
// P4 の括弧入れ子は約 620–750 byte。3 倍前後の安全率を見て 1 深さ単位 2048 byte とする。
/// 既定呼出し（呼出し元 thread）の番兵。旧来の固定値のまま（呼出し元が 1 MiB 未満の
/// 明示的に小さい stack で呼んでも安全）。
pub(crate) const NATIVE_STACK_SENTINEL_BYTES: usize = 256 * 1024;
/// エスカレーション先 thread が使ってよい native stack の目安（byte）。
pub(crate) fn escalated_stack_budget(max_depth: usize) -> usize {
    const BYTES_PER_DEPTH: usize = 2048;
    max_depth.saturating_mul(BYTES_PER_DEPTH)
}
/// エスカレーション先 thread に実際に確保する stack size。番兵の閾値より確実に大きくし
/// （番兵が実枯渇より先に必ず発火するように）、下限 8 MiB・上限 512 MiB に丸める。
pub(crate) fn escalated_thread_stack_bytes(max_depth: usize) -> usize {
    escalated_stack_budget(max_depth)
        .saturating_add(2 * 1024 * 1024)
        .clamp(8 * 1024 * 1024, 512 * 1024 * 1024)
}

// issue #35 / D-071: 既定の `arena_entries`（2,000,000）は 1 MB の入力を typed AST 付きで
// 解析すると足りない（実測 4.29 entries/byte、docs/reports/2026-09-24-runtime-limits.md）。
// 明示的に小さい値を設定したテスト・呼出し（`resource_limits_fail_without_partial_success` 等）
// を壊さないよう、既定値と厳密に一致するときだけ入力長に比例して引き上げる。
/// 実測の最大（Operators-512 の 9.00 entries/byte）に約 1.8 倍の安全率を見た値。
const ARENA_ENTRIES_PER_BYTE: usize = 16;
/// 既定スケーリングの上限（約 2,000,000 byte 入力相当）。それを超える入力は
/// `arena_entries` を明示するか、`ResourceLimits::default()` 以外の値を選ぶ。
const ARENA_ENTRIES_CEILING: usize = 32_000_000;
pub(crate) fn scaled_default_arena_entries(input_bytes: usize) -> usize {
    DEFAULT_ARENA_ENTRIES
        .max(input_bytes.saturating_mul(ARENA_ENTRIES_PER_BYTE))
        .min(ARENA_ENTRIES_CEILING)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EventId(pub usize);
#[derive(Clone, Copy, Debug)]
pub(crate) enum Event {
    Empty,
    /// 回復した領域。残りの観測（規則・mode・同期範囲・診断・公開候補）は
    /// `Session::recovery_events[detail]` にある（event arena の要素を小さく保つため）。
    Recovery {
        span: Span,
        detail: u32,
    },
    Join(EventId, EventId),
    Values {
        span: Span,
        child: EventId,
        wrap: bool,
        /// D-078: 意味値を持つ選択の text だけの候補。一致範囲の字句（空でも）を 1 つの値にする。
        text: bool,
    },
    Capture {
        token_extent: bool,
        site: usize,
        span: Span,
        child: EventId,
    },
    Rule {
        rule: usize,
        span: Span,
        child: EventId,
        /// この rule の直下 capture が `caps_flat` のどこにあるか（開始, 個数）。
        /// 出現収集が書き、AST 構築が読む。event を読むときに同じ cache line に載るので、
        /// event id で索く別表（x64 で 640 KB の疎な書き込み）を持たない。
        caps: (u32, u32),
    },
    Token {
        text_span: Option<Span>,
        content_span: Option<Span>,
        expr: usize,
        rule: usize,
        span: Span,
    },
    /// `@nestedCaptures` の境界（#172）。kind は `tree::CELL_*`、span は消費した byte 範囲。
    Nest {
        kind: u8,
        span: Span,
        child: EventId,
    },
    /// 原文でない値を返した ADAPTER の token（#164）。`span` は消費した入力、`logical` は値の
    /// 論理範囲（生成は入口の幅 0）。text は `Session::sources[text]`。入力 span と混同しない。
    Source {
        span: Span,
        logical: Span,
        text: u32,
        generated: bool,
    },
}
/// mixed の葉（#173）を表す `nested_value` の葉の種類。
pub(crate) const LEAF_MIXED: u8 = 255;
/// mixed の選択の候補の印の kind の始まり（`MIXED_MARK + tree::LEAF_*`）。
pub(crate) const MIXED_MARK: u8 = 3;
/// nested の `@typeof`（#174）が比べる capture の値の形（`typeof_key` の `shape`）。
pub(crate) const TYPEOF_TEXT: u8 = 0;
pub(crate) const TYPEOF_INTEGER: u8 = 1;
pub(crate) const TYPEOF_OPTIONAL: u8 = 2;
pub(crate) const TYPEOF_LIST: u8 = 3;
pub(crate) const TYPEOF_NODE: u8 = 4;
pub(crate) const TYPEOF_MIXED: u8 = 5;
/// 回復 event の本体（`Event::Recovery::detail` が索く）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct RecoveryEvent {
    rule: usize,
    mode: &'static str,
    sync_span: Option<Span>,
    diag: Diag,
    /// `Session::recovery_hints` の添字。回復した規則の frame に属する公開候補
    /// （D-027 の表示語彙）を回復時に取っておく（診断は後段の走査で組み立てる）。
    hints: u32,
}
/// event arena の 1 要素（D-077、32 byte。`Event` のままだと 88 byte で、JSON 1 MB の
/// typed AST では 156 万 event × 88 byte の arena とその伸長が確保の 7 割を占めていた）。
/// 位置・event id・site / expr の番号は u32 に収まる（入力は `u32::MAX` byte 以下、arena は
/// `u32::MAX` 要素以下で打ち切る）。Recovery の本体は別表（`RecoveryEvent`）。
/// 読むときは `Session::ev` で `Event` に戻す（値の複製。書き換えは `set_ev`）。
/// `unpack` の結果は scalar だけなので、`match self.ev(id)` は memory へ実体化されない。
#[derive(Clone, Copy, Debug)]
pub(crate) struct PackedEvent {
    tag: u8,
    flags: u8,
    /// Token の規則（`u16::MAX` は無し）。
    rule: u16,
    w: [u32; 7],
}
const EV_EMPTY: u8 = 0;
const EV_RECOVERY: u8 = 1;
const EV_JOIN: u8 = 2;
const EV_VALUES: u8 = 3;
const EV_CAPTURE: u8 = 4;
const EV_RULE: u8 = 5;
const EV_TOKEN: u8 = 6;
const EV_SOURCE: u8 = 7;
const EV_NEST: u8 = 8;
const NO_RULE: u16 = u16::MAX;
#[inline(always)]
fn w32(value: usize) -> u32 {
    debug_assert!(value <= u32::MAX as usize);
    value as u32
}
#[inline(always)]
fn wide(value: u32) -> usize {
    if value == u32::MAX {
        usize::MAX
    } else {
        value as usize
    }
}
impl PackedEvent {
    const EMPTY: Self = Self {
        tag: EV_EMPTY,
        flags: 0,
        rule: 0,
        w: [0; 7],
    };
    #[inline(always)]
    fn pack(event: Event) -> Self {
        let mut p = Self::EMPTY;
        match event {
            Event::Empty => {}
            Event::Recovery { span, detail } => {
                p.tag = EV_RECOVERY;
                p.w[0] = w32(span[0]);
                p.w[1] = w32(span[1]);
                p.w[2] = detail;
            }
            Event::Join(a, b) => {
                p.tag = EV_JOIN;
                p.w[0] = w32(a.0);
                p.w[1] = w32(b.0);
            }
            Event::Values {
                span,
                child,
                wrap,
                text,
            } => {
                p.tag = EV_VALUES;
                p.flags = wrap as u8 | (text as u8) << 1;
                p.w[..3].copy_from_slice(&[w32(span[0]), w32(span[1]), w32(child.0)]);
            }
            Event::Nest { kind, span, child } => {
                p.tag = EV_NEST;
                p.flags = kind;
                p.w[..3].copy_from_slice(&[w32(span[0]), w32(span[1]), w32(child.0)]);
            }
            Event::Capture {
                token_extent,
                site,
                span,
                child,
            } => {
                p.tag = EV_CAPTURE;
                p.flags = token_extent as u8;
                p.w[..4].copy_from_slice(&[w32(site), w32(span[0]), w32(span[1]), w32(child.0)]);
            }
            Event::Rule {
                rule,
                span,
                child,
                caps,
            } => {
                p.tag = EV_RULE;
                p.w[..6].copy_from_slice(&[
                    w32(rule),
                    w32(span[0]),
                    w32(span[1]),
                    w32(child.0),
                    caps.0,
                    caps.1,
                ]);
            }
            Event::Token {
                text_span,
                content_span,
                expr,
                rule,
                span,
            } => {
                p.tag = EV_TOKEN;
                p.rule = if rule == usize::MAX {
                    NO_RULE
                } else {
                    debug_assert!(rule < NO_RULE as usize);
                    rule as u16
                };
                p.w[0] = w32(span[0]);
                p.w[1] = w32(span[1]);
                if let Some(t) = text_span {
                    p.flags |= 1;
                    p.w[2] = w32(t[0]);
                    p.w[3] = w32(t[1]);
                }
                if let Some(c) = content_span {
                    p.flags |= 2;
                    p.w[4] = w32(c[0]);
                    p.w[5] = w32(c[1]);
                }
                p.w[6] = if expr == usize::MAX {
                    u32::MAX
                } else {
                    w32(expr)
                };
            }
            Event::Source {
                span,
                logical,
                text,
                generated,
            } => {
                p.tag = EV_SOURCE;
                p.flags = generated as u8;
                p.w[..5].copy_from_slice(&[w32(span[0]), w32(span[1]), w32(logical[0]), w32(logical[1]), text]);
            }
        }
        p
    }
    #[inline(always)]
    fn span_at(&self, i: usize) -> Span {
        [self.w[i] as usize, self.w[i + 1] as usize]
    }
    #[inline(always)]
    fn token_rule(&self) -> usize {
        if self.rule == NO_RULE {
            usize::MAX
        } else {
            self.rule as usize
        }
    }
    #[inline(always)]
    fn unpack(self) -> Event {
        let w = self.w;
        match self.tag {
            EV_JOIN => Event::Join(EventId(w[0] as usize), EventId(w[1] as usize)),
            EV_VALUES => Event::Values {
                span: self.span_at(0),
                child: EventId(w[2] as usize),
                wrap: self.flags & 1 != 0,
                text: self.flags & 2 != 0,
            },
            EV_NEST => Event::Nest {
                kind: self.flags,
                span: self.span_at(0),
                child: EventId(w[2] as usize),
            },
            EV_CAPTURE => Event::Capture {
                token_extent: self.flags != 0,
                site: w[0] as usize,
                span: self.span_at(1),
                child: EventId(w[3] as usize),
            },
            EV_RULE => Event::Rule {
                rule: w[0] as usize,
                span: self.span_at(1),
                child: EventId(w[3] as usize),
                caps: (w[4], w[5]),
            },
            EV_TOKEN => Event::Token {
                text_span: (self.flags & 1 != 0).then(|| self.span_at(2)),
                content_span: (self.flags & 2 != 0).then(|| self.span_at(4)),
                expr: wide(w[6]),
                rule: self.token_rule(),
                span: self.span_at(0),
            },
            EV_SOURCE => Event::Source {
                span: self.span_at(0),
                logical: self.span_at(2),
                text: w[4],
                generated: self.flags != 0,
            },
            EV_RECOVERY => Event::Recovery {
                span: self.span_at(0),
                detail: w[2],
            },
            _ => Event::Empty,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    pub ok: bool,
    pub state: State,
    pub events: EventId,
    pub diag: Diag,
}
impl Step {
    pub fn yes(state: State) -> Self {
        Self {
            ok: true,
            state,
            events: EventId(0),
            diag: Diag::NONE,
        }
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Saved {
    consumed: u32,
    matched: u32,
    events: u32,
    diag: u32,
    diag_pos: u32,
    flags: u32,
    effects: [u32; 2],
    display: DisplaySnapshot,
}
impl Saved {
    fn new(step: Step, effects: Span, display: DisplaySnapshot) -> Self {
        Self {
            display,
            consumed: u32::try_from(step.state.consumed).expect("cursor"),
            matched: u32::try_from(step.state.matched).expect("cursor"),
            events: u32::try_from(step.events.0).expect("arena"),
            diag: step.diag.id,
            diag_pos: step.diag.pos,
            flags: step.ok as u32
                | ((step.state.invert as u32) << 1)
                | ((step.state.reset as u32) << 2),
            effects: effects.map(|p| u32::try_from(p).expect("effects")),
        }
    }
    fn step(self) -> Step {
        Step {
            ok: self.flags & 1 != 0,
            state: State {
                consumed: self.consumed as usize,
                matched: self.matched as usize,
                invert: self.flags & 2 != 0,
                reset: self.flags & 4 != 0,
            },
            events: EventId(self.events as usize),
            diag: Diag {
                id: self.diag,
                pos: self.diag_pos,
            },
        }
    }
}
/// capture の出現（site, span, 子 event）。
pub(crate) type Cap = (usize, Span, EventId);
#[derive(Clone, Copy)]
pub(crate) struct Mark {
    scope: Checkpoint,
    effects: usize,
    owned: usize,
}
// 効果は Rc で共有する。memo の save / replay は参照を複製するだけで文字列を複製しない
// （scope 側の Decl / Reference は結果 API なので所有する）。
struct MappingFailure {
    message: String,
    // 内側の構築規則が持つ byte 区間。公開診断にする段階で code point に変換する。
    span: Option<Span>,
}

type MappingResult<T> = Result<T, Box<MappingFailure>>;

fn mapping_failure(message: impl Into<String>) -> Box<MappingFailure> {
    Box::new(MappingFailure {
        message: message.into(),
        span: None,
    })
}

#[derive(Clone)]
struct Effect {
    value: std::rc::Rc<ScanEffect>,
    mode: &'static str,
    offset_cp: usize,
    length_cp: usize,
    /// D-029: enter / leave が属する規則名。declare / use は効果自身が名前を持つ。
    name: Option<&'static str>,
}
/// parse をまたいで再利用する大きな buffer（`ParseOptions::reuse_buffers`）。
/// 内容は parse ごとに捨て、確保だけを thread ごとに 1 組保持する。大きな入力を扱った後は
/// `POOL_RETAIN_BYTES` を超える組を捨てて、常駐量を抑える。結果には影響しない。
pub(crate) struct Buffers {
    arena: Vec<PackedEvent>,
    diag: Diagnostics,
    display: DisplayDiagnostics,
    memo: Memo<Saved>,
    trivia_cache: Memo<(Step, DisplaySnapshot)>,
    lex: LexCache,
    trivia_skip: SkipCache,
    effects: Vec<Effect>,
    saved_effects: Vec<Effect>,
    stacks: Vec<Vec<(EventId, bool)>>,
    captures_pool: Vec<Vec<Cap>>,
    values_pool: Vec<Vec<u32>>,
    scope_pool: Vec<Vec<(usize, Span)>>,
    /// AST の構築先（D-077）。所有 `Ast` だけを返す parse では木を捨てずに再利用する。
    tree: AstTree,
    caps_flat: Vec<Cap>,
    caps_pending: Vec<Cap>,
}
const POOL_RETAIN_BYTES: usize = 64 << 20;
/// 位置ごとの字句 cache の上限（入力長に比例するため）。超える入力では cache を使わない。
const LEX_CACHE_MAX_BYTES: usize = 256 << 20;
thread_local! {
    static POOL: std::cell::RefCell<Option<Buffers>> = const { std::cell::RefCell::new(None) };
}
impl Buffers {
    fn bytes(&self) -> usize {
        self.arena.capacity() * std::mem::size_of::<PackedEvent>()
            + self.diag.capacity_bytes()
            + self.display.capacity_bytes()
            + self.memo.capacity_bytes()
            + self.trivia_cache.capacity_bytes()
            + self.lex.capacity_bytes()
            + self.trivia_skip.capacity_bytes()
            + (self.effects.capacity() + self.saved_effects.capacity())
                * std::mem::size_of::<Effect>()
            + (self.caps_flat.capacity() + self.caps_pending.capacity())
                * std::mem::size_of::<Cap>()
    }
}
/// 回復した規則の frame の公開候補（最遠位置 byte, label, 書ける終端）。
type RecoveryHint = (usize, Vec<&'static str>, Vec<&'static str>, Vec<&'static str>);
/// COMMIT / LABEL が通常失敗から変えた失敗（D-127）。失敗が伝播する間だけ session に載り、
/// 捕捉した構造（recovery・CATCH）が消す。offset は raise した演算子の開始 byte 位置。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Raised {
    pub label: bool,
    pub message: &'static str,
    pub offset: usize,
    /// 名前 snapshot の失敗（#180）の種類（`unresolved_name` など）。recovery は label と同じく通す。
    pub name: Option<&'static str>,
    /// 失敗の範囲の終わり（byte）。名前の失敗は trim 後の名前の範囲、ほかは `offset` と同じ。
    pub end: usize,
}
/// 生成 parser の session。`DIAG` は診断を記録するかの単相化 flag で、`ParseOptions::diagnostics`
/// と 1 対 1 に対応する（D-036）。`false` は fast mode で、主診断 DAG と公開 farthest の配管が
/// 機械語から消える。
pub(crate) struct Session<'a, const DIAG: bool> {
    pub token_stream_profile: bool,
    pub stream_profile: Option<usize>,
    pub stream_lexemes: std::collections::BTreeMap<usize, Vec<RawLexeme>>,
    pub stream_frontiers: std::collections::BTreeMap<usize, usize>,
    pub stream_cache: std::collections::BTreeMap<(usize, usize), Option<(usize, usize)>>,
    /// 有効な字句 goal（`@lexicalContext`、#178）。0 は goal なし。規則の出入りで切り替えて戻す。
    pub lexical_goal: usize,
    /// (goal, 位置) ごとに選ばれた (terminal, 終わり)。
    pub goal_cache: std::collections::BTreeMap<(usize, usize), Option<(usize, usize)>>,
    pub raised: Option<Raised>,
    /// 入口で検証した名前 snapshot（#180）。`NAME_REQUIREMENTS` と同じ順で、名前 → TYPE か。
    pub(crate) name_tables: Vec<std::collections::HashMap<String, bool>>,
    /// `@predicate` の規則本体の choice が選んだ先読み token の byte 長（#179、Classic の返却 token）。
    pub(crate) returned: Option<usize>,
    /// unique-longest の選択が同率・空一致で失敗したか（D-129）。最終診断の kind を決める。
    pub unique_failed: bool,
    /// 0 は空の束縛集合。各要素は直前の集合を指すので、分岐を定数時間で切り替えられる。
    pub owned: usize,
    /// owned capture の束縛（名前、入力 span、直前の束縛、投影・生成 source の text の番号）。
    owned_bindings: Vec<(&'static str, Span, usize, Option<u32>)>,
    pub text: &'a str,
    pub input: Input<'a>,
    pub options: ParseOptions,
    pub scanner: &'a mut dyn TokenScanner,
    pub arena: Vec<PackedEvent>,
    /// `Event::Recovery` の本体（`Event::Recovery::detail` が索く）。
    recovery_events: Vec<RecoveryEvent>,
    /// ADAPTER が返した投影・生成 text（`Event::Source::text` が索く、#164）。
    pub(crate) sources: Vec<String>,
    pub diag: Diagnostics,
    pub display: DisplayDiagnostics,
    pub memo: Memo<Saved>,
    pub scope: ScopeStore,
    pub trivia_cache: Memo<(Step, DisplaySnapshot)>,
    /// 位置ごとの字句 cache（統合 DFA の結果）。key は位置だけ（rt/lexcache.rs の健全性議論）。
    pub lex: LexCache,
    /// trivia policy ごとの「次の非 trivia 位置」（診断を記録しない読み飛ばし）。
    pub trivia_skip: SkipCache,
    /// cache を引くか（`ParseOptions::lexical_cache` と、文法に cache 対象があるか）。
    pub lex_enabled: bool,
    effects: Vec<Effect>,
    saved_effects: Vec<Effect>,
    pub statistics: Statistics,
    /// AST の構築先（D-077）。節点・Text はここへ積み、所有 `Ast` はここから写す。
    pub tree: AstTree,
    /// AST 構築の走査用 stack の再利用 pool（再帰するので複数）。
    stacks: Vec<Vec<(EventId, bool)>>,
    /// AST 構築の作業 Vec の再利用 pool（capture 出現、field 値、field 文字列）。
    captures_pool: Vec<Vec<Cap>>,
    values_pool: Vec<Vec<u32>>,
    scope_pool: Vec<Vec<(usize, Span)>>,
    /// 出現収集で組み立てる「rule ごとの直下 capture」の並び。どの区間がどの rule のものかは
    /// `Event::Rule::caps`（開始, 個数）が持つ。AST 構築はその区間を写すだけで木を再走査しない。
    caps_flat: Vec<Cap>,
    caps_pending: Vec<Cap>,
    pub depth: usize,
    stack_anchor: Option<usize>,
    depth_failure: Option<usize>,
    /// D-070: `depth_failure` が native stack 番兵（`native_stack_budget`）によるものか。
    /// true なら `options.max_depth` へはまだ達していない失敗で、大きい stack を持つ
    /// thread へのエスカレーションで通る可能性がある（`enter_rule` は論理上限に先に
    /// 当たっていれば `limit` を呼ぶ前に `depth_failure` を確定させるので、両方が
    /// 同時に true になることはない）。
    depth_failure_is_stack: bool,
    /// この session が使ってよい native stack の目安（byte）。既定呼出しは
    /// `NATIVE_STACK_SENTINEL_BYTES`、エスカレーション後の thread は
    /// `escalated_stack_budget(options.max_depth)`。
    native_stack_budget: usize,
    /// D-071: 実効の arena 上限（byte 単位の `arena_entries`）。既定値のときだけ
    /// `scaled_default_arena_entries` で入力長に応じて引き上げたもの。
    arena_limit: usize,
    pub resource_failure: Option<(usize, &'static str)>,
    effect_work: usize,
    effect_bytes: usize,
    mapping_depth: usize,
    /// #172: mapping で作った nested capture の根の cell（site, cell）。`capture_boundaries` に写す。
    pub(crate) nested_roots: Vec<(usize, u32)>,
    mapping_anchor: Option<usize>,
    /// #86: いま値を組み立てている意味値の領域（`Values{text:false}`）の入れ子の深さ。
    /// 写像される規則の本体に入るたびに 0 から数え直す。
    value_region: u32,
    /// 回復ごとの公開候補（最遠位置 byte, label, 書ける終端）。`Event::Recovery::hints` が索く。
    recovery_hints: Vec<Option<RecoveryHint>>,
    /// 終端の中を読んでいるか（D-171。その間は書ける終端を記録しない）。
    in_terminal: bool,
    /// 書ける終端を記録する解析で、否定先読みの中にいる深さ。中の終端は書けない側なので数えない。
    muted: usize,
    /// #269: 書ける終端を囲む capture の文脈（`\u{1}規則\u{1}capture`）。終端を頼んだ解析だけが積む。
    cursor_frames: Vec<&'static str>,
    /// #269: `frame` から呼び直された式が、もう一度積まずに本体へ進むための印。
    frame_entered: bool,
}
impl<'a, const DIAG: bool> Session<'a, DIAG> {
    // 診断の配管は `const DIAG` で単相化する（D-036）。fast mode（`ParseOptions::diagnostics ==
    // false`）は `Session::<false>` で走り、以下の wrapper が定数 false の分岐になるので、主診断
    // DAG（`Diagnostics`）と公開 farthest（`DisplayDiagnostics`）への呼出しが機械語から消える。
    // 実行時の `enabled` 検査だけでは、呼出し・引数の準備・`Step.diag` の合流が残っていた。
    // 診断モードは `Session::<true>` で従来どおり記録する。観測は両者で変わらない。
    #[inline(always)]
    pub fn diag_fail(&mut self, pos: usize, label: &'static str) -> Diag {
        if DIAG {
            self.diag.fail(pos, label)
        } else {
            Diag::NONE
        }
    }
    #[inline(always)]
    pub fn diag_join(&mut self, a: Diag, b: Diag) -> Diag {
        if DIAG {
            self.diag.join(a, b)
        } else {
            Diag::NONE
        }
    }
    #[inline(always)]
    pub fn diag_rule(&mut self, rule: usize, child: Diag) -> Diag {
        if DIAG {
            self.diag.rule(rule, child)
        } else {
            Diag::NONE
        }
    }
    /// 失敗した規則の開始位置 max(consumed, matched) を主診断の失敗位置にする（Classic #753、D-157）。
    /// 中の trivia や消費は、規則より前の先読みの到達を下げるので、規則の外でだけ分かる。
    /// 候補の label は足さない。token stream の字句解析では Classic と同じく消費位置のまま。
    #[inline(always)]
    pub fn diag_frame(&mut self, state: State, child: Diag) -> Diag {
        if DIAG
            && state.matched > state.consumed
            && !(self.token_stream_profile && self.options.lexing_mode.is_tokens())
        {
            self.diag.reach(state.matched, child)
        } else {
            child
        }
    }
    #[inline(always)]
    pub fn display_reach(&mut self, reached: usize) {
        if DIAG {
            self.display.reach(reached);
        }
    }
    #[inline(always)]
    pub fn display_failures(&mut self, pos: usize, labels: &'static [&'static str]) {
        if DIAG {
            self.display.failures(pos, labels);
        }
    }
    #[inline(always)]
    pub fn display_fail(&mut self, pos: usize, label: &'static str) {
        if DIAG {
            self.display.fail(pos, label);
        }
    }
    #[inline(always)]
    pub fn display_local_far(&self) -> Option<usize> {
        if DIAG {
            self.display.local_far()
        } else {
            None
        }
    }
    #[inline(always)]
    pub fn display_enter(&mut self, reached: usize) {
        if DIAG {
            self.display.enter(reached);
        }
    }
    #[inline(always)]
    pub fn display_leave(&mut self) {
        if DIAG {
            self.display.leave();
        }
    }
    /// D-171: 書ける終端を今の位置で記録するか。診断を記録しない解析では定数 false になる。
    #[inline(always)]
    pub fn wants_terminals(&self) -> bool {
        DIAG && self.options.expected_terminals && !self.in_terminal && self.muted == 0
    }
    /// D-171: 終端 `text` を読み、失敗したら、その終端の中で最も進んだ失敗位置に印を残す。
    /// 印は記録済みの失敗と同じ位置だけに置くので、最遠位置と表示の候補は変わらない。
    /// #269: `rule` は終端を書いた規則の文脈（`\u{1}規則`）、`own` は終端自身の capture の文脈（無ければ空）。
    /// 失敗したら、終端の印と同じ位置に、終端を囲む最も内側の capture（終端自身か `frame` で積んだもの）の
    /// 文脈の印も残す。
    #[inline(never)]
    pub fn terminal(
        &mut self,
        state: State,
        text: &'static str,
        rule: &'static str,
        own: &'static str,
        parse: fn(&mut Self, State) -> Step,
    ) -> Step {
        self.in_terminal = true;
        self.display.enter(state.consumed.max(state.matched));
        let out = parse(self, state);
        let far = self.display.local_far();
        self.display.leave();
        self.in_terminal = false;
        if let (false, false, Some(far)) = (out.ok, state.invert, far) {
            self.display.terminal(far, text);
            let context = if !own.is_empty() {
                own
            } else {
                self.cursor_frames.last().copied().unwrap_or(rule)
            };
            self.display.context(far, context);
        }
        out
    }
    /// #269: capture を持つ式が文脈を積むか。`frame` から呼び直された 1 回は偽を返して本体へ進ませる。
    #[inline(always)]
    pub fn frames(&mut self) -> bool {
        DIAG && self.options.expected_terminals && !std::mem::replace(&mut self.frame_entered, false)
    }
    /// #269: capture の文脈 `label`（`\u{1}規則\u{1}capture`）を積んで式 `parse` を解析する。
    #[inline(never)]
    pub fn frame(&mut self, state: State, label: &'static str, parse: fn(&mut Self, State) -> Step) -> Step {
        self.cursor_frames.push(label);
        self.frame_entered = true;
        let out = parse(self, state);
        self.frame_entered = false;
        self.cursor_frames.pop();
        out
    }
    #[inline(always)]
    pub fn display_enter_guard(&mut self, reached: usize) {
        if DIAG {
            self.muted += usize::from(self.options.expected_terminals);
            self.display.enter_guard(reached);
        }
    }
    #[inline(always)]
    pub fn display_leave_guard(&mut self) {
        if DIAG {
            self.muted -= usize::from(self.options.expected_terminals);
            self.display.leave_guard();
        }
    }
    #[inline(always)]
    pub fn display_discard(&mut self) {
        if DIAG {
            self.muted -= usize::from(self.options.expected_terminals);
            self.display.discard();
        }
    }
    #[inline(always)]
    pub fn display_snapshot(&mut self) -> DisplaySnapshot {
        if DIAG {
            self.display.snapshot()
        } else {
            DisplaySnapshot::default()
        }
    }
    #[inline(always)]
    pub fn display_merge(&mut self, snapshot: DisplaySnapshot) {
        if DIAG {
            self.display.merge(snapshot);
        }
    }

    pub fn new(
        text: &'a str,
        mut options: ParseOptions,
        scanner: &'a mut dyn TokenScanner,
        native_stack_budget: usize,
    ) -> Self {
        let rejected = text.len() > options.limits.input_bytes.min(u32::MAX as usize);
        if options.lexing_mode.is_tokens() {
            options.scan = false;
            options.ll1 = false;
        }
        if options.expected_terminals && DIAG {
            // 候補の失敗を静的に再生する経路は終端を呼ばないので、参照経路で走る（結果は同じ）。
            options.predict = false;
            options.factor = false;
        }
        let text = if rejected { "" } else { text };
        // D-071: 既定値のときだけ入力長に応じて引き上げる（明示的に設定した値はそのまま使う）。
        let arena_limit = if options.limits.arena_entries == DEFAULT_ARENA_ENTRIES {
            scaled_default_arena_entries(text.len())
        } else {
            options.limits.arena_entries
        };
        let arena_capacity = if options.wants_ast() || options.lexical || HAS_SCOPE || HAS_RECOVERY || HAS_SOURCES {
            // P4 実測 約 4.4 event / byte（小さい入力はこの見積りで倍々伸長を避ける）。
            // D-077: 大きい入力は 2 event / byte を下限に見積もる（JSON は D-072 後 1.56、
            // P4 3.8、Operators 9.0）。以前は 32,768 で打ち切って倍々で伸ばしていたので、
            // pool の無い最初の parse は JSON 1 MB で 210 万 event 分を 7 回確保し直していた。
            text.len()
                .saturating_mul(5)
                .min(32768)
                .max(text.len().saturating_mul(2))
                .min(arena_limit)
                .saturating_add(8)
        } else {
            1
        };
        // fast mode（`ParseOptions::diagnostics == false`）は主診断 DAG も公開 farthest も
        // 記録しない。arena は確保せず、予算（limit 0）も消費しない。
        // 単相化（D-036）と `ParseOptions::diagnostics` は入口で 1 対 1 に対応する。
        let diag_on = DIAG;
        let diag_limit = if diag_on { options.limits.diagnostics } else { 0 };
        let diag_capacity = if diag_on {
            text.len().saturating_mul(24).saturating_add(64).min(1 << 20)
        } else {
            0
        };
        // memo は rule 本体単位（P4 実測 約 2.3 entry / byte。候補除外で失敗 entry が減った）。
        let memo_capacity = text.len().saturating_mul(3).saturating_add(64).min(1 << 20);
        // 字句 cache は位置で直接引く（位置は 0..=text.len()、EOF 位置を含む）。
        // 文法に cache 対象の literal / trivia policy が無ければ 0 を渡して確保しない。
        // 表は入力長に比例するので、割に合わない大きさになるときは cache を使わない。
        let lex_bytes = (text.len() + 1)
            .saturating_mul(LEX_WORDS * std::mem::size_of::<u64>() + std::mem::size_of::<u32>());
        let lex_enabled = options.lexical_cache
            && !rejected
            && lex_bytes <= LEX_CACHE_MAX_BYTES
            && (LEX_WORDS != 0 || TRIVIA_POLICIES != 0);
        let lex_words = if lex_enabled { LEX_WORDS } else { 0 };
        let skip_policies = if lex_enabled { TRIVIA_POLICIES } else { 0 };
        let lex_positions = if lex_enabled { text.len() + 1 } else { 0 };
        let pooled = if options.reuse_buffers {
            POOL.with(|p| p.borrow_mut().take())
        } else {
            None
        };
        let mut buffers = match pooled {
            Some(mut b) => {
                b.arena.clear();
                b.diag.reset(diag_limit);
                b.display.reset(options.limits.diagnostics);
                b.memo.reset(memo_capacity);
                // trivia cache は前回の entry 数を見積りにする（0 だと毎 parse 縮小と再拡張を繰り返す）。
                let trivia_capacity = b.trivia_cache.len();
                b.trivia_cache.reset(trivia_capacity);
                b.lex.reset(lex_words, lex_positions);
                b.trivia_skip.reset(skip_policies, lex_positions);
                b.effects.clear();
                b.saved_effects.clear();
                b.tree.clear();
                b.values_pool.iter_mut().for_each(Vec::clear);
                b
            }
            None => Buffers {
                arena: Vec::with_capacity(arena_capacity),
                diag: Diagnostics::with_limit_and_capacity(diag_limit, diag_capacity),
                display: DisplayDiagnostics::new(options.limits.diagnostics),
                memo: Memo::with_capacity(memo_capacity),
                trivia_cache: Memo::default(),
                lex: {
                    let mut lex = LexCache::default();
                    lex.reset(lex_words, lex_positions);
                    lex
                },
                trivia_skip: {
                    let mut cache = SkipCache::default();
                    cache.reset(skip_policies, lex_positions);
                    cache
                },
                effects: vec![],
                saved_effects: vec![],
                stacks: vec![],
                captures_pool: vec![],
                values_pool: vec![],
                scope_pool: vec![],
                tree: AstTree::default(),
                caps_flat: vec![],
                caps_pending: vec![],
            },
        };
        if HAS_RECOVERY {
            // D-161: 回復診断の候補は回復した規則の frame で決める（D-069）。
            buffers.display.keep_below_floor();
        }
        buffers.diag.enable(diag_on);
        buffers.display.enable(diag_on);
        let mut arena = buffers.arena;
        arena.push(PackedEvent::EMPTY);
        Self {
            stream_cache: Default::default(),
            lexical_goal: 0,
            goal_cache: Default::default(),
            stream_frontiers: Default::default(),
            token_stream_profile: false,
            stream_profile: None,
            stream_lexemes: Default::default(),
            text,
            input: Input::new(text),
            options,
            scanner,
            arena,
            diag: buffers.diag,
            display: buffers.display,
            memo: buffers.memo,
            scope: ScopeStore::new(),
            raised: None,
            name_tables: Vec::new(),
            returned: None,
            unique_failed: false,
            owned: 0,
            owned_bindings: Vec::new(),
            trivia_cache: buffers.trivia_cache,
            lex: buffers.lex,
            trivia_skip: buffers.trivia_skip,
            lex_enabled,
            effects: buffers.effects,
            saved_effects: buffers.saved_effects,
            statistics: Statistics::default(),
            tree: buffers.tree,
            stacks: buffers.stacks,
            captures_pool: buffers.captures_pool,
            values_pool: buffers.values_pool,
            scope_pool: buffers.scope_pool,
            caps_flat: buffers.caps_flat,
            caps_pending: buffers.caps_pending,
            depth: 0,
            stack_anchor: None,
            depth_failure: None,
            depth_failure_is_stack: false,
            native_stack_budget,
            arena_limit,
            resource_failure: rejected.then_some((0, "input byte budget exceeded")),
            effect_work: 0,
            effect_bytes: 0,
            mapping_depth: 0,
            nested_roots: Vec::new(),
            mapping_anchor: None,
            value_region: 0,
            recovery_hints: Vec::new(),
            in_terminal: false,
            muted: 0,
            cursor_frames: Vec::new(),
            frame_entered: false,
            recovery_events: Vec::new(),
            sources: Vec::new(),
        }
    }
    /// 大きな buffer を thread の pool へ返す（`finish` の最後）。
    fn recycle(&mut self) {
        if !self.options.reuse_buffers {
            return;
        }
        let mut buffers = Buffers {
            arena: std::mem::take(&mut self.arena),
            diag: std::mem::replace(&mut self.diag, Diagnostics::with_limit_and_capacity(0, 0)),
            display: std::mem::replace(&mut self.display, DisplayDiagnostics::new(0)),
            memo: std::mem::take(&mut self.memo),
            trivia_cache: std::mem::take(&mut self.trivia_cache),
            lex: std::mem::take(&mut self.lex),
            trivia_skip: std::mem::take(&mut self.trivia_skip),
            effects: std::mem::take(&mut self.effects),
            saved_effects: std::mem::take(&mut self.saved_effects),
            stacks: std::mem::take(&mut self.stacks),
            captures_pool: std::mem::take(&mut self.captures_pool),
            values_pool: std::mem::take(&mut self.values_pool),
            scope_pool: std::mem::take(&mut self.scope_pool),
            tree: std::mem::take(&mut self.tree),
            caps_flat: std::mem::take(&mut self.caps_flat),
            caps_pending: std::mem::take(&mut self.caps_pending),
        };
        if buffers.bytes() > POOL_RETAIN_BYTES {
            // 伸長の倍々で余った容量だけで上限を超えることがある（JSON 1 MB: event 156 万に
            // 容量 210 万）。使った分へ縮めて収まるなら保持する。同じ規模の次の parse は
            // 伸長しないので、縮めるのは規模が変わったときだけ。
            buffers.arena.shrink_to_fit();
            buffers.caps_flat.shrink_to_fit();
            buffers.caps_pending.shrink_to_fit();
        }
        if buffers.bytes() <= POOL_RETAIN_BYTES {
            POOL.with(|p| *p.borrow_mut() = Some(buffers));
        }
    }
    // Rust cannot recover from native stack overflow. Stop before consuming the
    // per-parse 256 KiB native stack budget, in addition to the logical rule limit.
    // Check expressions too: one rule may contain a deeply nested expression tree.
    #[inline(never)]
    pub fn limit(&mut self, state: State) -> Option<Step> {
        if self.diag.exhausted || self.display.exhausted {
            self.resource_failure
                .get_or_insert((state.consumed, "diagnostic budget exceeded"));
        }
        if let Some((offset, label)) = self.resource_failure {
            return Some(self.fail(state, offset, label));
        }
        let frame = 0u8;
        let address = std::ptr::addr_of!(frame) as usize;
        let anchor = *self.stack_anchor.get_or_insert(address);
        if self.depth_failure.is_none() && anchor.abs_diff(address) > self.native_stack_budget {
            self.depth_failure = Some(state.consumed.max(state.matched));
            self.depth_failure_is_stack = true;
        }
        self.depth_failure
            .map(|offset| self.fail(state, offset, "maximum parse depth exceeded"))
    }
    /// D-070: 直近の `depth_failure` が native stack 番兵によるものだったか
    /// （`options.max_depth` にはまだ達していない）。エスカレーション判定に使う。
    #[inline]
    pub fn stack_sentinel_tripped(&self) -> bool {
        self.depth_failure_is_stack
    }
    // 候補除外の失敗再生（§3.4、predict.rs）は rule 入口の検査を行わないので、
    // 再生中に limit / 深さ上限が発火し得る状態では本物の候補関数へ戻す。
    #[inline]
    pub fn can_replay(&self, nesting: usize) -> bool {
        self.depth + nesting <= self.options.max_depth
            && !self.diag.exhausted
            && !self.display.exhausted
            && self.resource_failure.is_none()
            && self.depth_failure.is_none()
    }
    pub fn enter_rule(&mut self, state: State) -> Option<Step> {
        if self.depth >= self.options.max_depth {
            self.depth_failure
                .get_or_insert(state.consumed.max(state.matched));
        }
        if let Some(limit) = self.limit(state) {
            return Some(limit);
        }
        self.depth += 1;
        None
    }
    pub fn cp(&self, byte: usize) -> usize {
        self.input.byte_to_cp(byte).expect("parser UTF-8 boundary")
    }
    pub fn span(&self, span: Span) -> Span {
        [self.cp(span[0]), self.cp(span[1])]
    }
    fn trimmed(&self, span: Span) -> &str {
        let [start, end] = self.trimmed_range(span);
        &self.text[start..end]
    }
    /// `trimmed` の byte 範囲（AST の Text 節点は値を複製せずこの範囲で持つ）。
    fn trimmed_range(&self, span: Span) -> [usize; 2] {
        let trim = |c: char| {
            c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
        };
        let text = &self.text[span[0]..span[1]];
        let head = text.trim_start_matches(trim);
        let start = span[0] + (text.len() - head.len());
        [start, start + head.trim_end_matches(trim).len()]
    }
    pub fn text(&self, span: Span) -> String {
        self.trimmed(span).to_owned()
    }
    pub fn mark(&self) -> Mark {
        Mark {
            scope: self.scope.checkpoint(),
            effects: self.effects.len(),
            owned: self.owned,
        }
    }
    pub fn restore(&mut self, mark: Mark) {
        self.scope.restore(mark.scope);
        self.effects.truncate(mark.effects);
        self.owned = mark.owned;
    }
    /// `span`: 子が消費せずに成功したとき、先読みした原文（matched の範囲）を値にするか（D-164、
    /// 生成器の `owned_result_span`）。偽なら consumed の範囲（空）を値にする。
    pub fn bind_owned<const MATCH: bool>(&mut self, name: &'static str, start: usize, state: State, events: EventId, span: bool) {
        if self.owned_bindings.len() >= self.options.limits.effect_entries {
            self.resource_failure.get_or_insert((start, "owned capture budget exceeded"));
            return;
        }
        let mut end = state.position::<MATCH>().max(start);
        if !MATCH && end == start && span {
            end = state.matched.max(start);
        }
        // #166: 子の結果が投影・生成 source なら、その text を束縛する（Classic は子が返す結果の原文）。
        let source = if self.sources.is_empty() { None } else { self.result_source(events) };
        self.owned_bindings.push((name, [start, end], self.owned, source));
        self.owned = self.owned_bindings.len();
    }
    pub fn replay_owned<const MATCH: bool>(&mut self, state: State, name: &str, label: &'static str) -> Step {
        let start = state.position::<MATCH>();
        let mut binding = self.owned;
        while binding != 0 {
            let (key, [from, to], previous, source) = self.owned_bindings[binding - 1];
            if key == name {
                let text = match source {
                    Some(index) => self.sources[index as usize].as_str(),
                    None => &self.text[from..to],
                };
                let length = self.input.starts_with(start, text).then_some(text.len());
                return self.primitive::<MATCH>(state, length, label);
            }
            binding = previous;
        }
        self.fail(state, start, label)
    }
    pub fn save_effects(&mut self, mark: Mark) -> Span {
        let start = self.saved_effects.len();
        let count = self.effects.len() - mark.effects;
        let bytes = self.effects[mark.effects..]
            .iter()
            .map(Self::effect_size)
            .sum::<usize>();
        if start.saturating_add(count) > self.options.limits.effect_entries.min(u32::MAX as usize)
            || self.effect_bytes.saturating_add(bytes) > self.options.limits.effect_bytes
        {
            self.resource_failure
                .get_or_insert((0, "saved effect budget exceeded"));
            return [0, 0];
        }
        self.effect_bytes += bytes;
        self.saved_effects
            .extend_from_slice(&self.effects[mark.effects..]);
        [start, self.saved_effects.len()]
    }
    pub fn replay_effects(&mut self, span: Span) {
        for i in span[0]..span[1] {
            let effect = self.saved_effects[i].clone();
            self.effect_shared(
                effect.value,
                effect.mode,
                effect.offset_cp,
                effect.length_cp,
                effect.name,
            );
        }
    }
    fn effect_size(effect: &Effect) -> usize {
        match &*effect.value {
            ScanEffect::Declare { name, .. } | ScanEffect::Use { name, .. } => name.len(),
            ScanEffect::Diagnostic { message, .. } => message.len(),
            _ => 0,
        }
    }
    pub fn effect(&mut self, effect: ScanEffect) {
        self.effect_at(effect, "lexical", 0, 0);
    }
    pub fn effect_at(
        &mut self,
        effect: ScanEffect,
        mode: &'static str,
        offset_cp: usize,
        length_cp: usize,
    ) {
        self.effect_shared(std::rc::Rc::new(effect), mode, offset_cp, length_cp, None);
    }
    /// D-029: scope を開閉する効果は、その scope を持つ規則名を伴う。
    pub fn effect_scope_at(
        &mut self,
        effect: ScanEffect,
        mode: &'static str,
        offset_cp: usize,
        length_cp: usize,
        name: &'static str,
    ) {
        self.effect_shared(
            std::rc::Rc::new(effect),
            mode,
            offset_cp,
            length_cp,
            Some(name),
        );
    }
    fn effect_shared(
        &mut self,
        effect: std::rc::Rc<ScanEffect>,
        mode: &'static str,
        offset_cp: usize,
        length_cp: usize,
        name: Option<&'static str>,
    ) {
        // D-029: trim 後に空になった記号名は記号ではない。宣言も参照も記録しない
        // （Java の `Session.applyEffects` と同じ規則）。
        if matches!(
            &*effect,
            ScanEffect::Declare { name, .. } | ScanEffect::Use { name, .. }
if name.is_empty()
        ) {
            return;
        }
        if self.effect_work
            >= self
                .options
                .limits
                .effect_entries
                .min(u32::MAX as usize - 1)
        {
            self.resource_failure
                .get_or_insert((0, "effect budget exceeded"));
            return;
        }
        let size = match &*effect {
            ScanEffect::Declare { name, .. } | ScanEffect::Use { name, .. } => name.len(),
            ScanEffect::Diagnostic { message, .. } => message.len(),
            _ => 0,
        };
        if self.effect_bytes.saturating_add(size) > self.options.limits.effect_bytes {
            self.resource_failure
                .get_or_insert((0, "effect byte budget exceeded"));
            return;
        }
        self.effect_work += 1;
        self.effect_bytes += size;
        match &*effect {
            ScanEffect::Diagnostic {
                message,
                offset_cp,
                len_cp,
                severity,
            } => self
                .scope
                .add_diagnostic(message, *offset_cp, *len_cp, *severity),
            ScanEffect::Enter => self.scope.enter(),
            ScanEffect::Leave => self.scope.leave(),
            ScanEffect::Clear => self.scope.clear_diagnostics(),
            ScanEffect::Declare { name, offset_cp } => self.scope.declare(name, *offset_cp),
            ScanEffect::Use {
                name,
                offset_cp,
                len_cp,
            } => {
                self.scope.add_reference(name, *offset_cp, *len_cp);
                if !self.scope.is_declared(name) {
                    self.scope.add_diagnostic(
                        &format!("未定義のシンボル: '{name}'"),
                        *offset_cp,
                        *len_cp,
                        Severity::Warning,
                    );
                }
            }
        }
        self.effects.push(Effect {
            value: effect,
            mode,
            offset_cp,
            length_cp,
            name,
        });
    }
    #[inline(always)]
    pub fn memo_key(&self, mut key: Key) -> Option<PreparedKey> {
        if self.options.memo {
            // 否定先読みの中の結果は書ける終端を持たないので、外の結果と分ける（D-171）。
            if DIAG && self.muted > 0 {
                key.version |= 1 << 31;
            }
            key.prepare()
        } else {
            None
        }
    }

    pub fn lookup(&mut self, key: Option<&PreparedKey>) -> Option<Step> {
        let saved = self.memo.get_prepared(key)?;
        self.statistics.memo_hits += 1;
        self.display_merge(saved.display);
        self.replay_effects(saved.effects.map(|p| p as usize));
        Some(saved.step())
    }
    pub fn store(&mut self, key: Option<&PreparedKey>, step: Step, mark: Mark) {
        if !self.options.memo || self.depth_failure.is_some() || self.resource_failure.is_some() {
            return;
        }
        if self.memo.len() >= self.options.limits.memo_entries.min(u32::MAX as usize - 1) {
            self.resource_failure
                .get_or_insert((step.state.consumed, "memo budget exceeded"));
            return;
        }
        let effects = if step.ok {
            self.save_effects(mark)
        } else {
            [0, 0]
        };
        let snapshot = self.display_snapshot();
        self.memo
            .insert_prepared(key, Saved::new(step, effects, snapshot));
    }
    #[inline(always)]
    pub fn event(&mut self, event: Event) -> EventId {
        // 認識だけの parse（scope / recovery の無い文法）は記録しない。判定だけを呼出し側へ inline する。
        if !self.options.build_ast
            && !self.options.ast_tree
            && !self.options.lexical
            && !HAS_SCOPE
            && !HAS_RECOVERY
            && !HAS_SOURCES
        {
            return EventId(0);
        }
        self.record_event(PackedEvent::pack(event))
    }
    #[inline]
    fn record_event(&mut self, packed: PackedEvent) -> EventId {
        if self.arena.len() >= self.arena_limit.min(u32::MAX as usize) {
            self.resource_failure
                .get_or_insert((0, "arena budget exceeded"));
            return EventId(0);
        }
        let id = EventId(self.arena.len());
        self.arena.push(packed);
        id
    }
    /// event を読む（`PackedEvent` から戻した値）。
    #[inline(always)]
    pub fn ev(&self, id: EventId) -> Event {
        self.arena[id.0].unpack()
    }
    /// literal / token 参照の結果の Token event を、expr と規則を付け替えて複製する
    /// （`Event` に戻さず packed のまま写す。Token でなければ `id` をそのまま返す）。
    #[inline(always)]
    pub fn relabel_token(&mut self, id: EventId, expr: usize, rule: usize) -> EventId {
        // 認識だけの parse では event を記録しない（`id` は 0 = Empty）ので、判定だけを inline にする。
        if self.arena[id.0].tag != EV_TOKEN {
            return id;
        }
        self.relabel_token_copy(id, expr, rule)
    }
    #[inline(never)]
    fn relabel_token_copy(&mut self, id: EventId, expr: usize, rule: usize) -> EventId {
        let mut packed = self.arena[id.0];
        debug_assert!(rule < NO_RULE as usize);
        packed.rule = rule as u16;
        packed.w[6] = w32(expr);
        self.record_event(packed)
    }
    /// Rule event の直下 capture 表の区間（出現収集が書く）。
    #[inline]
    pub fn set_rule_caps(&mut self, id: EventId, caps: (u32, u32)) {
        let packed = &mut self.arena[id.0];
        if packed.tag == EV_RULE {
            packed.w[4] = caps.0;
            packed.w[5] = caps.1;
        }
    }
    /// event を書き換える（書き換える箇所は Token / Capture だけ）。
    #[inline(always)]
    pub fn set_ev(&mut self, id: EventId, event: Event) {
        self.arena[id.0] = PackedEvent::pack(event);
    }
    pub fn join(&mut self, a: EventId, b: EventId) -> EventId {
        if a.0 == 0 {
            return b;
        }
        if b.0 == 0 {
            return a;
        }
        self.event(Event::Join(a, b))
    }
    pub fn combine(&mut self, a: Step, b: Step) -> Step {
        Step {
            ok: b.ok,
            state: b.state,
            events: if b.ok {
                self.join(a.events, b.events)
            } else {
                EventId(0)
            },
            diag: self.diag_join(a.diag, b.diag),
        }
    }
    /// 失敗を記録する。現在の cursor での失敗は、Java の `fail(Frame, …)` と同じく max(consumed, matched)
    /// に置く（D-165。Classic は #706 以後 Java・Rust とも max(consumed, matched)）。
    pub fn fail(&mut self, state: State, offset: usize, label: &'static str) -> Step {
        let at = if offset == state.consumed {
            offset.max(state.matched)
        } else {
            offset
        };
        Step {
            ok: false,
            state,
            events: EventId(0),
            diag: self.diag_fail(at, label),
        }
    }
    pub fn primitive<const MATCH: bool>(
        &mut self,
        mut state: State,
        length: Option<usize>,
        label: &'static str,
    ) -> Step {
        let start = state.position::<MATCH>();
        let length = if state.invert {
            if length.is_some() {
                None
            } else {
                self.input.cp_at(start).map(|(_, n)| n)
            }
        } else {
            length
        };
        match length {
            Some(length) => {
                state.advance::<MATCH>(length);
                let mut step = Step::yes(state);
                step.events = self.event(Event::Token {
                    text_span: None,
                    content_span: None,
                    expr: usize::MAX,
                    rule: usize::MAX,
                    span: [start, start + length],
                });
                step
            }
            None => {
                // D-165: Java の `fail(f, label); f.advance(0);` と同じく、matched を戻す前の
                // max(consumed, matched) に置く。
                let at = state.consumed.max(state.matched);
                state.advance::<MATCH>(0);
                self.fail(state, at, label)
            }
        }
    }
    /// 統合 DFA の結果を位置ごとに引く。範囲外（起こらないはず）は None を返し、
    /// 呼出し側は走査へ戻る。`lex_fill` は (入力, 位置) だけの関数なので、どの parser 状態
    /// から引いても同じ答えになる。
    #[inline]
    pub fn lex_matches(&mut self, pos: usize, id: u32) -> Option<bool> {
        if self.lex.need_fill(pos)? {
            self.lex_run(pos);
        }
        Some(self.lex.test(pos, id))
    }
    /// この位置の統合 DFA を 1 回走らせて bitset を埋める（cache miss のときだけ）。
    #[inline]
    pub fn lex_run(&mut self, pos: usize) {
        let bytes = self.text.as_bytes();
        let out = self.lex.slot(pos);
        lex_fill(bytes, pos, out);
    }
    /// `boundary` は D-040 の語境界。末尾が識別子構成文字のリテラルにだけ front が
    /// 立てる。境界違反は「一致しなかった」と同じ失敗記録（同じ位置・同じ label）になる。
    pub fn literal<const MATCH: bool>(
        &mut self,
        state: State,
        word: &'static str,
        sensitive: bool,
        lit: u32,
        boundary: bool,
        label: &'static str,
    ) -> Step {
        let start = state.position::<MATCH>();
        let length = 'length: {
            if self.lex_enabled && lit != u32::MAX {
                if let Some(hit) = self.lex_matches(start, lit) {
                    break 'length hit.then_some(word.len());
                }
            }
            if sensitive {
                self.input.starts_with(start, word).then_some(word.len())
            } else {
                let mut p = start;
                let mut ok = true;
                for expected in word.chars() {
                    let Some((actual, n)) = self.input.cp_at(p) else {
                        ok = false;
                        break;
                    };
                    if !super::rt::input::equal_ignore_case(actual, expected) {
                        ok = false;
                        break;
                    }
                    p += n;
                }
                ok.then_some(p - start)
            }
        };
        let length = match length {
            Some(n) if boundary && self.input.identifier_byte_at(start + n) => None,
            other => other,
        };
        self.primitive::<MATCH>(state, length, label)
    }
    pub fn any<const MATCH: bool>(&mut self, state: State, label: &'static str) -> Step {
        self.primitive::<MATCH>(
            state,
            self.input.cp_at(state.position::<MATCH>()).map(|(_, n)| n),
            label,
        )
    }
    pub fn empty(&mut self, state: State) -> Step {
        let mut child = state.begin();
        if let Some((_, length)) = self.input.cp_at(child.matched) {
            child.matched += length;
        } else {
            self.display_fail(state.consumed.max(child.matched), "WildCardCharacterParser");
        }
        Step::yes(state.commit(child))
    }
    pub fn eof<const MATCH: bool>(&mut self, state: State, label: &'static str) -> Step {
        if state.begin().position::<MATCH>() == self.text.len() {
            self.display_fail(state.consumed.max(state.begin().matched),"WildCardCharacterParser");
            Step::yes(state)
        } else {
            self.fail(state, state.position::<MATCH>(), label)
        }
    }
    pub fn number<const MATCH: bool>(&mut self, state: State, label: &'static str) -> Step {
        // 現 pin の Classic と同じく、不完全指数は仮数まで受理しても
        // 指数内の失敗位置を診断へ残す（unlaxer-parser #717/#752）。
        let start = state.position::<MATCH>();
        let bytes = self.text.as_bytes();
        let mut p = start;
        if matches!(bytes.get(p), Some(b'+' | b'-')) { p += 1; }
        else { self.display_fail(p, "SignParser"); }
        let digits = p;
        while bytes.get(p).is_some_and(u8::is_ascii_digit) { p += 1; }
        self.display_fail(p, "DigitParser");
        let mut count = p - digits;
        if count == 0 { self.display_fail(p, "OneOrMore"); }
        if bytes.get(p) == Some(&b'.') {
            p += 1;
            let fraction = p;
            while bytes.get(p).is_some_and(u8::is_ascii_digit) { p += 1; }
            self.display_fail(p, "DigitParser");
            if p == fraction { self.display_fail(p, "OneOrMore"); }
            count += p - fraction;
            if count == 0 { self.display_fail(start,"Chain"); self.display_fail(start,"'.'"); }
        } else {
            self.display_fail(p, "'.'");
            if count == 0 { self.display_fail(digits,"Chain"); }
        }
        if count == 0 {
            self.display_fail(start,"NumberParser");
            let mut out = self.primitive::<MATCH>(state, None, label);
            if !out.ok { out.diag = self.diag_fail(p,label); }
            return out;
        }
        let mut exponent_failure = None;
        if matches!(bytes.get(p), Some(b'e' | b'E')) {
            let exponent = p;
            p += 1;
            if matches!(bytes.get(p), Some(b'+' | b'-')) { p += 1; }
            else { self.display_fail(p,"SignParser"); }
            let digits = p;
            while bytes.get(p).is_some_and(u8::is_ascii_digit) { p += 1; }
            self.display_fail(p,"DigitParser");
            if digits == p { self.display_fail(p,"OneOrMore"); exponent_failure = Some(self.diag_fail(p,label)); p = exponent; }
        } else { self.display_fail(p,"EParser"); self.display_fail(p,"ExponentParser"); }
        let mut out = self.primitive::<MATCH>(state, Some(p - start), label);
        if let Some(failure) = exponent_failure { out.diag = self.diag_join(out.diag, failure); }
        out
    }
    pub fn identifier<const MATCH: bool>(&mut self, state: State, label: &'static str) -> Step {
        let start = state.position::<MATCH>();
        let bytes = self.text.as_bytes();
        let mut p = start;
        if bytes
            .get(p)
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        {
            p += 1;
            while bytes
                .get(p)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
            {
                p += 1;
            }
        }
        if p == start { self.display_fail(start,"AlphabetUnderScoreParser"); self.display_fail(start,"IdentifierParser"); }
        else { self.display_fail(p,"AlphabetNumericUnderScoreParser"); }
        self.primitive::<MATCH>(state, (p > start).then_some(p - start), label)
    }
    pub fn quoted<const MATCH: bool>(
        &mut self,
        state: State,
        quote: char,
        label: &'static str,
    ) -> Step {
        let start = state.position::<MATCH>();
        let mut p = start;
        if self.input.cp_at(p).is_none_or(|(c, _)| c != quote) {
            return self.fail(state, start, label);
        }
        p += 1;
        while let Some((c, n)) = self.input.cp_at(p) {
            p += n;
            if c == quote {
                let step = self.primitive::<MATCH>(state, Some(p - start), label);
                let mut event = self.ev(step.events);
                if let Event::Token { text_span, content_span, .. } = &mut event {
                    *text_span = Some([start, p]);
                    *content_span = Some([start + 1, p - 1]);
                    self.set_ev(step.events, event);
                }
                return step;
            }
            if c == '\\' {
                if let Some((_, n)) = self.input.cp_at(p) {
                    p += n;
                } else {
                    break;
                }
            }
        }
        self.display_fail(p, if quote == '\'' {"SingleQuoted"} else {"Quoted"});
        self.fail(state, start, label)
    }
    pub fn until<const MATCH: bool>(&mut self, state: State, terminator: &'static str, display: &'static str) -> Step {
        let mut out = state.begin();
        loop {
            if !terminator.is_empty() && self.input.starts_with(out.matched, terminator) {
                if !MATCH {
                    out.matched += terminator.len();
                }
                return Step::yes(state.commit(out));
            }
            if !terminator.is_empty() { self.display_fail(out.consumed.max(out.matched),display); }
            let Some((_, n)) = self.input.cp_at(out.position::<MATCH>()) else {
                self.display_fail(out.consumed.max(out.matched),"ANY");
                return Step::yes(state.commit(out));
            };
            out.advance::<MATCH>(n);
        }
    }
    pub fn scan<const MATCH: bool>(
        &mut self,
        state: State,
        logical_id: &'static str,
        label: &'static str,
    ) -> Step {
        let mark = self.mark();
        let result = self
            .scanner
            .scan(logical_id, self.text, state, MATCH, &self.scope);
        let valid = result.consumed_end >= state.consumed
            && (!MATCH || result.consumed_end == state.consumed)
            && result.matched_end >= result.consumed_end
            && result.value_span[0] <= result.value_span[1]
            && [
                result.consumed_end,
                result.matched_end,
                result.value_span[0],
                result.value_span[1],
            ]
            .iter()
            .all(|&p| self.input.byte_to_cp(p).is_some())
            && result
                .diagnostics
                .iter()
                .all(|d| self.input.byte_to_cp(d.offset).is_some());
        if !valid {
            return self.fail(state, state.position::<MATCH>(), "valid Extern cursor/span");
        }
        let mut step = Step::yes(State {
            consumed: result.consumed_end,
            matched: result.matched_end,
            ..state
        });
        step.ok = result.ok;
        for d in result.diagnostics {
            self.display_fail(d.offset, d.expected);
            let diag = self.diag_fail(d.offset, d.expected);
            step.diag = self.diag_join(step.diag, diag);
        }
        if step.ok {
            for effect in result.effects {
                self.effect(effect);
            }
            step.events = self.event(Event::Token {
                expr: usize::MAX,
                rule: usize::MAX,
                span: result.value_span,
                text_span: Some(result.value_span),
                content_span: None,
            });
        } else {
            self.restore(mark);
            if step.diag.id == 0 {
                step.diag = self.diag_fail(state.position::<MATCH>(), label);
            }
        }
        step
    }
    /// 左因数分解（factor.rs）: 共有要素を先頭候補の expression 関数で評価した後、採用された
    /// 候補の capture site / token expr に付け替える。共有要素の wrapper は memo されないので
    /// この event は今回の結果からしか参照されない。
    pub fn retag(&mut self, id: EventId, site: Option<usize>, expr: Option<usize>) {
        if id.0 == 0 {
            return;
        }
        let mut target = id;
        let mut event = self.ev(id);
        if let Event::Capture {
            site: current,
            child,
            ..
        } = &mut event
        {
            if let Some(site) = site {
                *current = site;
                target = *child;
                self.set_ev(id, event);
            } else {
                target = *child;
            }
        }
        let mut event = self.ev(target);
        if let (Some(expr), Event::Token { expr: current, .. }) = (expr, &mut event) {
            *current = expr;
            self.set_ev(target, event);
        }
    }
    pub fn take_stack(&mut self) -> Vec<(EventId, bool)> {
        let mut stack = self.stacks.pop().unwrap_or_default();
        stack.clear();
        stack
    }
    pub fn give_stack(&mut self, stack: Vec<(EventId, bool)>) {
        self.stacks.push(stack);
    }
    /// #172: nested capture の field 値。capture の event の下の境界（`Event::Nest`）から
    /// nested cell の木を作る（原文は解析し直さない）。整数葉は Java `String.trim()` と同じ端の
    /// 文字を除いて十進 i32 に変換し、範囲外・小数は葉の範囲の mapping 失敗にする。
    /// `leaf` は葉の種類（`tree::LEAF_*`。mixed は `LEAF_MIXED`）。
    fn nested_value(&mut self, caps: &[Cap], sites: &[usize], leaf: u8) -> MappingResult<u32> {
        let Some(&(site, _, child)) = caps.iter().find(|c| sites.contains(&c.0)) else {
            return Err(mapping_failure("nested capture requires one value"));
        };
        let mut roots = Vec::new();
        self.nest_children(child, &mut roots);
        let [root] = roots[..] else {
            return Err(mapping_failure("nested capture requires one boundary"));
        };
        let cell = self.nested_cell_of(root, leaf)?;
        self.nested_roots.push((site, cell));
        Ok(cell)
    }
    /// #174: nested の `@typeof` の private capture の束縛。出現があれば境界の木を作って公開する。
    #[allow(dead_code)]
    fn nested_private(&mut self, caps: &[Cap], site: usize, leaf: u8) -> MappingResult<()> {
        if caps.iter().any(|c| c.0 == site) {
            self.nested_value(caps, &[site], leaf)?;
        }
        Ok(())
    }
    /// #174: nested の `@typeof` が比べる外側の意味型（Java の型の単純名）と範囲（byte）。
    /// container は `Optional` / `List` で中身は比べない。空の container の範囲は所有規則の範囲
    /// `rule`（Classic と同じ）。葉は `String` / `Integer`、node と enum は型の名前、mixed は
    /// 成功した選択の候補の葉の型。capture の出現が無ければ比べない。
    #[allow(dead_code)]
    fn typeof_key(&mut self, caps: &[Cap], site: usize, shape: u8, rule: Span) -> MappingResult<Option<(&'static str, Span)>> {
        let Some(&(_, span, child)) = caps.iter().find(|c| c.0 == site) else {
            return Ok(None);
        };
        let name = match shape {
            TYPEOF_OPTIONAL | TYPEOF_LIST => {
                let mut roots = Vec::new();
                self.nest_children(child, &mut roots);
                let empty = match roots[..] {
                    [root] => match self.ev(root) {
                        Event::Nest { child, .. } => {
                            let mut inner = Vec::new();
                            self.nest_children(child, &mut inner);
                            inner.is_empty()
                        }
                        _ => true,
                    },
                    _ => true,
                };
                let name = if shape == TYPEOF_OPTIONAL { "Optional" } else { "List" };
                return Ok(Some((name, if empty { rule } else { span })));
            }
            TYPEOF_TEXT => "String",
            TYPEOF_INTEGER => "Integer",
            _ => {
                let leaf = if shape == TYPEOF_MIXED { self.mixed_leaf(child) } else { tree::LEAF_NODE };
                match leaf {
                    tree::LEAF_TEXT => "String",
                    tree::LEAF_INTEGER => "Integer",
                    _ => {
                        let mut out = self.take_values();
                        self.build_values_into(child, &mut out)?;
                        let name = out.first().map(|&v| self.tree.type_name_of(v));
                        self.give_values(out);
                        match name {
                            Some(name) => name.rsplit('.').next().unwrap_or(name),
                            None => return Ok(None),
                        }
                    }
                }
            }
        };
        Ok(Some((name, span)))
    }
    /// mixed の葉の境界の中の、成功した選択の候補の印（`Event::Nest` の kind 3〜5、#173）から
    /// 葉の種類を決める。印が無ければ text。
    fn mixed_leaf(&self, child: EventId) -> u8 {
        let mut marks = Vec::new();
        self.nest_children(child, &mut marks);
        marks
            .iter()
            .find_map(|&id| match self.ev(id) {
                Event::Nest { kind, .. }
if kind >= MIXED_MARK => Some(kind - MIXED_MARK),
                _ => None,
            })
            .unwrap_or(tree::LEAF_TEXT)
    }
    /// `root` の下の最も近い境界（`Event::Nest`）を出現順に集める。境界の中には入らない。
    fn nest_children(&self, root: EventId, out: &mut Vec<EventId>) {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            match self.ev(id) {
                Event::Join(a, b) => {
                    stack.push(b);
                    stack.push(a);
                }
                Event::Nest { .. } => out.push(id),
                // 境界は capture の規則の中だけにある（alias は展開済み）。参照した規則の中の境界
                // （その規則自身の nested capture）は数えない。
                Event::Capture { child, .. } | Event::Values { child, .. } => stack.push(child),
                _ => {}
            }
        }
    }
    fn nested_cell_of(&mut self, id: EventId, leaf: u8) -> MappingResult<u32> {
        let Event::Nest { kind, span, child } = self.ev(id) else {
            return Err(mapping_failure("nested capture boundary expected"));
        };
        let cp = self.span(span);
        let mut children = Vec::new();
        self.nest_children(child, &mut children);
        match kind {
            tree::CELL_OPTIONAL => {
                let inner = match children.first() {
                    Some(&c) => Some(self.nested_cell_of(c, leaf)?),
                    None => None,
                };
                Ok(self.tree.nested_cell(kind, cp, span, inner, &[], None))
            }
            tree::CELL_LIST => {
                let mut cells = Vec::with_capacity(children.len());
                for c in children {
                    cells.push(self.nested_cell_of(c, leaf)?);
                }
                Ok(self.tree.nested_cell(kind, cp, span, None, &cells, None))
            }
            _ => {
                // #173: mapped node / enum の葉は境界の中の節点 1 つ。mixed の葉は、節点が
                // あれば node、整数の候補（`Event::Values` の無い token）は i32、ほかは text。
                let leaf = if leaf == LEAF_MIXED { self.mixed_leaf(child) } else { leaf };
                if leaf == tree::LEAF_NODE {
                    let mut out = self.take_values();
                    self.build_values_into(child, &mut out)?;
                    let node = (out.len() == 1).then(|| out[0]);
                    self.give_values(out);
                    let Some(node) = node else {
                        return Err(Box::new(MappingFailure {
                            message: "nested capture requires one node".into(),
                            span: Some(span),
                        }));
                    };
                    return Ok(self.tree.nested_node_cell(cp, span, node));
                }
                let integer = leaf == tree::LEAF_INTEGER;
                let value = if integer {
                    let text = self.text[span[0]..span[1]].trim_matches(|c: char| c <= '\u{20}');
                    match text.parse::<i32>() {
                        Ok(value) => Some(value),
                        Err(_) => {
                            return Err(Box::new(MappingFailure {
                                message: format!("nested capture value is not a signed 32-bit integer: {}", &self.text[span[0]..span[1]]),
                                span: Some(span),
                            }))
                        }
                    }
                } else {
                    None
                };
                Ok(self.tree.nested_cell(tree::CELL_VALUE, cp, span, None, &[], value))
            }
        }
    }
    /// #172: mapping で作った nested capture の境界の木（公開の `CaptureBoundary`）。
    pub fn capture_boundaries(&self) -> Vec<CaptureBoundary> {
        // 境界の span は cell に code point で持つ（Classic の `boundary` と同じ）。
        fn walk<const D: bool>(s: &Session<'_, D>, site: usize, cell: u32) -> CaptureBoundary {
            let tree = &s.tree;
            let children = match tree.nested_kind(cell) {
                tree::CELL_OPTIONAL => tree.nested_some(cell).into_iter().map(|c| walk(s, site, c)).collect(),
                tree::CELL_LIST => tree.nested_items(cell).iter().map(|&c| walk(s, site, c)).collect(),
                _ => Vec::new(),
            };
            CaptureBoundary {
                site_id: SITES[site].0,
                name: SITES[site].1,
                kind: match tree.nested_kind(cell) {
                    tree::CELL_OPTIONAL => "optional",
                    tree::CELL_LIST => "list",
                    _ => "value",
                },
                span: tree.nested_span(cell),
                children,
            }
        }
        self.nested_roots.iter().map(|&(site, cell)| walk(self, site, cell)).collect()
    }
    /// rule の直下 capture 出現（完了順）を出現収集が並べた区間から写す。
    /// 以前は rule ごとに局所 event を再走査していた（`collect_captures`）。同じ木を 2 度
    /// 下るのをやめ、出現収集の 1 回の走査で rule ごとに切り出しておく。
    pub fn rule_captures(&mut self, caps: (u32, u32), out: &mut Vec<Cap>) {
        let (offset, len) = (caps.0 as usize, caps.1 as usize);
        out.extend_from_slice(&self.caps_flat[offset..offset + len]);
    }
    pub fn take_captures(&mut self) -> Vec<Cap> {
        let mut v = self.captures_pool.pop().unwrap_or_default();
        v.clear();
        v
    }
    pub fn give_captures(&mut self, v: Vec<Cap>) {
        self.captures_pool.push(v);
    }
    pub fn take_values(&mut self) -> Vec<u32> {
        let mut v = self.values_pool.pop().unwrap_or_default();
        v.clear();
        v
    }
    pub fn give_values(&mut self, v: Vec<u32>) {
        self.values_pool.push(v);
    }
    /// text 変換の field 値（recovery で直接置換された出現は除く）。
    pub fn text_values(&mut self, caps: &[Cap], sites: &[usize], out: &mut Vec<u32>) {
        for &(site, span, child) in caps {
            if sites.contains(&site) && !self.directly_recovered(child) {
                let text = self.semantic_text(child, span);
                out.push(text);
            }
        }
    }
    pub fn text_nodes(&mut self, caps: &[Cap], sites: &[usize], out: &mut Vec<u32>) {
        self.text_values(caps, sites, out);
    }
    /// node 変換の field 値。出現ごとに子の値を構築し、値が無く空でない出現は字句 Text にする。
    /// `text_sites` は中身が text だけの site で、出現 1 つが一致範囲の字句 1 つになる（#89、D-032）。
    /// `fallback` は leaf 型（Text を leaf node に昇格する recipe）。
    fn node_values(
        &mut self,
        caps: &[Cap],
        sites: &[usize],
        text_sites: &[usize],
        empty_sites: &[usize],
        fallback: Option<usize>,
        out: &mut Vec<u32>,
    ) -> MappingResult<()> {
        for &(site, span, child) in caps {
            if !sites.contains(&site) {
                continue;
            }
            let start = out.len();
            // D-163: text だけの site は、空の一致でも字句 1 つ（`""`）を値にする（Classic と同じ）。
            // ただし出現の式が省略・反復（`[ X ]{1,}` の項目など）なら、空の一致は出現が無いのと同じ。
            if text_sites.contains(&site)
                && (span[0] != span[1] || empty_sites.contains(&site))
                && !self.has_recovery(child)
            {
                let text = self.semantic_text(child, span);
                out.push(text);
            } else {
                self.build_values_into(child, out)?;
            }
            if out.len() == start
                && span[0] != span[1]
                && !self.has_recovery(child)
                && !self.has_value_group(child)
            {
                let text = self.semantic_text(child, span);
                out.push(text);
            }
            if let Some(ty) = fallback {
                let mut i = start;
                while i < out.len() {
                    if self.tree.kind(out[i]) == super::ast::tree::KIND_TEXT {
                        out[i] = self.leaf(ty, span, out[i])?;
                    }
                    i += 1;
                }
            }
        }
        Ok(())
    }
    /// field の出現のどれかが recovery を含む（値が欠けた node は作らず省略する）。
    pub fn missing_field(&mut self, caps: &[Cap], sites: &[usize]) -> bool {
        if !HAS_RECOVERY {
            return false;
        }
        for &(site, _, child) in caps {
            if sites.contains(&site) && self.has_recovery(child) {
                return true;
            }
        }
        false
    }
    pub fn selected_extent(&mut self, root: EventId, fallback: Span) -> Span {
        let mut stack = self.take_stack();
        stack.push((root, false));
        let mut span = None;
        while let Some((id, _)) = stack.pop() {
            match self.ev(id) {
                Event::Join(a, b) => {
                    stack.push((b, false));
                    stack.push((a, false));
                }
                Event::Capture { child, .. } | Event::Values { child, .. } | Event::Nest { child, .. } => {
                    stack.push((child, false))
                }
                Event::Rule { span: child, .. } | Event::Token { span: child, .. }
                | Event::Source { span: child, .. } => {
                    span = Some(span.map_or(child, |s: Span| [s[0], child[1]]));
                }
                Event::Empty => {}
                Event::Recovery { span: child, .. } => {
                    span = Some(span.map_or(child, |s: Span| [s[0], child[1]]));
                }
            }
        }
        self.give_stack(stack);
        span.unwrap_or(fallback)
    }
    pub fn significant_end(&self, root: EventId) -> Option<usize> {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            match self.ev(id) {
                Event::Join(a, b) => {
                    stack.push(a);
                    stack.push(b);
                }
                Event::Rule { child, .. }
                | Event::Capture { child, .. }
                | Event::Nest { child, .. }
                | Event::Values { child, .. } => stack.push(child),
                Event::Token { span, .. } => return Some(span[1]),
                _ => {}
            }
        }
        None
    }
    pub fn has_recovery(&mut self, root: EventId) -> bool {
        // recovery を持たない文法では Recovery event が無い（走査を省く）。
        if !HAS_RECOVERY {
            return false;
        }
        let mut stack = self.take_stack();
        stack.push((root, false));
        let mut found = false;
        while let Some((id, _)) = stack.pop() {
            match self.ev(id) {
                Event::Recovery { .. } => {
                    found = true;
                    break;
                }
                Event::Join(a, b) => {
                    stack.push((b, false));
                    stack.push((a, false));
                }
                Event::Capture { child, .. }
                | Event::Rule { child, .. }
                | Event::Nest { child, .. }
                | Event::Values { child, .. } => stack.push((child, false)),
                _ => {}
            }
        }
        self.give_stack(stack);
        found
    }
    pub fn directly_recovered(&self, mut root: EventId) -> bool {
        if !HAS_RECOVERY {
            return false;
        }
        loop {
            match self.ev(root) {
                Event::Recovery { .. } => return true,
                Event::Capture { child, .. } | Event::Values { child, .. } | Event::Nest { child, .. } => root = child,
                _ => return false,
            }
        }
    }
    /// 子の通常失敗だけを raised failure に変える。内側の raised failure はそのまま通す。
    #[inline]
    pub fn raise(&mut self, label: bool, message: &'static str, offset: usize) {
        if self.raised.is_none() {
            self.raised = Some(Raised { label, message, offset, name: None, end: offset });
        }
    }
    /// design v1 §3.10。mode / 同期集合 / `consume_sync` / `no_sync` は IR が正本で、
    /// ここでは推測しない。SYNC だけが同期文字列を消費し、AUTO の同期文字列（FOLLOW）は
    /// 外側が待っている字句なので残す。SKIP は同期文字列の手前まで進む別規則。
    /// recovery 境界は committed error も通常失敗と同じく回復する。label は通す。回復できなければ
    /// committed error のまま伝播する（D-127）。
    #[allow(clippy::too_many_arguments)]
    pub fn recover<const MATCH: bool>(
        &mut self,
        state: State,
        failed: Step,
        rule: usize,
        mode: &'static str,
        patterns: &[&str],
        consume_sync: bool,
        no_sync: &'static str,
    ) -> Step {
        let raised = self.raised;
        if raised.is_some_and(|r| r.label) {
            return failed;
        }
        self.raised = None;
        let out = self.recover_ordinary::<MATCH>(state, failed, rule, mode, patterns, consume_sync, no_sync);
        if !out.ok {
            self.raised = raised;
        }
        out
    }
    #[allow(clippy::too_many_arguments)]
    fn recover_ordinary<const MATCH: bool>(
        &mut self,
        state: State,
        failed: Step,
        rule: usize,
        mode: &'static str,
        patterns: &[&str],
        consume_sync: bool,
        no_sync: &'static str,
    ) -> Step {
        if self.depth_failure.is_some() || self.resource_failure.is_some() || self.diag.exhausted {
            return failed;
        }
        let start = state.position::<MATCH>();
        let one = |s: &Self, at: usize| s.input.cp_at(at).map_or(0, |(_, n)| n);
        let eof = self.input.bytes().len();
        // §3.10: AUTO の FOLLOW が空なら既定の `;`。既定文字列は FOLLOW ではないので消費する。
        let fallback = mode == "AUTO" && patterns.is_empty();
        let patterns = if fallback { &[";"][..] } else { patterns };
        let consume_sync = consume_sync || fallback;
        let mut sync_span = None;
        let mut at = start;
        while !patterns.is_empty() {
            let Some((_, n)) = self.input.cp_at(at) else {
                break;
            };
            // 最も手前の位置で、同位置なら最長（D-158）。
            if let Some(sync) = patterns
                .iter()
                .filter(|s| !s.is_empty() && self.input.starts_with(at, s))
                .max_by_key(|s| s.len())
            {
                sync_span = Some([at, at + sync.len()]);
                break;
            }
            at += n;
        }
        let end = if mode == "SKIP" {
            match sync_span {
                _ if self.input.cp_at(start).is_none() => return failed,
                None if patterns.is_empty() => start + one(self, start),
                None => eof,
                Some([found, _]) if found == start => start + one(self, start),
                Some([found, _]) => found,
            }
        } else {
            match sync_span {
                Some([found, stop]) => {
                    if consume_sync {
                        stop
                    } else {
                        found
                    }
                }
                None => match no_sync {
                    "consumeToEof" => eof,
                    "succeed" => start,
                    _ => return failed,
                },
            }
        };
        if end <= start {
            return failed;
        }
        let mut child = state.begin();
        child.advance::<MATCH>(end - start);
        let diag = self.diag_rule(rule, failed.diag);
        // D-027: 公開候補は表示語彙で、回復した規則の frame に属するものだけ
        // （生成側が回復つき規則の本体を `display_enter` / `display_leave` で囲う）。
        let hints = u32::try_from(self.recovery_hints.len()).unwrap_or(u32::MAX);
        self.recovery_hints.push(if DIAG {
            let (terminals, contexts) = if self.options.expected_terminals {
                (self.display.local_terminals(), self.display.local_contexts())
            } else {
                (vec![], vec![])
            };
            self.display.local_summary().map(|(at, labels)| (at, labels, terminals, contexts))
        } else {
            None
        });
        let detail = u32::try_from(self.recovery_events.len()).unwrap_or(u32::MAX);
        self.recovery_events.push(RecoveryEvent {
            rule,
            mode,
            sync_span,
            diag,
            hints,
        });
        let events = self.event(Event::Recovery {
            span: [start, end],
            detail,
        });
        Step {
            ok: true,
            state: state.commit(child),
            events,
            diag: failed.diag,
        }
    }
    pub fn has_value_group(&mut self, root: EventId) -> bool {
        let mut stack = self.take_stack();
        stack.push((root, false));
        let mut found = false;
        while let Some((id, _)) = stack.pop() {
            match self.ev(id) {
                Event::Values { .. } => {
                    found = true;
                    break;
                }
                Event::Join(a, b) => {
                    stack.push((b, false));
                    stack.push((a, false));
                }
                Event::Rule { child, .. } | Event::Capture { child, .. } | Event::Nest { child, .. } => {
                    stack.push((child, false))
                }
                _ => {}
            }
        }
        self.give_stack(stack);
        found
    }
    /// record の範囲（#166）。部分木の投影・生成 source のうち、入力の開始が rule の開始と同じ最初のものは
    /// 開始を、入力の終わりが rule の終わりと同じ最後のものは終わりを、その論理範囲にする。
    pub(crate) fn source_extent(&mut self, span: Span, root: EventId) -> Span {
        let mut stack = self.take_stack();
        stack.push((root, false));
        let (mut start, mut end) = (None, None);
        while let Some((id, _)) = stack.pop() {
            match self.ev(id) {
                Event::Join(a, b) => {
                    stack.push((b, false));
                    stack.push((a, false));
                }
                Event::Values { child, .. } | Event::Rule { child, .. } | Event::Capture { child, .. } => {
                    stack.push((child, false))
                }
                Event::Source { span: input, logical, .. } => {
                    if input[0] == span[0] && start.is_none() {
                        start = Some(logical[0]);
                    }
                    if input[1] == span[1] {
                        end = Some(logical[1]);
                    }
                }
                _ => {}
            }
        }
        self.give_stack(stack);
        [start.unwrap_or(span[0]), end.unwrap_or(span[1])]
    }
    /// 子の結果そのものが原文でない ADAPTER token（#164）なら、その text の番号（#166）。rule・capture・
    /// 値の包みと空の連接は透過し、選択は採用した候補の結果を返す。ほかの連接は消費した原文なので None。
    fn result_source(&self, mut root: EventId) -> Option<u32> {
        loop {
            match self.ev(root) {
                Event::Rule { child, .. } | Event::Capture { child, .. } | Event::Values { child, .. } => root = child,
                Event::Join(a, b) => match (self.ev(a), self.ev(b)) {
                    (Event::Empty, _) => root = b,
                    (_, Event::Empty) => root = a,
                    _ => return None,
                },
                Event::Source { text, .. } => return Some(text),
                _ => return None,
            }
        }
    }
    /// 部分木に原文でない ADAPTER token（#164）があれば、最初のものの論理開始。
    /// AST field の site はこれを見て、投影・生成 source を値にしない（Classic と同じく構文失敗）。
    pub(crate) fn noninput_source(&mut self, root: EventId) -> Option<usize> {
        if self.sources.is_empty() {
            return None;
        }
        let mut stack = self.take_stack();
        stack.push((root, false));
        let mut found = None;
        while let Some((id, _)) = stack.pop() {
            match self.ev(id) {
                Event::Join(a, b) => {
                    stack.push((b, false));
                    stack.push((a, false));
                }
                Event::Values { child, .. }
                | Event::Rule { child, .. }
                | Event::Capture { child, .. }
                | Event::Nest { child, .. } => stack.push((child, false)),
                Event::Source { logical, .. } => {
                    found = Some(logical[0]);
                    break;
                }
                _ => {}
            }
        }
        self.give_stack(stack);
        found
    }
    pub fn has_token_text(&self, mut root: EventId) -> bool {
        loop {
            match self.ev(root) {
                Event::Capture { child, .. }
                | Event::Rule { child, .. }
                | Event::Nest { child, .. }
                | Event::Values { child, .. } => root = child,
                Event::Token { text_span, .. } => return text_span.is_some(),
                _ => return false,
            }
        }
    }
    pub fn text_extent(&self, mut root: EventId, fallback: Span) -> Span {
        loop {
            match self.ev(root) {
                Event::Capture { child, .. }
                | Event::Rule { child, .. }
                | Event::Nest { child, .. }
                | Event::Values { child, .. } => root = child,
                Event::Token {
                    text_span: Some(span),
                    ..
                } => return span,
                _ => return fallback,
            }
        }
    }
    fn text_content_extent(&self, mut root: EventId, fallback: Span) -> Span {
        loop {
            match self.ev(root) {
                Event::Capture { child, .. } | Event::Rule { child, .. } | Event::Values { child, .. } | Event::Nest { child, .. } => root = child,
                Event::Token { content_span, text_span, .. } => return content_span.or(text_span).unwrap_or(fallback),
                _ => return fallback,
            }
        }
    }
    /// capture の値となる Text 節点を作る（D-077: 値は複製せず入力の byte 範囲で持つ）。
    pub fn semantic_text(&mut self, root: EventId, span: Span) -> u32 {
        // Token まで下って text_span / content_span を 1 回の走査で読む
        // （text_extent / text_content_extent / has_token_text と同じ規則）。
        let mut node = root;
        let token = loop {
            match self.ev(node) {
                Event::Capture { child, .. } | Event::Rule { child, .. } | Event::Values { child, .. } | Event::Nest { child, .. } => node = child,
                Event::Token { text_span, content_span, .. } => break Some((text_span, content_span)),
                _ => break None,
            }
        };
        let (extent, content, token_text) = match token {
            Some((Some(text), content)) => (text, content.unwrap_or(text), true),
            Some((None, content)) => (span, content.unwrap_or(span), false),
            None => (span, span, false),
        };
        let value = if token_text { content } else { self.trimmed_range(content) };
        let extent = self.span(extent);
        self.tree.text(extent, value)
    }
    pub fn take_scope(&mut self) -> Vec<(usize, Span)> {
        let mut v = self.scope_pool.pop().unwrap_or_default();
        v.clear();
        v
    }
    pub fn give_scope(&mut self, v: Vec<(usize, Span)>) {
        self.scope_pool.push(v);
    }
    /// scope イベントの capture 出現（trim 済み span）を完了順に集める。
    pub fn scope_captures(&mut self, root: EventId, sites: &[usize], out: &mut Vec<(usize, Span)>) {
        let mut stack = self.take_stack();
        stack.push((root, false));
        while let Some((id, done)) = stack.pop() {
            match self.ev(id) {
                Event::Join(a, b) => {
                    stack.push((b, false));
                    stack.push((a, false));
                }
                Event::Values { child, .. } | Event::Nest { child, .. } => stack.push((child, false)),
                Event::Capture {
                    site, span, child, ..
                } => {
                    if done {
                        if sites.contains(&site) {
                            let text = &self.text[span[0]..span[1]];
                            let leading =
                                text.len() - text.trim_start_matches(|c: char| c <= '\u{20}').len();
                            let len = text.trim_matches(|c: char| c <= '\u{20}').len();
                            out.push((site, [span[0] + leading, span[0] + leading + len]));
                        }
                    } else {
                        stack.push((id, true));
                        stack.push((child, false));
                    }
                }
                _ => {}
            }
        }
        self.give_stack(stack);
    }
}

pub mod lexical_program {
use std::collections::HashMap;

#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    LITERAL,
    ANY,
    EOF,
    BOF,
    BOL,
    EOL,
    RANGE,
    EXCEPT,
    SEQUENCE,
    CHOICE,
    REPEAT,
    LOOK,
    NOT,
    CAPTURE,
    BACKREF,
    SCOPE,
}

#[derive(Clone, Debug)]
pub struct LexicalExpression {
    pub op: Op,
    pub text: &'static str,
    pub min: i32,
    pub max: i32,
    pub children: &'static [LexicalExpression],
}

impl LexicalExpression {
    pub fn match_at(&self, source: &str, start: usize) -> Option<usize> {
        self.run(source, start, &mut HashMap::new())
    }
    fn run<'a>(
        &self,
        s: &'a str,
        p: usize,
        bindings: &mut HashMap<&'static str, &'a str>,
    ) -> Option<usize> {
        let before = bindings.clone();
        let end = self.eval(s, p, bindings);
        if end.is_none() {
            *bindings = before;
        }
        end
    }
    fn eval<'a>(
        &self,
        s: &'a str,
        p: usize,
        bindings: &mut HashMap<&'static str, &'a str>,
    ) -> Option<usize> {
        match self.op {
            Op::LITERAL => s[p..].starts_with(self.text).then_some(p + self.text.len()),
            Op::ANY => s[p..].chars().next().map(|c| p + c.len_utf8()),
            Op::EOF => (p == s.len()).then_some(p),
            Op::BOF => (p == 0).then_some(p),
            Op::BOL => {
                (p == 0 || matches!(s.as_bytes().get(p - 1), Some(b'\r' | b'\n'))).then_some(p)
            }
            Op::EOL => {
                (p == s.len() || matches!(s.as_bytes().get(p), Some(b'\r' | b'\n'))).then_some(p)
            }
            Op::RANGE => s[p..]
                .chars()
                .next()
                .filter(|c| (*c as i32) >= self.min && (*c as i32) <= self.max)
                .map(|c| p + c.len_utf8()),
            Op::EXCEPT => s[p..]
                .chars()
                .next()
                .filter(|c| !self.text.contains(*c))
                .map(|c| p + c.len_utf8()),
            Op::SEQUENCE => self
                .children
                .iter()
                .try_fold(p, |p, child| child.run(s, p, bindings)),
            Op::CHOICE => self
                .children
                .iter()
                .find_map(|child| child.run(s, p, bindings)),
            Op::REPEAT => {
                let mut end = p;
                let mut count = 0;
                while self.max < 0 || count < self.max {
                    let Some(next) = self.children[0].run(s, end, bindings) else {
                        break;
                    };
                    count += 1;
                    assert!(next != end || self.max >= 0, "nullable lexical repeat");
                    end = next;
                }
                (count >= self.min).then_some(end)
            }
            Op::LOOK | Op::NOT => {
                let matched = self.children[0].run(s, p, &mut bindings.clone()).is_some();
                (matched == (self.op == Op::LOOK)).then_some(p)
            }
            Op::CAPTURE => {
                let end = self.children[0].run(s, p, bindings)?;
                bindings.insert(self.text, &s[p..end]);
                Some(end)
            }
            Op::BACKREF => bindings
                .get(self.text)
                .filter(|text| s[p..].starts_with(**text))
                .map(|text| p + text.len()),
            Op::SCOPE => self.children[0].run(s, p, &mut HashMap::new()),
        }
    }
}


}
// LL(1) 認識専用 VM。失敗・予算超過では Session を変更せず参照経路へ戻す。
type Ll1Ranges = &'static [(u32, u32)];
#[derive(Clone, Copy)]
enum Ll1Op {
    Sequence(&'static [usize]),
    Choice(&'static [(Ll1Ranges, usize)]),
    Optional(usize),
    Repeat(usize, u64, Option<u64>),
    Call(usize),
    Literal(&'static str, bool),
    Class(Ll1Ranges),
    Eof,
}
#[derive(Clone, Copy)]
enum Ll1Frame {
    Sequence(&'static [usize], usize),
    Optional(usize),
    Repeat { target: usize, min: u64, max: Option<u64>, count: u64, last: usize },
    Call,
}
fn ll1_contains(ranges: Ll1Ranges, cp: u32) -> bool {
    ranges.iter().any(|&(lo, hi)| lo <= cp && cp <= hi)
}
impl<const DIAG: bool> Session<'_, DIAG> {
    pub fn ll1_run(&self, root: usize, start: usize, scan: impl Fn(usize,usize)->Option<Option<usize>>) -> Option<usize> {
        let mut p = start;
        let mut current = root;
        let mut frames = Vec::with_capacity(32);
        let mut calls = 0usize;
        'enter: loop {
            // 明示 stack の作業量を制限。深い再帰の資源診断は従来経路で確定する。
            if frames.len() >= 256 { return None; }
            let mut ok = true;
            if let Some(end) = scan(current, p) {
                match end { Some(end) => p = end, None => ok = false }
            } else {
            match LL1_TABLE[current] {
                Ll1Op::Sequence(items) => {
                    if let Some(&first) = items.first() {
                        frames.push(Ll1Frame::Sequence(items, 1));
                        current = first;
                        continue;
                    }
                }
                Ll1Op::Choice(rows) => {
                    let cp = self.input.cp_at(p).map(|(c, _)| c as u32);
                    if let Some((_, target)) = rows.iter().find(|(rs, _)| cp.is_some_and(|c| ll1_contains(rs, c))) {
                        current = *target;
                        continue;
                    }
                    ok = false;
                }
                Ll1Op::Optional(target) => {
                    frames.push(Ll1Frame::Optional(p));
                    current = target;
                    continue;
                }
                Ll1Op::Repeat(target, min, max) => {
                    if max == Some(0) { ok = min == 0; }
                    else {
                        frames.push(Ll1Frame::Repeat { target, min, max, count: 0, last: p });
                        current = target;
                        continue;
                    }
                }
                Ll1Op::Call(target) => {
                    if calls >= 32 || self.depth.saturating_add(calls) >= self.options.max_depth { return None; }
                    calls += 1;
                    frames.push(Ll1Frame::Call);
                    current = target;
                    continue;
                }
                Ll1Op::Literal(word, boundary) => {
                    ok = self.input.starts_with(p, word)
                        && !(boundary && self.input.identifier_byte_at(p + word.len()));
                    if ok { p += word.len(); }
                }
                Ll1Op::Class(ranges) => {
                    if let Some((c, n)) = self.input.cp_at(p).filter(|(c, _)| ll1_contains(ranges, *c as u32)) {
                        let _ = c;
                        p += n;
                    } else { ok = false; }
                }
                Ll1Op::Eof => ok = p == self.text.len(),
            }
            }
            loop {
                match frames.pop() {
                    None => return ok.then_some(p),
                    Some(Ll1Frame::Call) => calls -= 1,
                    Some(Ll1Frame::Sequence(items, next)) => {
                        if ok && next < items.len() {
                            frames.push(Ll1Frame::Sequence(items, next + 1));
                            current = items[next];
                            continue 'enter;
                        }
                    }
                    Some(Ll1Frame::Optional(start)) => {
                        if !ok { p = start; ok = true; }
                    }
                    Some(Ll1Frame::Repeat { target, min, max, count, last }) => {
                        if ok {
                            if p == last { return None; }
                            let count = count + 1;
                            if max.is_none_or(|max| count < max) {
                                frames.push(Ll1Frame::Repeat { target, min, max, count, last: p });
                                current = target;
                                continue 'enter;
                            }
                            ok = count >= min;
                        } else {
                            p = last;
                            ok = count >= min;
                        }
                    }
                }
            }
        }
    }
}

static LL1_TABLE:&[Ll1Op]=&[
Ll1Op::Literal("@import",true),
Ll1Op::Literal("from",true),
Ll1Op::Literal("grammar",true),
Ll1Op::Literal("{",false),
Ll1Op::Literal("}",false),
Ll1Op::Literal("@",false),
Ll1Op::Literal(":",false),
Ll1Op::Literal("2",true),
Ll1Op::Literal("{",false),
Ll1Op::Literal("}",false),
Ll1Op::Literal(":",false),
Ll1Op::Literal("token",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal("::=",false),
Ll1Op::Literal(";",false),
Ll1Op::Literal("|",false),
Ll1Op::Call(182),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("[",false),
Ll1Op::Literal("]",false),
Ll1Op::Literal("{",false),
Ll1Op::Literal("}",false),
Ll1Op::Literal("LOOKAHEAD",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("NEGATIVE_LOOKAHEAD",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("CAPTURE",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("SAME_AS",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("CHAR_RANGE",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("NEGATION",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("XID_IDENTIFIER",true),
Ll1Op::Literal("XID_IDENTIFIER",true),
Ll1Op::Literal("UNTIL",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("NEGATION",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("LOOKAHEAD",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("NEGATIVE_LOOKAHEAD",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("CHAR_RANGE",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("CI",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("ADAPTER",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("version",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("ANY",true),
Ll1Op::Literal("EOF",true),
Ll1Op::Literal("EMPTY",true),
Ll1Op::Literal("@root",true),
Ll1Op::Literal("@mapping",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("params",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal("[",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("]",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@eval",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("kind",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("=",false),
Ll1Op::Literal("@whitespace",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@lexicalContext",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("tokens",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal("[",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("]",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("literals",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal("[",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("]",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@interleave",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("profile",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@backref",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("name",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@scopeTree",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("mode",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@declares",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("symbol",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("description",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@catalog",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("context",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@leftAssoc",true),
Ll1Op::Literal("@rightAssoc",true),
Ll1Op::Literal("@longestChoice",true),
Ll1Op::Literal("@uniqueLongestChoice",true),
Ll1Op::Literal("@namePredicate",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("snapshot",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("version",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("name",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("kind",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@predicate",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@predictiveChoice",true),
Ll1Op::Literal("@precedence",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("level",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@doc",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@recovery",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal("sync",true),
Ll1Op::Literal("=",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@skip",true),
Ll1Op::Literal("@commonField",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@enum",true),
Ll1Op::Literal("@",false),
Ll1Op::Literal("|",false),
Ll1Op::Optional(179),
Ll1Op::Call(182),
Ll1Op::Literal("%",false),
Ll1Op::Literal("@",false),
Ll1Op::Choice(&[(&[(43, 43)], 183),(&[(63, 63)], 184),(&[(42, 42)], 185)]),
Ll1Op::Literal("+",false),
Ll1Op::Literal("?",false),
Ll1Op::Literal("*",false),
Ll1Op::Literal("{",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal("}",false),
Ll1Op::Literal("CAPTURE(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("SAME_AS(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("CAPTURE_SCOPE(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("COMMIT(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("LABEL(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("CATCH(",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(",",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("[",false),
Ll1Op::Literal("]",false),
Ll1Op::Literal("{",false),
Ll1Op::Literal("}",false),
Ll1Op::Literal("ERROR",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal("@typeof",true),
Ll1Op::Literal("(",false),
Ll1Op::Literal(")",false),
Ll1Op::Literal(".",false),
];
/// 統合 DFA の bitset 語数（literal 81 個）。0 なら cache を作らない。
const LEX_WORDS:usize=2;
/// 診断を記録しない読み飛ばし cache を持つ trivia policy 数（区切り集合で正規化済み）。
const TRIVIA_POLICIES:usize=1;
/// 全 literal 終端を 1 本にまとめた DFA（trie）。位置 `pos` から 1 回走らせ、
/// 一致した literal の id を `out` の bitset に立てる。長さは id ごとに静的。
fn lex_fill(bytes:&[u8],pos:usize,out:&mut [u64]) {
let mut p=pos;let mut state=0usize;
loop {
let Some(&c)=bytes.get(p) else {return;};
state=match state {
0=>match c {
37=>{out[0]|=1;1},
40=>{out[0]|=2;2},
41=>{out[0]|=4;3},
42=>{out[0]|=8;4},
43=>{out[0]|=16;5},
44=>{out[0]|=32;6},
46=>{out[0]|=64;7},
50=>{out[0]|=128;8},
58=>{out[0]|=256;9},
59=>{out[0]|=1024;12},
61=>{out[0]|=2048;13},
63=>{out[0]|=4096;14},
64=>{out[0]|=8192;15},
65=>218,
67=>227,
69=>262,
76=>273,
78=>287,
83=>307,
85=>315,
88=>320,
91=>{out[0]|=576460752303423488;334},
93=>{out[0]|=1152921504606846976;335},
99=>336,
100=>343,
102=>354,
103=>358,
107=>365,
108=>369,
109=>381,
110=>385,
112=>389,
115=>401,
116=>416,
118=>422,
123=>{out[1]|=16384;429},
124=>{out[1]|=32768;430},
125=>{out[1]|=65536;431},
_=>return,
},
9=>match c {
58=>10,
_=>return,
},
10=>match c {
61=>{out[0]|=512;11},
_=>return,
},
15=>match c {
98=>16,
99=>23,
100=>40,
101=>50,
105=>57,
108=>72,
109=>105,
110=>112,
112=>125,
114=>151,
115=>171,
116=>183,
117=>189,
119=>208,
_=>return,
},
16=>match c {
97=>17,
_=>return,
},
17=>match c {
99=>18,
_=>return,
},
18=>match c {
107=>19,
_=>return,
},
19=>match c {
114=>20,
_=>return,
},
20=>match c {
101=>21,
_=>return,
},
21=>match c {
102=>{out[0]|=16384;22},
_=>return,
},
23=>match c {
97=>24,
111=>30,
_=>return,
},
24=>match c {
116=>25,
_=>return,
},
25=>match c {
97=>26,
_=>return,
},
26=>match c {
108=>27,
_=>return,
},
27=>match c {
111=>28,
_=>return,
},
28=>match c {
103=>{out[0]|=32768;29},
_=>return,
},
30=>match c {
109=>31,
_=>return,
},
31=>match c {
109=>32,
_=>return,
},
32=>match c {
111=>33,
_=>return,
},
33=>match c {
110=>34,
_=>return,
},
34=>match c {
70=>35,
_=>return,
},
35=>match c {
105=>36,
_=>return,
},
36=>match c {
101=>37,
_=>return,
},
37=>match c {
108=>38,
_=>return,
},
38=>match c {
100=>{out[0]|=65536;39},
_=>return,
},
40=>match c {
101=>41,
111=>48,
_=>return,
},
41=>match c {
99=>42,
_=>return,
},
42=>match c {
108=>43,
_=>return,
},
43=>match c {
97=>44,
_=>return,
},
44=>match c {
114=>45,
_=>return,
},
45=>match c {
101=>46,
_=>return,
},
46=>match c {
115=>{out[0]|=131072;47},
_=>return,
},
48=>match c {
99=>{out[0]|=262144;49},
_=>return,
},
50=>match c {
110=>51,
118=>54,
_=>return,
},
51=>match c {
117=>52,
_=>return,
},
52=>match c {
109=>{out[0]|=524288;53},
_=>return,
},
54=>match c {
97=>55,
_=>return,
},
55=>match c {
108=>{out[0]|=1048576;56},
_=>return,
},
57=>match c {
109=>58,
110=>63,
_=>return,
},
58=>match c {
112=>59,
_=>return,
},
59=>match c {
111=>60,
_=>return,
},
60=>match c {
114=>61,
_=>return,
},
61=>match c {
116=>{out[0]|=2097152;62},
_=>return,
},
63=>match c {
116=>64,
_=>return,
},
64=>match c {
101=>65,
_=>return,
},
65=>match c {
114=>66,
_=>return,
},
66=>match c {
108=>67,
_=>return,
},
67=>match c {
101=>68,
_=>return,
},
68=>match c {
97=>69,
_=>return,
},
69=>match c {
118=>70,
_=>return,
},
70=>match c {
101=>{out[0]|=4194304;71},
_=>return,
},
72=>match c {
101=>73,
111=>93,
_=>return,
},
73=>match c {
102=>74,
120=>81,
_=>return,
},
74=>match c {
116=>75,
_=>return,
},
75=>match c {
65=>76,
_=>return,
},
76=>match c {
115=>77,
_=>return,
},
77=>match c {
115=>78,
_=>return,
},
78=>match c {
111=>79,
_=>return,
},
79=>match c {
99=>{out[0]|=8388608;80},
_=>return,
},
81=>match c {
105=>82,
_=>return,
},
82=>match c {
99=>83,
_=>return,
},
83=>match c {
97=>84,
_=>return,
},
84=>match c {
108=>85,
_=>return,
},
85=>match c {
67=>86,
_=>return,
},
86=>match c {
111=>87,
_=>return,
},
87=>match c {
110=>88,
_=>return,
},
88=>match c {
116=>89,
_=>return,
},
89=>match c {
101=>90,
_=>return,
},
90=>match c {
120=>91,
_=>return,
},
91=>match c {
116=>{out[0]|=16777216;92},
_=>return,
},
93=>match c {
110=>94,
_=>return,
},
94=>match c {
103=>95,
_=>return,
},
95=>match c {
101=>96,
_=>return,
},
96=>match c {
115=>97,
_=>return,
},
97=>match c {
116=>98,
_=>return,
},
98=>match c {
67=>99,
_=>return,
},
99=>match c {
104=>100,
_=>return,
},
100=>match c {
111=>101,
_=>return,
},
101=>match c {
105=>102,
_=>return,
},
102=>match c {
99=>103,
_=>return,
},
103=>match c {
101=>{out[0]|=33554432;104},
_=>return,
},
105=>match c {
97=>106,
_=>return,
},
106=>match c {
112=>107,
_=>return,
},
107=>match c {
112=>108,
_=>return,
},
108=>match c {
105=>109,
_=>return,
},
109=>match c {
110=>110,
_=>return,
},
110=>match c {
103=>{out[0]|=67108864;111},
_=>return,
},
112=>match c {
97=>113,
_=>return,
},
113=>match c {
109=>114,
_=>return,
},
114=>match c {
101=>115,
_=>return,
},
115=>match c {
80=>116,
_=>return,
},
116=>match c {
114=>117,
_=>return,
},
117=>match c {
101=>118,
_=>return,
},
118=>match c {
100=>119,
_=>return,
},
119=>match c {
105=>120,
_=>return,
},
120=>match c {
99=>121,
_=>return,
},
121=>match c {
97=>122,
_=>return,
},
122=>match c {
116=>123,
_=>return,
},
123=>match c {
101=>{out[0]|=134217728;124},
_=>return,
},
125=>match c {
114=>126,
_=>return,
},
126=>match c {
101=>127,
_=>return,
},
127=>match c {
99=>128,
100=>135,
_=>return,
},
128=>match c {
101=>129,
_=>return,
},
129=>match c {
100=>130,
_=>return,
},
130=>match c {
101=>131,
_=>return,
},
131=>match c {
110=>132,
_=>return,
},
132=>match c {
99=>133,
_=>return,
},
133=>match c {
101=>{out[0]|=268435456;134},
_=>return,
},
135=>match c {
105=>136,
_=>return,
},
136=>match c {
99=>137,
_=>return,
},
137=>match c {
97=>138,
116=>141,
_=>return,
},
138=>match c {
116=>139,
_=>return,
},
139=>match c {
101=>{out[0]|=536870912;140},
_=>return,
},
141=>match c {
105=>142,
_=>return,
},
142=>match c {
118=>143,
_=>return,
},
143=>match c {
101=>144,
_=>return,
},
144=>match c {
67=>145,
_=>return,
},
145=>match c {
104=>146,
_=>return,
},
146=>match c {
111=>147,
_=>return,
},
147=>match c {
105=>148,
_=>return,
},
148=>match c {
99=>149,
_=>return,
},
149=>match c {
101=>{out[0]|=1073741824;150},
_=>return,
},
151=>match c {
101=>152,
105=>159,
111=>168,
_=>return,
},
152=>match c {
99=>153,
_=>return,
},
153=>match c {
111=>154,
_=>return,
},
154=>match c {
118=>155,
_=>return,
},
155=>match c {
101=>156,
_=>return,
},
156=>match c {
114=>157,
_=>return,
},
157=>match c {
121=>{out[0]|=2147483648;158},
_=>return,
},
159=>match c {
103=>160,
_=>return,
},
160=>match c {
104=>161,
_=>return,
},
161=>match c {
116=>162,
_=>return,
},
162=>match c {
65=>163,
_=>return,
},
163=>match c {
115=>164,
_=>return,
},
164=>match c {
115=>165,
_=>return,
},
165=>match c {
111=>166,
_=>return,
},
166=>match c {
99=>{out[0]|=4294967296;167},
_=>return,
},
168=>match c {
111=>169,
_=>return,
},
169=>match c {
116=>{out[0]|=8589934592;170},
_=>return,
},
171=>match c {
99=>172,
107=>180,
_=>return,
},
172=>match c {
111=>173,
_=>return,
},
173=>match c {
112=>174,
_=>return,
},
174=>match c {
101=>175,
_=>return,
},
175=>match c {
84=>176,
_=>return,
},
176=>match c {
114=>177,
_=>return,
},
177=>match c {
101=>178,
_=>return,
},
178=>match c {
101=>{out[0]|=17179869184;179},
_=>return,
},
180=>match c {
105=>181,
_=>return,
},
181=>match c {
112=>{out[0]|=34359738368;182},
_=>return,
},
183=>match c {
121=>184,
_=>return,
},
184=>match c {
112=>185,
_=>return,
},
185=>match c {
101=>186,
_=>return,
},
186=>match c {
111=>187,
_=>return,
},
187=>match c {
102=>{out[0]|=68719476736;188},
_=>return,
},
189=>match c {
110=>190,
_=>return,
},
190=>match c {
105=>191,
_=>return,
},
191=>match c {
113=>192,
_=>return,
},
192=>match c {
117=>193,
_=>return,
},
193=>match c {
101=>194,
_=>return,
},
194=>match c {
76=>195,
_=>return,
},
195=>match c {
111=>196,
_=>return,
},
196=>match c {
110=>197,
_=>return,
},
197=>match c {
103=>198,
_=>return,
},
198=>match c {
101=>199,
_=>return,
},
199=>match c {
115=>200,
_=>return,
},
200=>match c {
116=>201,
_=>return,
},
201=>match c {
67=>202,
_=>return,
},
202=>match c {
104=>203,
_=>return,
},
203=>match c {
111=>204,
_=>return,
},
204=>match c {
105=>205,
_=>return,
},
205=>match c {
99=>206,
_=>return,
},
206=>match c {
101=>{out[0]|=137438953472;207},
_=>return,
},
208=>match c {
104=>209,
_=>return,
},
209=>match c {
105=>210,
_=>return,
},
210=>match c {
116=>211,
_=>return,
},
211=>match c {
101=>212,
_=>return,
},
212=>match c {
115=>213,
_=>return,
},
213=>match c {
112=>214,
_=>return,
},
214=>match c {
97=>215,
_=>return,
},
215=>match c {
99=>216,
_=>return,
},
216=>match c {
101=>{out[0]|=274877906944;217},
_=>return,
},
218=>match c {
68=>219,
78=>225,
_=>return,
},
219=>match c {
65=>220,
_=>return,
},
220=>match c {
80=>221,
_=>return,
},
221=>match c {
84=>222,
_=>return,
},
222=>match c {
69=>223,
_=>return,
},
223=>match c {
82=>{out[0]|=549755813888;224},
_=>return,
},
225=>match c {
89=>{out[0]|=1099511627776;226},
_=>return,
},
227=>match c {
65=>228,
72=>246,
73=>{out[0]|=70368744177664;255},
79=>256,
_=>return,
},
228=>match c {
80=>229,
84=>242,
_=>return,
},
229=>match c {
84=>230,
_=>return,
},
230=>match c {
85=>231,
_=>return,
},
231=>match c {
82=>232,
_=>return,
},
232=>match c {
69=>{out[0]|=2199023255552;233},
_=>return,
},
233=>match c {
40=>{out[0]|=4398046511104;234},
95=>235,
_=>return,
},
235=>match c {
83=>236,
_=>return,
},
236=>match c {
67=>237,
_=>return,
},
237=>match c {
79=>238,
_=>return,
},
238=>match c {
80=>239,
_=>return,
},
239=>match c {
69=>240,
_=>return,
},
240=>match c {
40=>{out[0]|=8796093022208;241},
_=>return,
},
242=>match c {
67=>243,
_=>return,
},
243=>match c {
72=>244,
_=>return,
},
244=>match c {
40=>{out[0]|=17592186044416;245},
_=>return,
},
246=>match c {
65=>247,
_=>return,
},
247=>match c {
82=>248,
_=>return,
},
248=>match c {
95=>249,
_=>return,
},
249=>match c {
82=>250,
_=>return,
},
250=>match c {
65=>251,
_=>return,
},
251=>match c {
78=>252,
_=>return,
},
252=>match c {
71=>253,
_=>return,
},
253=>match c {
69=>{out[0]|=35184372088832;254},
_=>return,
},
256=>match c {
77=>257,
_=>return,
},
257=>match c {
77=>258,
_=>return,
},
258=>match c {
73=>259,
_=>return,
},
259=>match c {
84=>260,
_=>return,
},
260=>match c {
40=>{out[0]|=140737488355328;261},
_=>return,
},
262=>match c {
77=>263,
79=>267,
82=>269,
_=>return,
},
263=>match c {
80=>264,
_=>return,
},
264=>match c {
84=>265,
_=>return,
},
265=>match c {
89=>{out[0]|=281474976710656;266},
_=>return,
},
267=>match c {
70=>{out[0]|=562949953421312;268},
_=>return,
},
269=>match c {
82=>270,
_=>return,
},
270=>match c {
79=>271,
_=>return,
},
271=>match c {
82=>{out[0]|=1125899906842624;272},
_=>return,
},
273=>match c {
65=>274,
79=>279,
_=>return,
},
274=>match c {
66=>275,
_=>return,
},
275=>match c {
69=>276,
_=>return,
},
276=>match c {
76=>277,
_=>return,
},
277=>match c {
40=>{out[0]|=2251799813685248;278},
_=>return,
},
279=>match c {
79=>280,
_=>return,
},
280=>match c {
75=>281,
_=>return,
},
281=>match c {
65=>282,
_=>return,
},
282=>match c {
72=>283,
_=>return,
},
283=>match c {
69=>284,
_=>return,
},
284=>match c {
65=>285,
_=>return,
},
285=>match c {
68=>{out[0]|=4503599627370496;286},
_=>return,
},
287=>match c {
69=>288,
_=>return,
},
288=>match c {
71=>289,
_=>return,
},
289=>match c {
65=>290,
_=>return,
},
290=>match c {
84=>291,
_=>return,
},
291=>match c {
73=>292,
_=>return,
},
292=>match c {
79=>293,
86=>295,
_=>return,
},
293=>match c {
78=>{out[0]|=9007199254740992;294},
_=>return,
},
295=>match c {
69=>296,
_=>return,
},
296=>match c {
95=>297,
_=>return,
},
297=>match c {
76=>298,
_=>return,
},
298=>match c {
79=>299,
_=>return,
},
299=>match c {
79=>300,
_=>return,
},
300=>match c {
75=>301,
_=>return,
},
301=>match c {
65=>302,
_=>return,
},
302=>match c {
72=>303,
_=>return,
},
303=>match c {
69=>304,
_=>return,
},
304=>match c {
65=>305,
_=>return,
},
305=>match c {
68=>{out[0]|=18014398509481984;306},
_=>return,
},
307=>match c {
65=>308,
_=>return,
},
308=>match c {
77=>309,
_=>return,
},
309=>match c {
69=>310,
_=>return,
},
310=>match c {
95=>311,
_=>return,
},
311=>match c {
65=>312,
_=>return,
},
312=>match c {
83=>{out[0]|=36028797018963968;313},
_=>return,
},
313=>match c {
40=>{out[0]|=72057594037927936;314},
_=>return,
},
315=>match c {
78=>316,
_=>return,
},
316=>match c {
84=>317,
_=>return,
},
317=>match c {
73=>318,
_=>return,
},
318=>match c {
76=>{out[0]|=144115188075855872;319},
_=>return,
},
320=>match c {
73=>321,
_=>return,
},
321=>match c {
68=>322,
_=>return,
},
322=>match c {
95=>323,
_=>return,
},
323=>match c {
73=>324,
_=>return,
},
324=>match c {
68=>325,
_=>return,
},
325=>match c {
69=>326,
_=>return,
},
326=>match c {
78=>327,
_=>return,
},
327=>match c {
84=>328,
_=>return,
},
328=>match c {
73=>329,
_=>return,
},
329=>match c {
70=>330,
_=>return,
},
330=>match c {
73=>331,
_=>return,
},
331=>match c {
69=>332,
_=>return,
},
332=>match c {
82=>{out[0]|=288230376151711744;333},
_=>return,
},
336=>match c {
111=>337,
_=>return,
},
337=>match c {
110=>338,
_=>return,
},
338=>match c {
116=>339,
_=>return,
},
339=>match c {
101=>340,
_=>return,
},
340=>match c {
120=>341,
_=>return,
},
341=>match c {
116=>{out[0]|=2305843009213693952;342},
_=>return,
},
343=>match c {
101=>344,
_=>return,
},
344=>match c {
115=>345,
_=>return,
},
345=>match c {
99=>346,
_=>return,
},
346=>match c {
114=>347,
_=>return,
},
347=>match c {
105=>348,
_=>return,
},
348=>match c {
112=>349,
_=>return,
},
349=>match c {
116=>350,
_=>return,
},
350=>match c {
105=>351,
_=>return,
},
351=>match c {
111=>352,
_=>return,
},
352=>match c {
110=>{out[0]|=4611686018427387904;353},
_=>return,
},
354=>match c {
114=>355,
_=>return,
},
355=>match c {
111=>356,
_=>return,
},
356=>match c {
109=>{out[0]|=9223372036854775808;357},
_=>return,
},
358=>match c {
114=>359,
_=>return,
},
359=>match c {
97=>360,
_=>return,
},
360=>match c {
109=>361,
_=>return,
},
361=>match c {
109=>362,
_=>return,
},
362=>match c {
97=>363,
_=>return,
},
363=>match c {
114=>{out[1]|=1;364},
_=>return,
},
365=>match c {
105=>366,
_=>return,
},
366=>match c {
110=>367,
_=>return,
},
367=>match c {
100=>{out[1]|=2;368},
_=>return,
},
369=>match c {
101=>370,
105=>374,
_=>return,
},
370=>match c {
118=>371,
_=>return,
},
371=>match c {
101=>372,
_=>return,
},
372=>match c {
108=>{out[1]|=4;373},
_=>return,
},
374=>match c {
116=>375,
_=>return,
},
375=>match c {
101=>376,
_=>return,
},
376=>match c {
114=>377,
_=>return,
},
377=>match c {
97=>378,
_=>return,
},
378=>match c {
108=>379,
_=>return,
},
379=>match c {
115=>{out[1]|=8;380},
_=>return,
},
381=>match c {
111=>382,
_=>return,
},
382=>match c {
100=>383,
_=>return,
},
383=>match c {
101=>{out[1]|=16;384},
_=>return,
},
385=>match c {
97=>386,
_=>return,
},
386=>match c {
109=>387,
_=>return,
},
387=>match c {
101=>{out[1]|=32;388},
_=>return,
},
389=>match c {
97=>390,
114=>395,
_=>return,
},
390=>match c {
114=>391,
_=>return,
},
391=>match c {
97=>392,
_=>return,
},
392=>match c {
109=>393,
_=>return,
},
393=>match c {
115=>{out[1]|=64;394},
_=>return,
},
395=>match c {
111=>396,
_=>return,
},
396=>match c {
102=>397,
_=>return,
},
397=>match c {
105=>398,
_=>return,
},
398=>match c {
108=>399,
_=>return,
},
399=>match c {
101=>{out[1]|=128;400},
_=>return,
},
401=>match c {
110=>402,
121=>409,
_=>return,
},
402=>match c {
97=>403,
_=>return,
},
403=>match c {
112=>404,
_=>return,
},
404=>match c {
115=>405,
_=>return,
},
405=>match c {
104=>406,
_=>return,
},
406=>match c {
111=>407,
_=>return,
},
407=>match c {
116=>{out[1]|=256;408},
_=>return,
},
409=>match c {
109=>410,
110=>414,
_=>return,
},
410=>match c {
98=>411,
_=>return,
},
411=>match c {
111=>412,
_=>return,
},
412=>match c {
108=>{out[1]|=512;413},
_=>return,
},
414=>match c {
99=>{out[1]|=1024;415},
_=>return,
},
416=>match c {
111=>417,
_=>return,
},
417=>match c {
107=>418,
_=>return,
},
418=>match c {
101=>419,
_=>return,
},
419=>match c {
110=>{out[1]|=2048;420},
_=>return,
},
420=>match c {
115=>{out[1]|=4096;421},
_=>return,
},
422=>match c {
101=>423,
_=>return,
},
423=>match c {
114=>424,
_=>return,
},
424=>match c {
115=>425,
_=>return,
},
425=>match c {
105=>426,
_=>return,
},
426=>match c {
111=>427,
_=>return,
},
427=>match c {
110=>{out[1]|=8192;428},
_=>return,
},
_=>return,
};
p+=1;
}
}

use super::ast::*;
const HAS_RECOVERY:bool=false;
const HAS_SOURCES:bool=false;
const SCOPE_MODES:&[&str]=&["sameRuleText"];
const HAS_SCOPE:bool=true;
const RULES:&[&str]=&["UBNF::UBNFFile", "UBNF::ImportDecl", "UBNF::GrammarDecl", "UBNF::GlobalSetting", "UBNF::SettingValue", "UBNF::StringSettingValue", "UBNF::BlockSettingValue", "UBNF::KeyValuePair", "UBNF::TokenDecl", "UBNF::DeclarativeTokenValue", "UBNF::LexicalBody", "UBNF::LexicalSequence", "UBNF::LexicalElement", "UBNF::LexicalAtom", "UBNF::LexicalLiteral", "UBNF::LexicalGroup", "UBNF::LexicalOptional", "UBNF::LexicalRepeat", "UBNF::LexicalLookahead", "UBNF::LexicalNegativeLookahead", "UBNF::LexicalCapture", "UBNF::LexicalSameAs", "UBNF::LexicalRange", "UBNF::LexicalNegation", "UBNF::LexicalXidIdentifier", "UBNF::LexicalReference", "UBNF::TokenValue", "UBNF::UntilExpression", "UBNF::NegationExpression", "UBNF::LookaheadExpression", "UBNF::NegativeLookaheadExpression", "UBNF::CharRangeExpression", "UBNF::CIExpression", "UBNF::AdapterExpression", "UBNF::AnyExpression", "UBNF::EofExpression", "UBNF::EmptyExpression", "UBNF::RuleDecl", "UBNF::Annotation", "UBNF::RootAnnotation", "UBNF::MappingAnnotation", "UBNF::EvalAnnotation", "UBNF::EvalParam", "UBNF::WhitespaceAnnotation", "UBNF::LexicalContextAnnotation", "UBNF::InterleaveAnnotation", "UBNF::BackrefAnnotation", "UBNF::ScopeTreeAnnotation", "UBNF::DeclaresAnnotation", "UBNF::CatalogAnnotation", "UBNF::LeftAssocAnnotation", "UBNF::RightAssocAnnotation", "UBNF::LongestChoiceAnnotation", "UBNF::UniqueLongestChoiceAnnotation", "UBNF::NamePredicateAnnotation", "UBNF::PredicateAnnotation", "UBNF::PredictiveChoiceAnnotation", "UBNF::PrecedenceAnnotation", "UBNF::DocAnnotation", "UBNF::RecoveryAnnotation", "UBNF::SkipAnnotation", "UBNF::CommonFieldAnnotation", "UBNF::EnumAnnotation", "UBNF::SimpleAnnotation", "UBNF::ChoiceBody", "UBNF::SequenceBody", "UBNF::AnnotatedElement", "UBNF::PostfixQuantifier", "UBNF::BoundedQuantifier", "UBNF::AtomicElement", "UBNF::OwnedCaptureElement", "UBNF::ReplayElement", "UBNF::CaptureScopeElement", "UBNF::CommitElement", "UBNF::LabelElement", "UBNF::CatchElement", "UBNF::GroupElement", "UBNF::OptionalElement", "UBNF::RepeatElement", "UBNF::ErrorElement", "UBNF::TerminalElement", "UBNF::QuantifiedRef", "UBNF::TypeofElement", "UBNF::DottedIdentifier", "UBNF::RuleBody"];
const EXPRESSIONS:&[&str]=&["expr:unlaxer-dsl/grammar/ubnf.ubnf:1725:1740:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:1725:1740:body/0/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:1727:1738:body/0/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:1898:1939:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:1898:1907:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:1908:1918:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:1926:1932:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:1933:1939:body/3/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2079:2266:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2079:2088:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2089:2099:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2111:2114:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2122:2136:body/3/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2124:2134:body/3/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2156:2173:body/4/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2158:2171:body/4/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2191:2212:body/5/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2193:2202:body/5/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2219:2258:body/6/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2221:2248:body/6/0/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2221:2229:body/6/0/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2239:2248:body/6/0/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2263:2266:body/7/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2366:2402:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2366:2369:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2370:2380:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2386:2389:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2390:2402:body/3/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2441:2484:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2441:2459:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2467:2484:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2563:2587:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2563:2587:body/0/group", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2564:2586:body/0/0/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2564:2580:body/0/0/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2583:2586:body/0/0/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2672:2705:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2672:2675:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2676:2692:body/1/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2678:2690:body/1/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2702:2705:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2777:2803:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2777:2787:body/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2793:2796:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2797:2803:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2945:3036:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2945:2952:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2953:2963:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2974:3036:body/2/group", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2976:3027:body/2/0/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2976:2990:body/2/0/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2976:2979:body/2/0/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2980:2990:body/2/0/0/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3000:3027:body/2/0/1/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3000:3005:body/2/0/1/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3006:3027:body/2/0/1/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3119:3142:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3119:3130:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3139:3142:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3212:3279:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3212:3227:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3242:3279:body/1/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3244:3263:body/1/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3244:3247:body/1/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3248:3263:body/1/0/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3351:3366:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3351:3366:body/0/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3351:3365:body/0/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3459:3535:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3459:3470:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3477:3535:body/1/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3479:3525:body/1/0/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3479:3496:body/1/0/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3508:3525:body/1/0/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3562:3823:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3562:3576:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3583:3595:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3602:3617:body/2/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3624:3637:body/3/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3644:3660:body/4/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3667:3691:body/5/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3698:3712:body/6/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3719:3732:body/7/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3739:3751:body/8/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3758:3773:body/9/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3780:3800:body/10/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3807:3823:body/11/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3890:3896:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3890:3896:body/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3965:3990:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3965:3968:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3969:3980:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3987:3990:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4058:4083:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4058:4061:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4062:4073:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4080:4083:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4147:4172:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4147:4150:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4151:4162:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4169:4172:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4242:4279:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4242:4253:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4254:4257:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4258:4269:body/2/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4276:4279:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4365:4411:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4365:4385:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4386:4389:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4390:4401:body/2/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4408:4411:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4483:4539:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4483:4492:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4493:4496:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4497:4507:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4514:4517:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4518:4529:body/4/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4536:4539:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4603:4637:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4603:4612:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4613:4616:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4617:4627:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4634:4637:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4703:4751:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4703:4715:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4716:4719:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4720:4726:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4732:4735:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4736:4742:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4748:4751:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4820:4852:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4820:4830:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4831:4834:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4835:4841:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4849:4852:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4915:4931:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4915:4931:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5001:5017:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5001:5017:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5074:5361:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5074:5089:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5097:5115:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5123:5142:body/2/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5150:5177:body/3/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5185:5204:body/4/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5212:5224:body/5/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5232:5249:body/6/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5257:5270:body/7/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5278:5291:body/8/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5299:5314:body/9/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5322:5338:body/10/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5345:5361:body/11/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5465:5499:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5465:5472:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5473:5476:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5477:5483:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5496:5499:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5602:5634:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5602:5612:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5613:5616:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5617:5623:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5631:5634:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5744:5779:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5744:5755:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5756:5759:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5760:5766:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5776:5779:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5914:5958:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5914:5934:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5935:5938:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5939:5945:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5955:5958:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6068:6116:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6068:6080:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6081:6084:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6085:6091:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6097:6100:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6101:6107:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6113:6116:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6202:6227:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6202:6206:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6207:6210:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6211:6217:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6224:6227:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6356:6428:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6356:6365:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6366:6369:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6370:6376:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6381:6384:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6385:6394:body/4/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6395:6398:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6399:6415:body/6/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6425:6428:body/7/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6491:6496:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6491:6496:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6559:6564:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6559:6564:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6633:6640:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6633:6640:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6831:6915:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6831:6845:body/0/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6833:6843:body/0/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6864:6874:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6886:6891:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6892:6900:body/3/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6912:6915:body/4/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6971:7607:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6971:6985:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6993:7010:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7018:7032:body/2/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7040:7060:body/3/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7068:7088:body/4/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7096:7120:body/5/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7128:7145:body/6/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7153:7172:body/7/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7180:7198:body/8/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7206:7223:body/9/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7231:7250:body/10/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7258:7278:body/11/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7286:7309:body/12/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7317:7346:body/13/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7353:7376:body/14/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7383:7402:body/15/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7409:7435:body/16/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7443:7463:body/17/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7471:7484:body/18/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7492:7510:body/19/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7518:7532:body/20/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7540:7561:body/21/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7569:7583:body/22/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7591:7607:body/23/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7662:7669:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7662:7669:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7767:7915:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7767:7777:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7778:7781:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7789:7805:body/2/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7824:7906:body/3/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7826:7904:body/3/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7826:7829:body/3/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7830:7838:body/3/0/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7839:7842:body/3/0/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7843:7846:body/3/0/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7847:7857:body/3/0/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7870:7900:body/3/0/5/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7872:7886:body/3/0/5/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7872:7875:body/3/0/5/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7876:7886:body/3/0/5/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7901:7904:body/3/0/6/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7912:7915:body/4/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7993:8058:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7993:8000:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8001:8004:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8005:8011:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8012:8015:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8016:8022:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8029:8054:body/5/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8031:8044:body/5/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8031:8034:body/5/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8035:8044:body/5/0/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8055:8058:body/6/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8124:8150:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8124:8134:body/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8140:8143:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8144:8150:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8240:8283:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8240:8253:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8254:8283:body/1/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8256:8281:body/1/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8256:8259:body/1/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8260:8270:body/1/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8278:8281:body/1/0/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8384:8549:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8384:8401:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8402:8405:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8406:8414:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8415:8418:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8419:8422:body/4/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8423:8464:body/5/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8425:8462:body/5/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8425:8431:body/5/0/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8440:8462:body/5/0/1/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8442:8452:body/5/0/1/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8442:8445:body/5/0/1/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8446:8452:body/5/0/1/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8465:8468:body/6/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8469:8545:body/7/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8471:8543:body/7/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8471:8474:body/7/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8475:8485:body/7/0/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8486:8489:body/7/0/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8490:8493:body/7/0/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8494:8539:body/7/0/4/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8496:8537:body/7/0/4/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8496:8502:body/7/0/4/0/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8513:8537:body/7/0/4/0/1/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8515:8525:body/7/0/4/0/1/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8515:8518:body/7/0/4/0/1/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8519:8525:body/7/0/4/0/1/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8540:8543:body/7/0/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8546:8549:body/8/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8634:8689:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8634:8647:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8648:8651:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8652:8661:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8662:8665:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8666:8676:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8686:8689:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8765:8811:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8765:8775:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8776:8779:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8780:8786:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8787:8790:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8791:8801:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8808:8811:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8891:8939:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8891:8903:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8904:8907:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8908:8914:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8915:8918:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8919:8929:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8936:8939:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9032:9133:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9032:9043:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9044:9047:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9048:9056:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9057:9060:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9061:9071:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9080:9129:body/5/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9082:9114:body/5/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9082:9085:body/5/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9086:9099:body/5/0/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9100:9103:body/5/0/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9104:9114:body/5/0/3/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9130:9133:body/6/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9212:9260:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9212:9222:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9223:9226:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9227:9236:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9237:9240:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9241:9247:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9257:9260:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9325:9337:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9325:9337:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9404:9417:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9404:9417:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9490:9506:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9490:9506:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9589:9611:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9589:9611:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9721:9867:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9721:9737:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9738:9741:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9742:9752:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9753:9756:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9757:9763:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9774:9777:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9778:9787:body/6/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9788:9791:body/7/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9792:9798:body/8/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9808:9811:body/9/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9812:9818:body/10/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9819:9822:body/11/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9823:9829:body/12/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9836:9839:body/13/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9840:9846:body/14/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9847:9850:body/15/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9851:9857:body/16/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9864:9867:body/17/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9944:9977:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9944:9956:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9957:9960:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9961:9967:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9974:9977:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10055:10074:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10055:10074:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10157:10214:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10157:10170:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10171:10174:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10175:10182:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10183:10186:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10187:10203:body/4/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10211:10214:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10282:10309:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10282:10288:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10289:10292:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10293:10299:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10306:10309:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10399:10471:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10399:10410:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10411:10414:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10415:10467:body/2/group", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10417:10459:body/2/0/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10417:10434:body/2/0/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10417:10423:body/2/0/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10424:10427:body/2/0/0/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10428:10434:body/2/0/0/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10449:10459:body/2/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10468:10471:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10526:10533:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10526:10533:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10696:10772:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10696:10710:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10711:10714:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10715:10725:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10738:10768:body/3/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10740:10754:body/3/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10740:10743:body/3/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10744:10754:body/3/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10769:10772:body/4/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10880:10887:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10880:10887:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10961:10975:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10961:10964:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10965:10975:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11095:11156:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11095:11107:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11122:11156:body/1/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11124:11140:body/1/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11124:11127:body/1/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11128:11140:body/1/0/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11242:11259:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11242:11259:body/0/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11242:11258:body/0/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11450:11692:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11450:11485:body/0/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11452:11465:body/0/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11493:11506:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11523:11553:body/2/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11525:11542:body/2/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11561:11590:body/3/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11563:11580:body/3/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11598:11630:body/4/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11600:11617:body/4/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11600:11603:body/4/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11604:11617:body/4/0/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11661:11692:body/5/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11663:11677:body/5/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11663:11666:body/5/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11667:11677:body/5/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11741:11756:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11741:11744:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11747:11750:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11753:11756:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11920:11989:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11920:11923:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11924:11940:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11946:11985:body/2/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11948:11983:body/2/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11948:11951:body/2/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11958:11983:body/2/0/1/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11960:11976:body/2/0/1/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11986:11989:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12136:12385:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12136:12155:body/0/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12162:12175:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12182:12201:body/2/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12208:12221:body/3/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12228:12240:body/4/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12247:12259:body/5/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12266:12278:body/6/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12285:12300:body/7/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12308:12321:body/8/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12329:12341:body/9/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12349:12364:body/10/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12372:12385:body/11/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12469:12519:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12469:12479:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12480:12490:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12497:12500:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12501:12509:body/3/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12516:12519:body/4/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12584:12615:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12584:12594:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12595:12605:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12612:12615:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12692:12727:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12692:12708:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12709:12717:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12724:12727:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12984:13036:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12984:12993:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12994:13002:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13009:13032:body/2/optional", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13011:13021:body/2/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13011:13014:body/2/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13015:13021:body/2/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13033:13036:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13109:13158:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13109:13117:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13118:13128:body/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13136:13139:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13140:13148:body/3/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13155:13158:body/4/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13245:13332:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13245:13253:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13254:13262:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13269:13272:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13273:13281:body/3/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13302:13328:body/4/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13304:13318:body/4/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13304:13307:body/4/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13308:13318:body/4/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13329:13332:body/5/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13422:13444:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13422:13425:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13426:13434:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13441:13444:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13534:13556:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13534:13537:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13538:13546:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13553:13556:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13647:13669:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13647:13650:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13651:13659:body/1/ruleRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13666:13669:body/2/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13769:13800:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13769:13776:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13777:13780:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13781:13787:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13797:13800:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13895:13901:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13895:13901:body/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14232:14287:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14232:14246:body/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14247:14276:body/1/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14249:14274:body/1/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14249:14259:body/1/0/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14271:14274:body/1/0/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14277:14287:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14414:14455:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14414:14423:body/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14424:14427:body/1/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14428:14438:body/2/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14452:14455:body/3/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14559:14602:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14559:14569:body/0/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14577:14602:body/1/repeat", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14579:14593:body/1/0/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14579:14582:body/1/0/0/literal", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14583:14593:body/1/0/1/tokenRef", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14660:14670:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14660:14670:body/0/ruleRef"];
const BODIES:&[&str]=&["expr:unlaxer-dsl/grammar/ubnf.ubnf:1725:1740:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:1898:1939:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2079:2266:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2366:2402:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2441:2484:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2563:2587:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2672:2705:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2777:2803:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:2945:3036:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3119:3142:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3212:3279:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3351:3366:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3459:3535:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3562:3823:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3890:3896:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:3965:3990:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4058:4083:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4147:4172:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4242:4279:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4365:4411:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4483:4539:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4603:4637:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4703:4751:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4820:4852:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:4915:4931:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5001:5017:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5074:5361:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5465:5499:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5602:5634:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5744:5779:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:5914:5958:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6068:6116:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6202:6227:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6356:6428:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6491:6496:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6559:6564:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6633:6640:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6831:6915:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:6971:7607:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7662:7669:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7767:7915:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:7993:8058:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8124:8150:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8240:8283:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8384:8549:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8634:8689:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8765:8811:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:8891:8939:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9032:9133:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9212:9260:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9325:9337:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9404:9417:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9490:9506:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9589:9611:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9721:9867:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:9944:9977:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10055:10074:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10157:10214:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10282:10309:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10399:10471:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10526:10533:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10696:10772:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10880:10887:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:10961:10975:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11095:11156:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11242:11259:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11450:11692:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11741:11756:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:11920:11989:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12136:12385:body/choice", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12469:12519:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12584:12615:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12692:12727:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:12984:13036:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13109:13158:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13245:13332:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13422:13444:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13534:13556:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13647:13669:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13769:13800:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:13895:13901:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14232:14287:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14414:14455:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14559:14602:body/seq", "expr:unlaxer-dsl/grammar/ubnf.ubnf:14660:14670:body/seq"];
const RULE_NODE:&[bool]=&[true, true, true, true, false, true, true, true, true, true, true, true, true, false, true, true, true, true, true, true, true, true, true, true, true, true, false, true, true, true, true, true, true, true, true, true, true, true, false, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, true, false, true, false, true, true, true, true, true, true, true, true, true, true, true, true, true, true, false];
const RULE_SLOTS:&[u32]=&[2, 2, 9, 2, 0, 1, 2, 2, 2, 1, 2, 2, 3, 0, 1, 1, 1, 1, 1, 1, 2, 1, 2, 1, 0, 1, 0, 1, 1, 1, 1, 2, 1, 2, 0, 0, 0, 4, 0, 0, 3, 3, 2, 1, 4, 1, 1, 1, 2, 1, 0, 0, 0, 0, 4, 1, 0, 1, 1, 2, 0, 2, 0, 1, 2, 2, 6, 0, 3, 0, 2, 1, 1, 2, 2, 4, 1, 1, 1, 1, 1, 3, 1, 2, 0];
const SITES:&[(&str,&str)]=&[("expr:unlaxer-dsl/grammar/ubnf.ubnf:1725:1740:body/0/repeat/capture/0", "grammars"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:1908:1918:body/1/tokenRef/capture/0", "alias"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:1933:1939:body/3/tokenRef/capture/0", "path"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2089:2099:body/1/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2122:2136:body/3/repeat/capture/0", "imports"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2156:2173:body/4/repeat/capture/0", "settings"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2193:2202:body/5/0/ruleRef/capture/0", "tokens"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2221:2229:body/6/0/0/ruleRef/capture/0", "rules"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2239:2248:body/6/0/1/ruleRef/capture/0", "tokens"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2370:2380:body/1/tokenRef/capture/0", "key"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2390:2402:body/3/ruleRef/capture/0", "value"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2563:2587:body/0/group/capture/0", "value"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2676:2692:body/1/repeat/capture/0", "entries"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2777:2787:body/0/tokenRef/capture/0", "key"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2797:2803:body/2/tokenRef/capture/0", "value"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2953:2963:body/1/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:2980:2990:body/2/0/0/1/ruleRef/capture/0", "value"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3006:3027:body/2/0/1/1/ruleRef/capture/0", "value"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3119:3130:body/0/ruleRef/capture/0", "source"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3212:3227:body/0/ruleRef/capture/0", "alternatives"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3248:3263:body/1/0/1/ruleRef/capture/0", "alternatives"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3351:3366:body/0/repeat/capture/0", "elements"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3459:3470:body/0/ruleRef/capture/0", "atom"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3479:3496:body/1/0/0/ruleRef/capture/0", "postfix"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3508:3525:body/1/0/1/ruleRef/capture/0", "bounds"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3890:3896:body/0/tokenRef/capture/0", "value"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:3969:3980:body/1/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4062:4073:body/1/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4151:4162:body/1/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4258:4269:body/2/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4390:4401:body/2/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4497:4507:body/2/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4518:4529:body/4/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4617:4627:body/2/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4720:4726:body/2/tokenRef/capture/0", "min"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4736:4742:body/4/tokenRef/capture/0", "max"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:4835:4841:body/2/tokenRef/capture/0", "chars"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:5001:5017:body/0/ruleRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:5477:5483:body/2/tokenRef/capture/0", "terminator"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:5617:5623:body/2/tokenRef/capture/0", "chars"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:5760:5766:body/2/tokenRef/capture/0", "pattern"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:5939:5945:body/2/tokenRef/capture/0", "pattern"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:6085:6091:body/2/tokenRef/capture/0", "min"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:6101:6107:body/4/tokenRef/capture/0", "max"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:6211:6217:body/2/tokenRef/capture/0", "word"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:6370:6376:body/2/tokenRef/capture/0", "id"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:6399:6415:body/6/tokenRef/capture/0", "version"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:6831:6845:body/0/repeat/capture/0", "annotations"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:6864:6874:body/1/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:6892:6900:body/3/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:7789:7805:body/2/ruleRef/capture/0", "className"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:7847:7857:body/3/0/4/tokenRef/capture/0", "paramNames"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:7876:7886:body/3/0/5/0/1/tokenRef/capture/0", "paramNames"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8016:8022:body/4/tokenRef/capture/0", "kind"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8035:8044:body/5/0/1/ruleRef/capture/0", "params"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8124:8134:body/0/tokenRef/capture/0", "key"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8144:8150:body/2/tokenRef/capture/0", "value"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8260:8270:body/1/0/1/tokenRef/capture/0", "style"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8425:8431:body/5/0/0/tokenRef/capture/0", "tokens"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8446:8452:body/5/0/1/0/1/tokenRef/capture/0", "tokens"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8496:8502:body/7/0/4/0/0/tokenRef/capture/0", "literals"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8519:8525:body/7/0/4/0/1/0/1/tokenRef/capture/0", "literals"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8666:8676:body/4/tokenRef/capture/0", "profile"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8791:8801:body/4/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:8919:8929:body/4/tokenRef/capture/0", "mode"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:9061:9071:body/4/tokenRef/capture/0", "symbol"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:9104:9114:body/5/0/3/tokenRef/capture/0", "description"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:9241:9247:body/4/tokenRef/capture/0", "context"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:9757:9763:body/4/tokenRef/capture/0", "snapshot"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:9792:9798:body/8/tokenRef/capture/0", "version"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:9823:9829:body/12/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:9851:9857:body/16/tokenRef/capture/0", "kind"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:9961:9967:body/2/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:10187:10203:body/4/tokenRef/capture/0", "level"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:10293:10299:body/2/tokenRef/capture/0", "text"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:10428:10434:body/2/0/0/2/tokenRef/capture/0", "syncTokens"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:10449:10459:body/2/0/1/tokenRef/capture/0", "mode"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:10715:10725:body/2/tokenRef/capture/0", "fieldNames"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:10744:10754:body/3/0/1/tokenRef/capture/0", "fieldNames"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:10965:10975:body/1/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11095:11107:body/0/ruleRef/capture/0", "alternatives"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11128:11140:body/1/0/1/ruleRef/capture/0", "alternatives"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11242:11259:body/0/repeat/capture/0", "elements"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11452:11465:body/0/0/ruleRef/capture/0", "typeofConstraint"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11493:11506:body/1/ruleRef/capture/0", "element"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11525:11542:body/2/0/ruleRef/capture/0", "postfix"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11563:11580:body/3/0/ruleRef/capture/0", "bounds"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11604:11617:body/4/0/1/ruleRef/capture/0", "separator"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11667:11677:body/5/0/1/tokenRef/capture/0", "captureName"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11924:11940:body/1/tokenRef/capture/0", "min"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11948:11951:body/2/0/0/literal/capture/0", "open"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:11960:11976:body/2/0/1/0/tokenRef/capture/0", "max"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:12480:12490:body/1/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:12501:12509:body/3/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:12595:12605:body/1/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:12709:12717:body/1/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:12994:13002:body/1/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13015:13021:body/2/0/1/tokenRef/capture/0", "message"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13118:13128:body/1/tokenRef/capture/0", "label"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13140:13148:body/3/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13254:13262:body/1/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13273:13281:body/3/ruleRef/capture/0", "alternative"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13308:13318:body/4/0/1/tokenRef/capture/0", "labels"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13426:13434:body/1/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13538:13546:body/1/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13651:13659:body/1/ruleRef/capture/0", "body"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13781:13787:body/2/tokenRef/capture/0", "message"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:13895:13901:body/0/tokenRef/capture/0", "value"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:14249:14259:body/1/0/0/tokenRef/capture/0", "namespace"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:14277:14287:body/2/tokenRef/capture/0", "name"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:14428:14438:body/2/tokenRef/capture/0", "captureName"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:14559:14569:body/0/tokenRef/capture/0", "parts"), ("expr:unlaxer-dsl/grammar/ubnf.ubnf:14583:14593:body/1/0/1/tokenRef/capture/0", "parts")];
impl<const DIAG: bool> Session<'_, DIAG> {
fn build_values(&mut self,root:EventId)->MappingResult<Vec<u32>> {let mut out=Vec::new();self.build_values_into(root,&mut out)?;Ok(out)}
#[inline(never)] fn build_values_into(&mut self,root:EventId,out:&mut Vec<u32>)->MappingResult<()> {let frame=0u8;let address=std::ptr::addr_of!(frame) as usize;let anchor=*self.mapping_anchor.get_or_insert(address);if self.mapping_depth>=self.options.limits.mapping_depth || anchor.abs_diff(address)>256*1024 {return Err(mapping_failure("maximum mapping depth exceeded"));}self.mapping_depth+=1;let result=self.build_values_inner(root,out);self.mapping_depth-=1;result}
fn build_values_inner(&mut self,mut root:EventId,out:&mut Vec<u32>)->MappingResult<()> {
// 大半の呼出しは Join を含まない 1 本の枝（P4 実測: complex-x64 で 10,883 回すべてが 1 event）。
// その場合は pool から stack を借りずに降りる。
loop {match self.ev(root) {
Event::Capture{child,..}|Event::Nest{child,..}=>root=child,
Event::Values{child,span,wrap,text}=>{let start=out.len();if !text {self.value_region+=1;}let built=self.build_values_into(child,out);if !text {self.value_region-=1;}built?;if text || wrap && ((out.len()==start+1 && self.tree.kind(out[start])==tree::KIND_TEXT) || (out.len()==start && span[0]!=span[1] && !self.has_recovery(child) && !self.has_value_group(child))) {let text=self.semantic_text(child,span);out.truncate(start);out.push(text);}return Ok(());},
Event::Rule{rule,span,child,caps}=>return self.build_rule(rule,caps,span,child,out),
Event::Join(..)=>break,
_=>return Ok(()),}}
let mut stack=self.take_stack();stack.push((root,false));while let Some((id,_))=stack.pop() {match self.ev(id) {Event::Join(a,b)=>{stack.push((b,false));stack.push((a,false));},Event::Capture{child,..}|Event::Nest{child,..}=>stack.push((child,false)),Event::Values{child,span,wrap,text}=>{let start=out.len();if !text {self.value_region+=1;}let built=self.build_values_into(child,out);if !text {self.value_region-=1;}built?;if text || wrap && ((out.len()==start+1 && self.tree.kind(out[start])==tree::KIND_TEXT) || (out.len()==start && span[0]!=span[1] && !self.has_recovery(child) && !self.has_value_group(child))) {let text=self.semantic_text(child,span);out.truncate(start);out.push(text);}},Event::Rule{rule,span,child,caps}=>self.build_rule(rule,caps,span,child,out)?,_=>{}}}self.give_stack(stack);Ok(())}
fn leaf(&mut self,ty:usize,span:Span,text:u32)->MappingResult<u32> {let span=self.span(span);self.tree.set_extent(text,span);let _=(span,text);Err(mapping_failure(format!("unknown leaf type {ty}")))}
fn build_rule(&mut self,rule:usize,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);let result=match rule {
0=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_0(caps,span,child,out);self.value_region=outer;built},
1=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_1(caps,span,child,out);self.value_region=outer;built},
2=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_2(caps,span,child,out);self.value_region=outer;built},
3=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_3(caps,span,child,out);self.value_region=outer;built},
4=>self.map_rule_4(caps,span,child,out),
5=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_5(caps,span,child,out);self.value_region=outer;built},
6=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_6(caps,span,child,out);self.value_region=outer;built},
7=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_7(caps,span,child,out);self.value_region=outer;built},
8=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_8(caps,span,child,out);self.value_region=outer;built},
9=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_9(caps,span,child,out);self.value_region=outer;built},
10=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_10(caps,span,child,out);self.value_region=outer;built},
11=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_11(caps,span,child,out);self.value_region=outer;built},
12=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_12(caps,span,child,out);self.value_region=outer;built},
13=>self.map_rule_13(caps,span,child,out),
14=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_14(caps,span,child,out);self.value_region=outer;built},
15=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_15(caps,span,child,out);self.value_region=outer;built},
16=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_16(caps,span,child,out);self.value_region=outer;built},
17=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_17(caps,span,child,out);self.value_region=outer;built},
18=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_18(caps,span,child,out);self.value_region=outer;built},
19=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_19(caps,span,child,out);self.value_region=outer;built},
20=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_20(caps,span,child,out);self.value_region=outer;built},
21=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_21(caps,span,child,out);self.value_region=outer;built},
22=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_22(caps,span,child,out);self.value_region=outer;built},
23=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_23(caps,span,child,out);self.value_region=outer;built},
24=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_24(caps,span,child,out);self.value_region=outer;built},
25=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_25(caps,span,child,out);self.value_region=outer;built},
26=>self.map_rule_26(caps,span,child,out),
27=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_27(caps,span,child,out);self.value_region=outer;built},
28=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_28(caps,span,child,out);self.value_region=outer;built},
29=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_29(caps,span,child,out);self.value_region=outer;built},
30=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_30(caps,span,child,out);self.value_region=outer;built},
31=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_31(caps,span,child,out);self.value_region=outer;built},
32=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_32(caps,span,child,out);self.value_region=outer;built},
33=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_33(caps,span,child,out);self.value_region=outer;built},
34=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_34(caps,span,child,out);self.value_region=outer;built},
35=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_35(caps,span,child,out);self.value_region=outer;built},
36=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_36(caps,span,child,out);self.value_region=outer;built},
37=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_37(caps,span,child,out);self.value_region=outer;built},
38=>self.map_rule_38(caps,span,child,out),
39=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_39(caps,span,child,out);self.value_region=outer;built},
40=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_40(caps,span,child,out);self.value_region=outer;built},
41=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_41(caps,span,child,out);self.value_region=outer;built},
42=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_42(caps,span,child,out);self.value_region=outer;built},
43=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_43(caps,span,child,out);self.value_region=outer;built},
44=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_44(caps,span,child,out);self.value_region=outer;built},
45=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_45(caps,span,child,out);self.value_region=outer;built},
46=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_46(caps,span,child,out);self.value_region=outer;built},
47=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_47(caps,span,child,out);self.value_region=outer;built},
48=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_48(caps,span,child,out);self.value_region=outer;built},
49=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_49(caps,span,child,out);self.value_region=outer;built},
50=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_50(caps,span,child,out);self.value_region=outer;built},
51=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_51(caps,span,child,out);self.value_region=outer;built},
52=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_52(caps,span,child,out);self.value_region=outer;built},
53=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_53(caps,span,child,out);self.value_region=outer;built},
54=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_54(caps,span,child,out);self.value_region=outer;built},
55=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_55(caps,span,child,out);self.value_region=outer;built},
56=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_56(caps,span,child,out);self.value_region=outer;built},
57=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_57(caps,span,child,out);self.value_region=outer;built},
58=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_58(caps,span,child,out);self.value_region=outer;built},
59=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_59(caps,span,child,out);self.value_region=outer;built},
60=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_60(caps,span,child,out);self.value_region=outer;built},
61=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_61(caps,span,child,out);self.value_region=outer;built},
62=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_62(caps,span,child,out);self.value_region=outer;built},
63=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_63(caps,span,child,out);self.value_region=outer;built},
64=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_64(caps,span,child,out);self.value_region=outer;built},
65=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_65(caps,span,child,out);self.value_region=outer;built},
66=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_66(caps,span,child,out);self.value_region=outer;built},
67=>self.map_rule_67(caps,span,child,out),
68=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_68(caps,span,child,out);self.value_region=outer;built},
69=>self.map_rule_69(caps,span,child,out),
70=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_70(caps,span,child,out);self.value_region=outer;built},
71=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_71(caps,span,child,out);self.value_region=outer;built},
72=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_72(caps,span,child,out);self.value_region=outer;built},
73=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_73(caps,span,child,out);self.value_region=outer;built},
74=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_74(caps,span,child,out);self.value_region=outer;built},
75=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_75(caps,span,child,out);self.value_region=outer;built},
76=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_76(caps,span,child,out);self.value_region=outer;built},
77=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_77(caps,span,child,out);self.value_region=outer;built},
78=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_78(caps,span,child,out);self.value_region=outer;built},
79=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_79(caps,span,child,out);self.value_region=outer;built},
80=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_80(caps,span,child,out);self.value_region=outer;built},
81=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_81(caps,span,child,out);self.value_region=outer;built},
82=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_82(caps,span,child,out);self.value_region=outer;built},
83=>{let outer=std::mem::take(&mut self.value_region);let built=self.map_rule_83(caps,span,child,out);self.value_region=outer;built},
84=>self.map_rule_84(caps,span,child,out),
_=>Err(mapping_failure(format!("unknown rule {rule}"))),};result.map_err(|mut failure|{failure.span.get_or_insert(span);failure})}
fn map_rule_0(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.node_values(&caps,&[0],&[],&[],None,&mut f0)?;
if !f0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_GrammarDecl}) {return Err(mapping_failure("grammars: mapped value type mismatch"));}
let f0:Vec<u32>=f0;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_UBNFFile,0,span,&[l0[0],l0[1]]);out.push(node);Ok(())}}
fn map_rule_1(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[1],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[1]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("alias requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[2],&mut t1);if t1.is_empty() && self.missing_field(&caps,&[2]) {return Ok(());}
if t1.len()!=1 {return Err(mapping_failure("path requires one value"));}let f1=t1.pop().unwrap();self.give_values(t1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_ImportDecl,1,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_2(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[3],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[3]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("name requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut f1=self.take_values();self.node_values(&caps,&[4],&[],&[],None,&mut f1)?;
if !f1.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ImportDecl}) {return Err(mapping_failure("imports: mapped value type mismatch"));}
let f1:Vec<u32>=f1;
let mut f2=self.take_values();self.node_values(&caps,&[5],&[],&[],None,&mut f2)?;
if !f2.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_GlobalSetting}) {return Err(mapping_failure("settings: mapped value type mismatch"));}
let f2:Vec<u32>=f2;
let mut f3=self.take_values();self.node_values(&caps,&[6, 8],&[],&[],None,&mut f3)?;
if !f3.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_TokenDecl}) {return Err(mapping_failure("tokens: mapped value type mismatch"));}
let f3:Vec<u32>=f3;
let mut f4=self.take_values();self.node_values(&caps,&[7],&[],&[],None,&mut f4)?;
if !f4.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_RuleDecl}) {return Err(mapping_failure("rules: mapped value type mismatch"));}
let f4:Vec<u32>=f4;
self.give_captures(caps);let span=self.span(span);let l1=self.tree.list(&f1);self.give_values(f1);let l2=self.tree.list(&f2);self.give_values(f2);let l3=self.tree.list(&f3);self.give_values(f3);let l4=self.tree.list(&f4);self.give_values(f4);let node=self.tree.record(tree::K_g_UBNFAST_2e_GrammarDecl,2,span,&[f0,l1[0],l1[1],l2[0],l2[1],l3[0],l3[1],l4[0],l4[1]]);out.push(node);Ok(())}}
fn map_rule_3(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[9],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[9]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("key requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut v1=self.take_values();self.node_values(&caps,&[10],&[],&[],None,&mut v1)?;
if !v1.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_BlockSettingValue || k==tree::K_g_UBNFAST_2e_StringSettingValue}) {return Err(mapping_failure("value: mapped value type mismatch"));}
if v1.is_empty() && self.missing_field(&caps,&[10]) {return Ok(());}
if v1.len()!=1 {return Err(mapping_failure("value requires one node"));}let f1=v1.pop().unwrap();self.give_values(v1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_GlobalSetting,3,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_4(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let start=out.len();self.build_values_into(child,out)?;if out.len()==start && !self.has_recovery(child) && !self.has_value_group(child) {let text=self.semantic_text(child,span);out.push(text);}else if out.len()==start+1 && self.tree.kind(out[start])==tree::KIND_TEXT {let text=self.semantic_text(child,span);out.truncate(start);out.push(text);}Ok(())}}
fn map_rule_5(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[11],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::KIND_TEXT || k==tree::K_g_UBNFAST_2e_DottedIdentifier}) {return Err(mapping_failure("value: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[11]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("value requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_StringSettingValue,5,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_6(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.node_values(&caps,&[12],&[],&[],None,&mut f0)?;
if !f0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_KeyValuePair}) {return Err(mapping_failure("entries: mapped value type mismatch"));}
let f0:Vec<u32>=f0;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_BlockSettingValue,6,span,&[l0[0],l0[1]]);out.push(node);Ok(())}}
fn map_rule_7(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[13],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[13]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("key requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[14],&mut t1);if t1.is_empty() && self.missing_field(&caps,&[14]) {return Ok(());}
if t1.len()!=1 {return Err(mapping_failure("value requires one value"));}let f1=t1.pop().unwrap();self.give_values(t1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_KeyValuePair,7,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_8(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[15],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[15]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("name requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut v1=self.take_values();self.node_values(&caps,&[16, 17],&[],&[],None,&mut v1)?;
if !v1.iter().all(|value|{let k=self.tree.kind(*value);k==tree::KIND_TEXT || k==tree::K_g_UBNFAST_2e_AdapterExpression || k==tree::K_g_UBNFAST_2e_AnyExpression || k==tree::K_g_UBNFAST_2e_CIExpression || k==tree::K_g_UBNFAST_2e_CharRangeExpression || k==tree::K_g_UBNFAST_2e_DeclarativeTokenValue || k==tree::K_g_UBNFAST_2e_DottedIdentifier || k==tree::K_g_UBNFAST_2e_EmptyExpression || k==tree::K_g_UBNFAST_2e_EofExpression || k==tree::K_g_UBNFAST_2e_LookaheadExpression || k==tree::K_g_UBNFAST_2e_NegationExpression || k==tree::K_g_UBNFAST_2e_NegativeLookaheadExpression || k==tree::K_g_UBNFAST_2e_UntilExpression}) {return Err(mapping_failure("value: mapped value type mismatch"));}
if v1.is_empty() && self.missing_field(&caps,&[16, 17]) {return Ok(());}
if v1.len()!=1 {return Err(mapping_failure("value requires one node"));}let f1=v1.pop().unwrap();self.give_values(v1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_TokenDecl,8,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_9(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[18],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalChoice}) {return Err(mapping_failure("source: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[18]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("source requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_DeclarativeTokenValue,9,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_10(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.node_values(&caps,&[19, 20],&[],&[],None,&mut f0)?;
if !f0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalSequence}) {return Err(mapping_failure("alternatives: mapped value type mismatch"));}
let f0:Vec<u32>=f0;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalChoice,10,span,&[l0[0],l0[1]]);out.push(node);Ok(())}}
fn map_rule_11(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.node_values(&caps,&[21],&[],&[],None,&mut f0)?;
if !f0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalElement}) {return Err(mapping_failure("elements: mapped value type mismatch"));}
let f0:Vec<u32>=f0;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalSequence,11,span,&[l0[0],l0[1]]);out.push(node);Ok(())}}
fn map_rule_12(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[22],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalCapture || k==tree::K_g_UBNFAST_2e_LexicalGroup || k==tree::K_g_UBNFAST_2e_LexicalLiteral || k==tree::K_g_UBNFAST_2e_LexicalLookahead || k==tree::K_g_UBNFAST_2e_LexicalNegation || k==tree::K_g_UBNFAST_2e_LexicalNegativeLookahead || k==tree::K_g_UBNFAST_2e_LexicalOptional || k==tree::K_g_UBNFAST_2e_LexicalRange || k==tree::K_g_UBNFAST_2e_LexicalReference || k==tree::K_g_UBNFAST_2e_LexicalRepeat || k==tree::K_g_UBNFAST_2e_LexicalSameAs || k==tree::K_g_UBNFAST_2e_LexicalXidIdentifier}) {return Err(mapping_failure("atom: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[22]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("atom requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[23],&mut t1);if t1.len()>1 {return Err(mapping_failure("postfix requires at most one value"));}let f1=t1.pop();self.give_values(t1);
let f1:Option<u32>=f1;
let mut v2=self.take_values();self.node_values(&caps,&[24],&[],&[],None,&mut v2)?;
if !v2.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_BoundedQuantifier}) {return Err(mapping_failure("bounds: mapped value type mismatch"));}
if v2.len()>1 {return Err(mapping_failure("bounds requires at most one node"));}let f2=v2.pop();self.give_values(v2);
let f2:Option<u32>=f2;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalElement,12,span,&[f0,f1.unwrap_or(tree::NONE),f2.unwrap_or(tree::NONE)]);out.push(node);Ok(())}}
fn map_rule_13(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let start=out.len();self.build_values_into(child,out)?;if out.len()==start && !self.has_recovery(child) && !self.has_value_group(child) {let text=self.semantic_text(child,span);out.push(text);}else if out.len()==start+1 && self.tree.kind(out[start])==tree::KIND_TEXT {let text=self.semantic_text(child,span);out.truncate(start);out.push(text);}Ok(())}}
fn map_rule_14(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[25],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[25]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("value requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalLiteral,14,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_15(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[26],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalChoice}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[26]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalGroup,15,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_16(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[27],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalChoice}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[27]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalOptional,16,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_17(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[28],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalChoice}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[28]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalRepeat,17,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_18(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[29],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalChoice}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[29]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalLookahead,18,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_19(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[30],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalChoice}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[30]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalNegativeLookahead,19,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_20(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[31],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[31]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("name requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut v1=self.take_values();self.node_values(&caps,&[32],&[],&[],None,&mut v1)?;
if !v1.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_LexicalChoice}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v1.is_empty() && self.missing_field(&caps,&[32]) {return Ok(());}
if v1.len()!=1 {return Err(mapping_failure("body requires one node"));}let f1=v1.pop().unwrap();self.give_values(v1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalCapture,20,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_21(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[33],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[33]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("name requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalSameAs,21,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_22(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[34],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[34]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("min requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[35],&mut t1);if t1.is_empty() && self.missing_field(&caps,&[35]) {return Ok(());}
if t1.len()!=1 {return Err(mapping_failure("max requires one value"));}let f1=t1.pop().unwrap();self.give_values(t1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalRange,22,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_23(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[36],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[36]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("chars requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalNegation,23,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_24(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalXidIdentifier,24,span,&[]);out.push(node);Ok(())}}
fn map_rule_25(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[37],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_DottedIdentifier}) {return Err(mapping_failure("name: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[37]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("name requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalReference,25,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_26(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let start=out.len();self.build_values_into(child,out)?;if out.len()==start && !self.has_recovery(child) && !self.has_value_group(child) {let text=self.semantic_text(child,span);out.push(text);}else if out.len()==start+1 && self.tree.kind(out[start])==tree::KIND_TEXT {let text=self.semantic_text(child,span);out.truncate(start);out.push(text);}Ok(())}}
fn map_rule_27(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[38],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[38]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("terminator requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_UntilExpression,27,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_28(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[39],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[39]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("chars requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_NegationExpression,28,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_29(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[40],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[40]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("pattern requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LookaheadExpression,29,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_30(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[41],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[41]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("pattern requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_NegativeLookaheadExpression,30,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_31(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[42],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[42]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("min requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[43],&mut t1);if t1.is_empty() && self.missing_field(&caps,&[43]) {return Ok(());}
if t1.len()!=1 {return Err(mapping_failure("max requires one value"));}let f1=t1.pop().unwrap();self.give_values(t1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_CharRangeExpression,31,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_32(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[44],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[44]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("word requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_CIExpression,32,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_33(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[45],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[45]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("id requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[46],&mut t1);if t1.is_empty() && self.missing_field(&caps,&[46]) {return Ok(());}
if t1.len()!=1 {return Err(mapping_failure("version requires one value"));}let f1=t1.pop().unwrap();self.give_values(t1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_AdapterExpression,33,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_34(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_AnyExpression,34,span,&[]);out.push(node);Ok(())}}
fn map_rule_35(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_EofExpression,35,span,&[]);out.push(node);Ok(())}}
fn map_rule_36(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_EmptyExpression,36,span,&[]);out.push(node);Ok(())}}
fn map_rule_37(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.node_values(&caps,&[47],&[],&[],None,&mut f0)?;
if !f0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_BackrefAnnotation || k==tree::K_g_UBNFAST_2e_CatalogAnnotation || k==tree::K_g_UBNFAST_2e_CommonFieldAnnotation || k==tree::K_g_UBNFAST_2e_DeclaresAnnotation || k==tree::K_g_UBNFAST_2e_DocAnnotation || k==tree::K_g_UBNFAST_2e_EnumAnnotation || k==tree::K_g_UBNFAST_2e_EvalAnnotation || k==tree::K_g_UBNFAST_2e_InterleaveAnnotation || k==tree::K_g_UBNFAST_2e_LeftAssocAnnotation || k==tree::K_g_UBNFAST_2e_LexicalContextAnnotation || k==tree::K_g_UBNFAST_2e_LongestChoiceAnnotation || k==tree::K_g_UBNFAST_2e_MappingAnnotation || k==tree::K_g_UBNFAST_2e_NamePredicateAnnotation || k==tree::K_g_UBNFAST_2e_PrecedenceAnnotation || k==tree::K_g_UBNFAST_2e_PredicateAnnotation || k==tree::K_g_UBNFAST_2e_PredictiveChoiceAnnotation || k==tree::K_g_UBNFAST_2e_RecoveryAnnotation || k==tree::K_g_UBNFAST_2e_RightAssocAnnotation || k==tree::K_g_UBNFAST_2e_RootAnnotation || k==tree::K_g_UBNFAST_2e_ScopeTreeAnnotation || k==tree::K_g_UBNFAST_2e_SimpleAnnotation || k==tree::K_g_UBNFAST_2e_SkipAnnotation || k==tree::K_g_UBNFAST_2e_UniqueLongestChoiceAnnotation || k==tree::K_g_UBNFAST_2e_WhitespaceAnnotation}) {return Err(mapping_failure("annotations: mapped value type mismatch"));}
let f0:Vec<u32>=f0;
let mut t1=self.take_values();self.text_values(&caps,&[48],&mut t1);if t1.is_empty() && self.missing_field(&caps,&[48]) {return Ok(());}
if t1.len()!=1 {return Err(mapping_failure("name requires one value"));}let f1=t1.pop().unwrap();self.give_values(t1);
let f1:u32=f1;
let mut v2=self.take_values();self.node_values(&caps,&[49],&[],&[],None,&mut v2)?;
if !v2.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v2.is_empty() && self.missing_field(&caps,&[49]) {return Ok(());}
if v2.len()!=1 {return Err(mapping_failure("body requires one node"));}let f2=v2.pop().unwrap();self.give_values(v2);
let f2:u32=f2;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_RuleDecl,37,span,&[l0[0],l0[1],f1,f2]);out.push(node);Ok(())}}
fn map_rule_38(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let start=out.len();self.build_values_into(child,out)?;if out.len()==start && !self.has_recovery(child) && !self.has_value_group(child) {let text=self.semantic_text(child,span);out.push(text);}else if out.len()==start+1 && self.tree.kind(out[start])==tree::KIND_TEXT {let text=self.semantic_text(child,span);out.truncate(start);out.push(text);}Ok(())}}
fn map_rule_39(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_RootAnnotation,39,span,&[]);out.push(node);Ok(())}}
fn map_rule_40(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[50],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_DottedIdentifier}) {return Err(mapping_failure("className: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[50]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("className requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
let mut f1=self.take_values();self.text_values(&caps,&[51, 52],&mut f1);
let f1:Vec<u32>=f1;
self.give_captures(caps);let span=self.span(span);let l1=self.tree.list(&f1);self.give_values(f1);let node=self.tree.record(tree::K_g_UBNFAST_2e_MappingAnnotation,40,span,&[f0,l1[0],l1[1]]);out.push(node);Ok(())}}
fn map_rule_41(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[53],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[53]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("kind requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut f1=self.take_values();self.node_values(&caps,&[54],&[],&[],None,&mut f1)?;
if !f1.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_EvalParam}) {return Err(mapping_failure("params: mapped value type mismatch"));}
let f1:Vec<u32>=f1;
self.give_captures(caps);let span=self.span(span);let l1=self.tree.list(&f1);self.give_values(f1);let node=self.tree.record(tree::K_g_UBNFAST_2e_EvalAnnotation,41,span,&[f0,l1[0],l1[1]]);out.push(node);Ok(())}}
fn map_rule_42(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[55],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[55]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("key requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[56],&mut t1);if t1.is_empty() && self.missing_field(&caps,&[56]) {return Ok(());}
if t1.len()!=1 {return Err(mapping_failure("value requires one value"));}let f1=t1.pop().unwrap();self.give_values(t1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_EvalParam,42,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_43(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[57],&mut t0);if t0.len()>1 {return Err(mapping_failure("style requires at most one value"));}let f0=t0.pop();self.give_values(t0);
let f0:Option<u32>=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_WhitespaceAnnotation,43,span,&[f0.unwrap_or(tree::NONE)]);out.push(node);Ok(())}}
fn map_rule_44(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.text_values(&caps,&[58, 59],&mut f0);
let f0:Vec<u32>=f0;
let mut f1=self.take_values();self.text_values(&caps,&[60, 61],&mut f1);
let f1:Vec<u32>=f1;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let l1=self.tree.list(&f1);self.give_values(f1);let node=self.tree.record(tree::K_g_UBNFAST_2e_LexicalContextAnnotation,44,span,&[l0[0],l0[1],l1[0],l1[1]]);out.push(node);Ok(())}}
fn map_rule_45(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[62],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[62]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("profile requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_InterleaveAnnotation,45,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_46(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[63],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[63]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("name requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_BackrefAnnotation,46,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_47(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[64],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[64]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("mode requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_ScopeTreeAnnotation,47,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_48(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[65],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[65]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("symbol requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[66],&mut t1);if t1.len()>1 {return Err(mapping_failure("description requires at most one value"));}let f1=t1.pop();self.give_values(t1);
let f1:Option<u32>=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_DeclaresAnnotation,48,span,&[f0,f1.unwrap_or(tree::NONE)]);out.push(node);Ok(())}}
fn map_rule_49(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[67],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[67]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("context requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_CatalogAnnotation,49,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_50(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LeftAssocAnnotation,50,span,&[]);out.push(node);Ok(())}}
fn map_rule_51(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_RightAssocAnnotation,51,span,&[]);out.push(node);Ok(())}}
fn map_rule_52(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LongestChoiceAnnotation,52,span,&[]);out.push(node);Ok(())}}
fn map_rule_53(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_UniqueLongestChoiceAnnotation,53,span,&[]);out.push(node);Ok(())}}
fn map_rule_54(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[68],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[68]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("snapshot requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[69],&mut t1);if t1.is_empty() && self.missing_field(&caps,&[69]) {return Ok(());}
if t1.len()!=1 {return Err(mapping_failure("version requires one value"));}let f1=t1.pop().unwrap();self.give_values(t1);
let f1:u32=f1;
let mut t2=self.take_values();self.text_values(&caps,&[70],&mut t2);if t2.is_empty() && self.missing_field(&caps,&[70]) {return Ok(());}
if t2.len()!=1 {return Err(mapping_failure("name requires one value"));}let f2=t2.pop().unwrap();self.give_values(t2);
let f2:u32=f2;
let mut t3=self.take_values();self.text_values(&caps,&[71],&mut t3);if t3.is_empty() && self.missing_field(&caps,&[71]) {return Ok(());}
if t3.len()!=1 {return Err(mapping_failure("kind requires one value"));}let f3=t3.pop().unwrap();self.give_values(t3);
let f3:u32=f3;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_NamePredicateAnnotation,54,span,&[f0,f1,f2,f3]);out.push(node);Ok(())}}
fn map_rule_55(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[72],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[72]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("name requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_PredicateAnnotation,55,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_56(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_PredictiveChoiceAnnotation,56,span,&[]);out.push(node);Ok(())}}
fn map_rule_57(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[73],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[73]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("level requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_PrecedenceAnnotation,57,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_58(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[74],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[74]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("text requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_DocAnnotation,58,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_59(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[76],&mut t0);if t0.len()>1 {return Err(mapping_failure("mode requires at most one value"));}let f0=t0.pop();self.give_values(t0);
let f0:Option<u32>=f0;
let mut t1=self.take_values();self.text_values(&caps,&[75],&mut t1);if t1.len()>1 {return Err(mapping_failure("syncTokens requires at most one value"));}let f1=t1.pop();self.give_values(t1);
let f1:Option<u32>=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_RecoveryAnnotation,59,span,&[f0.unwrap_or(tree::NONE),f1.unwrap_or(tree::NONE)]);out.push(node);Ok(())}}
fn map_rule_60(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_SkipAnnotation,60,span,&[]);out.push(node);Ok(())}}
fn map_rule_61(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.text_values(&caps,&[77, 78],&mut f0);
let f0:Vec<u32>=f0;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_CommonFieldAnnotation,61,span,&[l0[0],l0[1]]);out.push(node);Ok(())}}
fn map_rule_62(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_EnumAnnotation,62,span,&[]);out.push(node);Ok(())}}
fn map_rule_63(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[79],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[79]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("name requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_SimpleAnnotation,63,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_64(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.node_values(&caps,&[80, 81],&[],&[],None,&mut f0)?;
if !f0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_SequenceBody}) {return Err(mapping_failure("alternatives: mapped value type mismatch"));}
let f0:Vec<u32>=f0;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_ChoiceBody,64,span,&[l0[0],l0[1]]);out.push(node);Ok(())}}
fn map_rule_65(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.node_values(&caps,&[82],&[],&[],None,&mut f0)?;
if !f0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_AnnotatedElement}) {return Err(mapping_failure("elements: mapped value type mismatch"));}
let f0:Vec<u32>=f0;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_SequenceBody,65,span,&[l0[0],l0[1]]);out.push(node);Ok(())}}
fn map_rule_66(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[84],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_CaptureScopeElement || k==tree::K_g_UBNFAST_2e_CatchElement || k==tree::K_g_UBNFAST_2e_CommitElement || k==tree::K_g_UBNFAST_2e_ErrorElement || k==tree::K_g_UBNFAST_2e_GroupElement || k==tree::K_g_UBNFAST_2e_LabelElement || k==tree::K_g_UBNFAST_2e_OptionalElement || k==tree::K_g_UBNFAST_2e_OwnedCaptureElement || k==tree::K_g_UBNFAST_2e_RepeatElement || k==tree::K_g_UBNFAST_2e_ReplayElement || k==tree::K_g_UBNFAST_2e_RuleRefElement || k==tree::K_g_UBNFAST_2e_TerminalElement}) {return Err(mapping_failure("element: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[84]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("element requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[85],&mut t1);if t1.len()>1 {return Err(mapping_failure("postfix requires at most one value"));}let f1=t1.pop();self.give_values(t1);
let f1:Option<u32>=f1;
let mut v2=self.take_values();self.node_values(&caps,&[86],&[],&[],None,&mut v2)?;
if !v2.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_BoundedQuantifier}) {return Err(mapping_failure("bounds: mapped value type mismatch"));}
if v2.len()>1 {return Err(mapping_failure("bounds requires at most one node"));}let f2=v2.pop();self.give_values(v2);
let f2:Option<u32>=f2;
let mut v3=self.take_values();self.node_values(&caps,&[87],&[],&[],None,&mut v3)?;
if !v3.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_CaptureScopeElement || k==tree::K_g_UBNFAST_2e_CatchElement || k==tree::K_g_UBNFAST_2e_CommitElement || k==tree::K_g_UBNFAST_2e_ErrorElement || k==tree::K_g_UBNFAST_2e_GroupElement || k==tree::K_g_UBNFAST_2e_LabelElement || k==tree::K_g_UBNFAST_2e_OptionalElement || k==tree::K_g_UBNFAST_2e_OwnedCaptureElement || k==tree::K_g_UBNFAST_2e_RepeatElement || k==tree::K_g_UBNFAST_2e_ReplayElement || k==tree::K_g_UBNFAST_2e_RuleRefElement || k==tree::K_g_UBNFAST_2e_TerminalElement}) {return Err(mapping_failure("separator: mapped value type mismatch"));}
if v3.len()>1 {return Err(mapping_failure("separator requires at most one node"));}let f3=v3.pop();self.give_values(v3);
let f3:Option<u32>=f3;
let mut t4=self.take_values();self.text_values(&caps,&[88],&mut t4);if t4.len()>1 {return Err(mapping_failure("captureName requires at most one value"));}let f4=t4.pop();self.give_values(t4);
let f4:Option<u32>=f4;
let mut v5=self.take_values();self.node_values(&caps,&[83],&[],&[],None,&mut v5)?;
if !v5.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_TypeofElement}) {return Err(mapping_failure("typeofConstraint: mapped value type mismatch"));}
if v5.len()>1 {return Err(mapping_failure("typeofConstraint requires at most one node"));}let f5=v5.pop();self.give_values(v5);
let f5:Option<u32>=f5;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_AnnotatedElement,66,span,&[f0,f1.unwrap_or(tree::NONE),f2.unwrap_or(tree::NONE),f3.unwrap_or(tree::NONE),f4.unwrap_or(tree::NONE),f5.unwrap_or(tree::NONE)]);out.push(node);Ok(())}}
fn map_rule_67(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{if self.value_region>0 {return Ok(());}let start=out.len();self.build_values_into(child,out)?;if out.len()==start && !self.has_recovery(child) && !self.has_value_group(child) {let text=self.semantic_text(child,span);out.push(text);}Ok(())}}
fn map_rule_68(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[89],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[89]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("min requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[90],&mut t1);if t1.len()>1 {return Err(mapping_failure("open requires at most one value"));}let f1=t1.pop();self.give_values(t1);
let f1:Option<u32>=f1;
let mut t2=self.take_values();self.text_values(&caps,&[91],&mut t2);if t2.len()>1 {return Err(mapping_failure("max requires at most one value"));}let f2=t2.pop();self.give_values(t2);
let f2:Option<u32>=f2;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_BoundedQuantifier,68,span,&[f0,f1.unwrap_or(tree::NONE),f2.unwrap_or(tree::NONE)]);out.push(node);Ok(())}}
fn map_rule_69(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let start=out.len();self.build_values_into(child,out)?;if out.len()==start && !self.has_recovery(child) && !self.has_value_group(child) {let text=self.semantic_text(child,span);out.push(text);}else if out.len()==start+1 && self.tree.kind(out[start])==tree::KIND_TEXT {let text=self.semantic_text(child,span);out.truncate(start);out.push(text);}Ok(())}}
fn map_rule_70(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[92],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[92]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("name requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut v1=self.take_values();self.node_values(&caps,&[93],&[],&[],None,&mut v1)?;
if !v1.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v1.is_empty() && self.missing_field(&caps,&[93]) {return Ok(());}
if v1.len()!=1 {return Err(mapping_failure("body requires one node"));}let f1=v1.pop().unwrap();self.give_values(v1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_OwnedCaptureElement,70,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_71(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[94],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[94]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("name requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_ReplayElement,71,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_72(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[95],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[95]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_CaptureScopeElement,72,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_73(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[96],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[96]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
let mut t1=self.take_values();self.text_values(&caps,&[97],&mut t1);if t1.len()>1 {return Err(mapping_failure("message requires at most one value"));}let f1=t1.pop();self.give_values(t1);
let f1:Option<u32>=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_CommitElement,73,span,&[f0,f1.unwrap_or(tree::NONE)]);out.push(node);Ok(())}}
fn map_rule_74(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[98],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[98]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("label requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
let mut v1=self.take_values();self.node_values(&caps,&[99],&[],&[],None,&mut v1)?;
if !v1.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v1.is_empty() && self.missing_field(&caps,&[99]) {return Ok(());}
if v1.len()!=1 {return Err(mapping_failure("body requires one node"));}let f1=v1.pop().unwrap();self.give_values(v1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_LabelElement,74,span,&[f0,f1]);out.push(node);Ok(())}}
fn map_rule_75(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[100],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[100]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
let mut v1=self.take_values();self.node_values(&caps,&[101],&[],&[],None,&mut v1)?;
if !v1.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("alternative: mapped value type mismatch"));}
if v1.is_empty() && self.missing_field(&caps,&[101]) {return Ok(());}
if v1.len()!=1 {return Err(mapping_failure("alternative requires one node"));}let f1=v1.pop().unwrap();self.give_values(v1);
let f1:u32=f1;
let mut f2=self.take_values();self.text_values(&caps,&[102],&mut f2);
let f2:Vec<u32>=f2;
self.give_captures(caps);let span=self.span(span);let l2=self.tree.list(&f2);self.give_values(f2);let node=self.tree.record(tree::K_g_UBNFAST_2e_CatchElement,75,span,&[f0,f1,l2[0],l2[1]]);out.push(node);Ok(())}}
fn map_rule_76(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[103],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[103]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_GroupElement,76,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_77(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[104],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[104]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_OptionalElement,77,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_78(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut v0=self.take_values();self.node_values(&caps,&[105],&[],&[],None,&mut v0)?;
if !v0.iter().all(|value|{let k=self.tree.kind(*value);k==tree::K_g_UBNFAST_2e_ChoiceBody}) {return Err(mapping_failure("body: mapped value type mismatch"));}
if v0.is_empty() && self.missing_field(&caps,&[105]) {return Ok(());}
if v0.len()!=1 {return Err(mapping_failure("body requires one node"));}let f0=v0.pop().unwrap();self.give_values(v0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_RepeatElement,78,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_79(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[106],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[106]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("message requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_ErrorElement,79,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_80(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[107],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[107]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("value requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_TerminalElement,80,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_81(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.text_values(&caps,&[108],&mut f0);
let f0:Vec<u32>=f0;
let mut t1=self.take_values();self.text_values(&caps,&[109],&mut t1);if t1.is_empty() && self.missing_field(&caps,&[109]) {return Ok(());}
if t1.len()!=1 {return Err(mapping_failure("name requires one value"));}let f1=t1.pop().unwrap();self.give_values(t1);
let f1:u32=f1;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_RuleRefElement,81,span,&[l0[0],l0[1],f1]);out.push(node);Ok(())}}
fn map_rule_82(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut t0=self.take_values();self.text_values(&caps,&[110],&mut t0);if t0.is_empty() && self.missing_field(&caps,&[110]) {return Ok(());}
if t0.len()!=1 {return Err(mapping_failure("captureName requires one value"));}let f0=t0.pop().unwrap();self.give_values(t0);
let f0:u32=f0;
self.give_captures(caps);let span=self.span(span);let node=self.tree.record(tree::K_g_UBNFAST_2e_TypeofElement,82,span,&[f0]);out.push(node);Ok(())}}
fn map_rule_83(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let mut slots=self.take_captures();self.rule_captures(caps,&mut slots);let caps=slots;
let mut f0=self.take_values();self.text_values(&caps,&[111, 112],&mut f0);
let f0:Vec<u32>=f0;
self.give_captures(caps);let span=self.span(span);let l0=self.tree.list(&f0);self.give_values(f0);let node=self.tree.record(tree::K_g_UBNFAST_2e_DottedIdentifier,83,span,&[l0[0],l0[1]]);out.push(node);Ok(())}}
fn map_rule_84(&mut self,caps:(u32,u32),span:Span,child:EventId,out:&mut Vec<u32>)->MappingResult<()> {let _=(caps,span,child,&out);{let start=out.len();self.build_values_into(child,out)?;if out.len()==start && !self.has_recovery(child) && !self.has_value_group(child) {let text=self.semantic_text(child,span);out.push(text);}else if out.len()==start+1 && self.tree.kind(out[start])==tree::KIND_TEXT {let text=self.semantic_text(child,span);out.truncate(start);out.push(text);}Ok(())}}
/// 出現（capture / rule / token）の収集と、AST 構築が rule ごとに読む直下 capture 表を
/// 1 回の走査で作る。以前は出現収集の後に AST 構築が rule ごとに `collect_captures` で
/// 同じ木をもう一度下っていた。
///
/// 直下 capture 表の作り方: capture は完了順に `pending` へ積む。走査は深さ優先なので
/// rule R に入った時点の `pending` の長さ `start` を覚えておけば、R が完了した時点の
/// `pending[start..]` はちょうど「R の直下 capture（間に別の rule を挟まないもの）を完了順に
/// 並べたもの」になる（内側の rule は自分の完了時に自分の分を抜き取って `pending` を
/// `start` まで戻すため、R の分だけが連続して残る）。これを `caps_flat` へ移して
/// `(開始, 個数)` を rule の event id に記録する。公開する出現（`captures` / `lexical` /
/// `tokens`）の並びと番号付けは従来どおり。
#[inline(never)]
fn occurrences<const OBSERVE: bool>(
    &mut self,
    root: EventId,
) -> (Vec<Capture>, Vec<LexicalOccurrence>, Vec<LexicalOccurrence>) {
    // 出現数は event 数で上から見積もる（capture / rule は event の一部）。伸長の複製を避ける。
    // P4 実測は capture も rule も event の 1/8 前後（complex 155+177 / 1,308、
    // complex-x64 9,731+10,824 / 80,246）。1/4 は 2 倍以上の過大確保で、x64 では
    // `Capture` 72 byte × 20,061 を確保して半分しか使っていなかった。
    let estimate = self.arena.len() / 6 + 8;
    // 公開観測を要求しない AST 走査では、出現表の分岐をコンパイル時に取り除く。
    let build_ast = !OBSERVE || self.options.wants_ast();
    let want_lexical = OBSERVE && self.options.lexical;
    // 公開する出現表は opt-in（D-035）。見積りで確保するのは要求されたときだけ
    // （AST だけのときに JSON 1 MB で 260,000 × 72 byte を確保して捨てていた）。
    let want_occurrences = OBSERVE;
    let mut captures = Vec::with_capacity(if want_occurrences { estimate } else { 0 });
    let mut lexical = Vec::new();
    let mut tokens = Vec::new();
    // AST の直下 capture 表（`pending` / `caps_flat`）は `build_ast` のままで、出現表の flag には
    // 依らない。走査の骨組み（rule ごとの開始位置）はどちらかが要るときに積む。
    let want_intervals = build_ast || want_occurrences;
    // 未完了の rule に属する capture の番号（完了順）。rule の完了時にその rule の
    // 完了順を直接書き込むので、所属表と後段の付け直しの走査は要らない。
    let mut pending_ids: Vec<u32> = Vec::with_capacity(if want_occurrences { estimate } else { 0 });
    // rule ごとの開始位置。`.0` は直下 capture 表（AST 用）、`.1` は公開出現の番号（出現表用）。
    let mut rule_starts: Vec<(u32, u32)> = Vec::new();
    let mut rule_occurrences: u32 = 0;
    let mut rule_order: u32 = 0;
    // 直下 capture 表（AST を作るときだけ）。event id で索く表は伸長だけする（本文の注記参照）。
    let mut caps_flat = std::mem::take(&mut self.caps_flat);
    let mut pending = std::mem::take(&mut self.caps_pending);
    if want_intervals {
        rule_starts.reserve(64);
    }
    if build_ast {
        caps_flat.clear();
        caps_flat.reserve(estimate);
        pending.clear();
    }
    // stack の要素は (event, 親 rule 出現, 出口か, 自身の rule 出現)。無しは u32::MAX。
    // event id も出現番号も入力 byte 数（u32 上限）で抑えられるので u32 に詰める（1 要素 16 byte）。
    const NONE: u32 = u32::MAX;
    let mut stack: Vec<(u32, u32, bool, u32)> = Vec::with_capacity(64);
    stack.push((root.0 as u32, NONE, false, NONE));
    let mut lexical_order = 0;
    // AST 木の見積り（D-077）: 完了した規則が作る record の slot 数の和。
    let mut rule_slots = 0usize;
    while let Some((mut id, mut parent, done, current)) = stack.pop() {
        // 左枝や単一の子へはそのまま降り、未訪問の右枝と完了処理だけを積む。
        // packed event から、走査の各段階で必要な欄だけを読む。
        loop {
            let event = &self.arena[id as usize];
            match event.tag {
                EV_JOIN => {
                    stack.push((event.w[1], parent, false, NONE));
                    id = event.w[0];
                }
                EV_VALUES | EV_NEST => id = event.w[2],
                EV_CAPTURE => {
                    let child = event.w[3];
                    if !done {
                        stack.push((id, parent, true, NONE));
                        id = child;
                        continue;
                    }
                    let site = event.w[0] as usize;
                    let span = event.span_at(1);
                    if build_ast {
                        let child = EventId(child as usize);
                        let extent = if event.flags != 0 {
                            self.selected_extent(child, span)
                        } else {
                            span
                        };
                        pending.push((site, extent, child));
                    }
                    if want_occurrences {
                        let order = captures.len();
                        pending_ids.push(order as u32);
                        captures.push(Capture {
                            rule_completion_order: 0,
                            occurrence_id: order,
                            site_id: SITES[site].0,
                            name: SITES[site].1,
                            span: self.span(span),
                            completion_order: order,
                        });
                    }
                    break;
                }
                EV_TOKEN => {
                    if want_lexical && event.w[6] != NONE {
                        tokens.push(LexicalOccurrence {
                            occurrence_id: tokens.len(),
                            parent_occurrence_id: (parent != NONE).then_some(parent as usize),
                            rule_id: RULES[event.token_rule()],
                            expr_id: EXPRESSIONS[event.w[6] as usize],
                            span: self.span(event.span_at(0)),
                            completion_order: lexical_order,
                        });
                        lexical_order += 1;
                    }
                    break;
                }
                EV_RULE => {
                    let rule = event.w[0] as usize;
                    if !done {
                        if want_intervals {
                            rule_starts.push((pending.len() as u32, pending_ids.len() as u32));
                        }
                        let index = if want_occurrences {
                            let index = rule_occurrences;
                            rule_occurrences += 1;
                            if want_lexical {
                                lexical.push(LexicalOccurrence {
                                    occurrence_id: index as usize,
                                    parent_occurrence_id: (parent != NONE).then_some(parent as usize),
                                    rule_id: RULES[rule],
                                    expr_id: BODIES[rule],
                                    span: self.span(event.span_at(1)),
                                    completion_order: 0,
                                });
                            }
                            index
                        } else {
                            parent
                        };
                        stack.push((id, parent, true, index));
                        id = event.w[3];
                        parent = index;
                        continue;
                    }
                    if want_intervals {
                        let (cap_start, id_start) = rule_starts.pop().unwrap_or((0, 0));
                        if build_ast {
                            rule_slots += RULE_SLOTS[rule] as usize;
                            let start = cap_start as usize;
                            let offset = caps_flat.len();
                            caps_flat.extend_from_slice(&pending[start..]);
                            pending.truncate(start);
                            self.set_rule_caps(
                                EventId(id as usize),
                                (offset as u32, (caps_flat.len() - offset) as u32),
                            );
                        }
                        if want_occurrences {
                            let start = id_start as usize;
                            // この rule の直下 capture に rule 完了順を書く（後段の走査の代わり）。
                            for &order in &pending_ids[start..] {
                                captures[order as usize].rule_completion_order =
                                    rule_order as usize;
                            }
                            pending_ids.truncate(start);
                        }
                    }
                    if current != NONE {
                        rule_order += 1;
                        if want_lexical {
                            let node: &mut LexicalOccurrence = &mut lexical[current as usize];
                            node.completion_order = lexical_order;
                        }
                        lexical_order += 1;
                    }
                    break;
                }
                _ => break,
            }
        }
    }
    for token in &mut tokens {
        token.occurrence_id += lexical.len();
    }
    if build_ast {
        // 木は所有 `Ast` だけの parse では pool に戻るので、既に足りていれば確保しない。
        // 根以外の値はどれかの capture の値なので、節点数は capture 数でほぼ決まる
        // （JSON 1 MB: capture 178,342 / 節点 178,343。P4 x64: capture 9,731 / 節点 10,434。
        // P4 は leaf 型への昇格が節点を足す）。slot は record の field 分（`RULE_SLOTS`）と
        // list の要素（capture 数が上限）。
        let captured = caps_flat.len();
        self.tree
            .reserve(captured + captured / 8 + 1, rule_slots + captured);
    }
    self.caps_flat = caps_flat;
    self.caps_pending = pending;
    (captures, lexical, tokens)
}
fn recovery_occurrences(&self, root: EventId) -> (Vec<Recovery>, Vec<Diagnostic>) {
    // D-025: `captureOccurrences` は「回復した領域を**自分の値としてそのまま持つ**
    // capture 出現」。間に AST ノードを作る（あるいは捨てる）規則が入ると、その外側の
    // capture の値はノードであって回復領域ではないので数えない。node 境界の深さを
    // 数え、capture と同じ深さにある回復だけを結び付ける。
    enum Visit {
        Enter(EventId),
        CaptureDone { start: usize, depth: u32 },
        NodeLeave,
    }
    let mut recoveries: Vec<Recovery> = Vec::new();
    // 回復ごとの node 境界の深さ（`recoveries` と同じ並び）。
    let mut recovery_depth: Vec<u32> = Vec::new();
    let mut diagnostics = Vec::new();
    let mut stack = vec![Visit::Enter(root)];
    let mut capture_order = 0;
    let mut depth = 0u32;
    while let Some(visit) = stack.pop() {
        let id = match visit {
            Visit::NodeLeave => {
                depth -= 1;
                continue;
            }
            Visit::CaptureDone { start, depth: at } => {
                // `capture_occurrence_ids` は出現表を返すかに依らない観測なので、
                // 番号付けは AST / lexical のときそのまま数える（D-035 の対象外）。
                if self.options.wants_ast() || self.options.lexical {
                    for (r, recovery) in recoveries[start..].iter_mut().enumerate() {
                        if recovery_depth[start + r] == at {
                            recovery.capture_occurrence_ids.push(capture_order);
                        }
                    }
                    capture_order += 1;
                }
                continue;
            }
            Visit::Enter(id) => id,
        };
        match self.ev(id) {
            Event::Join(a, b) => {
                stack.push(Visit::Enter(b));
                stack.push(Visit::Enter(a));
            }
            Event::Rule { rule, child, .. } => {
                if RULE_NODE[rule] {
                    depth += 1;
                    stack.push(Visit::NodeLeave);
                }
                stack.push(Visit::Enter(child));
            }
            Event::Values { child, .. } | Event::Nest { child, .. } => stack.push(Visit::Enter(child)),
            Event::Capture { child, .. } => {
                stack.push(Visit::CaptureDone {
                    start: recoveries.len(),
                    depth,
                });
                stack.push(Visit::Enter(child));
            }
            Event::Recovery { span, detail } => {
                let RecoveryEvent {
                    rule,
                    mode,
                    sync_span,
                    diag,
                    hints,
                } = self.recovery_events[detail as usize];
                // D-027: 公開する候補は表示語彙（`farthestExpected` と同じ蓄積）で、
                // 範囲は回復した規則の frame。主診断 DAG の label は Rust 内部の語彙
                // なので候補には使わず、規則経路の復元にだけ使う（D-020）。
                let path = self.diag.summary(diag).map_or(vec![], |(_, _, path)| path);
                let (far, expected, expected_terminals, contexts) = self
                    .recovery_hints
                    .get(hints as usize)
                    .and_then(Clone::clone)
                    .unwrap_or((span[0], vec![], vec![], vec![]));
                let rule_path: Vec<_> = path.into_iter().map(|r| RULES[r]).collect();
                let span = self.span(span);
                diagnostics.push(Diagnostic {
                    kind: DiagnosticKind::Recovery,
                    offset_cp: span[0],
                    length_cp: span[1] - span[0],
                    farthest_cp: self.cp(far),
                    expected: expected.clone(),
                    farthest_expected: expected,
                    expected_terminals,
                    expected_contexts: CursorContext::decode(&contexts),
                    deepest_rule: rule_path.last().copied(),
                    rule_path,
                    message: Some("recovered input".into()),
                    recovery_id: Some(recoveries.len()),
                });
                recovery_depth.push(depth);
                recoveries.push(Recovery {
                    rule_id: RULES[rule],
                    mode,
                    span,
                    sync_span: sync_span.map(|s| self.span(s)),
                    capture_occurrence_ids: vec![],
                });
            }
            _ => {}
        }
    }
    (recoveries, diagnostics)
}
pub(crate) fn finish(self, step: Step) -> ParseResult {
    self.finish_checked(step).0
}
/// 結果と「診断付きで解析し直す必要があるか」を返す（`ParseOptions::diagnostics` 参照）。
/// fast mode で診断が要る結果になった入口は、同じ入力を診断モードで解析し直す。
pub(crate) fn finish_checked(mut self, mut step: Step) -> (ParseResult, bool) {
    if let Some(offset) = self.depth_failure {
        step = self.fail(State::default(), offset, "maximum parse depth exceeded");
    }
    if self.diag.exhausted || self.display.exhausted {
        self.resource_failure
            .get_or_insert((0, "diagnostic budget exceeded"));
    }
    if self.resource_failure.is_some() {
        step = Step {
            ok: false,
            ..Step::yes(State::default())
        };
    }
    // require_eof を問わず「入力が残った」ことを再解析の条件にする（保守的）。
    let incomplete = step.state.consumed != self.text.len();
    let trailing = step.ok && self.options.require_eof && incomplete;
    let ok = step.ok && !trailing;
    let consumed_cp = if step.ok {
        self.cp(step.state.consumed)
    } else {
        0
    };
    let matched_cp = if step.ok {
        self.cp(step.state.matched)
    } else {
        0
    };
    let mut diagnostics = Vec::new();
    if let Some((offset, label)) = self.resource_failure {
        diagnostics.push(Diagnostic {
            kind: DiagnosticKind::Resource,
            offset_cp: self.cp(offset),
            farthest_cp: self.cp(offset),
            expected: vec![label],
            farthest_expected: vec![label],
            expected_terminals: vec![],
            expected_contexts: vec![],
            deepest_rule: None,
            rule_path: vec![],
            message: Some(label.into()),
            recovery_id: None,
            length_cp: 0,
        });
    }
    // D-127: 最終の失敗は最遠失敗より raised failure を優先する（資源上限はさらに優先）。
    let raised = if step.ok || self.resource_failure.is_some() { None } else { self.raised };
    if let Some(raised) = raised {
        let offset = self.cp(raised.offset);
        diagnostics.push(Diagnostic {
            kind: match raised.name {
                Some(kind) => DiagnosticKind::Name(kind),
                None if raised.label => DiagnosticKind::Label,
                None => DiagnosticKind::Commit,
            },
            offset_cp: offset,
            farthest_cp: offset,
            expected: vec![raised.message],
            farthest_expected: vec![raised.message],
            expected_terminals: vec![],
            expected_contexts: vec![],
            deepest_rule: None,
            rule_path: vec![],
            message: Some(raised.message.into()),
            recovery_id: None,
            length_cp: self.cp(raised.end) - offset,
        });
    } else if let Some((pos, expected, path)) = self.diag.summary(step.diag) {
        let rule_path: Vec<_> = path.into_iter().map(|r| RULES[r]).collect();
        // D-129: 最遠位置に unique-longest の期待値が残っていれば、その種類の失敗にする（Classic と同じ）。
        let kind = if self.unique_failed && expected.contains(&"unique longest alternative") {
            DiagnosticKind::Ambiguity
        } else if self.unique_failed && expected.contains(&"nonempty unique longest alternative") {
            DiagnosticKind::EmptyChoice
        } else {
            DiagnosticKind::Syntax
        };
        diagnostics.push(Diagnostic {
            kind,
            offset_cp: self.cp(pos),
            farthest_cp: self.cp(pos),
            farthest_expected: expected.clone(),
            expected_terminals: vec![],
            expected_contexts: vec![],
            expected,
            deepest_rule: rule_path.last().copied(),
            rule_path,
            message: None,
            recovery_id: None,
            length_cp: 0,
        });
    }
    // D-014: farthest は失敗 frame / 成功枝内の失敗も含む独立観測。
    let (display_pos, display_expected) = self.display.summary();
    for diagnostic in &mut diagnostics {
        if matches!(diagnostic.kind, DiagnosticKind::Syntax | DiagnosticKind::Ambiguity | DiagnosticKind::EmptyChoice) {
            diagnostic.farthest_cp = self.cp(display_pos);
            diagnostic.farthest_expected = display_expected.clone();
        }
    }
    // D-171: 頼まれたときだけ、同じ最遠位置で実際に書ける終端を添える。
    let (terminals, contexts) = if DIAG
        && self.options.expected_terminals
        && self.resource_failure.is_none()
        && self.depth_failure.is_none()
    {
        (self.display.terminals(), CursorContext::decode(&self.display.contexts()))
    } else {
        (vec![], vec![])
    };
    for diagnostic in &mut diagnostics {
        diagnostic.expected_terminals.clone_from(&terminals);
        diagnostic.expected_contexts.clone_from(&contexts);
    }
    let hints = diagnostics
        .iter()
        .filter(|d| d.kind == DiagnosticKind::Syntax)
        .cloned()
        .collect();
    if trailing {
        let (mut farthest_cp, mut farthest_expected, deepest_rule, rule_path) =
            diagnostics
                .pop()
                .map_or((self.cp(display_pos), display_expected, None, vec![]), |d| {
                    (
                        d.farthest_cp,
                        d.farthest_expected,
                        d.deepest_rule,
                        d.rule_path,
                    )
                });
        if self.token_stream_profile && farthest_cp <= consumed_cp {
            farthest_cp = consumed_cp;
            farthest_expected.push("end of input");
            farthest_expected.sort_unstable();
            farthest_expected.dedup();
        }
        diagnostics.push(Diagnostic {
            kind: DiagnosticKind::TrailingInput,
            offset_cp: consumed_cp,
            farthest_cp,
            farthest_expected,
            expected_terminals: terminals,
            expected_contexts: contexts,
            expected: vec!["end of input"],
            deepest_rule,
            rule_path,
            message: None,
            recovery_id: None,
            length_cp: 0,
        });
    }
    if ok {
        diagnostics.clear();
    }
    // recovery を持たない文法では Recovery event が無く、走査しても空になる（走査を省く）。
    let (recoveries, recovery_diagnostics) = if step.ok && HAS_RECOVERY {
        self.recovery_occurrences(step.events)
    } else {
        (vec![], vec![])
    };
    diagnostics.splice(0..0, recovery_diagnostics);
    // 走査は AST の直下 capture 表のために `build_ast` でも要る。公開する出現表を作るかは
    // `occurrences` / `lexical` が決める（D-035）。認識だけで要求も無ければ走査ごと省く。
    // 出現表は解析全体が成立したときだけ公開する（D-158）。回復した解析は、回復領域の
    // `capture_occurrences` が表の添字を指すので、入力が残っていても公開する。
    let (captures, lexical, tokens) =
        if (ok || !recoveries.is_empty()) && (self.options.occurrences || self.options.lexical) {
            self.occurrences::<true>(step.events)
        } else if ok && self.options.wants_ast() {
            self.occurrences::<false>(step.events)
        } else {
            (vec![], vec![], vec![])
        };
    // D-077: AST は木（`self.tree`）へ作り、所有 `Ast` はそこから写す。
    let mut root = None;
    let mut mapped = false;
    self.nested_roots.clear();
    if ok && self.options.wants_ast() {
        match self.build_values(step.events).and_then(|mut nodes| {
            
            // D-160: 入口の AST 値は node（写像した規則・enum）で数える（Java は入口の node の列、
            // Classic は投影した node の数で決める）。node が無く、値が字句 1 つだけのときは、その字句を
            // AST にする（写像の無い入口の単独の text。`docs/harness-driver-protocol.md` の Rust の観測）。
            // node が無く字句が 2 つ以上なら AST なしの成功（D-028 (a)・D-156。Java も `ast: null`）。
            if nodes.len() > 1 {
                if nodes.iter().any(|&node| self.tree.kind(node) != super::ast::tree::KIND_TEXT) {
                    nodes.retain(|&node| self.tree.kind(node) != super::ast::tree::KIND_TEXT);
                } else {
                    nodes.clear();
                }
            }
            if nodes.len() == 1 {
                Ok(Some(nodes[0]))
            } else if nodes.is_empty() {
                // D-028: entry が AST 値を作らないのは mapping 失敗ではない（ast=null / mappingError=null）。
                Ok(None)
            } else {
                Err(mapping_failure("entry produced more than one AST value"))
            }
        }) {
            Ok(value) => {
                root = value;
                mapped = true;
            }
            Err(failure) => {
                let [start, end] = failure.span.map_or([consumed_cp; 2], |span| self.span(span));
                diagnostics.push(Diagnostic {
                    kind: DiagnosticKind::Mapping,
                    offset_cp: start,
                    farthest_cp: start,
                    expected: vec![],
                    farthest_expected: vec![],
                    expected_terminals: vec![],
                    expected_contexts: vec![],
                    deepest_rule: None,
                    rule_path: vec![],
                    message: Some(failure.message),
                    recovery_id: None,
                    length_cp: end - start,
                });
            }
        }
    }
    let ast = if self.options.build_ast {
        root.map(|root| self.tree.project(self.text, root))
    } else {
        None
    };
    let mut node_spans = Vec::new();
    if mapped && self.options.build_ast {
        node_spans.reserve_exact(self.tree.typed_node_count());
        self.tree.push_node_spans(&mut node_spans);
    }
    self.statistics.memo_entries = self.memo.len();
    self.statistics.memo_max_probe = self
        .memo
        .max_probe_len()
        .max(self.trivia_cache.max_probe_len());
    self.statistics.recipes = self.arena.len() - 1;
    self.statistics.ast_nodes = if mapped {
        self.tree.typed_node_count()
    } else {
        0
    };
    self.statistics.lexical_runs = self.lex.runs;
    self.statistics.lexical_probes = self.lex.probes;
    self.statistics.trivia_skip_hits = self.trivia_skip.hits.get();
    self.statistics.trivia_skip_misses = self.trivia_skip.misses.get();
    // value span は要求されたときだけ集める（D-035）。AST 自体は先に完成している。
    let mut value_spans = Vec::new();
    if let (true, Some(root)) = (self.options.value_spans, root) {
        value_spans.reserve(self.tree.node_count());
        let mut path = String::with_capacity(128);
        self.tree
            .collect_value_spans(self.text, root, &mut path, &mut value_spans);
    }
    // 木を返すときは結果へ移し（入力を 1 回複製する）、返さないときは pool へ戻す。
    let tree = match root {
        Some(root) if self.options.ast_tree => {
            let mut tree = std::mem::take(&mut self.tree);
            tree.set_root(root);
            tree.set_source(self.text);
            Some(tree)
        }
        _ => None,
    };
    let capture_boundaries = if mapped { self.capture_boundaries() } else { Vec::new() };
    let lexing = if self.options.collect_lexemes { self.stream_profile.map(|profile| LexingSession::new(self.text, self.options.preserve_trivia, profile, self.stream_lexemes.remove(&profile).unwrap_or_default(), Self::stream_next)) } else { None };
    let result = ParseResult {
        lexing,
        capture_boundaries,
        value_spans,
        ok,
        consumed_cp,
        matched_cp,
        farthest_cp: if ok { consumed_cp } else { self.cp(display_pos) },
        ast,
        tree,
        captures,
        lexical,
        tokens,
        node_spans,
        diagnostics,
        hints,
        recoveries,
        declarations: if step.ok {
            self.scope.all_declarations().to_vec()
        } else {
            vec![]
        },
        references: if step.ok {
            self.scope.references().to_vec()
        } else {
            vec![]
        },
        scope_diagnostics: if step.ok {
            self.scope.diagnostics().to_vec()
        } else {
            vec![]
        },
        statistics: self.statistics,
        scope: ScopeResult {
            depth: self.scope.depth(),
            mode: SCOPE_MODES.to_vec(),
            events: if step.ok {
                self.effects
                    .iter()
                    .enumerate()
                    .map(|(order, effect)| {
                        // D-029: enter / leave / clear の name は scope を持つ規則名。
                        let owner = || effect.name.map(str::to_owned);
                        let (action, name, offset_cp, length_cp) = match &*effect.value {
                            ScanEffect::Enter => ("enter", owner(), effect.offset_cp, 0),
                            ScanEffect::Leave => ("leave", owner(), effect.offset_cp, 0),
                            ScanEffect::Clear => ("clear", owner(), effect.offset_cp, 0),
                            ScanEffect::Declare { name, offset_cp } => {
                                ("declare", Some(name.clone()), *offset_cp, effect.length_cp)
                            }
                            ScanEffect::Use {
                                name,
                                offset_cp,
                                len_cp,
                            } => ("use", Some(name.clone()), *offset_cp, *len_cp),
                            ScanEffect::Diagnostic {
                                message,
                                offset_cp,
                                len_cp,
                                ..
                            } => ("error", Some(message.clone()), *offset_cp, *len_cp),
                        };
                        ScopeEvent {
                            order,
                            action,
                            mode: effect.mode,
                            name,
                            offset_cp,
                            length_cp,
                        }
                    })
                    .collect()
            } else {
                vec![]
            },
        },
    };
    // 診断を要する結果（失敗・入力の残り・recovery / mapping / resource 診断）は fast mode では
    // 観測を持たないので、入口が診断モードで解析し直す。scope の意味診断（`scope_diagnostics`）は
    // 診断機構ではなく scope store の効果なので、fast mode でも同じものが得られる（再解析しない）。
    let escalate = !DIAG
        && (!result.ok
            || incomplete
            || !result.diagnostics.is_empty()
            || !result.recoveries.is_empty());
    self.recycle();
    (result, escalate)
}
}
