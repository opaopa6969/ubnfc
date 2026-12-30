//! #184: ADAPTER 経由の shared-input 子文法呼出し（`embedded::Registry` / `Embedded.Registry`）を、固定 Classic
//! fixture（`shared-language-calls/`）と比べる。通常の Rust テストと Maven（`UBNFC_CLASSIC_JAVA_CLASSES`）から同じ
//! 手順で動く。
//!
//! - Parent・ChildA・ChildB・Boundary の 4 文法を生成し、1 つの consumer にまとめる（Rust は文法ごとの crate、
//!   Java は別 package）。`@tokenAdapter` の provider は Classic の `probe.rs` / `java/*.java` と同じ働きの host を書く。
//! - `cases.tsv` の 15 入力: 受理・消費した CP・失敗の CP・確定した呼出しの文法と範囲・親の値・子の AST の終わり。
//!   ubnfc は呼出しの metadata を保持しないので、確定した token の出現（`tokens` / `lexical`）の位置で同じ呼出しを
//!   やり直して子の結果を得る（解析は決定的。D 表の #184 の行）。memo と最適化の on/off の両方で同じ結果を要求する。
//! - `controls.tsv`: ubnfc の API で観測できる行（直接の失敗・入力の上限・空の成功・回復・未公開の入口・入れ子の上限・
//!   子の木）を比べる。Classic の ParseContext・CST・保持の会計・照会に固有の行は比べない（D 表の #184 の行）。
//! - `lexical-sessions.tsv`: 子の消費と呼出し側の続き（`!`）の位置。字句の 4 方式は ubnfc では 1 つの経路。
//! - Java の実行では Rust と同じ出力を要求する。

use super::adapters::{backend_and_java, Fixtures};
use super::*;

const GRAMMARS: [(&str, &str); 4] = [
    ("childa", "ChildA"),
    ("childb", "ChildB"),
    ("boundary", "Boundary"),
    ("parent", "Parent"),
];

/// ChildA / ChildB の `shared.state`（Classic `StateToken` と同じく `a` を 1 文字受理する）。
const HOST_CHILD_RUST: &str = r#"
pub fn state_token(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {
    if context.remaining().starts_with('a') {
        api::TokenAdapterResult::Match(1)
    } else {
        api::TokenAdapterResult::Mismatch { offset: 0, expected: "a" }
    }
}
"#;

const HOST_BOUNDARY_RUST: &str = r#"
pub fn language(entry: &str) -> embedded::Language {
    embedded::Language::new("boundary", "example/boundary", "1", "Boundary", entry)
}
/// Classic `boundary_registry`: Boundary の入口だけを登録する。
pub fn registry(entry: &str) -> embedded::Registry {
    embedded::Registry::new([(language(entry), embedded::embedded_grammar().callee())]).unwrap()
}
pub fn recur_call(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {
    registry("Recur").parse(context, &language("Recur"))
}
pub fn call_a(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {
    let a = embedded::Language::new("a", "example/a", "1", "ChildA", "Root");
    embedded::Registry::new([(a.clone(), childa::embedded_grammar().callee())]).unwrap().parse(context, &a)
}
"#;

const HOST_PARENT_RUST: &str = r#"
pub fn language(grammar: &str, version: &str) -> embedded::Language {
    let id = if grammar == "ChildA" { "a" } else { "b" };
    embedded::Language::new(id, &format!("example/{id}"), version, grammar, "Root")
}
/// Classic `registry()`: ChildA・ChildB の Root（版 1）。
pub fn registry() -> &'static embedded::Registry {
    static VALUE: std::sync::OnceLock<embedded::Registry> = std::sync::OnceLock::new();
    VALUE.get_or_init(|| {
        embedded::Registry::new([
            (language("ChildA", "1"), childa::embedded_grammar().callee()),
            (language("ChildB", "1"), childb::embedded_grammar().callee()),
        ])
        .unwrap()
    })
}
pub fn call_a(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {
    registry().parse(context, &language("ChildA", "1"))
}
pub fn call_b(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {
    registry().parse(context, &language("ChildB", "1"))
}
pub fn call_missing(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {
    registry().parse(context, &language("ChildA", "2"))
}
/// Classic `ahead_a`（`call_a` の肯定先読み、消費しない）。
pub fn ahead_a(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {
    let start = context.position();
    match registry().call(context.source(), start, &language("ChildA", "1")) {
        Ok(_) => api::TokenAdapterResult::Match(0),
        Err(failure) => api::TokenAdapterResult::Mismatch { offset: failure.offset - start, expected: "shared language call" },
    }
}
/// Classic `not_a`（`call_a` の否定先読み、消費しない）。
pub fn not_a(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {
    match registry().call(context.source(), context.position(), &language("ChildA", "1")) {
        Ok(_) => api::TokenAdapterResult::Mismatch { offset: 0, expected: "not shared language call" },
        Err(_) => api::TokenAdapterResult::Match(0),
    }
}
"#;

const PROBE_RUST: &str = r#"use std::fs;

fn decode(hex: &str) -> String {
    let bytes = hex.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect();
    String::from_utf8(bytes).unwrap()
}

macro_rules! value {
    ($result:expr) => {
        $result.value_spans.iter().find(|v| v.path == "/fields/value").and_then(|v| v.text.clone()).unwrap_or_else(|| "-".to_owned())
    };
}
macro_rules! root {
    ($result:expr) => {{
        let root = $result.node_spans.iter().find(|n| n.node_id == 0).expect("child AST root");
        (root.node_type.to_owned(), root.span[1], value!($result))
    }};
}

fn describe(source: &str, memo: bool, calls: &[(String, String)]) -> String {
    let options = parent::api::ParseOptions {
        build_ast: true,
        lexical: true,
        occurrences: true,
        value_spans: true,
        memo,
        predict: memo,
        factor: memo,
        scan: memo,
        ll1: memo,
        lexical_cache: memo,
        ..Default::default()
    };
    let result = parent::parse_entry_with_options("Parent", Some("Root"), source, options).unwrap();
    if !result.ok {
        return format!("false\t0\t{}\t-\t0\t0\t-\t0\t-\t-", result.diagnostics.first().map_or(0, |d| d.offset_cp));
    }
    let value = value!(result);
    let mut found = Vec::new();
    for token in &result.tokens {
        let Some((_, grammar)) = calls.iter().find(|(id, _)| id == token.expr_id) else { continue };
        let call = parent::registry().call(source, token.span[0], &parent::language(grammar, "1")).expect("確定した呼出しをやり直せる");
        assert_eq!(call.span, token.span, "呼出しの範囲が token と異なります");
        let (kind, end, child) = match grammar.as_str() {
            "ChildA" => root!(call.result::<childa::api::ParseResult>().unwrap()),
            _ => root!(call.result::<childb::api::ParseResult>().unwrap()),
        };
        found.push(format!("{grammar}\t{}\t{}\t{value}\t{}\t{kind}\t{child}", call.span[0], call.span[1], call.span[0] + end));
    }
    match found.as_slice() {
        [] => format!("true\t{}\t-1\t-\t0\t0\t{value}\t0\t-\t-", result.consumed_cp),
        [one] => format!("true\t{}\t-1\t{one}", result.consumed_cp),
        _ => format!("呼出しが複数あります: {found:?}"),
    }
}

fn show<T>(name: &str, result: Result<T, parent::embedded::Failure>, ok: impl Fn(T) -> String) {
    match result {
        Ok(value) => println!("control\t{name}\t{}", ok(value)),
        Err(failure) => println!("control\t{name}\t{}\t{}", failure.kind.name(), failure.offset),
    }
}
fn bshow(name: &str, result: Result<boundary::embedded::Call, boundary::embedded::Failure>) {
    match result {
        Ok(call) => println!("control\t{name}\tCOMPLETE\t{}", call.span[1]),
        Err(failure) => println!("control\t{name}\t{}\t{}", failure.kind.name(), failure.offset),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let calls: Vec<(String, String)> = fs::read_to_string(&args[2])
        .unwrap()
        .lines()
        .map(|l| {
            let (id, grammar) = l.split_once('\t').unwrap();
            (id.to_owned(), grammar.to_owned())
        })
        .collect();
    for row in fs::read_to_string(&args[1]).unwrap().lines() {
        let f: Vec<&str> = row.split('\t').collect();
        let source = decode(f[1]);
        let (fast, reference) = (describe(&source, true, &calls), describe(&source, false, &calls));
        if fast != reference {
            println!("mode\t{}\t{fast}\t{reference}", f[0]);
        }
        println!("case\t{}\t{fast}", f[0]);
    }
    let registry = parent::registry();
    let a = parent::language("ChildA", "1");
    show("direct-failure", registry.call("😀D:aX;", 3, &a), |c| format!("{:?}", c.span));
    // Classic の 2 列目（呼出し側の ParseContext に残った遠い失敗）は ubnfc に無い。呼出しの失敗は自分の診断だけを持つ。
    println!("control\tlocal-failure\tSYNTAX\t{}", registry.call("😀D:aX;", 3, &a).unwrap_err().offset);
    show("input-limit", registry.call(&format!("ab{}", "x".repeat(1_048_575)), 0, &a), |c| format!("{:?}", c.span));
    show("source-limit", registry.call(&format!("ab{}", "x".repeat(1_048_574)), 0, &a), |c| format!("COMPLETE\t{}", c.span[1]));
    for (name, source, entry) in [("nullable", "x", "Empty"), ("empty-host", "", "Empty"), ("recovered", "bad;", "Recover")] {
        bshow(name, boundary::registry(entry).call(source, 0, &boundary::language(entry)));
    }
    let missing = boundary::embedded::Registry::new([(boundary::language("Missing"), boundary::embedded::embedded_grammar().callee())]);
    println!("control\tmissing-entry\t{}", if missing.is_err() { "REJECTED" } else { "ACCEPTED" });
    for length in [32, 33] {
        let source = format!("{}z", "a".repeat(length));
        bshow(&format!("depth-{length}"), boundary::registry("Recur").call(&source, 0, &boundary::language("Recur")));
    }
    let retained = registry.call("ab", 0, &a).unwrap();
    let (kind, _, child) = root!(retained.result::<childa::api::ParseResult>().unwrap());
    println!("control\tretained-tree\t{kind}\t{child}");
    show("unavailable", registry.call("ab", 0, &parent::language("ChildA", "2")), |c| format!("{:?}", c.span));
    // 登録の拒否（Classic の上限と identity の検査）。
    let callee = || childa::embedded_grammar().callee();
    let reject = |name: &str, registrations: Vec<(parent::embedded::Language, parent::embedded::PlainCallee)>| {
        let message = parent::embedded::Registry::new(registrations).err().unwrap_or("accepted");
        println!("registry\t{name}\t{message}");
    };
    reject("too-many", (0..65).map(|i| (parent::embedded::Language::new(&format!("a{i}"), "example/a", "1", "ChildA", "Root"), callee())).collect());
    reject("limit", (0..64).map(|i| (parent::embedded::Language::new(&format!("a{i}"), "example/a", "1", "ChildA", "Root"), callee())).collect());
    reject("empty", vec![(parent::embedded::Language::new("", "example/a", "1", "ChildA", "Root"), callee())]);
    reject("long", vec![(parent::embedded::Language::new(&"😀".repeat(257), "example/a", "1", "ChildA", "Root"), callee())]);
    reject("grammar", vec![(parent::embedded::Language::new("a", "example/a", "1", "ChildB", "Root"), callee())]);
    for row in fs::read_to_string(&args[3]).unwrap().lines() {
        let f: Vec<&str> = row.split('\t').collect();
        match registry.call(f[1], 0, &a) {
            Ok(call) => {
                let suffix = call.span[1] + usize::from(f[1].chars().nth(call.span[1]) == Some('!'));
                println!("lexical\t{}\t{}\ttrue\t{}\t{suffix}", f[0], f[1], call.span[1]);
            }
            Err(_) => println!("lexical\t{}\t{}\tfalse\t0\t0", f[0], f[1]),
        }
    }
}
"#;

const HOST_JAVA: [(&str, &str); 7] = [
    (
        "CallA",
        r#"package example.shared;
import java.util.Map;
public final class CallA {
    private CallA() {}
    public static final probe.parent.api.Embedded.Language A = new probe.parent.api.Embedded.Language("a", "example/a", "1", "ChildA", "Root");
    public static final probe.parent.api.Embedded.Language B = new probe.parent.api.Embedded.Language("b", "example/b", "1", "ChildB", "Root");
    public static final probe.parent.api.Embedded.Registry REGISTRY = new probe.parent.api.Embedded.Registry(
        Map.of(A, probe.childa.ChildAParser.embeddedGrammar().callee(), B, probe.childb.ChildBParser.embeddedGrammar().callee()));
    public static probe.parent.api.TokenAdapter.Result parse(probe.parent.api.TokenAdapter.Context context) {
        return REGISTRY.parse(context, A);
    }
    public static probe.boundary.api.TokenAdapter.Result parse(probe.boundary.api.TokenAdapter.Context context) {
        var a = new probe.boundary.api.Embedded.Language("a", "example/a", "1", "ChildA", "Root");
        return new probe.boundary.api.Embedded.Registry(Map.of(a, probe.childa.ChildAParser.embeddedGrammar().callee())).parse(context, a);
    }
}
"#,
    ),
    (
        "CallB",
        r#"package example.shared;
public final class CallB {
    private CallB() {}
    public static probe.parent.api.TokenAdapter.Result parse(probe.parent.api.TokenAdapter.Context context) {
        return CallA.REGISTRY.parse(context, CallA.B);
    }
}
"#,
    ),
    (
        "CallMissing",
        r#"package example.shared;
public final class CallMissing {
    private CallMissing() {}
    public static probe.parent.api.TokenAdapter.Result parse(probe.parent.api.TokenAdapter.Context context) {
        return CallA.REGISTRY.parse(context, new probe.parent.api.Embedded.Language("a", "example/a", "2", "ChildA", "Root"));
    }
}
"#,
    ),
    (
        "AheadA",
        r#"package example.shared;
public final class AheadA {
    private AheadA() {}
    public static probe.parent.api.TokenAdapter.Result parse(probe.parent.api.TokenAdapter.Context context) {
        int start = context.position();
        if (CallA.REGISTRY.call(context.source(), start, CallA.A) instanceof probe.parent.api.Embedded.Failure failure)
            return new probe.parent.api.TokenAdapter.Mismatch(failure.offset() - start, "shared language call");
        return new probe.parent.api.TokenAdapter.Match(0);
    }
}
"#,
    ),
    (
        "NotA",
        r#"package example.shared;
public final class NotA {
    private NotA() {}
    public static probe.parent.api.TokenAdapter.Result parse(probe.parent.api.TokenAdapter.Context context) {
        if (CallA.REGISTRY.call(context.source(), context.position(), CallA.A) instanceof probe.parent.api.Embedded.Failure)
            return new probe.parent.api.TokenAdapter.Match(0);
        return new probe.parent.api.TokenAdapter.Mismatch(0, "not shared language call");
    }
}
"#,
    ),
    (
        "RecurCall",
        r#"package example.shared;
import java.util.Map;
public final class RecurCall {
    private RecurCall() {}
    public static probe.boundary.api.Embedded.Language language(String entry) {
        return new probe.boundary.api.Embedded.Language("boundary", "example/boundary", "1", "Boundary", entry);
    }
    public static probe.boundary.api.Embedded.Registry registry(String entry) {
        return new probe.boundary.api.Embedded.Registry(Map.of(language(entry), probe.boundary.BoundaryParser.embeddedGrammar().callee()));
    }
    public static probe.boundary.api.TokenAdapter.Result parse(probe.boundary.api.TokenAdapter.Context context) {
        return registry("Recur").parse(context, language("Recur"));
    }
}
"#,
    ),
    (
        "StateToken",
        r#"package example.shared;
public final class StateToken {
    private StateToken() {}
    public static probe.childa.api.TokenAdapter.Result parse(probe.childa.api.TokenAdapter.Context context) {
        return context.remaining().startsWith("a") ? new probe.childa.api.TokenAdapter.Match(1) : new probe.childa.api.TokenAdapter.Mismatch(0, "a");
    }
    public static probe.childb.api.TokenAdapter.Result parse(probe.childb.api.TokenAdapter.Context context) {
        return context.remaining().startsWith("a") ? new probe.childb.api.TokenAdapter.Match(1) : new probe.childb.api.TokenAdapter.Mismatch(0, "a");
    }
}
"#,
    ),
];

const PROBE_JAVA: &str = r#"import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import example.shared.CallA;
import example.shared.RecurCall;
import probe.parent.api.Embedded;
import probe.parent.api.ParseOptions;

public final class Probe {
    private Probe() {}
    static final StringBuilder OUT = new StringBuilder();

    static String decode(String hex) {
        byte[] bytes = new byte[hex.length() / 2];
        for (int i = 0; i < bytes.length; i++) bytes[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
        return new String(bytes, StandardCharsets.UTF_8);
    }
    static String value(List<?> spans) {
        for (Object o : spans) {
            String text = o.toString();
            // ValueSpan[path=/fields/value, span=..., text=...] は package ごとに型が違うので record の accessor を反射で読む。
            try {
                var path = (String) o.getClass().getMethod("path").invoke(o);
                if (path.equals("/fields/value")) {
                    var value = (String) o.getClass().getMethod("text").invoke(o);
                    return value == null ? "-" : value;
                }
            } catch (ReflectiveOperationException e) {
                throw new IllegalStateException(text, e);
            }
        }
        return "-";
    }
    static String child(String grammar, Embedded.Call call) throws Exception {
        if (grammar.equals("ChildA")) {
            var r = (probe.childa.api.ParseResult<?>) call.result();
            return childRoot(r.ast().orElseThrow(), r.nodeSpans(), r.valueSpans());
        }
        var r = (probe.childb.api.ParseResult<?>) call.result();
        return childRoot(r.ast().orElseThrow(), r.nodeSpans(), r.valueSpans());
    }
    static String childRoot(Object ast, Map<Object, ?> spans, List<?> values) throws Exception {
        Object span = spans.get(ast);
        int end = (Integer) span.getClass().getMethod("end").invoke(span);
        return ast.getClass().getSimpleName() + "\t" + end + "\t" + value(values);
    }
    static String describe(String source, boolean memo, List<String[]> calls) throws Exception {
        var options = new ParseOptions(true, true, true, memo, Map.of(), ParseOptions.DEFAULT_MAX_DEPTH, true, true, false, true);
        var result = probe.parent.ParentParser.parseEntry("Parent", "Root", source, options);
        if (!result.ok()) return "false\t0\t" + result.diagnostics().offset() + "\t-\t0\t0\t-\t0\t-\t-";
        String value = value(result.valueSpans());
        var found = new ArrayList<String>();
        for (var token : result.lexical()) {
            if (token.token() == null) continue;
            String grammar = null;
            for (var c : calls) if (c[0].equals(token.exprId())) grammar = c[1];
            if (grammar == null) continue;
            var language = grammar.equals("ChildA") ? CallA.A : CallA.B;
            var call = (Embedded.Call) CallA.REGISTRY.call(source, token.span().start(), language);
            if (!call.span().equals(token.span())) throw new AssertionError("呼出しの範囲が token と異なります");
            String[] c = child(grammar, call).split("\t", -1);
            found.add(grammar + "\t" + call.span().start() + "\t" + call.span().end() + "\t" + value + "\t"
                + (call.span().start() + Integer.parseInt(c[1])) + "\t" + c[0] + "\t" + c[2]);
        }
        if (found.isEmpty()) return "true\t" + result.consumedCp() + "\t-1\t-\t0\t0\t" + value + "\t0\t-\t-";
        if (found.size() == 1) return "true\t" + result.consumedCp() + "\t-1\t" + found.get(0);
        return "呼出しが複数あります: " + found;
    }
    static void show(String name, Embedded.CallResult result, String ok) {
        if (result instanceof Embedded.Failure f) OUT.append("control\t").append(name).append('\t').append(f.kind()).append('\t').append(f.offset()).append('\n');
        else OUT.append("control\t").append(name).append('\t').append(ok).append('\n');
    }
    static void bshow(String name, probe.boundary.api.Embedded.CallResult result) {
        if (result instanceof probe.boundary.api.Embedded.Failure f) OUT.append("control\t").append(name).append('\t').append(f.kind()).append('\t').append(f.offset()).append('\n');
        else OUT.append("control\t").append(name).append("\tCOMPLETE\t").append(((probe.boundary.api.Embedded.Call) result).span().end()).append('\n');
    }
    static void reject(String name, Map<Embedded.Language, List<?>> registrations) {
        String message;
        try {
            new Embedded.Registry(registrations);
            message = "accepted";
        } catch (Embedded.EmbeddingException e) {
            message = e.getMessage();
        }
        OUT.append("registry\t").append(name).append('\t').append(message).append('\n');
    }
    public static void main(String[] args) throws Exception {
        var calls = new ArrayList<String[]>();
        for (String line : Files.readAllLines(Path.of(args[1]), StandardCharsets.UTF_8)) calls.add(line.split("\t", -1));
        for (String line : Files.readAllLines(Path.of(args[0]), StandardCharsets.UTF_8)) {
            String[] f = line.split("\t", -1);
            String source = decode(f[1]);
            String fast = describe(source, true, calls), reference = describe(source, false, calls);
            if (!fast.equals(reference)) OUT.append("mode\t").append(f[0]).append('\t').append(fast).append('\t').append(reference).append('\n');
            OUT.append("case\t").append(f[0]).append('\t').append(fast).append('\n');
        }
        var registry = CallA.REGISTRY;
        var a = CallA.A;
        show("direct-failure", registry.call("😀D:aX;", 3, a), "");
        var local = registry.call("😀D:aX;", 3, a);
        OUT.append("control\tlocal-failure\tSYNTAX\t").append(((Embedded.Failure) local).offset()).append('\n');
        show("input-limit", registry.call("ab" + "x".repeat(1_048_575), 0, a), "");
        var limit = registry.call("ab" + "x".repeat(1_048_574), 0, a);
        show("source-limit", limit, limit instanceof Embedded.Call c ? "COMPLETE\t" + c.span().end() : "");
        String[][] boundary = {{"nullable", "x", "Empty"}, {"empty-host", "", "Empty"}, {"recovered", "bad;", "Recover"}};
        for (String[] b : boundary) bshow(b[0], RecurCall.registry(b[2]).call(b[1], 0, RecurCall.language(b[2])));
        String missing;
        try {
            RecurCall.registry("Missing");
            missing = "ACCEPTED";
        } catch (probe.boundary.api.Embedded.EmbeddingException e) {
            missing = "REJECTED";
        }
        OUT.append("control\tmissing-entry\t").append(missing).append('\n');
        for (int length : new int[] {32, 33})
            bshow("depth-" + length, RecurCall.registry("Recur").call("a".repeat(length) + "z", 0, RecurCall.language("Recur")));
        var retained = (Embedded.Call) registry.call("ab", 0, a);
        String[] tree = child("ChildA", retained).split("\t", -1);
        OUT.append("control\tretained-tree\t").append(tree[0]).append('\t').append(tree[2]).append('\n');
        show("unavailable", registry.call("ab", 0, new Embedded.Language("a", "example/a", "2", "ChildA", "Root")), "");
        var callee = probe.childa.ChildAParser.embeddedGrammar().callee();
        var many = new java.util.LinkedHashMap<Embedded.Language, List<?>>();
        for (int i = 0; i < 65; i++) many.put(new Embedded.Language("a" + i, "example/a", "1", "ChildA", "Root"), callee);
        reject("too-many", many);
        many.remove(new Embedded.Language("a64", "example/a", "1", "ChildA", "Root"));
        reject("limit", many);
        reject("empty", Map.of(new Embedded.Language("", "example/a", "1", "ChildA", "Root"), callee));
        reject("long", Map.of(new Embedded.Language("😀".repeat(257), "example/a", "1", "ChildA", "Root"), callee));
        reject("grammar", Map.of(new Embedded.Language("a", "example/a", "1", "ChildB", "Root"), callee));
        for (String line : Files.readAllLines(Path.of(args[2]), StandardCharsets.UTF_8)) {
            String[] f = line.split("\t", -1);
            if (registry.call(f[1], 0, a) instanceof Embedded.Call call) {
                int end = call.span().end();
                int suffix = end + (end < f[1].codePointCount(0, f[1].length()) && f[1].codePointAt(f[1].offsetByCodePoints(0, end)) == '!' ? 1 : 0);
                OUT.append("lexical\t").append(f[0]).append('\t').append(f[1]).append("\ttrue\t").append(end).append('\t').append(suffix).append('\n');
            } else {
                OUT.append("lexical\t").append(f[0]).append('\t').append(f[1]).append("\tfalse\t0\t0\n");
            }
        }
        var stdout = new PrintStream(System.out, true, StandardCharsets.UTF_8);
        stdout.print(OUT);
        stdout.flush();
    }
}
"#;

fn success(output: std::process::Output) -> String {
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn java_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            java_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "java") {
            out.push(path);
        }
    }
}

/// 4 文法を 1 つの consumer にまとめて probe を実行し、出力の行を返す。
fn run_probe(
    work: &Path,
    java: Option<&Path>,
    irs: &[(&str, GrammarIr)],
    inputs: [&Path; 3],
) -> String {
    if let Some(classes) = java {
        let sources = work.join("java");
        for (module, ir) in irs {
            let ir_path = work.join(format!("{module}.ir.json"));
            fs::write(&ir_path, to_canonical_json(ir)).unwrap();
            success(
                Command::new("java")
                    .arg("-cp")
                    .arg(classes)
                    .args(["org.unlaxer.ubnfc.java.Main", "--ir"])
                    .arg(&ir_path)
                    .arg("--out")
                    .arg(&sources)
                    .args(["--package", &format!("probe.{module}"), "--no-emit-driver"])
                    .output()
                    .unwrap(),
            );
        }
        let host = sources.join("example/shared");
        fs::create_dir_all(&host).unwrap();
        for (name, source) in HOST_JAVA {
            fs::write(host.join(format!("{name}.java")), source).unwrap();
        }
        fs::write(sources.join("Probe.java"), PROBE_JAVA).unwrap();
        let mut files = Vec::new();
        java_files(&sources, &mut files);
        files.sort();
        let classes_out = work.join("classes");
        fs::create_dir(&classes_out).unwrap();
        // 生成物の最低 Java は 17（D-081）。custom ADAPTER の生成 Java も 17 で通る（#287）。
        success(
            Command::new("javac")
                .args([
                    "--release",
                    "17",
                    "-Xlint:all",
                    "-Werror",
                    "-encoding",
                    "UTF-8",
                    "-d",
                ])
                .arg(&classes_out)
                .args(files)
                .output()
                .unwrap(),
        );
        return success(
            Command::new("java")
                .arg("-cp")
                .arg(&classes_out)
                .arg("Probe")
                .args(inputs)
                .output()
                .unwrap(),
        );
    }
    // 生成 crate ごとに `crate::state_token` などの provider の path が自分の root を指すので、文法ごとに rlib にする。
    for (module, ir) in irs {
        let generated = ubnfc_rust::emit(
            ir,
            &ubnfc_rust::EmitOptions {
                emit_driver: false,
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("{module}: {e:?}"));
        let dir = work.join(module);
        generated.write_to(&dir).unwrap();
        let host = match *module {
            "childa" | "childb" => HOST_CHILD_RUST,
            "boundary" => HOST_BOUNDARY_RUST,
            _ => HOST_PARENT_RUST,
        };
        let mut root = fs::read_to_string(dir.join("mod.rs")).unwrap();
        root.push_str(host);
        fs::write(dir.join("mod.rs"), root).unwrap();
    }
    let rlib = |name: &str| work.join(format!("lib{name}.rlib"));
    for (module, externs) in [
        ("childa", &[][..]),
        ("childb", &[]),
        ("boundary", &["childa"]),
        ("parent", &["childa", "childb"]),
    ] {
        let mut command = Command::new("rustc");
        command.args([
            "--edition=2021",
            "-Awarnings",
            "--crate-type",
            "rlib",
            "--crate-name",
            module,
            "-L",
        ]);
        command.arg(format!("dependency={}", work.display()));
        for name in externs {
            command
                .arg("--extern")
                .arg(format!("{name}={}", rlib(name).display()));
        }
        success(
            command
                .arg(work.join(module).join("mod.rs"))
                .arg("-o")
                .arg(rlib(module))
                .output()
                .unwrap(),
        );
    }
    fs::write(work.join("main.rs"), PROBE_RUST).unwrap();
    let mut command = Command::new("rustc");
    command
        .args(["--edition=2021", "-Awarnings", "-L"])
        .arg(format!("dependency={}", work.display()));
    for name in ["childa", "childb", "boundary", "parent"] {
        command
            .arg("--extern")
            .arg(format!("{name}={}", rlib(name).display()));
    }
    success(
        command
            .arg(work.join("main.rs"))
            .arg("-o")
            .arg(work.join("probe"))
            .output()
            .unwrap(),
    );
    success(
        Command::new(work.join("probe"))
            .args(inputs)
            .output()
            .unwrap(),
    )
}

/// Classic `controls.tsv` のうち ubnfc の API で観測できる行と、比べる列の数。
const CONTROLS: [(&str, usize); 10] = [
    ("direct-failure", 3),
    // 2 列目（呼出し側の ParseContext に残った遠い失敗 6）は Classic の ParseContext に固有。
    ("local-failure", 2),
    ("input-limit", 3),
    ("nullable", 3),
    ("empty-host", 3),
    ("recovered", 3),
    ("missing-entry", 2),
    ("depth-32", 3),
    ("depth-33", 3),
    ("retained-tree", 3),
];

/// Classic の表に無い、ubnfc で足した期待値（Classic の文書の上限と検査）。
const EXTRA: [&str; 7] = [
    "control\tsource-limit\tCOMPLETE\t2",
    "control\tunavailable\tUNAVAILABLE\t0",
    "registry\ttoo-many\ttoo many shared language registrations",
    "registry\tlimit\taccepted",
    "registry\tempty\tinvalid language identity",
    "registry\tlong\tinvalid language identity",
    "registry\tgrammar\tgrammar identity mismatch",
];

#[test]
fn shared_language_calls_match_classic() {
    let fixtures = Fixtures::load();
    let irs: Vec<(&str, GrammarIr)> = GRAMMARS
        .into_iter()
        .map(|(module, name)| {
            let source = fixtures.text(&format!("shared-language-calls/{name}.ubnf"));
            (
                module,
                compile(&source).unwrap_or_else(|e| panic!("{name}: {e}")),
            )
        })
        .collect();
    let parent = &irs[3].1;
    let token = |id: &str| {
        parent
            .semantics
            .symbols
            .iter()
            .find(|s| s.name == id)
            .unwrap()
            .id
            .clone()
    };
    let (a, b) = (token("A"), token("B"));
    let mut calls = String::new();
    for expr in &parent.semantics.expressions {
        if let ubnfc_front::ir::ExprNode::TokenRef { symbol_id } = &expr.node {
            let grammar = if *symbol_id == a {
                "ChildA"
            } else if *symbol_id == b {
                "ChildB"
            } else {
                continue;
            };
            calls.push_str(&format!("{}\t{grammar}\n", expr.id.0));
        }
    }
    let cases = fixtures.text("shared-language-calls/cases.tsv");
    let rows: Vec<Vec<&str>> = cases.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(rows.len(), 15, "Classic の 15 入力");
    let mut want: Vec<String> = Vec::new();
    for row in &rows {
        let (kind, child) = match row[5] {
            "ChildA" => ("AValue", "a"),
            "ChildB" => ("BValue", "a"),
            _ => ("-", "-"),
        };
        want.push(format!(
            "case\t{}\t{}\t{kind}\t{child}",
            row[0],
            row[2..].join("\t")
        ));
    }
    let controls = fixtures.text("shared-language-calls/controls.tsv");
    assert_eq!(controls.lines().count(), 19, "Classic の 19 制御");
    for (name, columns) in CONTROLS {
        let row: Vec<&str> = controls
            .lines()
            .find(|l| l.split('\t').next() == Some(name))
            .unwrap()
            .split('\t')
            .collect();
        let mut fields = row[..columns].to_vec();
        if name == "local-failure" {
            fields.insert(1, "SYNTAX");
        }
        want.push(format!("control\t{}", fields.join("\t")));
    }
    let lexical = fixtures.text("shared-language-calls/lexical-sessions.tsv");
    for row in lexical.lines() {
        let f: Vec<&str> = row.split('\t').collect();
        want.push(format!("lexical\t{}", f[..5].join("\t")));
    }
    want.extend(EXTRA.iter().map(|l| (*l).to_owned()));
    let scratch = Scratch::new().unwrap();
    let paths = [
        scratch.0.join("cases.tsv"),
        scratch.0.join("calls.tsv"),
        scratch.0.join("lexical.tsv"),
    ];
    fs::write(&paths[0], &cases).unwrap();
    fs::write(&paths[1], &calls).unwrap();
    fs::write(&paths[2], &lexical).unwrap();
    let (backend, java) = backend_and_java();
    let mut runs = vec![("rust", None)];
    if let Some(classes) = java.as_deref() {
        runs.push(("java", Some(classes)));
    }
    let mut failures = Vec::new();
    let mut outputs = Vec::new();
    for (label, classes) in runs {
        let work = scratch.0.join(label);
        fs::create_dir(&work).unwrap();
        let output = run_probe(&work, classes, &irs, [&paths[0], &paths[1], &paths[2]]);
        let lines: Vec<&str> = output.lines().collect();
        for line in &want {
            if !lines.contains(&line.as_str()) {
                failures.push(format!("{label}: {line} がありません"));
            }
        }
        for line in lines.iter().filter(|l| l.starts_with("mode\t")) {
            failures.push(format!(
                "{label}: memo・最適化の on/off で結果が異なります: {line}"
            ));
        }
        outputs.push(output);
    }
    if outputs.len() == 2 && outputs[0] != outputs[1] {
        failures.push(format!(
            "Java と Rust の出力が異なります\nRust:\n{}\nJava:\n{}",
            outputs[0], outputs[1]
        ));
    }
    assert!(
        failures.is_empty(),
        "{backend}: Classic と異なります\n{}\n出力:\n{}",
        failures.join("\n"),
        outputs[0]
    );
}
