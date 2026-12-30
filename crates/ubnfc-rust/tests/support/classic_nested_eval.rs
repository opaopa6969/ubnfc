//! 固定 Classic の `spec-corpus/nested-auto-eval`（#175）を、両 backend の生成 consumer の
//! typed evaluator で照合する probe。
//!
//! Classic の probe（`*-probe.rs` / `*-probe.java.txt`）と同じ callback 契約を、ubnfc の公開 evaluator
//! （`Evaluator` / `<Name>Evaluator<T>`）で書く。manual callback は nested の値全体（Rust
//! `Vec<Option<Box<Ast>>>` / `Vec<Option<String>>`、Java `List<Optional<Leaf>>` / `List<Optional<String>>`）を受ける。
//! ubnfc の auto の `literal` は値をそのまま返す（Classic の `convertValue` の hook は無い。D-146）ので、
//! Classic の `convertValue` の観測（`literal@a:b=x` と `!` の失敗）は、auto の結果を受け取った側で同じ
//! 規則で作る。preferred の選択（Classic の `select(Some("Leaf"))`）は ubnfc の API に無いので、
//! Classic と同じ節点（literal は最後の present な Leaf、無ければ Root。passthrough は nested の Leaf）を
//! probe が選んで評価する。
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};
use ubnfc_harness::runner::Executable;

/// 解析の構成（memo off/on × 診断の既定・詳細・無し）。Classic の 2×3 と同じ数。
const MODES: [&str; 6] = [
    "memo=off,diagnostics=auto",
    "memo=off,diagnostics=detailed",
    "memo=off,diagnostics=none",
    "memo=on,diagnostics=auto",
    "memo=on,diagnostics=detailed",
    "memo=on,diagnostics=none",
];

/// Classic の期待値に、両文法の規則（`@whitespace: none`、Leaf の literal 以外は拒否）から決まる
/// 拒否の入力を足す（CRLF・補助面文字の代わりの BMP 文字）。値は全文の拒否の位置（CP）。
const DERIVED_REJECTS: [(&str, &str, u64); 3] = [
    ("crlf", "😀\r\n", 1),
    ("bmp-substitute", "e\u{301}\u{263a}", 2),
    ("lf-only", "\n", 0),
];

/// 1 文法の全入力・全構成を照合し、差を `(見出し, 内容)` で返す。
pub fn compare(
    scratch: &Path,
    java: bool,
    executable: &Executable,
    name: &str,
    cases: &[Value],
) -> Vec<(String, Value)> {
    let mut rows: Vec<(String, String, Value)> = cases
        .iter()
        .map(|row| {
            (
                row["id"].as_str().unwrap().to_owned(),
                row["input"].as_str().unwrap().to_owned(),
                row.clone(),
            )
        })
        .collect();
    for (id, input, at) in DERIVED_REJECTS {
        rows.push((
            format!("derived-{id}"),
            input.to_owned(),
            json!({"error": "trailing_input", "error_cp": at}),
        ));
    }
    let inputs: Vec<&str> = rows.iter().map(|(_, input, _)| input.as_str()).collect();
    let output = if java {
        let source = scratch.join("Probe.java");
        fs::write(&source, java_probe(name)).unwrap();
        Command::new("java")
            .args(&executable.args[..2])
            .arg(source)
            .args(&inputs)
            .output()
    } else {
        fs::write(scratch.join("src/bin/eval_probe.rs"), rust_probe(name)).unwrap();
        let manifest = scratch.join("Cargo.toml");
        let mut content = fs::read_to_string(&manifest).unwrap();
        content.push_str("\n[[bin]]\nname = \"eval_probe\"\npath = \"src/bin/eval_probe.rs\"\n");
        fs::write(&manifest, content).unwrap();
        Command::new(env!("CARGO"))
            .current_dir(scratch)
            .args([
                "run",
                "--offline",
                "--quiet",
                "--bin",
                "eval_probe",
                "--target-dir",
            ])
            .arg(scratch.join("target"))
            .arg("--")
            .args(&inputs)
            .output()
    }
    .unwrap();
    assert!(
        output.status.success(),
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{name}: {e}: {line}")))
        .collect();
    assert_eq!(lines.len(), rows.len() * MODES.len(), "{name}: 観測の数");
    let mut differences = Vec::new();
    for (index, (id, _, expected)) in rows.iter().enumerate() {
        for (m, mode) in MODES.iter().enumerate() {
            let actual = &lines[index * MODES.len() + m];
            assert_eq!(actual["mode"], *mode, "{name}/{id}: 構成の順");
            let label = format!("nested-auto-eval/{name}/{id}/{mode}");
            if expected.get("error").is_some() {
                // 全文の拒否。evaluator は呼ばない。
                if actual["rejected"] != expected["error_cp"] {
                    differences.push((
                        label,
                        json!({"classic": expected["error_cp"], "ubnfc": actual}),
                    ));
                }
                continue;
            }
            if actual["consumed"] != expected["consumed_cp"] {
                differences.push((
                    format!("{label}/consumed"),
                    json!({"classic": expected["consumed_cp"], "ubnfc": actual["consumed"]}),
                ));
            }
            // 初回と、別の入力（`!😀`）を解析・写像した後の保持した AST の再評価を比べる。
            for (selection, keys) in [
                ("default", ["default", "retainedDefault"]),
                ("leaf", ["leaf", "retainedLeaf"]),
            ] {
                for key in keys {
                    if actual[key] != expected[selection] {
                        differences.push((
                            format!("{label}/{key}"),
                            json!({"classic": expected[selection], "ubnfc": actual[key]}),
                        ));
                    }
                }
            }
        }
    }
    differences
}

/// 観測を JSON の 1 行にする部品（生成 crate は serde を持たないので手で書く）。両 probe で共通。
const RUST_JSON: &str = r#"
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
fn list(items: &[String]) -> String { format!("[{}]", items.join(",")) }
#[derive(Default)]
struct Probe { events: Vec<String>, values: Vec<Option<String>>, failure: Option<[usize; 2]> }
impl Probe {
    fn observe(ast: &Ast, select: impl Fn(&mut Probe) -> EvalResult) -> String {
        let mut probe = Probe::default();
        let result = select(&mut probe);
        let s = span(ast);
        let events = list(&probe.events.iter().map(|e| quote(e)).collect::<Vec<_>>());
        match result {
            Ok(_) => {
                let values = probe.values.iter()
                    .map(|v| v.as_deref().map(quote).unwrap_or_else(|| "null".into()))
                    .collect::<Vec<_>>();
                format!("{{\"span\":[{},{}],\"events\":{events},\"value\":{}}}", s[0], s[1], list(&values))
            }
            Err(error) => {
                let at = probe.failure.expect("requested failure span");
                format!("{{\"span\":[{},{}],\"events\":{events},\"error\":{},\"error_span\":[{},{}]}}",
                    s[0], s[1], quote(&error.0), at[0], at[1])
            }
        }
    }
}
fn options(mode: usize) -> ParseOptions {
    let mut options = ParseOptions::default();
    options.memo = mode >= 3;
    match mode % 3 {
        1 => options.diagnostics = true,
        2 => { options.diagnostics = false; options.occurrences = false; }
        _ => {}
    }
    options
}
const MODES: [&str; 6] = ["memo=off,diagnostics=auto", "memo=off,diagnostics=detailed", "memo=off,diagnostics=none",
    "memo=on,diagnostics=auto", "memo=on,diagnostics=detailed", "memo=on,diagnostics=none"];
fn main() {
    for input in std::env::args().skip(1) {
        for (mode, label) in MODES.iter().enumerate() {
            let parsed = parse_with_options(&input, options(mode));
            if !parsed.ok {
                println!("{{\"mode\":{},\"rejected\":{}}}", quote(label), parsed.consumed_cp);
                continue;
            }
            let ast = parsed.ast.unwrap();
            let first = [Probe::observe(&ast, |p| p.eval(&ast)), Probe::observe(select(&ast), |p| p.eval(select(&ast)))];
            // 別の入力を解析・写像してから、保持した AST を再評価する。
            let other = parse_with_options("!😀", options(mode));
            assert!(other.ok && other.ast.is_some());
            drop(other);
            let retained = [Probe::observe(&ast, |p| p.eval(&ast)), Probe::observe(select(&ast), |p| p.eval(select(&ast)))];
            println!("{{\"mode\":{},\"consumed\":{},\"default\":{},\"leaf\":{},\"retainedDefault\":{},\"retainedLeaf\":{}}}",
                quote(label), parsed.consumed_cp, first[0], first[1], retained[0], retained[1]);
        }
    }
}
"#;

fn rust_probe(name: &str) -> String {
    let body = match name {
        "LiteralLeaf" => {
            r#"
fn span(ast: &Ast) -> [usize; 2] {
    match ast {
        Ast::g_LiteralLeafAST_2e_Root(n) => n.span,
        Ast::g_LiteralLeafAST_2e_Leaf(n) => n.span,
        other => panic!("{other:?}"),
    }
}
/// Classic の preferred（`Leaf`）: 最後の present な Leaf、無ければ Root。
fn select(ast: &Ast) -> &Ast {
    let Ast::g_LiteralLeafAST_2e_Root(root) = ast else { panic!("root") };
    root.g_value.iter().rev().find_map(|c| c.as_deref()).unwrap_or(ast)
}
impl Probe {
    /// Classic の `convertValue` の観測: auto の literal の値（Text のまま）を受け、`!` は Leaf の範囲で失敗。
    fn literal(&mut self, leaf: &Ast) -> EvalResult {
        let Value::Text(text) = self.eval(leaf)? else { panic!("literal must preserve Text input") };
        let s = span(leaf);
        self.events.push(format!("literal@{}:{}={}", s[0], s[1], text));
        if text == "!" {
            self.failure = Some(s);
            return Err(EvalError("requested failure".into()));
        }
        self.values.push(Some(text));
        Ok(Value::Null)
    }
}
impl Evaluator for Probe {
    fn eval_g_LiteralLeafAST_2e_Root(&mut self, node: &g_LiteralLeafAST_2e_Root) -> EvalResult {
        self.events.push(format!("root@{}:{}", node.span[0], node.span[1]));
        // manual callback は nested の値全体（Vec<Option<Box<Ast>>>）を受ける。
        let value: &Vec<Option<Box<Ast>>> = &node.g_value;
        for child in value {
            match child {
                Some(leaf) => { self.literal(leaf)?; }
                None => { self.events.push("none".into()); self.values.push(None); }
            }
        }
        Ok(Value::Null)
    }
}
fn eval_selected(probe: &mut Probe, ast: &Ast) -> EvalResult {
    match ast {
        Ast::g_LiteralLeafAST_2e_Leaf(_) => probe.literal(ast),
        _ => probe.eval(ast),
    }
}
"#
        }
        _ => {
            r#"
fn span(ast: &Ast) -> [usize; 2] {
    match ast {
        Ast::g_PassthroughLeafAST_2e_Root(n) => n.span,
        Ast::g_PassthroughLeafAST_2e_Leaf(n) => n.span,
        other => panic!("{other:?}"),
    }
}
/// Classic の preferred（`Leaf`）: nested の Leaf。
fn select(ast: &Ast) -> &Ast {
    let Ast::g_PassthroughLeafAST_2e_Root(root) = ast else { panic!("root") };
    &root.g_value
}
impl Evaluator for Probe {
    fn eval_g_PassthroughLeafAST_2e_Leaf(&mut self, node: &g_PassthroughLeafAST_2e_Leaf) -> EvalResult {
        self.events.push(format!("leaf@{}:{}", node.span[0], node.span[1]));
        // manual callback は nested の値全体（Vec<Option<String>>）を受ける。
        let value: &Vec<Option<String>> = &node.g_value;
        for child in value {
            let Some(text) = child else {
                self.events.push("none".into());
                self.values.push(None);
                continue;
            };
            self.events.push(format!("text={text}"));
            if text == "!" {
                self.failure = Some(node.span);
                return Err(EvalError("requested failure".into()));
            }
            self.values.push(Some(text.clone()));
        }
        Ok(Value::Null)
    }
}
fn eval_selected(probe: &mut Probe, ast: &Ast) -> EvalResult { probe.eval(ast) }
"#
        }
    };
    let main = RUST_JSON
        .replace("|p| p.eval(&ast)", "|p| eval_selected(p, &ast)")
        .replace(
            "|p| p.eval(select(&ast))",
            "|p| eval_selected(p, select(&ast))",
        );
    format!("#![allow(non_snake_case)]\nuse ubnfc_generated::{{parse_with_options, ParseOptions, ast::*, evaluator::*}};\n{body}\n{main}")
}

fn java_probe(name: &str) -> String {
    let (ast, body) = match name {
        "LiteralLeaf" => (
            "LiteralLeafAST",
            r#"
    /** Classic の preferred（Leaf）: 最後の present な Leaf、無ければ Root。 */
    static LiteralLeafAST select(LiteralLeafAST ast) {
        var root = (LiteralLeafAST.Root) ast;
        LiteralLeafAST last = ast;
        for (var child : root.value()) if (child.isPresent()) last = child.orElseThrow();
        return last;
    }
    /** Classic の convertValue の観測: auto の literal の値（String のまま）を受け、! は Leaf の範囲で失敗。 */
    void literal(LiteralLeafAST.Leaf leaf) {
        Object raw = eval(leaf);
        if (!(raw instanceof String text)) throw new AssertionError("literal must preserve Text input");
        int[] s = span(leaf);
        events.add("literal@" + s[0] + ":" + s[1] + "=" + text);
        if (text.equals("!")) throw new Failure(s);
        values.add(text);
    }
    @Override protected Object evalRoot(LiteralLeafAST.Root node) {
        int[] s = span(node);
        events.add("root@" + s[0] + ":" + s[1]);
        // manual callback は nested の値全体（List<Optional<Leaf>>）を受ける。
        java.util.List<java.util.Optional<LiteralLeafAST.Leaf>> value = node.value();
        for (var child : value) {
            if (child.isPresent()) literal(child.orElseThrow());
            else { events.add("none"); values.add(null); }
        }
        return null;
    }
    void evalSelected(LiteralLeafAST node) {
        if (node instanceof LiteralLeafAST.Leaf leaf) literal(leaf); else eval(node);
    }
"#,
        ),
        _ => (
            "PassthroughLeafAST",
            r#"
    /** Classic の preferred（Leaf）: nested の Leaf。 */
    static PassthroughLeafAST select(PassthroughLeafAST ast) { return ((PassthroughLeafAST.Root) ast).value(); }
    @Override protected Object evalLeaf(PassthroughLeafAST.Leaf node) {
        int[] s = span(node);
        events.add("leaf@" + s[0] + ":" + s[1]);
        // manual callback は nested の値全体（List<Optional<String>>）を受ける。
        java.util.List<java.util.Optional<String>> value = node.value();
        for (var child : value) {
            if (child.isEmpty()) { events.add("none"); values.add(null); continue; }
            String text = child.orElseThrow();
            events.add("text=" + text);
            if (text.equals("!")) throw new Failure(s);
            values.add(text);
        }
        return null;
    }
    void evalSelected(PassthroughLeafAST node) { eval(node); }
"#,
        ),
    };
    let evaluator = format!("{}Evaluator", name);
    let parser = format!("{}Parser", name);
    format!(
        r#"import target.*;
import target.api.*;
import java.util.*;
public final class Probe extends {evaluator}<Object> {{
    static final class Failure extends RuntimeException {{
        final int[] span;
        Failure(int[] span) {{ super("requested failure"); this.span = span; }}
    }}
    final Map<Object, Span> spans;
    final List<String> events = new ArrayList<>();
    final List<String> values = new ArrayList<>();
    Probe(Map<Object, Span> spans) {{ this.spans = spans; }}
    int[] span(Object node) {{ Span s = Objects.requireNonNull(spans.get(node), "span"); return new int[]{{s.start(), s.end()}}; }}
{body}
    static String quote(String text) {{
        var out = new StringBuilder("\"");
        text.codePoints().forEach(c -> {{
            if (c == '"') out.append("\\\""); else if (c == '\\') out.append("\\\\");
            else if (c == '\n') out.append("\\n"); else if (c == '\r') out.append("\\r");
            else if (c < 0x20) out.append(String.format("\\u%04x", c)); else out.appendCodePoint(c);
        }});
        return out.append('"').toString();
    }}
    static String list(List<String> items) {{ return "[" + String.join(",", items) + "]"; }}
    static String observe(Map<Object, Span> spans, {ast} root, {ast} node) {{
        var probe = new Probe(spans);
        int[] s = probe.span(node);
        String head = "{{\"span\":[" + s[0] + "," + s[1] + "],\"events\":";
        try {{
            probe.evalSelected(node);
            var values = probe.values.stream().map(v -> v == null ? "null" : quote(v)).toList();
            return head + list(probe.events.stream().map(Probe::quote).toList()) + ",\"value\":" + list(values) + "}}";
        }} catch (Failure failure) {{
            return head + list(probe.events.stream().map(Probe::quote).toList()) + ",\"error\":" + quote(failure.getMessage())
                + ",\"error_span\":[" + failure.span[0] + "," + failure.span[1] + "]}}";
        }}
    }}
    static final String[] MODES = {{"memo=off,diagnostics=auto", "memo=off,diagnostics=detailed", "memo=off,diagnostics=none",
        "memo=on,diagnostics=auto", "memo=on,diagnostics=detailed", "memo=on,diagnostics=none"}};
    static ParseOptions options(int mode) {{
        ParseOptions options = ParseOptions.DEFAULT.withMemo(mode >= 3);
        return switch (mode % 3) {{
            case 1 -> options.withDiagnostics();
            case 2 -> options.withObservations(false, false);
            default -> options;
        }};
    }}
    public static void main(String[] inputs) {{
        for (String input : inputs) {{
            for (int mode = 0; mode < MODES.length; mode++) {{
                var parsed = {parser}.parse(input, options(mode));
                if (!parsed.ok()) {{
                    System.out.println("{{\"mode\":" + quote(MODES[mode]) + ",\"rejected\":" + parsed.consumedCp() + "}}");
                    continue;
                }}
                {ast} ast = parsed.ast().orElseThrow();
                var spans = parsed.nodeSpans();
                String first = observe(spans, ast, ast), firstLeaf = observe(spans, ast, select(ast));
                // 別の入力を解析・写像してから、保持した AST を再評価する。
                var other = {parser}.parse("!😀", options(mode));
                if (!other.ok() || other.ast().isEmpty()) throw new AssertionError("interference");
                String retained = observe(spans, ast, ast), retainedLeaf = observe(spans, ast, select(ast));
                System.out.println("{{\"mode\":" + quote(MODES[mode]) + ",\"consumed\":" + parsed.consumedCp() + ",\"default\":" + first
                    + ",\"leaf\":" + firstLeaf + ",\"retainedDefault\":" + retained + ",\"retainedLeaf\":" + retainedLeaf + "}}");
            }}
        }}
    }}
}}
"#
    )
}
