//! `@embedded: { rule: … body: … language: … package: … version: … grammar: … entry: … }` と
//! `@embedding: enabled`（#183）の生成前検査。Classic `rust/unlaxer-generator/src/embedded.rs` の
//! `declarations`（pin d3ea73e8）と同じ順序で最初の誤りを `E-EMBEDDING` で返す。
//!
//! 設定はどちらも IR の `grammarUnits[].annotations`（`embedded` は block の値、`embedding` は文字列）に
//! そのまま入り、backend はそこから境界規則と language identity を読む（D 表の #183 の行）。

use crate::syntax::ast::{Atom, BuiltinCall, GlobalSetting, GrammarDecl, RuleBody};
use crate::validate::ValidationIssue;

/// 1 つの `@embedded` 宣言（検査済み）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub rule: String,
    pub body: String,
    pub language: String,
    pub package: String,
    pub version: String,
    pub grammar: String,
    pub entry: String,
}

/// `@embedded` の key（Classic と同じ 7 つ）。
pub const KEYS: [&str; 7] = [
    "rule", "body", "language", "package", "version", "grammar", "entry",
];

/// grammar が embedding の provider API を生成するか（`@embedding` か `@embedded` があるか）。
pub fn enabled(grammar: &GrammarDecl) -> bool {
    grammar
        .settings
        .iter()
        .any(|s| matches!(key(s), "embedding" | "embedded"))
}

fn key(setting: &GlobalSetting) -> &str {
    match setting {
        GlobalSetting::String { key, .. } | GlobalSetting::Block { key, .. } => key,
    }
}

fn invalid(grammar: &str, message: &str) -> ValidationIssue {
    ValidationIssue {
        code: "E-EMBEDDING".into(),
        message: format!("E-EMBEDDING: {message}"),
        hint: "Use one scalar body capture and exact language identity.".into(),
        rule: None,
        grammar: grammar.into(),
        span: None,
    }
}

/// 構文だけで決まる検査（宣言の順）。
pub fn validate_syntax(grammar: &crate::resolve::ResolvedGrammar) -> Result<(), ValidationIssue> {
    for unit in &grammar.units {
        declarations(&unit.ast)?;
    }
    Ok(())
}

/// 宣言を検査して返す。
pub fn declarations(grammar: &GrammarDecl) -> Result<Vec<Declaration>, ValidationIssue> {
    let name = grammar.name.as_str();
    let mut result: Vec<Declaration> = Vec::new();
    let mut profiles = 0;
    for setting in &grammar.settings {
        if key(setting) == "embedding" {
            profiles += 1;
            if profiles > 1
                || !matches!(setting, GlobalSetting::String { value, .. } if value == "enabled")
            {
                return Err(invalid(name, "embedding must be enabled once"));
            }
        }
        if key(setting) != "embedded" {
            continue;
        }
        let GlobalSetting::Block { entries, .. } = setting else {
            return Err(invalid(name, "embedded needs a block"));
        };
        let mut values: Vec<(&str, &str)> = Vec::new();
        for pair in entries {
            if pair.value.is_empty() || values.iter().any(|(k, _)| *k == pair.key) {
                return Err(invalid(name, "empty or duplicate embedding field"));
            }
            values.push((&pair.key, &pair.value));
        }
        if values.len() != KEYS.len() || !values.iter().all(|(k, _)| KEYS.contains(k)) {
            return Err(invalid(
                name,
                "embedding fields must be rule/body/language/package/version/grammar/entry",
            ));
        }
        let value = |k: &str| {
            values
                .iter()
                .find(|(key, _)| *key == k)
                .map(|(_, v)| (*v).to_owned())
                .unwrap()
        };
        let rule_name = value("rule");
        let body = value("body");
        if result.iter().any(|d| d.rule == rule_name) {
            return Err(invalid(name, "duplicate embedded rule"));
        }
        let rule = grammar
            .rules
            .iter()
            .find(|r| r.name == rule_name)
            .ok_or_else(|| invalid(name, "unknown embedded rule"))?;
        let RuleBody::Choice { alternatives, .. } = &rule.body;
        let shape = "embedding needs one direct body capture in an unrecovered sequence";
        if alternatives.len() != 1
            || rule
                .annotations
                .iter()
                .any(|a| matches!(a, crate::syntax::ast::Annotation::Recovery { .. }))
        {
            return Err(invalid(name, shape));
        }
        let direct: Vec<_> = alternatives[0]
            .elements
            .iter()
            .filter(|e| e.capture.as_deref() == Some(body.as_str()))
            .collect();
        if direct.len() != 1 || count(&rule.body, &body) != 1 {
            return Err(invalid(name, shape));
        }
        let element = direct[0];
        if matches!(element.atom, Atom::Optional { .. } | Atom::Repeat { .. })
            || element.quantifier.is_some()
            || element.postfix_quantifier.is_some()
            || element.separator.is_some()
        {
            return Err(invalid(name, "embedding body must be a scalar capture"));
        }
        result.push(Declaration {
            rule: rule_name,
            body,
            language: value("language"),
            package: value("package"),
            version: value("version"),
            grammar: value("grammar"),
            entry: value("entry"),
        });
    }
    Ok(result)
}

/// 規則本体の中の名前 `name` の capture の数（入れ子の group・optional・repeat・関数形式を含む。
/// Classic `count_captures`）。
fn count(body: &RuleBody, name: &str) -> usize {
    let RuleBody::Choice { alternatives, .. } = body;
    alternatives
        .iter()
        .flat_map(|s| &s.elements)
        .map(|e| {
            let own = usize::from(e.capture.as_deref() == Some(name));
            let nested = match &e.atom {
                Atom::Group { body, .. }
                | Atom::Optional { body, .. }
                | Atom::Repeat { body, .. } => count(body, name),
                Atom::Builtin { call, .. } => match call {
                    BuiltinCall::Capture { body, .. }
                    | BuiltinCall::CaptureScope { body }
                    | BuiltinCall::Commit { body, .. }
                    | BuiltinCall::Label { body, .. } => count(body, name),
                    BuiltinCall::Catch { body, .. } => count(body, name),
                    BuiltinCall::SameAs { .. } => 0,
                },
                _ => 0,
            };
            let separator = match &e.separator {
                Some(
                    Atom::Group { body, .. }
                    | Atom::Optional { body, .. }
                    | Atom::Repeat { body, .. },
                ) => count(body, name),
                _ => 0,
            };
            own + nested + separator
        })
        .sum()
}

/// IR から読んだ境界規則の束縛（backend が生成に使う）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrBinding {
    /// 境界規則の symbol id。
    pub rule_id: String,
    /// body capture の site id。
    pub site_id: String,
    /// language / package / version / grammar / entry。
    pub language: [String; 5],
}

/// IR の入口の文法の embedding（provider API を生成する文法だけ `Some`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrEmbedding {
    /// provider の文法名（入口の文法）。
    pub grammar: String,
    /// 公開の入口（入口の文法の全規則の名前、IR の規則の順）。
    pub entries: Vec<String>,
    /// 境界規則の束縛（宣言の順）。
    pub bindings: Vec<IrBinding>,
}

/// IR の `grammarUnits[].annotations` の `embedded` / `embedding` を読み、生成前検査と同じ条件を
/// 確かめる（改ざんした IR を backend が拒否する）。宣言の無い IR は `Ok(None)`。
pub fn from_ir(ir: &crate::ir::GrammarIr) -> Result<Option<IrEmbedding>, String> {
    use crate::ir::JsonValue;
    let declared = |u: &crate::ir::GrammarUnit| {
        u.annotations
            .iter()
            .any(|a| matches!(a.name.as_str(), "embedded" | "embedding"))
    };
    let feature = ir
        .required_features
        .contains(&crate::ir::RequiredFeature::EmbeddedGrammars);
    if feature != ir.grammar_units.iter().any(declared) {
        return Err("embeddedGrammars feature mismatch".into());
    }
    let Some(unit) = ir
        .grammar_units
        .iter()
        .find(|u| u.id == ir.entry.grammar_id)
    else {
        return Err("missing entry grammar".into());
    };
    if !declared(unit) {
        return Ok(None);
    }
    let symbols: Vec<&crate::ir::Symbol> = ir
        .semantics
        .rules
        .iter()
        .filter_map(|r| ir.semantics.symbols.iter().find(|s| s.id == r.symbol_id))
        .filter(|s| s.grammar_id == unit.id)
        .collect();
    let mut bindings: Vec<IrBinding> = Vec::new();
    let mut profiles = 0;
    for annotation in &unit.annotations {
        let value = annotation.arguments.get("value");
        match annotation.name.as_str() {
            "embedding" => {
                profiles += 1;
                if profiles > 1 || !matches!(value, Some(JsonValue::String(v)) if v == "enabled") {
                    return Err("embedding must be enabled once".into());
                }
            }
            "embedded" => {
                let Some(JsonValue::Object(fields)) = value else {
                    return Err("embedded needs a block".into());
                };
                if fields.len() != KEYS.len()
                    || !KEYS.iter().all(
                        |k| matches!(fields.get(*k), Some(JsonValue::String(v)) if !v.is_empty()),
                    )
                {
                    return Err(
                        "embedding fields must be rule/body/language/package/version/grammar/entry"
                            .into(),
                    );
                }
                let field = |k: &str| match &fields[k] {
                    JsonValue::String(v) => v.clone(),
                    _ => unreachable!(),
                };
                let symbol = symbols
                    .iter()
                    .find(|s| s.name == field("rule"))
                    .ok_or_else(|| "unknown embedded rule".to_owned())?;
                if bindings.iter().any(|b| b.rule_id == symbol.id) {
                    return Err("duplicate embedded rule".into());
                }
                let sites: Vec<&crate::ir::Capture> = ir
                    .semantics
                    .captures
                    .iter()
                    .filter(|c| c.rule_id == symbol.id && c.name == field("body"))
                    .collect();
                let [site] = sites[..] else {
                    return Err(
                        "embedding needs one direct body capture in an unrecovered sequence".into(),
                    );
                };
                if site.skip
                    || site.cardinality != crate::ir::Cardinality::Scalar
                    || ir.semantics.recovery.iter().any(|r| r.rule_id == symbol.id)
                {
                    return Err("embedding body must be a scalar capture".into());
                }
                bindings.push(IrBinding {
                    rule_id: symbol.id.clone(),
                    site_id: site.site_id.clone(),
                    language: ["language", "package", "version", "grammar", "entry"].map(field),
                });
            }
            _ => {}
        }
    }
    Ok(Some(IrEmbedding {
        grammar: unit.name.clone(),
        entries: symbols.iter().map(|s| s.name.clone()).collect(),
        bindings,
    }))
}
