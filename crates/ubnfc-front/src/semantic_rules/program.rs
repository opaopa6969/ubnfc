// 固定 Classic d3ea73e8 の schema 契約から移植（MIT）。
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Emit {
    Scope,
    Type,
    Field,
    Symbol,
    Signature,
    Expression,
    Reference,
    Call,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Capture,
    Field,
    Literal,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    pub source: Source,
    pub name: String,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Shape {
    pub captures: BTreeSet<String>,
    pub fields: BTreeSet<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Inventory {
    pub grammar: String,
    pub nodes: BTreeMap<String, Shape>,
}
#[derive(Debug, Clone)]
pub struct Rule {
    pub id: String,
    pub node: String,
    pub emit: Emit,
    pub depends_on: Vec<String>,
    pub selectors: BTreeMap<String, Selector>,
    pub owner: String,
    pub visibility: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaError {
    pub code: &'static str,
    pub path: String,
}
impl std::fmt::Display for SchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.path)
    }
}
impl std::error::Error for SchemaError {}
pub fn schema(code: &'static str, path: impl Into<String>) -> SchemaError {
    SchemaError {
        code,
        path: path.into(),
    }
}
/// Scalar and aggregate text limits apply to hand-authored IR as well as JSON.
pub fn scalar(value: &str, nonempty: bool) -> Result<(), SchemaError> {
    if nonempty && value.is_empty() {
        return Err(schema("EMPTY_NAME", ""));
    }
    if value.chars().count() > 1024 {
        return Err(schema("LIMIT", ""));
    }
    Ok(())
}
pub fn rule_scalars(rule: &Rule) -> Result<(), SchemaError> {
    scalar(&rule.id, true)?;
    scalar(&rule.node, true)?;
    scalar(&rule.owner, false)?;
    scalar(&rule.visibility, false)?;
    for value in &rule.depends_on {
        scalar(value, true)?;
    }
    for (key, selector) in &rule.selectors {
        scalar(key, true)?;
        scalar(&selector.name, true)?;
    }
    Ok(())
}
struct TextBudget(usize);
impl TextBudget {
    fn add(&mut self, value: &str) -> Result<(), SchemaError> {
        scalar(value, false)?;
        self.0 += value.len();
        if self.0 > 1048576 {
            return Err(schema("LIMIT", ""));
        }
        Ok(())
    }
}
#[derive(Debug, Clone)]
pub struct Program {
    inventory: Inventory,
    rules: Vec<Rule>,
    unknown_literals: BTreeSet<String>,
}
fn phase(emit: Emit) -> usize {
    match emit {
        Emit::Scope => 0,
        Emit::Type | Emit::Field => 1,
        Emit::Symbol | Emit::Signature | Emit::Expression | Emit::Reference => 2,
        Emit::Call => 3,
    }
}
impl Program {
    pub fn new(
        schema_version: i64,
        grammar: String,
        profile: String,
        unknown_literals: Vec<String>,
        rules: Vec<Rule>,
        inventory: Inventory,
    ) -> Result<Self, SchemaError> {
        if schema_version != 1 {
            return Err(schema("SCHEMA_VERSION", "schemaVersion"));
        }
        if profile != "portableNominal/1" {
            return Err(schema("UNSUPPORTED_PROFILE", "profile"));
        }
        if grammar != inventory.grammar {
            return Err(schema("GRAMMAR_MISMATCH", "grammar"));
        }
        if rules.len() > 256 {
            return Err(schema("LIMIT", "rules"));
        }
        scalar(&inventory.grammar, true)?;
        if inventory.nodes.len() > 4096 {
            return Err(schema("LIMIT", "inventory"));
        }
        let mut budget = TextBudget(0);
        budget.add(&grammar)?;
        budget.add(&profile)?;
        let mut slots = 0;
        for (name, shape) in &inventory.nodes {
            scalar(name, true)?;
            budget.add(name)?;
            slots += shape.captures.len() + shape.fields.len();
            if slots > 16384 {
                return Err(schema("LIMIT", "inventory"));
            }
            for value in shape.captures.iter().chain(shape.fields.iter()) {
                scalar(value, true)?;
                budget.add(value)?;
            }
        }
        for value in &unknown_literals {
            budget.add(value)?;
        }
        for rule in &rules {
            rule_scalars(rule)?;
            for value in [&rule.id, &rule.node, &rule.owner, &rule.visibility] {
                budget.add(value)?;
            }
            for value in &rule.depends_on {
                budget.add(value)?;
            }
            for (key, selector) in &rule.selectors {
                budget.add(key)?;
                budget.add(&selector.name)?;
            }
        }
        let mut by_id = BTreeMap::new();
        let mut bindings = BTreeSet::new();
        for rule in &rules {
            if rule.id.is_empty() || rule.node.is_empty() {
                return Err(schema("EMPTY_NAME", ""));
            }
            if by_id.insert(rule.id.clone(), rule).is_some() {
                return Err(schema("DUPLICATE_RULE", &rule.id));
            }
            if !bindings.insert((&rule.node, rule.emit)) {
                return Err(schema("AMBIGUOUS_BINDING", &rule.id));
            }
            let shape = inventory
                .nodes
                .get(&rule.node)
                .ok_or_else(|| schema("UNDEFINED_NODE", format!("{}.node", rule.id)))?;
            let required: &[&str] = match rule.emit {
                Emit::Scope => &[],
                Emit::Type => &["name", "kind"],
                Emit::Field | Emit::Symbol => &["name", "type"],
                Emit::Signature => &["name", "parameters", "result"],
                Emit::Expression => &["type"],
                Emit::Reference => &["name"],
                Emit::Call => &["name", "arguments"],
            };
            if required
                .iter()
                .any(|key| !rule.selectors.contains_key(*key))
                || rule.selectors.keys().any(|key| {
                    !(required.contains(&key.as_str())
                        || rule.emit == Emit::Type && key == "parents")
                })
            {
                return Err(schema("INVALID_SELECTOR_SET", &rule.id));
            }
            for (key, selector) in &rule.selectors {
                let path = format!("{}.{}", rule.id, key);
                if selector.name.is_empty() {
                    return Err(schema("EMPTY_NAME", ""));
                }
                if selector.source == Source::Field && !shape.fields.contains(&selector.name) {
                    return Err(schema("UNDEFINED_FIELD", path));
                }
                if selector.source != Source::Literal && !shape.captures.contains(&selector.name) {
                    return Err(schema(
                        if selector.source == Source::Field {
                            "UNMAPPED_FIELD"
                        } else {
                            "UNDEFINED_CAPTURE"
                        },
                        path,
                    ));
                }
            }
            if rule.emit == Emit::Symbol
                && !["after", "scopeStart"].contains(&rule.visibility.as_str())
                || rule.emit != Emit::Symbol && !rule.visibility.is_empty()
            {
                return Err(schema("INVALID_VISIBILITY", &rule.id));
            }
            if rule.emit != Emit::Field && !rule.owner.is_empty() {
                return Err(schema("INVALID_OWNER", &rule.id));
            }
            if rule.depends_on.iter().collect::<BTreeSet<_>>().len() != rule.depends_on.len() {
                return Err(schema("DUPLICATE_DEPENDENCY", &rule.id));
            }
        }
        for rule in &rules {
            if rule.emit == Emit::Field
                && by_id
                    .get(&rule.owner)
                    .is_none_or(|owner| owner.emit != Emit::Type)
            {
                return Err(schema("INVALID_OWNER", &rule.id));
            }
            if rule.depends_on.iter().any(|id| !by_id.contains_key(id)) {
                return Err(schema("UNDEFINED_DEPENDENCY", &rule.id));
            }
        }
        let mut remaining: BTreeSet<_> = by_id.keys().cloned().collect();
        while !remaining.is_empty() {
            let ready: Vec<_> = remaining
                .iter()
                .filter(|id| {
                    by_id[*id]
                        .depends_on
                        .iter()
                        .all(|dep| !remaining.contains(dep))
                })
                .cloned()
                .collect();
            if ready.is_empty() {
                return Err(schema("CYCLIC_RULES", "rules"));
            }
            for id in ready {
                remaining.remove(&id);
            }
        }
        for rule in &rules {
            if rule
                .depends_on
                .iter()
                .any(|dep| phase(by_id[dep].emit) > phase(rule.emit))
            {
                return Err(schema("RULE_PHASE", &rule.id));
            }
        }
        Ok(Self {
            inventory,
            rules,
            unknown_literals: unknown_literals.into_iter().collect(),
        })
    }
    pub fn inventory(&self) -> &Inventory {
        &self.inventory
    }
    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }
    pub fn unknown_literals(&self) -> &BTreeSet<String> {
        &self.unknown_literals
    }
}
