use crate::{
    ast::{ident, type_ident},
    tree::{Repr, enum_variants},
};
use std::{collections::BTreeMap, fmt::Write};
use ubnfc_front::ir::{AstType, Cardinality, GrammarIr, ValueType, ValueTypeNumberJava};

pub(crate) fn generate(
    ir: &GrammarIr,
    files: &mut BTreeMap<String, String>,
    manifest: &mut String,
) {
    manifest.push_str("\n[[bin]]\nname = \"dap\"\npath = \"src/bin/dap.rs\"\n");
    let mut dap = include_str!("../templates/dap.rs").to_owned();
    let grammar = ir
        .grammar_units
        .iter()
        .find(|unit| unit.id == ir.entry.grammar_id)
        .unwrap();
    writeln!(dap, "const GRAMMAR: &str = {:?};", grammar.name).unwrap();
    // DapEmitter.AstWalk の isNode と同じ型を子として扱う。
    let types = &ir.semantics.ast_types;
    let unions: Vec<_> = types
        .iter()
        .filter_map(|ty| match ty {
            AstType::TransparentUnion { id, variants, .. } => Some((id, variants)),
            _ => None,
        })
        .collect();
    let children: Vec<_> = types
        .iter()
        .filter(|ty| match ty {
            AstType::TransparentUnion { .. } => false,
            AstType::Record { implements, .. } => {
                unions.is_empty()
                    || unions.iter().any(|(id, variants)| {
                        implements.contains(id) || variants.iter().any(|variant| variant == ty.id())
                    })
            }
            AstType::Enum { .. } => unions
                .iter()
                .any(|(_, variants)| variants.iter().any(|variant| variant == ty.id())),
        })
        .map(|ty| ty.id())
        .collect();
    if children.is_empty() {
        dap.push_str("fn is_ast_child(_: &str) -> bool { false }\n");
    } else {
        let pattern = children
            .iter()
            .map(|id| format!("{id:?}"))
            .collect::<Vec<_>>()
            .join(" | ");
        writeln!(
            dap,
            "fn is_ast_child(id: &str) -> bool {{ matches!(id, {pattern}) }}"
        )
        .unwrap();
    }
    files.insert("dap.rs".into(), dap);
    files.insert(
        "dap_breakpoints.rs".into(),
        include_str!("../templates/dap_breakpoints.rs").into(),
    );
    files.insert(
        "dap_reverse.rs".into(),
        include_str!("../templates/dap_reverse.rs").into(),
    );
    let mut variables = include_str!("../templates/dap_variables.rs").to_owned();
    write_fields(ir, &mut variables);
    files.insert("dap_variables.rs".into(), variables);
    files.insert(
        "src/bin/dap.rs".into(),
        "fn main() -> std::io::Result<()> { ubnfc_generated::dap::serve(std::io::stdin().lock(), std::io::stdout().lock()) }\n".into(),
    );
}

fn write_fields(ir: &GrammarIr, output: &mut String) {
    output.push_str(
        "\nfn fields(node: NodeRef<'_>) -> Vec<(&'static str, FieldValue)> { match node.get() {\n",
    );
    for ty in &ir.semantics.ast_types {
        let AstType::Record { fields, .. } = ty else {
            continue;
        };
        if fields.is_empty() {
            continue;
        }
        writeln!(output, "Node::{}(value) => vec![", type_ident(ty)).unwrap();
        for field in fields {
            let name = &field.name;
            let getter = format!("value.{}()", ident(name));
            let text = if matches!(
                field.value_type,
                ValueType::Number {
                    java: ValueTypeNumberJava::Int32Exact,
                    ..
                }
            ) {
                "FieldValue::number"
            } else {
                "FieldValue::text"
            };
            let projection = match Repr::of(field) {
                Repr::Text => format!("{text}({getter})"),
                Repr::OptText => format!("FieldValue::optional({getter}.map({text}))"),
                Repr::TextList => {
                    format!("FieldValue::List({getter}.iter().map({text}).collect())")
                }
                Repr::Node => format!("FieldValue::node({getter})"),
                Repr::OptNode => {
                    if matches!(field.cardinality, Cardinality::Optional)
                        || matches!(field.value_type, ValueType::Optional { .. })
                    {
                        format!("FieldValue::optional({getter}.map(FieldValue::node))")
                    } else {
                        format!("{getter}.map_or(FieldValue::Null, FieldValue::node)")
                    }
                }
                Repr::NodeList => {
                    format!("FieldValue::List({getter}.iter().map(FieldValue::node).collect())")
                }
                Repr::Nested => format!("FieldValue::nested({getter})"),
            };
            writeln!(output, "({name:?}, {projection}),").unwrap();
        }
        output.push_str("],\n");
    }
    output.push_str("_ => Vec::new() }}\n");

    output.push_str(
        "fn enum_value(node: NodeRef<'_>) -> Option<(&'static str, &'static str)> { match node.get() {\n",
    );
    for ty in &ir.semantics.ast_types {
        let AstType::Enum { variants, id, .. } = ty else {
            continue;
        };
        let rust_type = type_ident(ty);
        let java_type = id.rsplit('.').next().unwrap();
        writeln!(
            output,
            "Node::{rust_type}(row) => Some((match row.value() {{"
        )
        .unwrap();
        for variant in enum_variants(variants) {
            writeln!(
                output,
                "super::super::ast::{rust_type}Value::{} => {:?},",
                ident(&variant.rust_name),
                variant.java_name
            )
            .unwrap();
        }
        writeln!(output, "}}, {java_type:?})),").unwrap();
    }
    output.push_str("_ => None }}\n");

    output.push_str(
        "fn mapping_rule(node: NodeRef<'_>) -> Option<&'static str> { match node.type_id() {\n",
    );
    let mut mappings = BTreeMap::new();
    for rule in &ir.semantics.rules {
        if let Some(ty) = &rule.mapping_type_id {
            mappings.entry(ty).or_insert(&rule.symbol_id);
        }
    }
    for (ty, rule) in mappings {
        writeln!(output, "{ty:?} => Some({rule:?}),").unwrap();
    }
    output.push_str("_ => None }}\n");
}
