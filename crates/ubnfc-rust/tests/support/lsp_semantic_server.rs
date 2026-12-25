//! 意味の口（#268）の試験用の実装。Java の fixtures/lsp/providers/TestSemantic.java と同じ規則。
use ubnfc_generated::{lsp::*, ParseResult};
const CATALOG: [&str; 3] = ["apple", "pear", "melon"];
struct Token {
    text: String,
    start: usize,
    end: usize,
}
/// ASCII の識別子・数字の並び・その他の 1 字。// から行末までは読み飛ばす。
fn tokens(source: &str) -> Vec<Token> {
    let cp: Vec<char> = source.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cp.len() {
        let c = cp[i];
        if c == '/' && cp.get(i + 1) == Some(&'/') {
            while i < cp.len() && cp[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if matches!(c, ' ' | '\t' | '\r' | '\n') {
            i += 1;
            continue;
        }
        let start = i;
        if c == '_' || c.is_ascii_alphabetic() {
            while i < cp.len() && (cp[i] == '_' || cp[i].is_ascii_alphanumeric()) {
                i += 1;
            }
        } else if c.is_ascii_digit() {
            while i < cp.len() && cp[i].is_ascii_digit() {
                i += 1;
            }
        } else {
            i += 1;
        }
        out.push(Token { text: cp[start..i].iter().collect(), start, end: i });
    }
    out
}
struct Semantic;
impl Validator for Semantic {
    fn validate(&self, text: &str, _: &ParseResult) -> Vec<SemanticDiagnostic> {
        let t = tokens(text);
        let mut out = Vec::new();
        for i in 0..t.len().saturating_sub(1) {
            if t[i].text != "price" {
                continue;
            }
            let name = &t[i + 1];
            if !CATALOG.contains(&name.text.as_str()) {
                out.push(SemanticDiagnostic {
                    start_cp: name.start,
                    end_cp: name.end,
                    message: format!("`{}` は品目の一覧にありません", name.text),
                    severity: 2,
                });
            }
            if i + 3 < t.len() && t[i + 2].text == "=" && t[i + 3].text == "0" {
                out.push(SemanticDiagnostic {
                    start_cp: t[i + 3].start,
                    end_cp: t[i + 3].end,
                    message: "値段が 0 です".into(),
                    severity: 3,
                });
            }
        }
        out
    }
}
impl CompletionProvider for Semantic {
    fn identifiers(&self, _: &str, _: usize) -> Vec<String> {
        ["apple", "pear", "melon", "9lives"].map(String::from).to_vec()
    }
}
impl HoverProvider for Semantic {
    fn documentation(&self, text: &str, cursor: usize) -> Option<String> {
        tokens(text)
            .into_iter()
            .find(|t| t.start <= cursor && cursor <= t.end && CATALOG.contains(&t.text.as_str()))
            .map(|t| format!("品目 `{}` は一覧にあります", t.text))
    }
}
impl SemanticQuickFix for Semantic {
    fn for_diagnostic(&self, document: &Analysis<'_>, d: &SemanticDiagnostic) -> Option<Replacement> {
        if d.severity != 2 {
            return None;
        }
        let name: String = document.text.chars().skip(d.start_cp).take(d.end_cp - d.start_cp).collect();
        let first = name.chars().next()?;
        let (title, text) = match CATALOG.iter().find(|known| known.starts_with(first)) {
            Some(known) => (format!("`{known}` に直す"), known.to_string()),
            // 名前を消すと構文が壊れる。サーバーはこの直し方を出さない。
            None => (format!("`{name}` を消す"), String::new()),
        };
        Some(Replacement { title, start_cp: d.start_cp, end_cp: d.end_cp, text })
    }
}
fn main() -> std::io::Result<()> {
    let mode = std::env::args().nth(1).unwrap();
    let server = if mode == "none" {
        Server::default()
    } else {
        Server::default()
            .with_semantic_validator(Box::new(Semantic))
            .with_completion_provider(Box::new(Semantic))
            .with_hover_provider(Box::new(Semantic))
            .with_semantic_quick_fix(Box::new(Semantic))
    };
    std::process::exit(serve_with(server, std::io::stdin().lock(), std::io::stdout().lock())?)
}
