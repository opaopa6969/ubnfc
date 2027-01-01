use std::{hint::black_box,time::Instant};
macro_rules! v{($m:ident,$a:expr,$l:expr)=>{|t:&str|{let r=$m::parse_with_options(t,$m::ParseOptions{build_ast:$a,ll1:$l,..Default::default()});(r.ok,r.consumed_cp,r.statistics.rule_evaluations.max(r.statistics.ast_nodes))}}}
type F=fn(&str)->(bool,usize,usize);
fn main(){let a:Vec<String>=std::env::args().collect();
let fs:Vec<(&str,F)>=vec![("base",v!(base,false,true)),("base-noll1",v!(base,false,false)),("direct",v!(direct,false,true)),("input",v!(input,false,true)),("both",v!(both,false,true)),("ast-base",v!(base,true,true)),("ast-input",v!(input,true,true)),("tree",v!(tree,false,true)),("serde-value",|t|(serde_json::from_str::<serde_json::Value>(t).is_ok(),0,0)),("arena-base",|t|{let r=base::parse_with_options(t,base::ParseOptions{build_ast:false,ast_tree:true,..Default::default()});(r.ok,0,r.statistics.ast_nodes)}),("serde-ignored",|t|(serde_json::from_str::<serde::de::IgnoredAny>(t).is_ok(),0,0))];
if a[1]=="check"{let mut bad=0;for f in &a[2..]{let Ok(t)=String::from_utf8(std::fs::read(f).unwrap())else{continue};let b=fs[0].1(&t);for i in [2,3,4,7]{let r=fs[i].1(&t);if (r.0,r.1)!=(b.0,b.1){bad+=1;println!("差 {} {f} {b:?} {r:?}",fs[i].0);}}}println!("差 {bad} 件 / {}",a.len()-2);return;}
let t=std::fs::read_to_string(&a[2]).unwrap();
if a[1]=="loop"{let f=fs.iter().find(|x|x.0==a[3]).unwrap().1;for _ in 0..a[4].parse::<usize>().unwrap(){black_box(f(black_box(&t)));}return;}
let mut m=vec![f64::MAX;fs.len()];for _ in 0..25{for(i,(_,f))in fs.iter().enumerate(){let n=(4_000_000/t.len()).max(1);let s=Instant::now();for _ in 0..n{black_box(f(black_box(&t)));}m[i]=m[i].min(s.elapsed().as_secs_f64()/n as f64);}}
for(i,(n,f))in fs.iter().enumerate(){println!("{n:14} min {:.5} us/byte rules {}",m[i]*1e6/t.len()as f64,f(&t).2);}}
