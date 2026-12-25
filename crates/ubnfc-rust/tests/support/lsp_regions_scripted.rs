//! #275 の試験: 決まった応答を返す子で `RegionServer` を動かす（fixtures/lsp/regions-scripted.json）。
//! Java の ubnfc-lsp/src/test/resources/regions/ScriptedRegions.java と同じ決まり。
#![allow(dead_code, unused_imports)]
#[path = "../sheet/mod.rs"]
mod sheet;
#[path = "../ubnfc_support/mod.rs"]
mod ubnfc_support;

use sheet::editor_json::{self, Json, ToJson};
use sheet::lsp::{Region, RegionServer};
use std::collections::BTreeMap;

fn text(value: &Json) -> String {
    let mut out = String::new();
    value.write(&mut out);
    out
}

fn number(value: &Json) -> usize {
    match value {
        Json::Number(n) => n.parse().unwrap(),
        _ => panic!("数ではありません"),
    }
}

fn replace(value: &Json, uri: &str) -> Json {
    match value {
        Json::String(s) if s == "$uri" => uri.to_json(),
        Json::Object(map) => Json::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), replace(v, uri)))
                .collect(),
        ),
        Json::Array(items) => Json::Array(items.iter().map(|v| replace(v, uri)).collect()),
        other => other.clone(),
    }
}

fn child(name: String, table: Json) -> impl FnMut(&str) -> Vec<String> {
    move |message: &str| {
        let request = editor_json::read(message).unwrap();
        let method = request
            .get("method")
            .and_then(|m| m.string().ok())
            .unwrap_or("");
        let null = Json::Null;
        let params = request.get("params").unwrap_or(&null);
        if table.get("failOn").and_then(|m| m.string().ok()) == Some(method) {
            panic!("{name} は {method} で失敗する");
        }
        let uri = params
            .get("textDocument")
            .and_then(|d| d.get("uri"))
            .and_then(|u| u.string().ok())
            .unwrap_or("")
            .to_owned();
        if let Some(id) = request.get("id") {
            let result = match method {
                "initialize" => Json::object([(
                    "capabilities",
                    table
                        .get("capabilities")
                        .cloned()
                        .unwrap_or(Json::Object(BTreeMap::new())),
                )]),
                "shutdown" => Json::Null,
                "textDocument/codeAction" => Json::Array(vec![Json::object([
                    ("title", format!("{name} の直し方").to_json()),
                    ("kind", "quickfix".to_json()),
                    (
                        "diagnostics",
                        params
                            .get("context")
                            .and_then(|c| c.get("diagnostics"))
                            .cloned()
                            .unwrap_or(Json::Array(vec![])),
                    ),
                ])]),
                _ => replace(table.get(method).unwrap_or(&Json::Null), &uri),
            };
            return vec![text(&Json::object([
                ("jsonrpc", "2.0".to_json()),
                ("id", id.clone()),
                ("result", result),
            ]))];
        }
        let diagnostics = match method {
            "textDocument/didOpen" | "textDocument/didChange" => table
                .get("diagnostics")
                .cloned()
                .unwrap_or(Json::Array(vec![])),
            "textDocument/didClose" => Json::Array(vec![]),
            _ => return Vec::new(),
        };
        vec![text(&Json::object([
            ("jsonrpc", "2.0".to_json()),
            ("method", "textDocument/publishDiagnostics".to_json()),
            (
                "params",
                Json::object([("uri", uri.to_json()), ("diagnostics", diagnostics)]),
            ),
        ]))]
    }
}

fn main() -> std::io::Result<()> {
    let path = std::env::args().nth(1).expect("fixture の path");
    let fixture = editor_json::read(&std::fs::read_to_string(path)?).unwrap();
    let regions = fixture.get("regions").cloned().unwrap();
    let provider = move |_uri: &str, text: &str| -> Vec<Region> {
        match regions.get(text) {
            Some(Json::Array(rows)) => rows
                .iter()
                .map(|row| match row {
                    Json::Array(r) => {
                        Region::new(number(&r[0]), number(&r[1]), r[2].string().unwrap())
                    }
                    _ => panic!("範囲ではありません"),
                })
                .collect(),
            _ => Vec::new(),
        }
    };
    let mut server = RegionServer::new(provider);
    let Some(Json::Array(languages)) = fixture.get("languages") else {
        panic!("languages")
    };
    for name in languages {
        let name = name.string().unwrap().to_owned();
        let table = fixture
            .get("children")
            .and_then(|c| c.get(&name))
            .cloned()
            .unwrap();
        server = server.language(name.clone(), child(name, table));
    }
    let code =
        sheet::lsp::serve_regions(server, std::io::stdin().lock(), std::io::stdout().lock())?;
    std::process::exit(code)
}
