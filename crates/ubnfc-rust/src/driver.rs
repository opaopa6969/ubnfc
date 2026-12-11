use crate::ast::{ident, type_ident};
use crate::tree::Repr;
use std::fmt::Write;
use ubnfc_front::ir::{AstType, GrammarIr, TokenSpec};

pub(crate) const MANIFEST: &str = r#"[package]
name = "ubnfc-generated"
version = "0.0.0"
edition = "2021"
autobins = false
[workspace]
[lib]
path = "mod.rs"
[features]
default = []
scanners = []
json = ["dep:serde", "dep:serde_json"]
[dependencies]
serde = { version = "1", optional = true }
serde_json = { version = "1", optional = true }
"#;
pub(crate) const BIN: &str = "\n[[bin]]\nname = \"driver\"\npath = \"src/bin/driver.rs\"\n";

const PREDICATE_STATE: &str = "thread_local! {\n    /// 要求ごとの `@predicate` の registry（#179）。prefix 解析と全入力解析が同じものを使う。\n    static DRIVER_PREDICATES: std::cell::RefCell<Option<ubnfc_generated::SemanticPredicates>> = const { std::cell::RefCell::new(None) };\n}\nfn parse_registered(";
const PREDICATE_REQUEST: &str = r#"    // #179: `@predicate` の registry。null は registry 無し（入口で predicate_missing）。
    let seen: std::sync::Arc<std::sync::Mutex<Vec<(String, usize, usize)>>> = Default::default();
    let predicates = match options.get("predicates") {
        None | Some(Json::Null) => None,
        Some(Json::Object(entries)) => {
            let mut registry = ubnfc_generated::SemanticPredicates::new();
            for (name, spec) in entries {
                let spec = spec.string().map_err(|_| "invalid predicates")?.to_owned();
                let seen = seen.clone();
                registry = registry
                    .with_fallible(name, move |candidate| {
                        seen.lock().unwrap().push((candidate.text.to_owned(), candidate.span[0], candidate.span[1]));
                        ubnfc_generated::driver_predicate(&spec, candidate)
                    })
                    .map_err(|_| "invalid predicates")?;
            }
            Some(registry)
        }
        Some(_) => return Err("invalid predicates"),
    };
    DRIVER_PREDICATES.with(|p| *p.borrow_mut() = predicates);
    // 位置ごとの字句 cache は既定 off。"#;

pub(crate) fn generate(ir: &GrammarIr) -> String {
    let mut s = include_str!("../templates/driver.rs").to_owned();
    if crate::emit::semantic_predicates(ir) {
        // #179: `options.predicates`（名前 → host の spec）から registry を作り、callback が見た候補を
        // `predicateCandidates` に出す。spec の意味は consumer の `driver_predicate` が決める。
        s = s
            .replacen(
                "return parse_entry_with_options(grammar, entry, input, options);",
                "return DRIVER_PREDICATES.with(|p| ubnfc_generated::parse_entry_with_predicates(grammar, entry, input, options, bindings, p.borrow().as_ref()));",
                1,
            )
            .replacen("fn parse_registered(", PREDICATE_STATE, 1)
            .replacen("    // 位置ごとの字句 cache は既定 off。", PREDICATE_REQUEST, 1)
            .replacen(
                "        (\"mappingError\", mapping),\n",
                "        (\"mappingError\", mapping),\n        (\"predicateCandidates\", Json::Array(seen.lock().unwrap().iter().map(|(text, start, end)| Json::Array(vec![text.to_json(), start.to_json(), end.to_json()])).collect())),\n",
                1,
            );
    } else if crate::emit::bindings_entry(ir) {
        s = s.replacen(
            "return parse_entry_with_options(grammar, entry, input, options);",
            "return ubnfc_generated::parse_entry_with_bindings(grammar, entry, input, options, bindings);",
            1,
        );
    }
    if ir.semantics.source_projection.is_some() {
        crate::mapped::driver(ir, &mut s);
    }
    scanner_hook(ir, &mut s);
    s.push_str("\nimpl ToJson for Ast { fn to_json(&self)->Json { match self { Self::Text(s)=>s.to_json(),Self::Null=>Json::Null,\n");
    for ty in &ir.semantics.ast_types {
        let n = type_ident(ty);
        match ty {
            AstType::Record { fields, name, .. } => {
                writeln!(s, "Self::{n}(node)=>Json::object([(\"type\", {name:?}.to_json()),(\"span\",node.span.to_json()),(\"fields\",Json::object(vec![").unwrap();
                for field in fields {
                    writeln!(
                        s,
                        "({:?},node.{}.to_json()),",
                        field.name,
                        ident(&field.name)
                    )
                    .unwrap();
                }
                // 空 record でも key 型が確定するようにする。
                s.push_str("] as Vec<(&str,Json)>))]),\n");
            }
            AstType::Enum { variants, .. } => {
                writeln!(s, "Self::{n}(node)=>match node.value {{").unwrap();
                let mut seen = std::collections::BTreeSet::new();
                for v in variants.iter().filter(|v| seen.insert(&v.rust_name)) {
                    writeln!(
                        s,
                        "{n}Value::{}=>{:?}.to_json(),",
                        ident(&v.rust_name),
                        v.variant
                    )
                    .unwrap();
                }
                s.push_str("},\n");
            }
            AstType::TransparentUnion { .. } => {}
        }
    }
    s.push_str("}}}\n");
    // #173: nested の enum の葉（型そのもの）と mixed の葉（`NestedValue`）の JSON。
    for ty in &ir.semantics.ast_types {
        if let AstType::Enum { .. } = ty {
            let n = type_ident(ty);
            writeln!(s, "impl ToJson for {n} {{ fn to_json(&self)->Json {{ Ast::{n}(self.clone()).to_json() }} }}").unwrap();
        }
    }
    if crate::ast::has_nested_mixed(ir) {
        s.push_str("impl ToJson for NestedValue { fn to_json(&self)->Json { match self { Self::Text(v)=>v.to_json(), Self::Integer(v)=>v.to_json(), Self::Node(v)=>v.to_json() } } }\n");
    }
    legacy_driver_texts(ir, &mut s);
    s.push_str("fn operator_ast(ast:&Ast)->bool {\n");
    let mut types = std::collections::BTreeSet::new();
    for rule in &ir.semantics.rules {
        if rule.operator.is_some() {
            for recipe in &ir.semantics.recipes {
                if recipe.rule_id == rule.symbol_id {
                    if let Some(id) = &recipe.result_type_id {
                        types.insert(id);
                    }
                }
            }
        }
    }
    if types.is_empty() {
        s.push_str("let _=ast;false\n}\n");
    } else {
        let patterns = types
            .iter()
            .map(|id| format!("Ast::{}(_)", ident(id)))
            .collect::<Vec<_>>();
        writeln!(s, "matches!(ast,{})\n}}", patterns.join("|")).unwrap();
    }
    s.push_str("const CAPTURE_BINDINGS: &[(&str,&str)] = &[\n");
    let mut counts = std::collections::HashMap::<&str, usize>::new();
    for capture in &ir.semantics.captures {
        let rule = ir
            .semantics
            .symbols
            .iter()
            .find(|s| s.id == capture.rule_id)
            .unwrap();
        let count = counts.entry(&capture.rule_id).or_default();
        writeln!(
            s,
            "({:?},{:?}),",
            capture.site_id,
            format!("{}:{}", rule.name, count)
        )
        .unwrap();
        *count += 1;
    }
    s.push_str("];\n");
    s
}

// The legacy driver "texts" field observes Ast::Text in dynamic slots only. The public
// value span table also contains lexemes from statically typed string slots.
fn legacy_driver_texts(ir: &GrammarIr, out: &mut String) {
    out.push_str(concat!(
        "fn legacy_text(ast: &Ast, path: &str) -> bool {\n",
        "    if path.is_empty() { return matches!(ast, Ast::Text(_)); }\n",
        "    let Some(path) = path.strip_prefix(\"/fields/\") else { return false; };\n",
        "    let (field, rest) = path.split_once('/').unwrap_or((path, \"\"));\n",
        "    let _ = (field, rest);\n",
        "    match ast {\n",
    ));
    for ty in &ir.semantics.ast_types {
        let AstType::Record { fields, .. } = ty else {
            continue;
        };
        let mut arms = String::new();
        for field in fields {
            let slot = ident(&field.name);
            let value = match Repr::of(field) {
                Repr::Node => format!("legacy_text(&node.{slot}, rest)"),
                Repr::OptNode => format!(
                    "node.{slot}.as_deref().is_some_and(|child| legacy_text(child, rest))"
                ),
                Repr::NodeList => format!(
                    "{{ let (index, tail) = rest.split_once('/').unwrap_or((rest, \"\")); index.parse::<usize>().ok().and_then(|i| node.{slot}.get(i)).is_some_and(|child| legacy_text(child, tail)) }}"
                ),
                _ => continue,
            };
            let name = field.name.replace('~', "~0").replace('/', "~1");
            writeln!(arms, "            {name:?} => {value},").unwrap();
        }
        if !arms.is_empty() {
            writeln!(
                out,
                "        Ast::{}(node) => match field {{",
                type_ident(ty)
            )
            .unwrap();
            out.push_str(&arms);
            out.push_str("            _ => false,\n        },\n");
        }
    }
    out.push_str("        _ => false,\n    }\n}\n");
}

// driver だけに scanner 対応の entry を追加する。公開 parser API と実行意味論は変更しない。
// 同じ emit 関数の parser を利用し、entry/root 選択を別実装にしない。
fn scanner_hook(ir: &GrammarIr, out: &mut String) {
    let generated = crate::emit::generate(
        ir,
        &crate::EmitOptions {
            documentation: None,
            emit_driver: false,
            ..Default::default()
        },
    )
    .expect("検証済み IR の driver scanner hook");
    let parser = &generated.files["parser.rs"];
    let start = parser
        .find("pub fn parse_entry_with_options(")
        .expect("entry API");
    let end = start
        + parser[start..]
            .find("\nimpl<const DIAG: bool> Session")
            .expect("entry 終端");
    let entry = parser[start..end]
        .replacen("parse_entry_with_options(", "parse_entry_with_scanner(", 1)
        .replacen(
            "options:ParseOptions)",
            "options:ParseOptions,scanner:&mut dyn TokenScanner)",
            1,
        )
        .replacen("let mut scanner=RejectExtern;\n", "", 1)
        .replace("&mut scanner", "&mut *scanner")
        // issue #35 / D-070: 外部 scanner は状態を持ち得るので thread をまたげない。native
        // stack 番兵に max_depth より先へ当たったときの専用 thread へのエスカレーションは
        // この変種では行わない（既知の制約。docs/reports/2026-09-24-runtime-limits.md）。
        .replacen(
            "/*STACK_ESCALATION*/parse_entry_escalated(grammar,entry,text,options)/*STACK_ESCALATION*/",
            "Ok(result)",
            1,
        );
    out.push_str("\n#[cfg(feature=\"scanners\")] use ubnfc_generated::{api, ast, rt};\n#[cfg(feature=\"scanners\")] #[path=\"../../runtime.rs\"] #[allow(dead_code)] mod runtime;\n#[cfg(feature=\"scanners\")] mod scanner_parser {\n");
    out.push_str(parser);
    out.push_str(&entry);
    out.push_str("\n}\nconst EXTERN_CLASSES: &[(&str,&str)] = &[\n");
    for token in &ir.semantics.tokens {
        if let TokenSpec::Extern {
            logical_id,
            original_class_name,
            ..
        } = &token.spec
        {
            writeln!(out, "({logical_id:?},{original_class_name:?}),").unwrap();
        }
    }
    out.push_str("];\n");
}
