//! #275 の例（Rust）: 外枠 Sheet と子 Items・Calc を、共通部分 1 組（#270 の `--support-module`）で 1 つの crate に入れ、
//! 1 つのサーバーで読む。生成の手順は examples/multi-grammar/README.md。
//!
//! - `regions`: 文書全体を外枠で読み、`section <名前> {…}` の中身を外の表（`TABLE`）で選んだ子の文法で読む。
//! - `sections`: 1 つの文法 Items を、`item` で始まる行ごとの区画に切って読む。
//! - それ以外: Items の生成サーバーをそのまま使う（区画に切らない）。
#![allow(dead_code, unused_imports)]
mod calc;
mod items;
mod sheet;
mod ubnfc_support;

/// 区画の名前 → 中身を読む文法。`memo` はサーバーに登録していないので、その区画には警告が出る。
const TABLE: &[(&str, &str)] = &[("fruits", "items"), ("sum", "calc"), ("notes", "memo")];

/// 外の表で区画の文法を選ぶ。外枠の文法 Sheet は区画の中身を読まず、どの子の文法で読むかも知らない。
fn sheet_regions(_uri: &str, text: &str) -> Vec<sheet::lsp::Region> {
    let points: Vec<char> = text.chars().collect();
    let mut out = vec![sheet::lsp::Region::new(0, points.len(), "sheet")];
    let prefix: Vec<char> = "section ".chars().collect();
    let mut line = 0;
    while line < points.len() {
        let next = points[line..]
            .iter()
            .position(|&c| c == '\n')
            .map_or(points.len(), |n| line + n)
            + 1;
        if points[line..].starts_with(&prefix) {
            let mut at = line + prefix.len();
            while at < points.len() && points[at] == ' ' {
                at += 1;
            }
            let name = at;
            while at < points.len() && (points[at].is_alphanumeric() || points[at] == '_') {
                at += 1;
            }
            let name: String = points[name..at].iter().collect();
            let language = TABLE.iter().find(|(n, _)| *n == name).map(|(_, l)| *l);
            let mut open = at;
            while open < points.len() && points[open] != '{' && points[open] != '\n' {
                open += 1;
            }
            if let (Some(language), Some('{')) = (language, points.get(open)) {
                let mut close = open + 1;
                while close < points.len() && points[close] != '}' {
                    close += 1;
                }
                out.push(sheet::lsp::Region::new(open + 1, close, language));
            }
        }
        line = next;
    }
    out
}

/// 区画の切り出し: `item` で始まる行ごとに別々に読む。
fn item_sections(_uri: &str, text: &str) -> Vec<items::lsp::Region> {
    items::lsp::sections(text, |line| line.trim_start().starts_with("item"), "items")
}

fn main() -> std::io::Result<()> {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let (input, output) = (std::io::stdin().lock(), std::io::stdout().lock());
    let code = match mode.as_str() {
        "regions" => {
            let (mut calc, mut items) =
                (calc::lsp::Server::default(), items::lsp::Server::default());
            let server = sheet::lsp::RegionServer::new(sheet_regions)
                .language_server("sheet", sheet::lsp::Server::default())
                .language("calc", move |message: &str| calc.exchange(message))
                .language("items", move |message: &str| items.exchange(message));
            sheet::lsp::serve_regions(server, input, output)?
        }
        "sections" => {
            let server = items::lsp::RegionServer::new(item_sections)
                .language_server("items", items::lsp::Server::default());
            items::lsp::serve_regions(server, input, output)?
        }
        _ => items::lsp::serve(input, output)?,
    };
    std::process::exit(code)
}
