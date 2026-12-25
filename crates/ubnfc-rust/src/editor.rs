use crate::EmitOptions;
use std::{collections::BTreeMap, fmt::Write};
use ubnfc_front::ir::GrammarIr;

pub(crate) fn generate(
    ir: &GrammarIr,
    options: &EmitOptions,
    files: &mut BTreeMap<String, String>,
    manifest: &mut String,
) {
    if !options.emit_lsp && !options.emit_editor {
        return;
    }
    let mut support = include_str!("../templates/editor_support.rs").to_owned();
    support.push_str("\n#[allow(clippy::match_single_binding)]\npub fn display(label: &str) -> &str { match label {\n");
    let mut labels = BTreeMap::new();
    for d in &ir.semantics.diagnostics.expected_display {
        labels.entry(&d.rust).or_insert(&d.java);
    }
    for (rust, java) in labels {
        writeln!(support, "{rust:?} => {java:?},").unwrap();
    }
    support.push_str("other => other }}\n");
    // D-171: ERROR('…') の文は終端ではないが、文法の作者が編集者に向けて書いたものなので診断に残す。
    let messages: Vec<_> = ir
        .semantics
        .expressions
        .iter()
        .filter_map(|e| match &e.node {
            ubnfc_front::ir::ExprNode::Error { message, .. } => Some(message.as_str()),
            _ => None,
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    writeln!(support, "const MESSAGES: &[&str] = &{messages:?};").unwrap();
    support.push_str("pub fn rule_name(id: &str) -> &str { match id {\n");
    for symbol in &ir.semantics.symbols {
        writeln!(support, "{:?} => {:?},", symbol.id, symbol.name).unwrap();
    }
    support.push_str("other => other }}\n");
    if options.emit_lsp {
        let value = serde_json::to_value(ir).expect("IR の直列化");
        let semantics = &value["semantics"];
        let mut sites = BTreeMap::new();
        for effect in semantics["scope"]["effects"]
            .as_array()
            .into_iter()
            .flatten()
        {
            for event in effect["events"].as_array().into_iter().flatten() {
                if let Some(site) = event["captureSiteId"].as_str() {
                    let expr = site.rsplit_once("/capture/").map_or(site, |(s, _)| s);
                    let row = sites.entry(expr).or_insert((false, false, ""));
                    match event["action"].as_str() {
                        Some("declare") => {
                            row.0 = true;
                            row.2 = effect["ruleId"].as_str().unwrap();
                        }
                        Some("use") => row.1 = true,
                        _ => {}
                    }
                }
            }
        }
        support.push_str("#[allow(clippy::match_single_binding)]\npub fn symbol_site(id: &str) -> (bool, bool, &str) { match id {\n");
        for (id, (decl, used, rule)) in sites {
            writeln!(support, "{id:?} => ({decl}, {used}, {rule:?}),").unwrap();
        }
        support.push_str("_ => (false, false, \"\") }}\n#[allow(clippy::match_single_binding)]\npub fn rule_body(id: &str) -> &str { match id {\n");
        for rule in semantics["rules"].as_array().into_iter().flatten() {
            writeln!(
                support,
                "{:?} => {:?},",
                rule["symbolId"].as_str().unwrap(),
                rule["body"].as_str().unwrap()
            )
            .unwrap();
        }
        support.push_str("_ => \"\" }}\n#[allow(clippy::match_single_binding)]\npub fn field_rule(id: &str) -> bool { match id {\n");
        for cat in semantics["catalogs"].as_array().into_iter().flatten() {
            if cat["context"]
                .as_str()
                .is_some_and(|c| c.split(',').any(|x| x == "field"))
            {
                writeln!(support, "{:?} => true,", cat["ruleId"].as_str().unwrap()).unwrap();
            }
        }
        support.push_str("_ => false }}\n");
        writeln!(
            support,
            "pub const ENTRY_NAME: &str = {:?};",
            ir.entry.rule_id.rsplit("::").next().unwrap()
        )
        .unwrap();
        support.push_str("#[allow(clippy::match_single_binding)]\npub fn rule_kind(id: &str) -> Option<&'static str> { match id {\n");
        for effect in semantics["scope"]["effects"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if effect["events"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|e| e["action"] == "declare")
            {
                let id = effect["ruleId"].as_str().unwrap();
                writeln!(
                    support,
                    "{id:?} => Some({:?}),",
                    id.rsplit("::").next().unwrap()
                )
                .unwrap();
            }
        }
        support.push_str("_ => None }}\n#[allow(clippy::match_single_binding)]\npub fn rule_description(id: &str) -> Option<&'static str> { match id {\n");
        for rule in semantics["rules"].as_array().unwrap() {
            let description = rule["annotations"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|a| a["name"] == "declares")
                .filter_map(|a| a["arguments"]["description"].as_str())
                .rfind(|s| !s.trim().is_empty());
            if let Some(description) = description {
                writeln!(
                    support,
                    "{:?} => Some({description:?}),",
                    rule["symbolId"].as_str().unwrap()
                )
                .unwrap();
            }
        }
        support.push_str("_ => None }}\n");
        let mut delimiters = Vec::new();
        for policy in semantics["trivia"]["policies"]
            .as_array()
            .into_iter()
            .flatten()
        {
            for d in policy["effectiveDelimiterSet"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if !matches!(d["kind"].as_str(), Some("lineComment" | "blockComment")) {
                    continue;
                }
                if let Some(open) = d["open"].as_str().filter(|s| !s.is_empty()) {
                    let pair = (open, d["close"].as_str());
                    if !delimiters.contains(&pair) {
                        delimiters.push(pair);
                    }
                }
            }
        }
        writeln!(
            support,
            "pub const COMMENT_DELIMITERS: &[(&str, Option<&str>)] = &{delimiters:?};"
        )
        .unwrap();
        let token_refs: std::collections::BTreeSet<_> = semantics["expressions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["node"]["kind"] == "tokenRef")
            .map(|e| e["id"].as_str().unwrap())
            .collect();
        let mut labels: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for capture in semantics["captures"].as_array().into_iter().flatten() {
            let id = capture["exprId"].as_str().unwrap();
            if capture["skip"] == true || !token_refs.contains(id) {
                continue;
            }
            let name = capture["name"].as_str().unwrap();
            let names = labels.entry(id).or_default();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        writeln!(
            support,
            "pub const HAS_INLAY: bool = {};",
            !labels.is_empty()
        )
        .unwrap();
        support.push_str("#[allow(clippy::match_single_binding)]\npub fn inlay_label(id: &str) -> Option<&'static str> { match id {\n");
        for (id, names) in labels {
            writeln!(
                support,
                "{id:?} => Some({:?}),",
                format!("{}:", names.join(", "))
            )
            .unwrap();
        }
        support.push_str("_ => None }}\n");
        files.insert(
            "lsp_presentation.rs".into(),
            include_str!("../templates/lsp_presentation.rs").into(),
        );
        files.insert(
            "lsp_navigation.rs".into(),
            include_str!("../templates/lsp_navigation.rs").into(),
        );
    }
    if options.emit_editor || options.emit_lsp {
        // Java LspEmitter と同じ IR の分類。実行時の依存は std のみ。
        let value = serde_json::to_value(ir).expect("IR の直列化");
        let semantics = &value["semantics"];
        let tokens: BTreeMap<_, _> = semantics["tokens"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| (t["symbolId"].as_str().unwrap(), &t["spec"]))
            .collect();
        support.push_str("#[allow(clippy::match_single_binding)]\npub fn token_type(id: &str) -> Option<usize> { match id {\n");
        for e in semantics["expressions"].as_array().unwrap() {
            let n = &e["node"];
            let ty = match n["kind"].as_str().unwrap_or("") {
                "literal" => Some(if is_word(n["value"].as_str().unwrap_or("")) {
                    0
                } else {
                    1
                }),
                "tokenRef" => Some(tokens.get(n["symbolId"].as_str().unwrap_or("")).map_or(
                    4,
                    |s| match s["kind"].as_str().unwrap_or("") {
                        "until" => 2,
                        "builtin" => match s["which"].as_str().unwrap_or("") {
                            "Number" | "Digit" | "UnsignedInteger" => 3,
                            "SingleQuoted" | "DoubleQuoted" | "Quoted" => 2,
                            _ => 4,
                        },
                        _ => {
                            if s["firstChars"].as_array().is_some_and(|rs| {
                                !rs.is_empty()
                                    && rs.iter().all(|r| {
                                        ["start", "end"]
                                            .iter()
                                            .all(|k| matches!(r[k].as_u64(), Some(34 | 39)))
                                    })
                            }) {
                                2
                            } else {
                                4
                            }
                        }
                    },
                )),
                _ => None,
            };
            if let Some(ty) = ty {
                writeln!(support, "{:?} => Some({ty}),", e["id"].as_str().unwrap()).unwrap();
            }
        }
        support.push_str(
            "_ => None }}\n#[allow(clippy::match_single_binding)]\npub fn rule_doc(id: &str) -> Option<&'static str> { match id {\n",
        );
        for r in semantics["rules"].as_array().unwrap() {
            let docs: Vec<_> = r["annotations"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|a| a["name"] == "doc" && a["arguments"].get("capture").is_none())
                .filter_map(|a| a["arguments"]["text"].as_str())
                .collect();
            if !docs.is_empty() {
                writeln!(
                    support,
                    "{:?} => Some({:?}),",
                    r["symbolId"].as_str().unwrap(),
                    docs.join("\n\n")
                )
                .unwrap();
            }
        }
        capture_docs(&semantics, &mut support);
        let keywords: std::collections::BTreeSet<_> = semantics["expressions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["node"]["kind"] == "literal")
            .filter_map(|e| e["node"]["value"].as_str())
            .filter(|v| is_word(v))
            .collect();
        support.push_str("_ => None }}\n#[allow(clippy::match_single_binding)]\npub fn keyword_literal(value: &str) -> bool { match value {\n");
        for keyword in keywords {
            writeln!(support, "{keyword:?} => true,").unwrap();
        }
        support.push_str("_ => false }}\n#[allow(clippy::match_single_binding)]\npub fn trivia_literal(value: &str) -> bool { match value {\n");
        let mut trivia = std::collections::BTreeSet::new();
        for policy in semantics["trivia"]["policies"]
            .as_array()
            .into_iter()
            .flatten()
        {
            for delimiter in policy["effectiveDelimiterSet"]
                .as_array()
                .into_iter()
                .flatten()
            {
                for key in ["open", "close"] {
                    if let Some(value) = delimiter[key].as_str() {
                        trivia.insert(value);
                    }
                }
            }
        }
        for value in trivia {
            writeln!(support, "{value:?} => true,").unwrap();
        }
        support.push_str("_ => false }}\n");
        files.insert(
            "editor.rs".into(),
            include_str!("../templates/editor.rs").into(),
        );
    }
    if options.emit_editor {
        files.insert("wasm.rs".into(), "#![deny(unsafe_code)]\n#[path = \"mod.rs\"] mod generated;\npub use generated::*;\n#[cfg(target_arch = \"wasm32\")]\n#[allow(unsafe_code)]\n#[path = \"editor_abi.rs\"] mod abi;\n".into());
        files.insert(
            "editor_abi.rs".into(),
            include_str!("../templates/editor_abi.rs").into(),
        );
        *manifest = manifest.replace(
            "path = \"mod.rs\"",
            "path = \"wasm.rs\"\ncrate-type = [\"rlib\", \"cdylib\"]",
        );
    }
    files.insert("editor_support.rs".into(), support);
    files.insert(
        "editor_json.rs".into(),
        include_str!("../templates/driver_json.rs").into(),
    );
}
fn is_word(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// #269: capture の説明（`@doc('@名前 説明')`、IR では規則の `doc` 注釈の `capture` 引数）の表。
/// `capture_doc` は（規則の名前, capture）→ 説明、`capture_params` は説明を持つ規則 → capture の名前
/// （文法の順、重複なし）、`capture_rule_doc` はその規則の `@doc`。規則の名前は記号の名前で、生成パーサーの
/// `CursorContext::rule` と同じ。Java の `Meta.CAPTURE_DOC` などと同じ値。
fn capture_docs(semantics: &serde_json::Value, support: &mut String) {
    let name = |id: &str| -> String {
        semantics["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .and_then(|s| s["name"].as_str())
            .unwrap_or_else(|| id.rsplit("::").next().unwrap_or(id))
            .to_owned()
    };
    let mut docs: Vec<(String, String, String)> = Vec::new();
    let mut rule_docs: Vec<(String, String)> = Vec::new();
    let mut params: Vec<(String, Vec<String>)> = Vec::new();
    for r in semantics["rules"].as_array().unwrap() {
        let id = r["symbolId"].as_str().unwrap();
        let rule = name(id);
        let mut documented = false;
        let mut plain = None;
        for a in r["annotations"].as_array().unwrap().iter().filter(|a| a["name"] == "doc") {
            let Some(text) = a["arguments"]["text"].as_str().filter(|t| !t.trim().is_empty()) else {
                continue;
            };
            match a["arguments"].get("capture").and_then(|c| c.as_str()) {
                Some(capture) => {
                    documented = true;
                    match docs.iter_mut().find(|(r, c, _)| *r == rule && c == capture) {
                        Some(entry) => {
                            entry.2.push_str("\n\n");
                            entry.2.push_str(text);
                        }
                        None => docs.push((rule.clone(), capture.to_owned(), text.to_owned())),
                    }
                }
                // Java の RULE_DOC と同じく、規則の説明が複数あれば最後のもの。
                None => plain = Some(text.to_owned()),
            }
        }
        if documented {
            let mut names: Vec<String> = Vec::new();
            for c in semantics["captures"].as_array().unwrap().iter().filter(|c| c["ruleId"] == id) {
                let capture = c["name"].as_str().unwrap().to_owned();
                if !names.contains(&capture) {
                    names.push(capture);
                }
            }
            params.push((rule.clone(), names));
            if let Some(plain) = plain {
                rule_docs.push((rule, plain));
            }
        }
    }
    writeln!(support, "_ => None }}}}\npub const HAS_CAPTURE_DOCS: bool = {};", !docs.is_empty()).unwrap();
    support.push_str("#[allow(clippy::match_single_binding)]\npub fn capture_doc(rule: &str, capture: &str) -> Option<&'static str> { match (rule, capture) {\n");
    for (rule, capture, text) in &docs {
        writeln!(support, "({rule:?}, {capture:?}) => Some({text:?}),").unwrap();
    }
    support.push_str("_ => None }}\n#[allow(clippy::match_single_binding)]\npub fn capture_params(rule: &str) -> Option<&'static [&'static str]> { match rule {\n");
    for (rule, names) in &params {
        writeln!(support, "{rule:?} => Some(&{names:?}),").unwrap();
    }
    support.push_str("_ => None }}\n#[allow(clippy::match_single_binding)]\npub fn capture_rule_doc(rule: &str) -> Option<&'static str> { match rule {\n");
    for (rule, text) in &rule_docs {
        writeln!(support, "{rule:?} => Some({text:?}),").unwrap();
    }
}
