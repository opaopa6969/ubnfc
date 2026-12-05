mod generated;

use generated::ast::Ast;
use generated::evaluator::{evaluate, EvalError, EvalResult, Evaluator, Value};

struct Arithmetic;
struct TracedArithmetic;

impl Evaluator for Arithmetic {
    fn eval_leaf(&mut self, text: &str) -> EvalResult {
        Ok(Value::Text(text.into()))
    }

    fn apply_binary(&mut self, op: &str, left: Value, right: Value) -> EvalResult {
        assert_eq!(op, "+");
        let left: i32 = text(&left).parse().unwrap();
        let right: i32 = text(&right).parse().unwrap();
        Ok(Value::Text((left + right).to_string()))
    }

    fn resolve_variable(&mut self, name: &str) -> EvalResult {
        let value = match name {
            "x" => "3",
            "y" => "5",
            _ => return Err(EvalError(format!("unknown variable: {name}"))),
        };
        Ok(Value::Text(value.into()))
    }
}

impl Evaluator for TracedArithmetic {
    fn on_enter(&mut self, node: &Ast) {
        println!("enter {}", kind(node));
    }

    fn on_exit(&mut self, node: &Ast, value: &Value) {
        println!("exit {} {}", kind(node), text(value));
    }

    fn eval_leaf(&mut self, text: &str) -> EvalResult {
        Arithmetic.eval_leaf(text)
    }

    fn apply_binary(&mut self, op: &str, left: Value, right: Value) -> EvalResult {
        Arithmetic.apply_binary(op, left, right)
    }

    fn resolve_variable(&mut self, name: &str) -> EvalResult {
        Arithmetic.resolve_variable(name)
    }
}

fn kind(node: &Ast) -> &str {
    match node {
        Ast::g_HookProbeAST_2e_Binary(_) => "Binary",
        Ast::g_HookProbeAST_2e_Literal(_) => "Literal",
        Ast::g_HookProbeAST_2e_Reference(_) => "Reference",
        _ => panic!("unexpected AST: {node:?}"),
    }
}

fn text(value: &Value) -> &str {
    let Value::Text(text) = value else {
        panic!("unexpected evaluation value: {value:?}");
    };
    text
}

fn main() {
    let mut args = std::env::args().skip(1);
    let source = args.next().unwrap();
    let parsed = generated::parse(&source);
    assert!(parsed.ok);
    assert_eq!(parsed.consumed_cp, source.chars().count());
    let ast = parsed.ast.as_ref().unwrap();
    let result = if args.next().as_deref() == Some("hooks") {
        evaluate(ast, &mut TracedArithmetic)
    } else {
        evaluate(ast, &mut Arithmetic)
    };
    match result {
        Ok(value) => println!("value {}", text(&value)),
        Err(error) => println!("error {error}"),
    }
}
