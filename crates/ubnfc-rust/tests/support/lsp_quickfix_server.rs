use ubnfc_generated::{lsp::*, Diagnostic};
struct Fix(String);
impl SyntaxQuickFix for Fix {
    fn for_diagnostic(&self, _: &Analysis<'_>, diagnostic: &Diagnostic) -> Option<Insertion> {
        let (title,text) = match self.0.as_str() {
            "quickfix-invalid" => ("無効な候補", "!"),
            "quickfix-empty" => ("空の挿入", ""),
            "quickfix-blank" => (" ", ";"),
            _ if diagnostic.expected.iter().any(|s| *s == ";" || *s == "';'") => ("セミコロンを挿入", ";"),
            _ => return None,
        };
        Some(Insertion { title: title.into(), text: text.into() })
    }
}
fn main() -> std::io::Result<()> {
    let mode=std::env::args().nth(1).unwrap();
    let server=if mode=="none" {Server::default()} else {Server::default().with_quick_fix(Box::new(Fix(mode)))};
    std::process::exit(serve_with(server,std::io::stdin().lock(),std::io::stdout().lock())?)
}
