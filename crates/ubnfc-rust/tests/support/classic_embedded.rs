//! #183: `@embedded` / `@embedding` の bounded 子文法 provider と言語領域の木を、固定 Classic fixture
//! （`embedded-grammars/`）と比べる。通常の Rust テストと Maven（`UBNFC_CLASSIC_JAVA_CLASSES`）から同じ手順で動く。
//!
//! - `invalid.tsv`: 宣言の拒否（`E-EMBEDDING`、LF と CRLF）。本文は Classic `embedded.rs` の文言。
//! - `cases.tsv`: FormulaInfo → TinyExpression → Java の 3 文法を生成し、1 つの consumer（Rust は module、
//!   Java は別 package）にまとめて、領域（文法・状態・full・body の CP 範囲）を比べる。Classic の probe と同じく
//!   source map・位置の照会・上限・入口の状態も確かめる。Java の実行では Rust と同じ出力を要求する。
//! - CRLF・空の本文・空の入力・補助面文字の本文の行は Classic の表に無いので、独立に書いた期待値で比べる。

use super::adapters::{backend_and_java, crlf, Fixtures};
use super::*;

/// 拒否する文法と、Classic `rust/unlaxer-generator/src/embedded.rs`（pin d3ea73e8）の本文。
const INVALID: [(&str, &str); 9] = [
    (
        "missing-field",
        "embedding fields must be rule/body/language/package/version/grammar/entry",
    ),
    ("duplicate-field", "empty or duplicate embedding field"),
    ("unknown-rule", "unknown embedded rule"),
    (
        "missing-capture",
        "embedding needs one direct body capture in an unrecovered sequence",
    ),
    (
        "optional-capture",
        "embedding body must be a scalar capture",
    ),
    (
        "choice-rule",
        "embedding needs one direct body capture in an unrecovered sequence",
    ),
    ("duplicate-rule", "duplicate embedded rule"),
    ("unknown-profile", "embedding must be enabled once"),
    (
        "recovered-boundary",
        "embedding needs one direct body capture in an unrecovered sequence",
    ),
];

#[test]
fn embedded_invalid_grammars_match_classic() {
    let fixtures = Fixtures::load();
    let table = fixtures.text("embedded-grammars/invalid.tsv");
    let rows: Vec<(&str, &str)> = table
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split_once('\t').unwrap())
        .collect();
    assert_eq!(
        rows.iter().map(|r| r.0).collect::<Vec<_>>(),
        INVALID.iter().map(|r| r.0).collect::<Vec<_>>()
    );
    let mut failures = Vec::new();
    for ((name, source), (_, message)) in rows.iter().zip(INVALID) {
        for (label, text) in [("LF", source.to_string()), ("CRLF", crlf(source))] {
            let observed = match compile(&text) {
                Ok(_) => ("accepted".to_owned(), String::new()),
                Err(error) => (
                    error["diagnostics"][0]["code"].as_str().unwrap().to_owned(),
                    error["diagnostics"][0]["message"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned(),
                ),
            };
            let want = ("E-EMBEDDING".to_owned(), format!("E-EMBEDDING: {message}"));
            if observed != want {
                failures.push(format!(
                    "{name} {label}: Classic {want:?} / ubnfc {observed:?}"
                ));
            }
        }
    }
    // 固定 fixture の 3 文法は受理し、embedding の feature を持つ。
    for name in ["FormulaInfo", "TinyExpression", "Java"] {
        let ir = compile(&fixtures.text(&format!("embedded-grammars/{name}.ubnf")))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        if !ir
            .required_features
            .contains(&ubnfc_front::ir::RequiredFeature::EmbeddedGrammars)
        {
            failures.push(format!("{name}: embeddedGrammars がありません"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// IR の embedding を書き換えると、両 backend の IR 検証が拒否する（生成前検査を迂回させない）。
#[test]
fn tampered_embedding_ir_is_rejected_by_both_backends() {
    let fixtures = Fixtures::load();
    let ir = compile(&fixtures.text("embedded-grammars/TinyExpression.ubnf")).unwrap();
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    let edits: [(&str, fn(&mut BTreeMap<String, ubnfc_front::ir::JsonValue>)); 3] = [
        ("unknown-rule", |f| {
            f.insert(
                "rule".into(),
                ubnfc_front::ir::JsonValue::String("Missing".into()),
            );
        }),
        ("missing-capture", |f| {
            f.insert(
                "body".into(),
                ubnfc_front::ir::JsonValue::String("missing".into()),
            );
        }),
        ("empty-field", |f| {
            f.insert(
                "version".into(),
                ubnfc_front::ir::JsonValue::String(String::new()),
            );
        }),
    ];
    for (case, edit) in edits {
        let mut tampered = ir.clone();
        let unit = tampered
            .grammar_units
            .iter_mut()
            .find(|u| u.id == ir.entry.grammar_id)
            .unwrap();
        let annotation = unit
            .annotations
            .iter_mut()
            .find(|a| a.name == "embedded")
            .unwrap();
        let Some(ubnfc_front::ir::JsonValue::Object(fields)) =
            annotation.arguments.get_mut("value")
        else {
            panic!("embedded の値がありません");
        };
        edit(fields);
        let serialized = to_canonical_json(&tampered);
        let rust_rejected = match ubnfc_front::ir::from_json(&serialized) {
            Ok(loaded) => ubnfc_rust::emit(&loaded, &Default::default()).is_err(),
            Err(_) => true,
        };
        if !rust_rejected {
            failures.push(format!("{case}: Rust の IR 検証が拒否しませんでした"));
        }
        if let Some(classpath) = java.as_deref() {
            let path = scratch.0.join(format!("tampered-{case}"));
            fs::create_dir(&path).unwrap();
            if !matches!(generate(&serialized, &path, Some(classpath)), Err(error) if error["stage"] == "loader")
            {
                failures.push(format!("{case}: Java の IR 検証が拒否しませんでした"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Classic の表に無い行（名前・mode・入力（`\r` `\n` は escape）・期待する領域）。
const EXTRA: [(&str, &str, &str, &str); 5] = [
    (
        "crlf-body",
        "all",
        "😀F{T[\\r\\n]T}F",
        "FormulaInfo:COMPLETE:0:11:0:11,TinyExpression:COMPLETE:1:11:3:9,Java:FAILED:3:9:5:7",
    ),
    (
        "empty-body",
        "all",
        "😀F{T[]T}F",
        "FormulaInfo:COMPLETE:0:9:0:9,TinyExpression:COMPLETE:1:9:3:7,Java:FAILED:3:7:5:5",
    ),
    (
        "supplementary-body",
        "all",
        "😀F{T[😀]T}F",
        "FormulaInfo:COMPLETE:0:10:0:10,TinyExpression:COMPLETE:1:10:3:8,Java:FAILED:3:8:5:6",
    ),
    ("empty-host", "all", "", "FormulaInfo:FAILED:0:0:0:0"),
    ("no-children", "all", "😀", "FormulaInfo:COMPLETE:0:1:0:1"),
];

/// Classic の probe が確かめる位置（`complete` の行）。
const POINTS: [(usize, &str); 6] = [
    (2, "FormulaInfo"),
    (4, "TinyExpression"),
    (5, "Java"),
    (36, "TinyExpression"),
    (38, "FormulaInfo"),
    (40, "NONE"),
];

const PROBE_RUST: &str = r#"#![allow(dead_code)]
mod formula;
mod tiny;
mod javasrc;
use formula::embedded::{self as e, Grammar, Language, Snapshot};
use std::collections::HashMap;
use std::fmt::Write;

fn lang(id: &str, grammar: &str, entry: &str) -> Language {
    Language::new(id, "example", "1", grammar, entry)
}
struct Stale;
impl Grammar for Stale {
    fn name(&self) -> &str {
        "FormulaInfo"
    }
    fn parse(&self, _: &str, snapshot: &Snapshot) -> Result<e::Parsed, &'static str> {
        Ok(e::Parsed { snapshot: Snapshot::new("other", snapshot.version, snapshot.text.clone()), state: e::State::Complete, children: vec![] })
    }
}
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let formula_p = formula::embedded::embedded_grammar();
    let tiny_p = e::Foreign::new("TinyExpression", |entry: &str, text: &str| tiny::embedded::embedded_grammar().parse_plain(entry, text));
    let java_p = e::Foreign::new("Java", |entry: &str, text: &str| javasrc::embedded::embedded_grammar().parse_plain(entry, text));
    let root = lang("formula", "FormulaInfo", "Document");
    let mut out = String::new();
    for line in std::fs::read_to_string(path).unwrap().lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let mut providers: HashMap<Language, &dyn Grammar> = HashMap::new();
        providers.insert(root.clone(), &formula_p);
        providers.insert(lang("tiny", "TinyExpression", "Expression"), &tiny_p);
        if f[1] != "missing" {
            providers.insert(lang("java", "Java", "CompilationUnit"), &java_p);
        }
        let host = Snapshot::new("host", 7, f[2].replace("\\r", "\r").replace("\\n", "\n"));
        let result = match e::parse(&host, &root, &providers, 8, 32) {
            Ok(result) => result,
            Err(message) => {
                writeln!(out, "case\t{}\terror:{message}", f[0]).unwrap();
                continue;
            }
        };
        let regions: Vec<String> = result
            .regions
            .iter()
            .map(|r| format!("{}:{}:{}:{}:{}:{}", r.language.grammar, r.state.name(), r.full[0], r.full[1], r.body[0], r.body[1]))
            .collect();
        writeln!(out, "case\t{}\t{}", f[0], regions.join(",")).unwrap();
        writeln!(out, "json\t{}\t{}", f[0], result.canonical_json()).unwrap();
        for r in &result.regions {
            let len = r.source.len();
            let copy = r.source.text == host.slice(r.body).unwrap()
                && r.source.version == host.version
                && r.to_host([0, len]) == Ok(r.body)
                && r.from_host(r.body[0]) == Some(0);
            writeln!(out, "map\t{}\t{}\t{}\t{}", f[0], r.id, r.source.uri, copy).unwrap();
        }
        if f[0] == "complete" {
            for point in 0..=host.len() {
                let at = result.at(point).unwrap().map_or("NONE", |r| r.language.grammar.as_str());
                writeln!(out, "at\t{point}\t{at}").unwrap();
            }
            for (label, depth, regions) in [("depth", 2, 32), ("regions", 8, 2), ("invalid", 0, 32)] {
                let observed = e::parse(&host, &root, &providers, depth, regions).err().unwrap_or("accepted");
                writeln!(out, "budget\t{label}\t{observed}").unwrap();
            }
            let mut mismatch = providers.clone();
            mismatch.insert(lang("tiny", "TinyExpression", "Expression"), &java_p);
            let observed = e::parse(&host, &root, &mismatch, 8, 32).err().unwrap_or("accepted");
            writeln!(out, "error\tidentity\t{observed}").unwrap();
            let observed = e::parse(&host, &lang("formula", "FormulaInfo", ""), &providers, 8, 32).err().unwrap_or("accepted");
            writeln!(out, "error\tempty\t{observed}").unwrap();
            let mut stale = providers.clone();
            stale.insert(root.clone(), &Stale);
            let observed = e::parse(&host, &root, &stale, 8, 32).err().unwrap_or("accepted");
            writeln!(out, "error\tstale\t{observed}").unwrap();
        }
    }
    let java = javasrc::embedded::embedded_grammar();
    for (entry, text) in [("RecoverableUnit", "bad;"), ("Missing", "{}"), ("Block", "{}"), ("CompilationUnit", "package p; import q; class C {}")] {
        let parsed = javasrc::embedded::Grammar::parse(&java, entry, &javasrc::embedded::Snapshot::new("child", 7, text)).unwrap();
        writeln!(out, "entry\t{entry}\t{}", parsed.state.name()).unwrap();
    }
    print!("{out}");
}
"#;

const PROBE_JAVA: &str = r#"import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import probe.formula.api.Embedded;
import probe.formula.api.Span;

public final class Probe {
    private Probe() {}
    static Embedded.Language lang(String id, String grammar, String entry) {
        return new Embedded.Language(id, "example", "1", grammar, entry);
    }
    static String error(Embedded.Snapshot host, Embedded.Language root, Map<Embedded.Language, Embedded.Grammar> providers, int depth, int regions) {
        try {
            Embedded.parse(host, root, providers, depth, regions);
            return "accepted";
        } catch (Embedded.EmbeddingException error) {
            return error.getMessage();
        }
    }
    public static void main(String[] args) throws Exception {
        var formula = probe.formula.FormulaInfoParser.embeddedGrammar();
        var tiny = Embedded.foreign("TinyExpression", (entry, text) -> probe.tiny.TinyExpressionParser.embeddedGrammar().parsePlain(entry, text));
        var javaP = Embedded.foreign("Java", (entry, text) -> probe.javasrc.JavaParser.embeddedGrammar().parsePlain(entry, text));
        var root = lang("formula", "FormulaInfo", "Document");
        var out = new StringBuilder();
        for (String line : Files.readAllLines(Path.of(args[0]), StandardCharsets.UTF_8)) {
            String[] f = line.split("\t", -1);
            var providers = new HashMap<Embedded.Language, Embedded.Grammar>();
            providers.put(root, formula);
            providers.put(lang("tiny", "TinyExpression", "Expression"), tiny);
            if (!f[1].equals("missing")) providers.put(lang("java", "Java", "CompilationUnit"), javaP);
            var host = new Embedded.Snapshot("host", 7, f[2].replace("\\r", "\r").replace("\\n", "\n"));
            Embedded.Output result;
            try {
                result = Embedded.parse(host, root, providers, 8, 32);
            } catch (Embedded.EmbeddingException error) {
                out.append("case\t").append(f[0]).append("\terror:").append(error.getMessage()).append('\n');
                continue;
            }
            var regions = new ArrayList<String>();
            for (var r : result.regions())
                regions.add(r.language().grammar() + ":" + r.state().name() + ":" + r.full().start() + ":" + r.full().end() + ":" + r.body().start() + ":" + r.body().end());
            out.append("case\t").append(f[0]).append('\t').append(String.join(",", regions)).append('\n');
            out.append("json\t").append(f[0]).append('\t').append(result.canonicalJson()).append('\n');
            for (var r : result.regions()) {
                int len = r.source().length();
                boolean copy = r.source().text().equals(host.slice(r.body())) && r.source().version() == host.version()
                    && r.toHost(new Span(0, len)).equals(r.body()) && r.fromHost(r.body().start()).equals(java.util.OptionalInt.of(0));
                out.append("map\t").append(f[0]).append('\t').append(r.id()).append('\t').append(r.source().uri()).append('\t').append(copy).append('\n');
            }
            if (f[0].equals("complete")) {
                for (int point = 0; point <= host.length(); point++)
                    out.append("at\t").append(point).append('\t').append(result.at(point).map(r -> r.language().grammar()).orElse("NONE")).append('\n');
                out.append("budget\tdepth\t").append(error(host, root, providers, 2, 32)).append('\n');
                out.append("budget\tregions\t").append(error(host, root, providers, 8, 2)).append('\n');
                out.append("budget\tinvalid\t").append(error(host, root, providers, 0, 32)).append('\n');
                var mismatch = new HashMap<>(providers);
                mismatch.put(lang("tiny", "TinyExpression", "Expression"), javaP);
                out.append("error\tidentity\t").append(error(host, root, mismatch, 8, 32)).append('\n');
                out.append("error\tempty\t").append(error(host, lang("formula", "FormulaInfo", ""), providers, 8, 32)).append('\n');
                var stale = new HashMap<>(providers);
                stale.put(root, new Embedded.Grammar() {
                    @Override public String name() { return "FormulaInfo"; }
                    @Override public Embedded.Parsed parse(String entry, Embedded.Snapshot snapshot) {
                        return new Embedded.Parsed(new Embedded.Snapshot("other", snapshot.version(), snapshot.text()), Embedded.State.COMPLETE, List.of());
                    }
                });
                out.append("error\tstale\t").append(error(host, root, stale, 8, 32)).append('\n');
            }
        }
        var javaGrammar = probe.javasrc.JavaParser.embeddedGrammar();
        String[][] entries = {{"RecoverableUnit", "bad;"}, {"Missing", "{}"}, {"Block", "{}"}, {"CompilationUnit", "package p; import q; class C {}"}};
        for (String[] entry : entries) {
            var parsed = javaGrammar.parse(entry[0], new probe.javasrc.api.Embedded.Snapshot("child", 7, entry[1]));
            out.append("entry\t").append(entry[0]).append('\t').append(parsed.state().name()).append('\n');
        }
        var stdout = new PrintStream(System.out, true, StandardCharsets.UTF_8);
        stdout.print(out);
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

/// 3 文法を 1 つの consumer にまとめて probe を実行し、出力の行を返す。
fn run_probe(work: &Path, java: Option<&Path>, irs: &[(&str, &GrammarIr)], cases: &Path) -> String {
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
        fs::write(sources.join("Probe.java"), PROBE_JAVA).unwrap();
        let mut files = Vec::new();
        java_files(&sources, &mut files);
        files.sort();
        let classes_out = work.join("classes");
        fs::create_dir(&classes_out).unwrap();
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
                .arg(cases)
                .output()
                .unwrap(),
        );
    }
    for (module, ir) in irs {
        let generated = ubnfc_rust::emit(
            ir,
            &ubnfc_rust::EmitOptions {
                emit_driver: false,
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("{module}: {e:?}"));
        generated.write_to(work.join(module)).unwrap();
    }
    fs::write(work.join("main.rs"), PROBE_RUST).unwrap();
    success(
        Command::new("rustc")
            .args(["--edition=2021", "-Awarnings"])
            .arg(work.join("main.rs"))
            .arg("-o")
            .arg(work.join("probe"))
            .output()
            .unwrap(),
    );
    success(
        Command::new(work.join("probe"))
            .arg(cases)
            .output()
            .unwrap(),
    )
}

#[test]
fn embedded_regions_match_classic() {
    let fixtures = Fixtures::load();
    let irs: Vec<(&str, GrammarIr)> = [
        ("formula", "FormulaInfo"),
        ("tiny", "TinyExpression"),
        ("javasrc", "Java"),
    ]
    .into_iter()
    .map(|(module, name)| {
        let source = fixtures.text(&format!("embedded-grammars/{name}.ubnf"));
        (
            module,
            compile(&source).unwrap_or_else(|e| panic!("{name}: {e}")),
        )
    })
    .collect();
    let irs: Vec<(&str, &GrammarIr)> = irs.iter().map(|(m, ir)| (*m, ir)).collect();
    let table = fixtures.text("embedded-grammars/cases.tsv");
    let rows: Vec<Vec<&str>> = table
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').collect())
        .collect();
    assert_eq!(rows.len(), 5);
    let scratch = Scratch::new().unwrap();
    let mut cases = String::new();
    let mut want: Vec<String> = Vec::new();
    for row in &rows {
        cases.push_str(&format!("{}\t{}\t{}\n", row[0], row[1], row[2]));
        want.push(format!("case\t{}\t{}", row[0], row[3]));
    }
    for (name, mode, input, regions) in EXTRA {
        cases.push_str(&format!("{name}\t{mode}\t{input}\n"));
        want.push(format!("case\t{name}\t{regions}"));
    }
    let cases_path = scratch.0.join("cases.tsv");
    fs::write(&cases_path, &cases).unwrap();
    let (backend, java) = backend_and_java();
    let mut runs = vec![("rust", None)];
    if let Some(classes) = java.as_deref() {
        runs.push(("java", Some(classes)));
    }
    let mut outputs = Vec::new();
    for (label, classes) in runs {
        let work = scratch.0.join(label);
        fs::create_dir(&work).unwrap();
        outputs.push((label, run_probe(&work, classes, &irs, &cases_path)));
    }
    let mut failures = Vec::new();
    let (_, rust) = &outputs[0];
    let lines: Vec<&str> = rust.lines().collect();
    let case_lines: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| l.starts_with("case\t"))
        .collect();
    if case_lines != want.iter().map(String::as_str).collect::<Vec<_>>() {
        failures.push(format!(
            "領域が Classic と異なります\nClassic:\n{}\nubnfc:\n{}",
            want.join("\n"),
            case_lines.join("\n")
        ));
    }
    for line in lines.iter().filter(|l| l.starts_with("map\t")) {
        let fields: Vec<&str> = line.split('\t').collect();
        let id = fields[2];
        let uri = if id == "root" {
            "host".to_owned()
        } else {
            format!("host#embedded/{id}")
        };
        if fields[3] != uri || fields[4] != "true" {
            failures.push(format!("source map: {line}"));
        }
    }
    for (point, grammar) in POINTS {
        let line = format!("at\t{point}\t{grammar}");
        if !lines.contains(&line.as_str()) {
            failures.push(format!("位置の照会: {line} がありません"));
        }
    }
    for line in [
        "budget\tdepth\tembedding budget exceeded",
        "budget\tregions\tembedding budget exceeded",
        "budget\tinvalid\tinvalid embedding budget",
        "error\tidentity\tgrammar identity mismatch",
        "error\tempty\tempty language identity",
        "error\tstale\tstale grammar response",
        "entry\tRecoverableUnit\tPARTIAL",
        "entry\tMissing\tUNSUPPORTED",
        "entry\tBlock\tCOMPLETE",
        "entry\tCompilationUnit\tCOMPLETE",
    ] {
        if !lines.contains(&line) {
            failures.push(format!("{line} がありません"));
        }
    }
    let complete = lines
        .iter()
        .find(|l| l.starts_with("json\tcomplete\t"))
        .unwrap();
    let json: Value = serde_json::from_str(complete.split('\t').nth(2).unwrap()).unwrap();
    if json["version"] != "7"
        || json["regions"][2]["parent"] != "root/0"
        || json["regions"][2]["id"] != "root/0/0"
    {
        failures.push(format!("canonical JSON: {complete}"));
    }
    if let Some((_, java_output)) = outputs.get(1) {
        if java_output != rust {
            failures.push(format!(
                "Java と Rust の出力が異なります\nJava:\n{java_output}\nRust:\n{rust}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{backend}: Classic と異なります\n{}",
        failures.join("\n")
    );
}
