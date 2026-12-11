//! 検証済みの意味規則を CST に実行し、意味モデルを作る（固定 Classic d3ea73e8 の semantic_rules.rs から移植、MIT）。
use super::editor_cst::{DefectKind, EditorCst, Node, Status};
use super::model::{self, SemanticModel};
use super::{Emit, Inventory, Program, Rule, Source, Span};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: String,
    pub uri: String,
    pub version: i64,
    pub span: Span,
    pub rule: String,
}
#[derive(Debug, Clone)]
pub struct Analysis {
    status: Status,
    model: Option<SemanticModel>,
    diagnostics: Vec<Diagnostic>,
}
impl Analysis {
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn model(&self) -> Option<&SemanticModel> {
        self.model.as_ref()
    }
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}
#[derive(Debug)]
struct Failure {
    code: String,
    span: Span,
    rule: String,
}
fn fail(code: impl Into<String>, span: Span, rule: impl Into<String>) -> Failure {
    Failure {
        code: code.into(),
        span,
        rule: rule.into(),
    }
}
fn contains(a: Span, b: Span) -> bool {
    a.start <= b.start && b.end <= a.end
}
fn overlaps(a: Span, b: Span) -> bool {
    a.start.max(b.start) < a.end.min(b.end)
}
fn width(span: Span) -> usize {
    span.end - span.start
}
fn trim(value: &str) -> &str {
    value.trim_matches(|c| c <= '\u{20}')
}
fn slice(source: &str, span: Span) -> String {
    source.chars().skip(span.start).take(width(span)).collect()
}
fn healthy(cst: &EditorCst, node: &Node) -> bool {
    !node.synthetic
        && node.captures.iter().all(|c| !c.synthetic)
        && !cst
            .defects()
            .iter()
            .any(|d| d.kind == DefectKind::Error && overlaps(node.span, d.span))
}
struct Binding<'a> {
    rule: &'a Rule,
    node: &'a Node,
    id: String,
}
struct Value {
    text: String,
    span: Span,
    synthetic: bool,
}
fn values(binding: &Binding<'_>, key: &str) -> Vec<Value> {
    let Some(selector) = binding.rule.selectors.get(key) else {
        return vec![];
    };
    if selector.source == Source::Literal {
        return vec![Value {
            text: selector.name.clone(),
            span: binding.node.span,
            synthetic: false,
        }];
    }
    binding
        .node
        .captures
        .iter()
        .filter(|c| c.name == selector.name)
        .map(|c| Value {
            text: c.text.clone(),
            span: c.span,
            synthetic: c.synthetic,
        })
        .collect()
}
fn one(binding: &Binding<'_>, key: &str) -> Result<Value, Failure> {
    let mut selected = values(binding, key);
    if selected.len() != 1 {
        return Err(fail(
            "SELECTOR_CARDINALITY",
            binding.node.span,
            format!("{}.{}", binding.rule.id, key),
        ));
    }
    let mut value = selected.remove(0);
    value.text = trim(&value.text).into();
    if value.text.chars().count() > 1024 {
        return Err(fail(
            "LIMIT",
            value.span,
            format!("{}.{}", binding.rule.id, key),
        ));
    }
    if value.synthetic || value.text.is_empty() {
        return Err(fail(
            "INCOMPLETE_BINDING",
            value.span,
            format!("{}.{}", binding.rule.id, key),
        ));
    }
    Ok(value)
}
fn names(binding: &Binding<'_>, key: &str) -> Result<Vec<String>, Failure> {
    values(binding, key)
        .into_iter()
        .map(|value| {
            let text = trim(&value.text);
            if text.chars().count() > 1024 {
                return Err(fail(
                    "LIMIT",
                    value.span,
                    format!("{}.{}", binding.rule.id, key),
                ));
            }
            if value.synthetic || text.is_empty() {
                Err(fail(
                    "INCOMPLETE_BINDING",
                    value.span,
                    format!("{}.{}", binding.rule.id, key),
                ))
            } else {
                Ok(text.into())
            }
        })
        .collect()
}
fn containing<'a>(
    scopes: &'a [model::Scope],
    target: Span,
    excluded: &str,
) -> Result<&'a model::Scope, Failure> {
    let mut candidates: Vec<_> = scopes
        .iter()
        .filter(|s| s.id != excluded && contains(s.span, target))
        .collect();
    candidates.sort_by_key(|s| width(s.span));
    if candidates.len() > 1
        && width(candidates[0].span) == width(candidates[1].span)
        && candidates[0].id != "$root"
        && candidates[1].id != "$root"
    {
        return Err(fail("AMBIGUOUS_SCOPE", target, ""));
    }
    candidates
        .iter()
        .find(|s| s.id != "$root")
        .copied()
        .or_else(|| candidates.last().copied())
        .ok_or_else(|| fail("INVALID_ROOT_SCOPE", target, ""))
}
fn convert(error: model::ModelError) -> Failure {
    fail(error.code, error.span, "")
}
/// 検証済みの規則を、今の文法の inventory と CST に対して実行する。
///
/// inventory は Program のものと完全に一致しなければならない。失敗は `Failed` の結果と位置付き診断で返し、
/// model は返さない。`Err` は snapshot（URI・version）が不正なときだけ。
pub fn analyze(
    program: &Program,
    current: &Inventory,
    uri: &str,
    version: i64,
    cst: &EditorCst,
) -> Result<Analysis, String> {
    if uri.is_empty() || version < 0 || uri.chars().count() > 4096 {
        return Err("invalid semantic snapshot".into());
    }
    let mut diagnostics = vec![];
    match execute(program, current, uri, version, cst, &mut diagnostics) {
        Ok(model) => Ok(Analysis {
            status: cst.status(),
            model: Some(model),
            diagnostics,
        }),
        Err(failure) => {
            diagnostics.push(Diagnostic {
                code: failure.code,
                uri: uri.into(),
                version,
                span: failure.span,
                rule: failure.rule,
            });
            Ok(Analysis {
                status: Status::Failed,
                model: None,
                diagnostics,
            })
        }
    }
}
fn execute(
    program: &Program,
    current: &Inventory,
    uri: &str,
    version: i64,
    cst: &EditorCst,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<SemanticModel, Failure> {
    let document = Span {
        start: 0,
        end: cst.source().chars().count(),
    };
    if program.inventory() != current {
        return Err(fail("INVENTORY_MISMATCH", document, ""));
    }
    // 未実装の emit を黙って無視しない（#187 で解除する）。
    if let Some(rule) = program
        .rules()
        .iter()
        .find(|rule| !matches!(rule.emit, Emit::Scope | Emit::Type | Emit::Field))
    {
        return Err(fail("UNSUPPORTED_EMIT", document, &rule.id));
    }
    if cst.status() == Status::Failed {
        return Err(fail(format!("PARSE_{}", cst.reason().name()), document, ""));
    }
    if cst.nodes().len() > 16384
        || cst.nodes().iter().map(|n| n.captures.len()).sum::<usize>() > 65536
    {
        return Err(fail("LIMIT", document, ""));
    }
    let mut capture_bytes = 0;
    for node in cst.nodes() {
        for capture in &node.captures {
            capture_bytes += capture.text.len();
            if capture_bytes > 4194304 {
                return Err(fail("LIMIT", document, ""));
            }
        }
    }
    let mut nodes: Vec<_> = cst.nodes().iter().collect();
    nodes.sort_by(|a, b| {
        (a.span.start, a.span.end, &a.rule).cmp(&(b.span.start, b.span.end, &b.rule))
    });
    let mut bindings = vec![];
    for node in nodes {
        let shape = current
            .nodes
            .get(&node.rule)
            .ok_or_else(|| fail("CST_INVENTORY", node.span, &node.rule))?;
        if !contains(document, node.span) {
            return Err(fail("CST_INVENTORY", node.span, &node.rule));
        }
        for capture in &node.captures {
            if !shape.captures.contains(&capture.name)
                || !contains(node.span, capture.span)
                || slice(cst.source(), capture.span) != capture.text
            {
                return Err(fail("CST_CAPTURE", node.span, &node.rule));
            }
        }
        for rule in program.rules() {
            if rule.node == node.rule {
                if bindings.len() >= 4096 {
                    return Err(fail("LIMIT", node.span, &rule.id));
                }
                bindings.push(Binding {
                    rule,
                    node,
                    id: format!("{}@{}:{}", rule.id, node.span.start, node.span.end),
                });
            }
        }
    }
    let mut identities = BTreeSet::new();
    for b in &bindings {
        if !identities.insert(&b.id) {
            return Err(fail("AMBIGUOUS_BINDING", b.node.span, &b.rule.id));
        }
    }
    let mut data = model::ModelData::default();
    data.scopes.push(model::Scope {
        id: "$root".into(),
        parent: None,
        span: document,
    });
    let mut scope_bindings: Vec<_> = bindings
        .iter()
        .filter(|b| b.rule.emit == Emit::Scope)
        .collect();
    scope_bindings.sort_by_key(|b| std::cmp::Reverse(width(b.node.span)));
    for b in scope_bindings {
        if width(b.node.span) == 0 {
            continue;
        }
        if data.scopes.len() >= 512 {
            return Err(fail("LIMIT", b.node.span, &b.rule.id));
        }
        if data
            .scopes
            .iter()
            .any(|s| s.id != "$root" && s.span == b.node.span)
        {
            return Err(fail("AMBIGUOUS_SCOPE", b.node.span, &b.rule.id));
        }
        let parent = containing(&data.scopes, b.node.span, "")?.id.clone();
        data.scopes.push(model::Scope {
            id: b.id.clone(),
            parent: Some(parent),
            span: b.node.span,
        });
    }
    let type_bindings: Vec<_> = bindings
        .iter()
        .filter(|b| b.rule.emit == Emit::Type && healthy(cst, b.node))
        .collect();
    if type_bindings.len() > 512 {
        return Err(fail("LIMIT", document, ""));
    }
    let mut fields: BTreeMap<String, Vec<model::Field>> = BTreeMap::new();
    for b in &bindings {
        if b.rule.emit == Emit::Field && healthy(cst, b.node) {
            let mut owners: Vec<_> = type_bindings
                .iter()
                .filter(|t| t.rule.id == b.rule.owner && contains(t.node.span, b.node.span))
                .collect();
            owners.sort_by_key(|t| width(t.node.span));
            let Some(owner) = owners.first() else {
                diagnostics.push(Diagnostic {
                    code: "INCOMPLETE_OWNER".into(),
                    uri: uri.into(),
                    version,
                    span: b.node.span,
                    rule: b.rule.id.clone(),
                });
                continue;
            };
            if owners.len() > 1 && owner.node.span == owners[1].node.span {
                return Err(fail("AMBIGUOUS_OWNER", b.node.span, &b.rule.id));
            }
            fields
                .entry(owner.id.clone())
                .or_default()
                .push(model::Field {
                    name: one(b, "name")?.text,
                    type_id: one(b, "type")?.text,
                    span: b.node.span,
                });
        }
    }
    for b in type_bindings {
        if containing(&data.scopes, b.node.span, "")?.id != "$root" {
            return Err(fail("TYPE_SCOPE_UNSUPPORTED", b.node.span, &b.rule.id));
        }
        let kind = one(b, "kind")?;
        let kind = match kind.text.to_ascii_uppercase().as_str() {
            "BUILTIN" => model::TypeKind::Builtin,
            "RECORD" => model::TypeKind::Record,
            "INTERFACE" => model::TypeKind::Interface,
            _ => return Err(fail("INVALID_TYPE_KIND", kind.span, &b.rule.id)),
        };
        data.types.push(model::Type {
            id: one(b, "name")?.text,
            kind,
            supertypes: names(b, "parents")?,
            fields: fields.remove(&b.id).unwrap_or_default(),
            span: b.node.span,
        });
    }
    SemanticModel::new(uri.into(), version, cst.source().into(), data).map_err(convert)
}
