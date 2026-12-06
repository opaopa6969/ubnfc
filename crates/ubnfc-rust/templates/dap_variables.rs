use super::super::ast::tree::{Node, NodeRef};
use super::super::editor_support::rule_doc;
use super::{integer, is_ast_child, text, Adapter, Json, Reply, ToJson};
use std::any::Any;

/// AST の scope に足す値、または評価結果を展開したときの子。
#[derive(Clone, Debug)]
pub struct NamedValue {
    pub name: String,
    pub value: String,
    pub type_name: Option<String>,
    pub children: Vec<NamedValue>,
}

/// Debug Console、watch、setVariable の評価結果。
#[derive(Clone, Debug)]
pub struct Evaluation {
    pub result: String,
    pub type_name: Option<String>,
    pub children: Vec<NamedValue>,
}

/// 読み取り専用の式を評価したときの実行エラー。
#[derive(Clone, Copy, Debug)]
pub struct EvaluationError;

/// 同じ launch 内の停止点を再現する不変のスナップショット。
pub type EvaluatorSnapshot = Box<dyn Any>;

/// 生成 adapter に言語固有の評価器を組み込む。
/// watch と変数の照会は評価器と外部の状態を変更しない。
pub trait EvaluatorBridge {
    fn on_launch(&mut self, _program: &str, _source: &str, _root: NodeRef<'_>) {}

    fn on_enter_node(&mut self, _node: NodeRef<'_>) {}

    fn on_exit_node(&mut self, _node: NodeRef<'_>) {}

    fn variables(&self, _node: NodeRef<'_>) -> Vec<NamedValue> {
        Vec::new()
    }

    fn evaluate(
        &mut self,
        _expression: &str,
        _node: Option<NodeRef<'_>>,
        _context: Option<&str>,
    ) -> Option<Evaluation> {
        None
    }

    fn watch(&self, _expression: &str, _node: NodeRef<'_>) -> Option<Evaluation> {
        None
    }

    /// 条件式を副作用なしで評価できる場合に有効にする。
    fn supports_conditional_breakpoints(&self) -> bool {
        false
    }

    /// 停止前の候補節点を観測する。未知の式は `Ok(None)` を返す。
    fn evaluate_condition(
        &self,
        _expression: &str,
        _candidate: NodeRef<'_>,
    ) -> Result<Option<bool>, EvaluationError> {
        Ok(None)
    }

    /// logpoint の式を副作用なしで評価できる場合に有効にする。
    fn supports_logpoint_expressions(&self) -> bool {
        false
    }

    /// 停止前の候補節点から表示する値を読む。未知の式は `Ok(None)` を返す。
    fn evaluate_logpoint_expression(
        &self,
        _expression: &str,
        _candidate: NodeRef<'_>,
    ) -> Result<Option<String>, EvaluationError> {
        Ok(None)
    }

    /// 評価器の状態を保存し、一括で復元できる場合にだけ有効にする。
    /// 評価器が保持する状態のうち、復元できない外部副作用がある場合は無効にする。
    fn supports_reverse_execution(&self) -> bool {
        false
    }

    /// 節点へ移動した後の値、スコープ、実行状態を保存する。
    /// 保存できない停止点では `None` を返し、それまでの履歴を無効にする。
    fn snapshot(&self) -> Option<EvaluatorSnapshot> {
        None
    }

    /// 保存した状態から置き換え用の評価器を構築する。
    /// 評価器や外部の状態を変更せず、すべて復元できた場合だけ置き換え用の値を返す。
    fn restored(&self, _snapshot: &dyn Any) -> Result<Self, EvaluationError>
    where
        Self: Sized,
    {
        Err(EvaluationError)
    }

    fn set_variable(
        &mut self,
        _reference: Option<i32>,
        _name: Option<&str>,
        _value: Option<&str>,
        _node: Option<NodeRef<'_>>,
    ) -> Option<Evaluation> {
        None
    }
}

impl EvaluatorBridge for () {}

#[allow(dead_code)]
#[derive(Clone)]
pub(super) enum FieldValue {
    Text(String),
    Number(String),
    Node(u32),
    Optional(Option<Box<Self>>),
    Null,
    List(Vec<Self>),
}

#[allow(dead_code)]
impl FieldValue {
    fn text(value: &str) -> Self {
        Self::Text(value.into())
    }

    fn number(value: &str) -> Self {
        Self::Number(
            value
                .parse::<i32>()
                .map_or_else(|_| value.to_owned(), |n| n.to_string()),
        )
    }

    fn optional(value: Option<Self>) -> Self {
        Self::Optional(value.map(Box::new))
    }

    /// #172: `@nestedCaptures` の値（optional / list / text / i32）。
    fn nested(value: super::super::ast::tree::NestedRef<'_>) -> Self {
        match value.kind() {
            "optional" => Self::optional(value.some().map(Self::nested)),
            "list" => Self::List(value.children().into_iter().map(Self::nested).collect()),
            _ => match value.integer() {
                Some(n) => Self::Number(n.to_string()),
                None => Self::text(value.text()),
            },
        }
    }

    fn node(value: NodeRef<'_>) -> Self {
        if let Some(text) = value.text() {
            Self::text(text)
        } else if value.is_null() {
            Self::Null
        } else {
            Self::Node(value.id())
        }
    }
}

#[derive(Clone)]
pub(super) enum Handle {
    Node(usize),
    Fields(Vec<FieldValue>),
    Named(Vec<NamedValue>),
}

impl<B: EvaluatorBridge> Adapter<B> {
    pub(super) fn scopes(&mut self, args: &Json) -> Json {
        let mut scopes = Vec::new();
        if let Some(index) = self.frame_index(args) {
            scopes.push(scope("AST node", self.handle(Handle::Node(index))));
            let symbols = self.visible_symbols(index);
            if !symbols.is_empty() {
                scopes.push(scope("Symbols", self.handle(Handle::Named(symbols))));
            }
        }
        Json::object([("scopes", Json::Array(scopes))])
    }

    pub(super) fn variables(&mut self, args: &Json) -> Json {
        let handle = integer(args, "variablesReference")
            .and_then(index_from_id)
            .and_then(|index| self.handles.get(index))
            .cloned();
        let values = match handle {
            Some(Handle::Node(index)) => self.node_variables(index),
            Some(Handle::Fields(fields)) => fields
                .into_iter()
                .enumerate()
                .map(|(index, field)| self.field(&format!("[{index}]"), field))
                .collect(),
            Some(Handle::Named(values)) => {
                values.into_iter().map(|value| self.named(value)).collect()
            }
            None => Vec::new(),
        };
        Json::object([("variables", Json::Array(values))])
    }

    fn node_variables(&mut self, index: usize) -> Vec<Json> {
        let step = &self.steps[index];
        let node = self.tree.node(step.node).unwrap();
        let [start, end] = step.span;
        let (line, column) = self.site(start);
        let (end_line, end_column) = self.site(end);
        let mut variables = vec![
            variable("#type", node.type_name(), Some("astType"), 0),
            variable(
                "#text",
                &quote(slice(self.tree.source(), start, end)),
                Some("text"),
                0,
            ),
            variable(
                "#range",
                &format!("{line}:{column}-{end_line}:{end_column}"),
                Some("range"),
                0,
            ),
        ];
        if let Some(doc) = mapping_rule(node).and_then(rule_doc) {
            variables.push(variable("#doc", doc, Some("text"), 0));
        }
        let fields = fields(node);
        let extra = self.bridge.variables(node);
        variables.extend(
            fields
                .into_iter()
                .map(|(name, value)| self.field(name, value)),
        );
        variables.extend(extra.into_iter().map(|value| self.named(value)));
        variables
    }

    fn field(&mut self, name: &str, value: FieldValue) -> Json {
        match value {
            FieldValue::Optional(None) => variable(name, "(none)", Some("optional"), 0),
            FieldValue::Optional(Some(value)) => self.field(name, *value),
            FieldValue::Null => variable(name, "null", None, 0),
            FieldValue::Text(text) => variable(name, &quote(&text), Some("text"), 0),
            FieldValue::Number(number) => variable(name, &number, Some("Integer"), 0),
            FieldValue::List(list) if list.is_empty() => variable(name, "[]", Some("list"), 0),
            FieldValue::List(list) => variable(
                name,
                &format!("List({})", list.len()),
                Some("list"),
                self.handle(Handle::Fields(list)),
            ),
            FieldValue::Node(id) => {
                let node = self.tree.node(id).unwrap();
                if is_ast_child(node.type_id()) {
                    let type_name = node.type_name();
                    let reference = self
                        .steps
                        .iter()
                        .position(|step| step.node == id)
                        .map_or(0, |index| self.handle(Handle::Node(index)));
                    variable(name, type_name, Some("astNode"), reference)
                } else if let Some((value, type_name)) = enum_value(node) {
                    variable(name, value, Some(type_name), 0)
                } else {
                    // Java AST の透過 union に属さない record は値として表示される。
                    let (value, type_name) = java_record_value(node);
                    variable(name, &value, Some(type_name), 0)
                }
            }
        }
    }

    fn visible_symbols(&self, index: usize) -> Vec<NamedValue> {
        self.declarations
            .iter()
            .filter(|decl| decl.offset_cp <= self.steps[index].span[0])
            .map(|decl| {
                let (line, column) = self.site(decl.offset_cp);
                NamedValue {
                    name: decl.name.clone(),
                    value: format!("declared at {line}:{column}"),
                    type_name: Some("declaration".into()),
                    children: Vec::new(),
                }
            })
            .collect()
    }

    fn named(&mut self, value: NamedValue) -> Json {
        let reference = self.named_handle(value.children);
        variable(
            &value.name,
            &value.value,
            value.type_name.as_deref(),
            reference,
        )
    }

    fn named_handle(&mut self, children: Vec<NamedValue>) -> usize {
        if children.is_empty() {
            0
        } else {
            self.handle(Handle::Named(children))
        }
    }

    fn handle(&mut self, handle: Handle) -> usize {
        self.handles.push(handle);
        self.handles.len()
    }

    fn frame_index(&self, args: &Json) -> Option<usize> {
        integer(args, "frameId")
            .and_then(index_from_id)
            .filter(|&index| index < self.steps.len())
    }

    pub(super) fn evaluate(&mut self, args: &Json) -> Reply {
        let context = text(args, "context");
        let expression = text(args, "expression").unwrap_or("");
        let index = if integer(args, "frameId").is_some() {
            self.frame_index(args)
        } else {
            self.cursor
        };
        let node = index.and_then(|index| self.tree.node(self.steps[index].node));
        let answer = if context == Some("watch") {
            let mut current = self.cursor;
            while current.is_some() && current != index {
                current = self.steps[current.unwrap()].parent;
            }
            let Some(node) = node.filter(|_| current.is_some()) else {
                return Err("watch の評価には現在の停止フレームが必要です。".into());
            };
            self.bridge.watch(expression, node).ok_or_else(|| {
                "この watch 式を評価できません。EvaluatorBridge が読み取り専用の評価に対応する必要があります。".into()
            })
        } else {
            self.bridge
                .evaluate(expression, node, context)
                .ok_or_else(|| unsupported("evaluate"))
        }?;
        let reference = self.named_handle(answer.children);
        Ok(Some(value_body(
            "result",
            &answer.result,
            answer.type_name.as_deref(),
            reference,
        )))
    }

    pub(super) fn set_variable(&mut self, args: &Json) -> Reply {
        let node = self
            .cursor
            .and_then(|index| self.tree.node(self.steps[index].node));
        let answer = self
            .bridge
            .set_variable(
                integer(args, "variablesReference"),
                text(args, "name"),
                text(args, "value"),
                node,
            )
            .ok_or_else(|| unsupported("setVariable"))?;
        Ok(Some(value_body(
            "value",
            &answer.result,
            answer.type_name.as_deref(),
            0,
        )))
    }
}

fn index_from_id(id: i32) -> Option<usize> {
    usize::try_from(id).ok()?.checked_sub(1)
}

fn scope(name: &str, reference: usize) -> Json {
    Json::object([
        ("name", name.to_json()),
        ("expensive", Json::Bool(false)),
        ("variablesReference", reference.to_json()),
    ])
}

fn variable(name: &str, value: &str, type_name: Option<&str>, reference: usize) -> Json {
    let Json::Object(mut fields) = value_body("value", value, type_name, reference) else {
        unreachable!();
    };
    fields.insert("name".into(), name.to_json());
    Json::Object(fields)
}

fn value_body(key: &str, value: &str, type_name: Option<&str>, reference: usize) -> Json {
    Json::object(
        [
            (key, truncate(value).to_json()),
            ("variablesReference", reference.to_json()),
        ]
        .into_iter()
        .chain(type_name.map(|ty| ("type", ty.to_json()))),
    )
}

fn unsupported(request: &str) -> String {
    format!(
        "{request} は文法デバッガでは未対応です（値を計算する評価器を持っていません）。\
        言語の評価器を差し込むには EvaluatorBridge を実装し、DebugAdapter に渡してください\
        （生成された EvaluatorBridge.java の Javadoc に例があります）。"
    )
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn slice(text: &str, start: usize, end: usize) -> &str {
    let byte = |offset| {
        text.char_indices()
            .nth(offset)
            .map_or(text.len(), |(index, _)| index)
    };
    &text[byte(start)..byte(end)]
}

fn truncate(value: &str) -> String {
    const LIMIT: usize = 200;
    let flat = value.replace("\r\n", " ").replace(['\n', '\r'], " ");
    let mut len = 0;
    for (index, ch) in flat.char_indices() {
        let next = len + ch.len_utf16();
        if next > LIMIT {
            // Java の UTF-8 エンコーダは上限で分割されたサロゲートを '?' に置換する。
            let replacement = if len == LIMIT { "" } else { "?" };
            return format!("{}{replacement}...", &flat[..index]);
        }
        len = next;
    }
    flat
}

fn java_record_value(node: NodeRef<'_>) -> (String, &'static str) {
    let type_name = node.type_id().rsplit('.').next().unwrap();
    let values = fields(node)
        .into_iter()
        .map(|(name, value)| format!("{name}={}", java_field_value(node, value)))
        .collect::<Vec<_>>()
        .join(", ");
    (format!("{type_name}[{values}]"), type_name)
}

fn java_field_value(node: NodeRef<'_>, value: FieldValue) -> String {
    match value {
        FieldValue::Text(text) | FieldValue::Number(text) => text,
        FieldValue::Null => "null".into(),
        FieldValue::Optional(None) => "Optional.empty".into(),
        FieldValue::Optional(Some(value)) => {
            format!("Optional[{}]", java_field_value(node, *value))
        }
        FieldValue::List(fields) => format!(
            "[{}]",
            fields
                .into_iter()
                .map(|value| java_field_value(node, value))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        FieldValue::Node(id) => {
            let child = node.tree().node(id).unwrap();
            enum_value(child).map_or_else(|| java_record_value(child).0, |(value, _)| value.into())
        }
    }
}
