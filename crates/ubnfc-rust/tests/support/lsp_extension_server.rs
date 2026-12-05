use ubnfc_generated::lsp::*;
struct Signatures;
impl SignatureHelpProvider for Signatures {
    fn trigger_characters(&self)->Vec<String>{vec!["(".into(),",".into()]}
    fn at(&self, document:&Analysis<'_>, cursor:usize)->Option<Call>{
        let chars:Vec<_>=document.text.chars().collect();
        let start=chars.iter().position(|c|*c=='(')?+1;
        let end=chars.iter().rposition(|c|*c==')').unwrap_or(chars.len());
        Some(Call{start_cp:start,end_cp:end,label:"sum(left, right)".into(),parameters:vec!["left".into(),"right".into()],active_parameter:chars[..cursor].iter().filter(|c|**c==',').count() as i32})
    }
}
struct Formatter(String);
impl DocumentFormatter for Formatter {
    fn format(&self,document:&Analysis<'_>)->Option<String>{Some(match self.0.as_str(){
        "mutating"=>document.text.replace('2',"3"),
        "invalid"=>"構文不正".into(),
        _=>document.text.replace(", ",",").replace(',',", "),
    })}
}
fn main()->std::io::Result<()> {
    let mode=std::env::args().nth(1).unwrap();
    let server=if mode=="none" {Server::default()} else {Server::with_providers(Some(Box::new(Signatures)),Some(Box::new(Formatter(mode))))};
    let code=serve_with(server,std::io::stdin().lock(),std::io::stdout().lock())?;
    std::process::exit(code)
}
