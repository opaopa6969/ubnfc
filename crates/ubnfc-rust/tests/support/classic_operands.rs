//! #230（D-154）: literal と写像された規則が混ざる operand の値と、自動評価（`@eval(binary_arithmetic)`）を、
//! 両 backend の生成 consumer で確かめる。値・型・範囲の Classic との比較は `classic_preferred.rs` の
//! `associative-projection/MixedRightOperands`。Classic の自動評価は、literal の operand を節点でなく literal の
//! callback（Java `evalLeaf(String)`、Rust `evaluate_literal`）に渡す。

use super::adapters::backend_and_java;
use super::*;

/// (名前, 結合, 右の operand)。左結合は左右の両方、右結合は左だけが混ざる。
const GRAMMARS: [(&str, &str, &str); 2] = [
    ("Right", "rightAssoc", "Expr"),
    ("Left", "leftAssoc", "Factor"),
];

/// (入力, 右結合の値, 左結合の値)。`<…>` が literal の callback、`[…]` が節点の callback。
const CASES: [(&str, Option<&str>, Option<&str>); 8] = [
    ("a", Some("<a>"), Some("<a>")),
    ("x", Some("[x]"), Some("[x]")),
    ("a+x", Some("(<a>+[x])"), Some("(<a>+[x])")),
    ("x+a+x", Some("([x]+(<a>+[x]))"), Some("(([x]+<a>)+[x])")),
    ("a\r\n+ a", Some("(<a>+<a>)"), Some("(<a>+<a>)")),
    ("😀+a", Some("(<😀>+<a>)"), Some("(<😀>+<a>)")),
    ("", None, None),
    ("a+", None, None),
];

fn grammar(name: &str, assoc: &str, right: &str) -> String {
    format!(
        "grammar {name} {{ @whitespace: javaStyle @root @mapping(Binary, params=[left, op, right]) \
         @eval(kind='binary_arithmetic', strategy='default') @{assoc} @precedence(level=10) \
         Expr ::= Factor @left {{ '+' @op {right} @right }}; Factor ::= 'a' | '😀' | Item; \
         @mapping(Item, params=[value]) Item ::= 'x' @value; }}"
    )
}

#[test]
fn mixed_literal_operands_evaluate_like_classic() {
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    for (name, assoc, right) in GRAMMARS {
        let ir = compile(&grammar(name, assoc, right)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(
            ir.semantics
                .recipes
                .iter()
                .all(|r| r.leaf_fallback.is_none()),
            "{name}"
        );
        let folder = scratch.0.join(name);
        fs::create_dir(&folder).unwrap();
        let executable = generate(&to_canonical_json(&ir), &folder, java.as_deref())
            .unwrap_or_else(|e| panic!("{name}: 生成: {e}"));
        let inputs = CASES.map(|(input, ..)| input);
        let output = if java.is_some() {
            let source = folder.join("Probe.java");
            fs::write(&source, java_probe(name)).unwrap();
            Command::new("java")
                .args(&executable.args[..2])
                .arg(source)
                .args(inputs)
                .output()
        } else {
            fs::write(folder.join("src/bin/operand_probe.rs"), rust_probe(name)).unwrap();
            let manifest = folder.join("Cargo.toml");
            let mut content = fs::read_to_string(&manifest).unwrap();
            content.push_str(
                "\n[[bin]]\nname = \"operand_probe\"\npath = \"src/bin/operand_probe.rs\"\n",
            );
            fs::write(&manifest, content).unwrap();
            Command::new(env!("CARGO"))
                .current_dir(&folder)
                .args([
                    "run",
                    "--offline",
                    "--quiet",
                    "--bin",
                    "operand_probe",
                    "--target-dir",
                ])
                .arg(folder.join("target"))
                .arg("--")
                .args(inputs)
                .output()
        }
        .unwrap();
        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: Vec<_> = CASES
            .iter()
            .map(|(_, r, l)| if name == "Right" { r } else { l }.unwrap_or("reject"))
            .collect();
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert_eq!(stdout.lines().collect::<Vec<_>>(), expected, "{name}");
    }
}

fn rust_probe(name: &str) -> String {
    format!(
        r#"use ubnfc_generated::ast::*;
use ubnfc_generated::evaluator::*;
struct Probe;
fn text(value: Value) -> String {{
    match value {{ Value::Text(text) => text, other => panic!("{{other:?}}") }}
}}
impl Evaluator for Probe {{
    fn eval_g_{name}AST_2e_Item(&mut self, node: &g_{name}AST_2e_Item) -> EvalResult {{
        Ok(Value::Text(format!("[{{}}]", node.g_value)))
    }}
    fn eval_leaf(&mut self, literal: &str) -> EvalResult {{
        Ok(Value::Text(format!("<{{literal}}>")))
    }}
    fn apply_binary(&mut self, op: &str, left: Value, right: Value) -> EvalResult {{
        Ok(Value::Text(format!("({{}}{{op}}{{}})", text(left), text(right))))
    }}
}}
fn main() {{
    for input in std::env::args().skip(1) {{
        let parsed = ubnfc_generated::parse(&input);
        match &parsed.ast {{
            Some(ast) if parsed.ok => println!("{{}}", text(evaluate(ast, &mut Probe).unwrap())),
            _ => println!("reject"),
        }}
    }}
}}
"#
    )
}

fn java_probe(name: &str) -> String {
    format!(
        r#"import target.*;
public final class Probe extends {name}Evaluator<String> {{
    @Override protected String evalItem({name}AST.Item node) {{ return "[" + node.value() + "]"; }}
    @Override protected String evalLeaf(String literal) {{ return "<" + literal + ">"; }}
    @Override protected String applyBinary(String op, String left, String right) {{ return "(" + left + op + right + ")"; }}
    public static void main(String[] inputs) {{
        var out = new java.io.PrintStream(System.out, true, java.nio.charset.StandardCharsets.UTF_8);
        for (String input : inputs) {{
            var parsed = {name}Parser.parse(input);
            out.print((parsed.ok() ? new Probe().eval(parsed.ast().orElseThrow()) : "reject") + "\n");
        }}
    }}
}}
"#
    )
}
