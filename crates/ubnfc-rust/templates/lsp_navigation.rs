//! Java Symbols と同じ文書内索引。綴りによる編集と scope による解決を分ける。
use super::super::{editor_support::*, parse_with_options, ParseOptions, ParseResult};
use super::{offset, range, Json, ToJson};
use std::collections::BTreeMap;

#[derive(Clone)]
struct Symbol {
    name: String,
    start: usize,
    end: usize,
    declaration: bool,
}
pub struct Index<'a> {
    text: &'a str,
    pub primary_ok: bool,
    pub parsed: ParseResult,
    symbols: Vec<Symbol>,
    lexical: bool,
}
impl<'a> Index<'a> {
    pub fn new(text: &'a str) -> Self {
        let options = ParseOptions {
            lexical: true,
            build_ast: false,
            ..Default::default()
        };
        let mut parsed = parse_with_options(text, options);
        let primary_ok = parsed.ok;
        if !primary_ok {
            let chars: Vec<_> = text.chars().collect();
            let farthest = parsed
                .diagnostics
                .iter()
                .map(|d| d.offset_cp.max(d.farthest_cp))
                .max()
                .unwrap_or(chars.len());
            for cut in (1..=chars.len().saturating_sub(1).min(farthest)).rev() {
                let prefix = parse_with_options(&chars[..cut].iter().collect::<String>(), options);
                if prefix.ok {
                    parsed = prefix;
                    break;
                }
            }
        }
        let mut symbols = Vec::new();
        if parsed.ok {
            for d in &parsed.declarations {
                symbols.push(Symbol {
                    name: d.name.clone(),
                    start: d.offset_cp,
                    end: d.offset_cp + d.name.chars().count(),
                    declaration: true,
                });
            }
            for r in &parsed.references {
                symbols.push(Symbol {
                    name: r.name.clone(),
                    start: r.offset,
                    end: r.offset + r.len,
                    declaration: false,
                });
            }
        }
        let lexical = symbols.is_empty();
        if lexical && parsed.ok {
            for t in &parsed.tokens {
                let (declaration, used, _) = symbol_site(t.expr_id);
                if !declaration && !used {
                    continue;
                }
                let name = text
                    .chars()
                    .skip(t.span[0])
                    .take(t.span[1] - t.span[0])
                    .collect::<String>()
                    .trim()
                    .to_owned();
                if !name.is_empty() {
                    symbols.push(Symbol {
                        name,
                        start: t.span[0],
                        end: t.span[1],
                        declaration,
                    });
                }
            }
        }
        Self {
            text,
            primary_ok,
            parsed,
            symbols,
            lexical,
        }
    }
    fn at(&self, cp: usize) -> Option<&Symbol> {
        self.symbols
            .iter()
            .filter(|s| s.start <= cp && cp <= s.end)
            .min_by_key(|s| (s.declaration, s.end - s.start))
    }
    fn declaration_rule(&self, cp: usize) -> &str {
        self.parsed
            .tokens
            .iter()
            .find_map(|t| {
                let (decl, _, rule) = symbol_site(t.expr_id);
                (decl && t.span[0] <= cp && cp < t.span[1]).then_some(rule)
            })
            .unwrap_or("")
    }
    fn registered_at(&self, cp: usize) -> usize {
        let body = rule_body(self.declaration_rule(cp));
        self.parsed
            .lexical
            .iter()
            .filter(|t| t.expr_id == body && t.span[0] <= cp && cp < t.span[1])
            .map(|t| t.span[1])
            .min()
            .unwrap_or(cp)
    }
    fn definitions(&self, s: &Symbol) -> Vec<Symbol> {
        if s.declaration {
            return vec![s.clone()];
        }
        if self.lexical || self.parsed.scope.events.is_empty() {
            return self
                .symbols
                .iter()
                .filter(|d| d.declaration && d.name == s.name)
                .cloned()
                .collect();
        }
        let mut stack: Vec<BTreeMap<String, Vec<Symbol>>> = vec![BTreeMap::new()];
        let mut clock = 0;
        for e in &self.parsed.scope.events {
            clock = clock.max(if e.action == "declare" {
                self.registered_at(e.offset_cp)
            } else {
                e.offset_cp
            });
            if clock > s.start || (e.action == "use" && e.offset_cp == s.start) {
                break;
            }
            match e.action {
                "enter" => stack.push(BTreeMap::new()),
                "leave" => {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                }
                "declare" => {
                    let name = e.name.clone().unwrap_or_default();
                    let d = Symbol {
                        name: name.clone(),
                        start: e.offset_cp,
                        end: e.offset_cp + e.length_cp,
                        declaration: true,
                    };
                    let values = stack.last_mut().unwrap().entry(name).or_default();
                    if field_rule(self.declaration_rule(d.start)) {
                        values.retain(|p| field_rule(self.declaration_rule(p.start)));
                    } else {
                        values.clear();
                    }
                    values.push(d);
                }
                _ => {}
            }
        }
        stack
            .iter()
            .rev()
            .find_map(|f| f.get(&s.name))
            .cloned()
            .unwrap_or_default()
    }
    fn node(
        &self,
        name: &str,
        start: usize,
        end: usize,
        container: bool,
        children: Vec<Json>,
    ) -> Json {
        let mut node = BTreeMap::from([
            ("name".into(), name.to_json()),
            (
                "kind".into(),
                (if container { 3usize } else { 13 }).to_json(),
            ),
            ("range".into(), range(self.text, start, end)),
            (
                "selectionRange".into(),
                range(self.text, start, if container { start } else { end }),
            ),
        ]);
        if !container {
            if let Some(t) = self
                .parsed
                .tokens
                .iter()
                .filter(|t| t.span[0] <= start && start <= t.span[1])
                .min_by_key(|t| t.span[1] - t.span[0])
            {
                node.insert("detail".into(), rule_name(t.rule_id).to_json());
            }
        }
        if !children.is_empty() {
            node.insert("children".into(), Json::Array(children));
        }
        Json::Object(node)
    }
    fn document_symbols(&self) -> Json {
        let mut roots = Vec::new();
        if !self.parsed.ok {
            return Json::Array(roots);
        }
        if self.parsed.scope.events.is_empty() {
            for s in self.symbols.iter().filter(|s| s.declaration) {
                roots.push(self.node(&s.name, s.start, s.end, false, vec![]));
            }
        } else {
            let mut stack: Vec<(String, usize, Vec<Json>)> = Vec::new();
            for e in &self.parsed.scope.events {
                let name = e.name.as_deref().unwrap_or("");
                let node = match e.action {
                    "enter" => {
                        stack.push((name.into(), e.offset_cp, vec![]));
                        continue;
                    }
                    "leave" => {
                        let Some((name, start, children)) = stack.pop() else {
                            continue;
                        };
                        self.node(&name, start, e.offset_cp, true, children)
                    }
                    "declare" => {
                        self.node(name, e.offset_cp, e.offset_cp + e.length_cp, false, vec![])
                    }
                    _ => continue,
                };
                if let Some((_, _, children)) = stack.last_mut() {
                    children.push(node);
                } else {
                    roots.push(node);
                }
            }
            while let Some((name, start, children)) = stack.pop() {
                let node = self.node(&name, start, self.text.chars().count(), true, children);
                if let Some((_, _, children)) = stack.last_mut() {
                    children.push(node);
                } else {
                    roots.push(node);
                }
            }
        }
        Json::Array(roots)
    }
}
pub fn request(method: &str, uri: &str, text: Option<&str>, params: &Json) -> Json {
    let empty_edit = || Json::object([("changes", Json::Object(BTreeMap::new()))]);
    let Some(text) = text else {
        return if method == "textDocument/rename" {
            empty_edit()
        } else {
            Json::Array(vec![])
        };
    };
    let index = Index::new(text);
    if method == "textDocument/documentSymbol" {
        return index.document_symbols();
    }
    let symbol = index.at(offset(text, params.get("position").unwrap_or(&Json::Null)));
    if method == "textDocument/rename" {
        let name = params
            .get("newName")
            .and_then(|j| j.string().ok())
            .unwrap_or("");
        // Java String.isBlank は NBSP を空白とみなさない。
        let blank = name.chars().all(|c| {
            (c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}'))
                && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}')
        });
        let Some(s) = symbol.filter(|_| index.primary_ok && !blank) else {
            return empty_edit();
        };
        let mut ranges = BTreeMap::new();
        for found in index.symbols.iter().filter(|d| d.name == s.name) {
            ranges.entry(found.start).or_insert(found);
        }
        let edits = ranges
            .values()
            .map(|d| {
                Json::object([
                    ("range", range(text, d.start, d.end)),
                    ("newText", name.to_json()),
                ])
            })
            .collect();
        return Json::object([(
            "changes",
            Json::Object(BTreeMap::from([(uri.into(), Json::Array(edits))])),
        )]);
    }
    let Some(s) = symbol else {
        return Json::Array(vec![]);
    };
    let found = if method == "textDocument/definition" {
        index.definitions(s)
    } else {
        let include = params
            .get("context")
            .and_then(|j| j.get("includeDeclaration"))
            == Some(&Json::Bool(true));
        index
            .symbols
            .iter()
            .filter(|d| d.name == s.name && (!d.declaration || include))
            .cloned()
            .collect()
    };
    Json::Array(
        found
            .iter()
            .map(|d| {
                Json::object([
                    ("uri", uri.to_json()),
                    ("range", range(text, d.start, d.end)),
                ])
            })
            .collect(),
    )
}
