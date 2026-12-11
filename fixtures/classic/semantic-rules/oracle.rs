// scripts/semantic-rules-oracle.py が固定 Classic loader と同じ crate に組み込む。
use serde_json::{json,Value};
fn main(){
 let args:Vec<_>=std::env::args().collect();let dir=std::path::Path::new(&args[1]);
 if args.get(2).is_some_and(|arg| arg == "--inventory-cases") {
  let mut cases=vec![];
  for style in ["group","optional","plus","catch"] { for depth in [15,16,21,22,31,32] {
   let mut expr="'x' @value".to_owned();
   for _ in 0..depth { expr=match style {"group"=>format!("({expr})"),"optional"=>format!("({expr})?"),"plus"=>format!("({expr})+"),_=>format!("CATCH({expr}, 'y', L)")}; }
   let source=format!("grammar Depth {{ Root ::= {expr}; }}");
   let grammar=unlaxer_ubnf::parse(&source).unwrap().grammars.remove(0);
   let expected=match loader::inventory(&grammar) {Ok(inv)=>json!({"captures":inv.nodes["Root"].captures}),Err(error)=>json!({"code":error.code,"path":error.path})};
   cases.push(json!({"id":format!("{style}-{depth}"),"grammar":source,"expected":expected}));
  }}
  println!("{}",serde_json::to_string_pretty(&cases).unwrap());return;
 }
 let grammar=unlaxer_ubnf::parse(&std::fs::read_to_string(dir.join("model.ubnf")).unwrap()).unwrap().grammars.remove(0);
 let p=loader::load(&std::fs::read_to_string(dir.join("rules.json")).unwrap(),&grammar).unwrap();
 let nodes:serde_json::Map<String,Value>=p.inventory().nodes.iter().map(|(k,v)|(k.clone(),json!({"captures":v.captures,"fields":v.fields}))).collect();
 let rules:Vec<Value>=p.rules().iter().map(|r|{
  let selectors:serde_json::Map<String,Value>=r.selectors.iter().map(|(k,v)|(k.clone(),json!({"source":format!("{:?}",v.source).to_uppercase(),"name":v.name}))).collect();
  json!({"id":r.id,"node":r.node,"emit":format!("{:?}",r.emit).to_uppercase(),"dependsOn":r.depends_on,"selectors":selectors,"owner":r.owner,"visibility":r.visibility})
 }).collect();
 println!("{}",serde_json::to_string_pretty(&json!({"inventory":{"grammar":p.inventory().grammar,"nodes":nodes},"rules":rules,"unknownLiterals":p.unknown_literals()})).unwrap());
}
