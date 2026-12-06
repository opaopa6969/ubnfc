use serde_json::Value;
use std::fmt::Write;
use std::{fs, path::Path, process::Command};
use ubnfc_front::ir::{AstType, GrammarIr};
use ubnfc_harness::runner::Executable;

pub fn compare(
    scratch: &Path,
    java: bool,
    executable: &Executable,
    ir: &GrammarIr,
    name: &str,
    rows: &[Value],
) {
    // Classic の文法は空白を許さない（@whitespace: none）。空入力・途中で切れた入力・
    // 末尾の CRLF・補助面文字の代わりの BMP 文字は、どちらの backend でも拒否する。
    let rejected = match name {
        "Nested" => ["", "a😀[]{}", "a😀[]{}on\r\n", "aé[]{}on"],
        _ => ["", "mon[😀]{on", "mon[😀]{on}\r\n", "m😀[on]{on}x"],
    };
    let inputs = rows
        .iter()
        .map(|row| row[0].as_str().unwrap())
        .chain(rejected);
    let output = if java {
        let source = scratch.join("Probe.java");
        fs::write(&source, java_probe(ir, name)).unwrap();
        Command::new("java")
            .args(&executable.args[..2])
            .arg(source)
            .args(inputs)
            .output()
    } else {
        fs::write(
            scratch.join("src/bin/common_probe.rs"),
            rust_probe(ir, name),
        )
        .unwrap();
        let manifest = scratch.join("Cargo.toml");
        let mut content = fs::read_to_string(&manifest).unwrap();
        content
            .push_str("\n[[bin]]\nname = \"common_probe\"\npath = \"src/bin/common_probe.rs\"\n");
        fs::write(&manifest, content).unwrap();
        Command::new(env!("CARGO"))
            .current_dir(scratch)
            .args([
                "run",
                "--offline",
                "--quiet",
                "--bin",
                "common_probe",
                "--target-dir",
            ])
            .arg(scratch.join("target"))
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
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        rows.iter()
            .map(|row| row[1].as_str().unwrap())
            .chain(rejected.map(|_| "reject"))
            .collect::<Vec<_>>(),
        "{name}: typed evaluator",
    );
}

fn java_probe(ir: &GrammarIr, name: &str) -> String {
    let mut source = format!(
        "import target.*;\nimport target.{name}AST.*;\nclass Probe extends {name}Evaluator<String> {{\n"
    );
    let variants = &ir.semantics.common_fields[0].variant_type_ids;
    for ty in &ir.semantics.ast_types {
        let (AstType::Record { name, .. } | AstType::Enum { name, .. }) = ty else {
            continue;
        };
        let body = if variants.iter().any(|id| id == ty.id()) {
            "return render(node);"
        } else {
            "throw new AssertionError(node);"
        };
        writeln!(
            source,
            "protected String eval{name}({name} node) {{ {body} }}"
        )
        .unwrap();
    }
    source.push_str("private String render(Node node) {\n");
    source.push_str(if name == "Nested" {
        r#"return node.text() + "|" + node.maybe().orElse("-") + "|" + node.many().size() + "|" + node.mode().name();"#
    } else {
        r#"return mixed(node.value()) + "|" + node.maybe().map(Probe::mixed).orElse("-") + "|"
            + String.join(",", node.many().stream().map(Probe::mixed).toList());
        }
        private static String mixed(Object value) {
            if (value instanceof Mode mode) return "Mode:" + (mode == Mode.ON ? "on" : "😀");
            if (value instanceof Heat heat) return "Heat:" + (heat == Heat.HOT ? "hot" : "cold");
            if (value instanceof Leaf node) return "node:" + node.text();
            if (value instanceof String text) return "text:" + text;
            throw new AssertionError(value);"#
    });
    writeln!(source, "}}\npublic static void main(String[] inputs) {{").unwrap();
    writeln!(source, "var evaluator = new Probe(); for (String input : inputs) {{ var parsed = {name}Parser.parse(input); System.out.println(parsed.ok() ? evaluator.eval(parsed.ast().orElseThrow()) : \"reject\"); }}\n}}\n}}").unwrap();
    source
}

fn rust_probe(ir: &GrammarIr, name: &str) -> String {
    let mut source = String::from(
        "use ubnfc_generated::{parse, ast::*, evaluator::*};\nstruct Probe;\nimpl Evaluator for Probe {\n",
    );
    let variants = &ir.semantics.common_fields[0].variant_type_ids;
    for ty in &ir.semantics.ast_types {
        if matches!(ty, AstType::TransparentUnion { .. }) {
            continue;
        }
        // Fixture IDs consist of ASCII identifiers separated by the AST owner dot.
        let ident = format!("g_{}", ty.id().replace('.', "_2e_"));
        let body = if variants.iter().any(|id| id == ty.id()) {
            format!("Ok(Value::Text(render(&Ast::{ident}(node.clone()))))")
        } else {
            "unreachable!(\"{node:?}\")".into()
        };
        writeln!(
            source,
            "fn eval_{ident}(&mut self, node: &{ident}) -> EvalResult {{ {body} }}"
        )
        .unwrap();
    }
    source.push_str("}\nfn render(node: &Ast) -> String {\n");
    source.push_str(if name == "Nested" {
        r#"let Ast::g_NestedAST_2e_Mode(mode) = node.common_3_g_mode().unwrap().as_ref() else { panic!("Mode") };
        let mode = match mode.value { g_NestedAST_2e_ModeValue::g_ON => "ON", g_NestedAST_2e_ModeValue::g_OFF => "OFF" };
        format!("{}|{}|{}|{mode}", node.common_0_g_text().unwrap(),
            node.common_1_g_maybe().unwrap().as_deref().unwrap_or("-"), node.common_2_g_many().unwrap().len())"#
    } else {
        r#"format!("{}|{}|{}", mixed(node.common_0_g_value().unwrap()),
            node.common_1_g_maybe().unwrap().as_deref().map(mixed).unwrap_or_else(|| "-".into()),
            node.common_2_g_many().unwrap().iter().map(mixed).collect::<Vec<_>>().join(","))
        }
        fn mixed(value: &Ast) -> String {
            match value {
                Ast::g_SharedMixedFieldsAST_2e_Mode(node) => format!("Mode:{}",
                    if node.value == g_SharedMixedFieldsAST_2e_ModeValue::g_ON { "on" } else { "😀" }),
                Ast::g_SharedMixedFieldsAST_2e_Heat(node) => format!("Heat:{}",
                    if node.value == g_SharedMixedFieldsAST_2e_HeatValue::g_HOT { "hot" } else { "cold" }),
                Ast::g_SharedMixedFieldsAST_2e_Leaf(node) => format!("node:{}", node.g_text),
                Ast::Text(text) => format!("text:{text}"),
                other => panic!("{other:?}"),
            }"#
    });
    source.push_str(
        r#"}
        fn main() {
            for input in std::env::args().skip(1) {
                let parsed = parse(&input);
                if !parsed.ok {
                    println!("reject");
                    continue;
                }
                let Value::Text(value) = evaluate(&parsed.ast.unwrap(), &mut Probe).unwrap() else {
                    panic!("text evaluator result");
                };
                println!("{value}");
            }
        }"#,
    );
    source
}
