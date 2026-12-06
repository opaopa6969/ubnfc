//! 採用結果だけから構築する AST。数値 capture は字句 String。
#![allow(non_camel_case_types, non_snake_case)]
use super::api::Span;
#[derive(Clone,Debug,PartialEq)]
pub enum Ast { Text(String), Null,
g_OptionalListAST_2e_Root(g_OptionalListAST_2e_Root),
}
pub type g_OptionalListAST = Ast;
#[derive(Clone,Debug,PartialEq)] pub struct g_OptionalListAST_2e_Root { pub span:Span, pub node_id:usize,
pub g_value: Option<Vec<String>>,
}
impl Ast { pub fn span(&self)->Option<Span> { match self {Self::Text(_)|Self::Null=>None,
Self::g_OptionalListAST_2e_Root(node)=>Some(node.span),
}}
pub fn type_name(&self)->&'static str { match self {Self::Text(_)=>"text",Self::Null=>"null",
Self::g_OptionalListAST_2e_Root(_)=>"Root",
}}
pub fn type_id(&self)->&'static str {match self {Self::Text(_)=>"text",Self::Null=>"null",
Self::g_OptionalListAST_2e_Root(_)=>"OptionalListAST.Root",
}}
#[cfg(feature="json")] pub fn canonical_value(&self)->serde_json::Value { match self { Self::Text(value)=>serde_json::Value::String(value.clone()),Self::Null=>serde_json::Value::Null,
Self::g_OptionalListAST_2e_Root(node)=>serde_json::json!({"fields":{
"value":({ let n = &node.g_value; match n { Some(n0) => serde_json::Value::Array(n0.iter().map(|n1| serde_json::Value::String(n1.clone())).collect()), None => serde_json::Value::Null } }),
},"span":node.span,"type":"Root"}),
}}
#[cfg(feature="json")] pub fn canonical_json(&self)->String {serde_json::to_string(&self.canonical_value()).expect("finite canonical AST")}
}
#[cfg(feature="json")] impl serde::Serialize for Ast {fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error> {self.canonical_value().serialize(serializer)}}
/// D-077: arena 形の AST。所有 `Ast` はこの木から写す。
pub mod tree {
#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, clippy::all)]
// D-077: 採用結果の AST を arena（SoA）で持つ形。所有 `Ast` は常にこの木から写す。
//
// - 節点は `nodes: Vec<TreeNode>`（24 byte）に作った順で並ぶ。子は `slots: Vec<u32>` の添字で指す。
// - 文字列は持たない。Text 節点は入力の byte 範囲 `[a, b)` で、値は常に入力の部分文字列
//   （semantic text は trim 済み範囲か token の content 範囲で、どちらも入力の中にある）。
// - record の field は宣言順に slot を持つ: scalar / optional は 1 slot（空は `NONE`）、
//   list は 2 slot（`slots` 内の開始位置と個数。要素は record より先に `slots` へ積む）。
// - `#[doc(hidden)] pub` の構築用メソッドは生成 runtime 専用（driver が runtime を別 crate へ
//   `#[path]` で取り込むため crate 内可視にできない）。利用者は呼ばない。
// - 作ったが採用されなかった節点（値の包み直しで捨てた Text 等）も `nodes` に残る。
//   根から辿れないだけで観測には出ない（所有 `Ast` と同じ）。
use super::super::api::{NodeSpan, Span, ValueSpan};
/// 空の slot（optional の無値）と、根の無い木。
pub const NONE: u32 = u32::MAX;
pub const KIND_TEXT: u16 = 0;
pub const KIND_NULL: u16 = 1;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TreeNode {
    kind: u16,
    /// 節点を作った規則（`RULE_IDS` の添字）。Text / Null は 0。
    rule: u16,
    /// 型付き節点の作成順（`NodeSpan::node_id`）。Text / Null は 0。
    node_id: u32,
    /// code point の範囲。Text は値の出自（extent）。
    span: [u32; 2],
    /// Text: byte 範囲。record: 最初の slot。enum: variant の番号。
    a: u32,
    b: u32,
}
/// `@nestedCaptures` の値の境界 1 つ（#172）。record の nested field の slot はこの添字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NestedCell {
    /// `CELL_VALUE` / `CELL_OPTIONAL` / `CELL_LIST`。
    kind: u8,
    /// 値の葉が i32 なら `a` が値（`CELL_VALUE` のとき）。
    integer: bool,
    /// code point の範囲。
    span: [u32; 2],
    /// 原文の byte 範囲。
    bytes: [u32; 2],
    /// optional: 子の cell（無ければ `NONE`）。list: `cell_items` の開始。value(i32): 値。
    a: u32,
    /// list: 要素の数。
    b: u32,
}
pub(crate) const CELL_VALUE: u8 = 0;
pub(crate) const CELL_OPTIONAL: u8 = 1;
pub(crate) const CELL_LIST: u8 = 2;
/// 1 回の parse の AST を arena に持つ木（`ParseOptions::ast_tree`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AstTree {
    source: String,
    nodes: Vec<TreeNode>,
    slots: Vec<u32>,
    cells: Vec<NestedCell>,
    cell_items: Vec<u32>,
    typed: u32,
    root: u32,
}
impl Default for AstTree {
    fn default() -> Self {
        Self {
            source: String::new(),
            nodes: Vec::new(),
            slots: Vec::new(),
            cells: Vec::new(),
            cell_items: Vec::new(),
            typed: 0,
            root: NONE,
        }
    }
}
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).expect("AST tree offsets fit in u32 (input_bytes <= u32::MAX)")
}
fn span_of(node: &TreeNode) -> Span {
    [node.span[0] as usize, node.span[1] as usize]
}
impl AstTree {
    /// 解析した入力（Text 節点の値はこの部分文字列）。
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn root(&self) -> Option<NodeRef<'_>> {
        (self.root != NONE).then_some(NodeRef {
            tree: self,
            id: self.root,
        })
    }
    /// 任意の節点（`NodeRef::id` の値）。範囲外は `None`。
    pub fn node(&self, id: u32) -> Option<NodeRef<'_>> {
        ((id as usize) < self.nodes.len()).then_some(NodeRef { tree: self, id })
    }
    /// arena の節点数（Text と、根から辿れない節点を含む）。
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    /// 子の参照に使っている slot（u32）の数。
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }
    /// 型付き節点の数（`Statistics::ast_nodes` と同じ）。
    pub fn typed_node_count(&self) -> usize {
        self.typed as usize
    }
    /// 所有 `Ast` へ写す（`ParseOptions::build_ast` が作るものと同じ値）。
    pub fn to_ast(&self) -> Option<super::Ast> {
        self.root().map(|root| root.to_ast())
    }
    /// `ParseResult::node_spans` と同じ表（作成順）。
    pub fn node_spans(&self) -> Vec<NodeSpan> {
        let mut out = Vec::with_capacity(self.typed as usize);
        self.push_node_spans(&mut out);
        out
    }
    /// `ParseOptions::value_spans` と同じ表（canonical AST の JSON pointer 順）。
    pub fn value_spans(&self) -> Vec<ValueSpan> {
        let mut out = Vec::new();
        if self.root != NONE {
            let mut path = String::with_capacity(128);
            self.collect_value_spans(&self.source, self.root, &mut path, &mut out);
        }
        out
    }
    /// この木が確保している byte 数（容量ベース）。
    pub fn heap_bytes(&self) -> usize {
        self.source.capacity()
            + self.nodes.capacity() * std::mem::size_of::<TreeNode>()
            + self.slots.capacity() * std::mem::size_of::<u32>()
            + self.cells.capacity() * std::mem::size_of::<NestedCell>()
            + self.cell_items.capacity() * std::mem::size_of::<u32>()
    }
    #[doc(hidden)]
    pub fn push_node_spans(&self, out: &mut Vec<NodeSpan>) {
        for node in &self.nodes {
            if node.kind > KIND_NULL {
                out.push(NodeSpan {
                    node_id: node.node_id as usize,
                    rule_id: RULE_IDS[node.rule as usize],
                    node_type: TYPE_NAMES[node.kind as usize],
                    span: span_of(node),
                });
            }
        }
    }
    #[doc(hidden)]
    pub fn clear(&mut self) {
        self.source.clear();
        self.nodes.clear();
        self.slots.clear();
        self.cells.clear();
        self.cell_items.clear();
        self.typed = 0;
        self.root = NONE;
    }
    #[doc(hidden)]
    pub fn reserve(&mut self, nodes: usize, slots: usize) {
        self.nodes.reserve(nodes);
        self.slots.reserve(slots);
    }
    #[doc(hidden)]
    pub fn set_root(&mut self, root: u32) {
        self.root = root;
    }
    #[doc(hidden)]
    pub fn set_source(&mut self, source: &str) {
        self.source.clear();
        self.source.push_str(source);
    }
    #[inline]
    fn push(&mut self, node: TreeNode) -> u32 {
        let id = to_u32(self.nodes.len());
        self.nodes.push(node);
        id
    }
    /// 入力 `[bytes[0], bytes[1])` を値とする Text 節点。`extent` は値の出自（code point）。
    #[inline]
    #[doc(hidden)]
    pub fn text(&mut self, extent: Span, bytes: [usize; 2]) -> u32 {
        self.push(TreeNode {
            kind: KIND_TEXT,
            rule: 0,
            node_id: 0,
            span: [to_u32(extent[0]), to_u32(extent[1])],
            a: to_u32(bytes[0]),
            b: to_u32(bytes[1]),
        })
    }
    /// Text の出自を付け直す（leaf 型へ昇格した Text は capture の範囲を出自にする）。
    #[doc(hidden)]
    pub fn set_extent(&mut self, id: u32, extent: Span) {
        self.nodes[id as usize].span = [to_u32(extent[0]), to_u32(extent[1])];
    }
    /// list field の要素を積み、record の 2 slot（開始, 個数）を返す。
    #[inline]
    #[doc(hidden)]
    pub fn list(&mut self, items: &[u32]) -> [u32; 2] {
        let start = to_u32(self.slots.len());
        self.slots.extend_from_slice(items);
        [start, to_u32(items.len())]
    }
    /// nested の境界 1 つを積み、その添字を返す（#172）。`items` は list の要素の cell。
    #[doc(hidden)]
    pub fn nested_cell(&mut self, kind: u8, span: Span, bytes: [usize; 2], child: Option<u32>, items: &[u32], integer: Option<i32>) -> u32 {
        let (a, b) = match kind {
            CELL_OPTIONAL => (child.unwrap_or(NONE), 0),
            CELL_LIST => {
                let start = to_u32(self.cell_items.len());
                self.cell_items.extend_from_slice(items);
                (start, to_u32(items.len()))
            }
            _ => (integer.map_or(0, |v| v as u32), 0),
        };
        let id = to_u32(self.cells.len());
        self.cells.push(NestedCell {
            kind,
            integer: integer.is_some(),
            span: [to_u32(span[0]), to_u32(span[1])],
            bytes: [to_u32(bytes[0]), to_u32(bytes[1])],
            a,
            b,
        });
        id
    }
    #[doc(hidden)]
    pub fn nested_value_spans(&self, source: &str, cell: u32, path: &mut String, out: &mut Vec<ValueSpan>) {
        let c = self.cells[cell as usize];
        match c.kind {
            CELL_OPTIONAL => {
                if c.a != NONE {
                    self.nested_value_spans(source, c.a, path, out);
                }
            }
            CELL_LIST => {
                for i in 0..c.b {
                    let item = self.cell_items[(c.a + i) as usize];
                    let len = path.len();
                    let _ = std::fmt::Write::write_fmt(path, format_args!("/{i}"));
                    self.nested_value_spans(source, item, path, out);
                    path.truncate(len);
                }
            }
            _ => out.push(ValueSpan {
                path: path.clone(),
                span: [c.span[0] as usize, c.span[1] as usize],
                text: Some(source[c.bytes[0] as usize..c.bytes[1] as usize].to_owned()),
            }),
        }
    }
    /// nested の境界（record の nested field の値）。
    pub fn nested(&self, cell: u32) -> NestedRef<'_> {
        NestedRef { tree: self, cell }
    }
    #[inline]
    #[doc(hidden)]
    pub fn record(&mut self, kind: u16, rule: u16, span: Span, fields: &[u32]) -> u32 {
        let first = to_u32(self.slots.len());
        self.slots.extend_from_slice(fields);
        let node_id = self.typed;
        self.typed += 1;
        self.push(TreeNode {
            kind,
            rule,
            node_id,
            span: [to_u32(span[0]), to_u32(span[1])],
            a: first,
            b: to_u32(fields.len()),
        })
    }
    #[inline]
    #[doc(hidden)]
    pub fn enumeration(&mut self, kind: u16, rule: u16, span: Span, value: u32) -> u32 {
        let node_id = self.typed;
        self.typed += 1;
        self.push(TreeNode {
            kind,
            rule,
            node_id,
            span: [to_u32(span[0]), to_u32(span[1])],
            a: value,
            b: 0,
        })
    }
    #[inline]
    #[doc(hidden)]
    pub fn kind(&self, id: u32) -> u16 {
        self.nodes[id as usize].kind
    }
    #[doc(hidden)]
    pub fn type_id_of(&self, id: u32) -> &'static str {
        TYPE_IDS[self.kind(id) as usize]
    }
    #[doc(hidden)]
    pub fn type_name_of(&self, id: u32) -> &'static str {
        TYPE_NAMES[self.kind(id) as usize]
    }
    #[inline]
    fn slot(&self, id: u32, index: usize) -> u32 {
        self.slots[self.nodes[id as usize].a as usize + index]
    }
    #[inline]
    fn items(&self, id: u32, index: usize) -> &[u32] {
        let first = self.nodes[id as usize].a as usize + index;
        let (start, len) = (self.slots[first] as usize, self.slots[first + 1] as usize);
        &self.slots[start..start + len]
    }
    /// list field の要素（`slots` の開始位置と個数）。
    #[inline]
    fn list_at(&self, start: u32, len: u32) -> &[u32] {
        &self.slots[start as usize..start as usize + len as usize]
    }
    #[inline]
    fn text_in<'s>(&self, source: &'s str, id: u32) -> &'s str {
        let node = &self.nodes[id as usize];
        &source[node.a as usize..node.b as usize]
    }
    fn text_value_span(&self, source: &str, id: u32, path: &str, out: &mut Vec<ValueSpan>) {
        out.push(ValueSpan {
            path: path.to_owned(),
            span: span_of(&self.nodes[id as usize]),
            text: Some(self.text_in(source, id).to_owned()),
        });
    }
}
/// `@nestedCaptures` の値の境界（#172）。optional / list の container と text / i32 の葉。
/// 境界の種類・原文の code point 範囲・原文を持ち、所有 `Ast` の型付き値もここから写す。
#[derive(Clone, Copy)]
pub struct NestedRef<'t> {
    tree: &'t AstTree,
    cell: u32,
}
impl std::fmt::Debug for NestedRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NestedRef").field("kind", &self.kind()).field("span", &self.span()).finish()
    }
}
impl<'t> NestedRef<'t> {
    fn cell(&self) -> &'t NestedCell {
        &self.tree.cells[self.cell as usize]
    }
    /// `value` / `optional` / `list`（Classic の境界の種類）。
    pub fn kind(&self) -> &'static str {
        match self.cell().kind {
            CELL_OPTIONAL => "optional",
            CELL_LIST => "list",
            _ => "value",
        }
    }
    /// 原文の code point 範囲。
    pub fn span(&self) -> Span {
        let c = self.cell();
        [c.span[0] as usize, c.span[1] as usize]
    }
    /// 原文（正規化・trim なし）。
    pub fn text(&self) -> &'t str {
        let c = self.cell();
        &self.tree.source_or_empty()[c.bytes[0] as usize..c.bytes[1] as usize]
    }
    /// optional の中身（無ければ `None`）。
    pub fn some(&self) -> Option<Self> {
        let c = self.cell();
        (c.kind == CELL_OPTIONAL && c.a != NONE).then_some(Self { tree: self.tree, cell: c.a })
    }
    /// list の要素（出現順）。optional なら中身 0〜1 個。
    pub fn children(&self) -> Vec<Self> {
        let c = self.cell();
        match c.kind {
            CELL_LIST => self.tree.cell_items[c.a as usize..(c.a + c.b) as usize]
                .iter()
                .map(|&cell| Self { tree: self.tree, cell })
                .collect(),
            CELL_OPTIONAL => self.some().into_iter().collect(),
            _ => Vec::new(),
        }
    }
    /// i32 の葉の値。
    pub fn integer(&self) -> Option<i32> {
        let c = self.cell();
        (c.kind == CELL_VALUE && c.integer).then_some(c.a as i32)
    }
}
impl AstTree {
    fn source_or_empty(&self) -> &str {
        &self.source
    }
    #[doc(hidden)]
    pub fn nested_text<'s>(&self, source: &'s str, cell: u32) -> &'s str {
        let c = &self.cells[cell as usize];
        &source[c.bytes[0] as usize..c.bytes[1] as usize]
    }
    #[doc(hidden)]
    pub fn nested_integer(&self, cell: u32) -> i32 {
        self.cells[cell as usize].a as i32
    }
    #[doc(hidden)]
    pub fn nested_some(&self, cell: u32) -> Option<u32> {
        let c = &self.cells[cell as usize];
        (c.a != NONE).then_some(c.a)
    }
    #[doc(hidden)]
    pub fn nested_items(&self, cell: u32) -> &[u32] {
        let c = &self.cells[cell as usize];
        &self.cell_items[c.a as usize..(c.a + c.b) as usize]
    }
    #[doc(hidden)]
    pub fn nested_span(&self, cell: u32) -> Span {
        let c = &self.cells[cell as usize];
        [c.span[0] as usize, c.span[1] as usize]
    }
    #[doc(hidden)]
    pub fn nested_kind(&self, cell: u32) -> u8 {
        self.cells[cell as usize].kind
    }
}
/// 木の 1 節点（Text / Null / 型付き節点）。
#[derive(Clone, Copy)]
pub struct NodeRef<'t> {
    tree: &'t AstTree,
    id: u32,
}
impl PartialEq for NodeRef<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.tree, other.tree) && self.id == other.id
    }
}
impl Eq for NodeRef<'_> {}
impl std::fmt::Debug for NodeRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeRef")
            .field("id", &self.id)
            .field("type", &self.type_name())
            .finish()
    }
}
impl<'t> NodeRef<'t> {
    pub fn id(&self) -> u32 {
        self.id
    }
    pub fn tree(&self) -> &'t AstTree {
        self.tree
    }
    /// 型付き節点の範囲（code point）。Text / Null は `None`（`Ast::span` と同じ）。
    pub fn span(&self) -> Option<Span> {
        let node = &self.tree.nodes[self.id as usize];
        (node.kind > KIND_NULL).then(|| span_of(node))
    }
    pub fn type_name(&self) -> &'static str {
        self.tree.type_name_of(self.id)
    }
    pub fn type_id(&self) -> &'static str {
        self.tree.type_id_of(self.id)
    }
    /// Text 節点の値（入力の部分文字列、複製しない）。
    pub fn text(&self) -> Option<&'t str> {
        (self.tree.kind(self.id) == KIND_TEXT)
            .then(|| self.tree.text_in(&self.tree.source, self.id))
    }
    pub fn is_null(&self) -> bool {
        self.tree.kind(self.id) == KIND_NULL
    }
    pub fn to_ast(&self) -> super::Ast {
        self.tree.project(&self.tree.source, self.id)
    }
}
/// list field（要素は節点）。
#[derive(Clone, Copy)]
pub struct NodeList<'t> {
    tree: &'t AstTree,
    ids: &'t [u32],
}
impl std::fmt::Debug for NodeList<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
impl<'t> NodeList<'t> {
    pub fn len(&self) -> usize {
        self.ids.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<NodeRef<'t>> {
        let tree = self.tree;
        self.ids.get(index).map(|&id| NodeRef { tree, id })
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = NodeRef<'t>> + 't {
        let tree = self.tree;
        self.ids.iter().map(move |&id| NodeRef { tree, id })
    }
}
/// list field（要素は文字列。入力の部分文字列を返す）。
#[derive(Clone, Copy)]
pub struct TextList<'t> {
    tree: &'t AstTree,
    ids: &'t [u32],
}
impl std::fmt::Debug for TextList<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
impl<'t> TextList<'t> {
    pub fn len(&self) -> usize {
        self.ids.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<&'t str> {
        let tree = self.tree;
        self.ids
            .get(index)
            .map(|&id| tree.text_in(&tree.source, id))
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &'t str> + 't {
        let tree = self.tree;
        self.ids
            .iter()
            .map(move |&id| tree.text_in(&tree.source, id))
    }
}
pub const K_g_OptionalListAST_2e_Root: u16 = 2;
pub(crate) const TYPE_IDS: &[&str] = &["text","null","OptionalListAST.Root"];
pub(crate) const TYPE_NAMES: &[&str] = &["text","null","Root"];
pub(crate) const RULE_IDS: &[&str] = &["OptionalList::Root"];
/// `super::Ast` と同じ形の、木への参照。
#[derive(Clone, Copy, Debug)]
pub enum Node<'t> { Text(&'t str), Null,
g_OptionalListAST_2e_Root(g_OptionalListAST_2e_Root<'t>),
}
impl<'t> NodeRef<'t> {
/// 型ごとの参照へ分ける。
pub fn get(&self) -> Node<'t> { let (tree, id) = (self.tree, self.id); match tree.kind(id) { KIND_TEXT => Node::Text(tree.text_in(&tree.source, id)), KIND_NULL => Node::Null,
K_g_OptionalListAST_2e_Root => Node::g_OptionalListAST_2e_Root(g_OptionalListAST_2e_Root { tree, id }),
_ => unreachable!("unknown AST node kind"), } }
}
impl<'t> NodeRef<'t> {
    /// Visits immediate typed children in field declaration and list order.
    /// Text, null and missing values are skipped. Each occurrence is visited,
    /// including repeated enum values. No owned AST is needed.
    pub fn for_each_child(&self, _visit: impl FnMut(Self)) {}
}
#[derive(Clone, Copy)] pub struct g_OptionalListAST_2e_Root<'t> { tree: &'t AstTree, id: u32 }
impl std::fmt::Debug for g_OptionalListAST_2e_Root<'_> { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.debug_struct("g_OptionalListAST_2e_Root").field("id", &self.id).finish() } }
impl<'t> g_OptionalListAST_2e_Root<'t> {
pub fn node(&self) -> NodeRef<'t> { NodeRef { tree: self.tree, id: self.id } }
pub fn span(&self) -> Span { span_of(&self.tree.nodes[self.id as usize]) }
pub fn node_id(&self) -> usize { self.tree.nodes[self.id as usize].node_id as usize }
pub fn to_ast(&self) -> super::g_OptionalListAST_2e_Root { self.tree.project_g_OptionalListAST_2e_Root(&self.tree.source, &self.tree.nodes[self.id as usize]) }
pub fn g_value(&self) -> NestedRef<'t> { self.tree.nested(self.tree.slot(self.id, 0)) }
}
impl AstTree {
/// 節点を所有 `Ast` へ写す。`source` は Text の byte 範囲を読む入力。
#[doc(hidden)] pub fn project(&self, source: &str, id: u32) -> super::Ast { let node = self.nodes[id as usize]; match node.kind { KIND_TEXT => super::Ast::Text(source[node.a as usize..node.b as usize].to_owned()), KIND_NULL => super::Ast::Null,
K_g_OptionalListAST_2e_Root => super::Ast::g_OptionalListAST_2e_Root(self.project_g_OptionalListAST_2e_Root(source, &node)),
_ => unreachable!("unknown AST node kind"), } }
fn project_g_OptionalListAST_2e_Root(&self, source: &str, node: &TreeNode) -> super::g_OptionalListAST_2e_Root { let f = &self.slots[node.a as usize..node.a as usize + 1]; super::g_OptionalListAST_2e_Root { span: span_of(node), node_id: node.node_id as usize,
g_value: self.nested_some(f[0]).map(|c0| self.nested_items(c0).iter().map(|&c1| self.nested_text(source, c1).to_owned()).collect::<Vec<_>>()),
} }
}
impl AstTree {
#[doc(hidden)] pub fn collect_value_spans(&self, source: &str, id: u32, path: &mut String, out: &mut Vec<ValueSpan>) { let _ = &source; let node = self.nodes[id as usize]; match node.kind { KIND_TEXT => out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: Some(self.text_in(source, id).to_owned()) }), KIND_NULL => {},
K_g_OptionalListAST_2e_Root => { out.push(ValueSpan { path: path.clone(), span: span_of(&node), text: None });
{ let len = path.len(); path.push_str("/fields/value"); self.nested_value_spans(source, self.slot(id, 0), path, out); path.truncate(len); }
},
_ => unreachable!("unknown AST node kind"), } }
}
#[cfg(feature="json")] impl AstTree {
/// 根の canonical JSON（所有 `Ast::canonical_json` と byte 一致）。
pub fn canonical_json(&self) -> Option<String> { self.root().map(|root| serde_json::to_string(&root.canonical_value()).expect("finite canonical AST")) }
}
#[cfg(feature="json")] impl<'t> NodeRef<'t> {
pub fn canonical_value(&self) -> serde_json::Value { let (tree, id) = (self.tree, self.id); let node = tree.nodes[id as usize]; let text = |v: u32| tree.text_in(&tree.source, v); let value = |v: u32| NodeRef { tree, id: v }.canonical_value(); let _ = (&text, &value); match node.kind { KIND_TEXT => serde_json::Value::String(text(id).to_owned()), KIND_NULL => serde_json::Value::Null,
K_g_OptionalListAST_2e_Root => serde_json::json!({"fields":{
"value":(match tree.nested_some(tree.slot(id, 0)) { Some(c0) => serde_json::Value::Array(tree.nested_items(c0).iter().map(|&c1| serde_json::Value::String(tree.nested_text(&tree.source, c1).to_owned())).collect()), None => serde_json::Value::Null }),
},"span":span_of(&node),"type":"Root"}),
_ => unreachable!("unknown AST node kind"), } }
}
}
