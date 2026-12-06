//! Typed evaluator dispatch. Rust numeric captures remain lexemes.
#![allow(non_snake_case,unused_imports)]
use super::ast::*;
#[derive(Clone,Debug,PartialEq)] pub enum Value {Text(String),Number(f64),Bool(bool),Node(Box<Ast>),Null}
#[derive(Clone,Debug,PartialEq,Eq)] pub struct EvalError(pub String);
impl std::fmt::Display for EvalError {fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {self.0.fmt(f)}}
impl std::error::Error for EvalError {}
pub type EvalResult=Result<Value,EvalError>;
pub trait Evaluator {
    /// Called before dispatch, including recursive calls through `eval`.
    fn on_enter(&mut self, _node: &Ast) {}
    /// Called after successful dispatch, with the value that `eval` returns.
    fn on_exit(&mut self, _node: &Ast, _value: &Value) {}
    fn eval(&mut self, node: &Ast) -> EvalResult {
        self.on_enter(node);
        let value = match node {
            Ast::Text(text) => Value::Text(text.clone()),
            Ast::Null => Value::Null,
            Ast::g_OptionalListAST_2e_Root(node) => self.eval_g_OptionalListAST_2e_Root(node)?,
        };
        self.on_exit(node, &value);
        Ok(value)
    }
fn eval_g_OptionalListAST_2e_Root(&mut self,node:&g_OptionalListAST_2e_Root)->EvalResult;
}
/// Automatic kinds work without overrides; semantic callbacks report a missing implementation.
pub struct DefaultEvaluator;
impl Evaluator for DefaultEvaluator {
fn eval_g_OptionalListAST_2e_Root(&mut self,node:&g_OptionalListAST_2e_Root)->EvalResult {let _=(node,);Err(EvalError("callback required: eval_g_OptionalListAST_2e_Root".into()))}
}
pub fn evaluate<E:Evaluator+?Sized>(node:&Ast,evaluator:&mut E)->EvalResult {evaluator.eval(node)}
