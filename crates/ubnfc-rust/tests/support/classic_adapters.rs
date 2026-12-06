//! #163: 版付き ADAPTER・tokenContract・feature の固定 Classic fixture を、通常の Rust テストと
//! Maven（`UBNFC_CLASSIC_JAVA_CLASSES`）から同じ手順で比べる。
//!
//! - 登録・参照の診断（`token-adapters/cases.tsv`・`diagnostics.json`・`generate-order.json`）と
//!   feature の診断（`feature-diagnostics/cases.json`）は front の結果を LF と CRLF で比べる。
//! - custom adapter（`runtime.json`）と組込み adapter（`tiny-string-token`・`tiny-code-fence`）は
//!   生成 consumer を compile して、受理・両カーソル・AST の全 field と CP span を各モードで比べる。
//!   custom の provider は Classic の独立実装と同じく「😀 → x」の順に読む。

use super::*;

/// 意図して残す差（D 番号）と後続 issue で扱う差。Classic の結果 → ubnfc の結果。
const FRONT_DIFFERENCES: [(&str, &str, &str); 5] = [
    (
        "custom-memo.ubnf",
        "E-MEMO-SAFE-TOKEN-KIND",
        "D-131: custom adapter の @memoSafeToken は Classic と同じく拒否する。ubnfc の code は既存の memoSafeToken 検査",
    ),
    (
        "adapter-name-collision.ubnf",
        "-",
        "D-131: ubnfc は token ごとに Java class を生成しないので、生成 class 名の衝突（P-STRUCTURE）が起きない",
    ),
    (
        "adapter-short-name-collision.ubnf",
        "-",
        "D-131: 同上（adapter wrapper が別 token の短名 class を隠す問題が無い）",
    ),
    (
        "adapter-short-name-reversed.ubnf",
        "-",
        "D-131: 同上",
    ),
    (
        "bindings.ubnf",
        "E-TOKEN-ADAPTER-UNSUPPORTED",
        "#164: context の bindings（parseBindingsV1）は #164 で実装する",
    ),
];

struct Fixtures {
    root: PathBuf,
    commit: String,
    files: serde_json::Map<String, Value>,
}

impl Fixtures {
    fn load() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
        let manifest: Value =
            serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
        Fixtures {
            commit: manifest["commit"].as_str().unwrap().to_owned(),
            files: manifest["tokenAdapters"].as_object().unwrap().clone(),
            root,
        }
    }
    fn bytes(&self, name: &str) -> Vec<u8> {
        let source = self
            .files
            .get(name)
            .unwrap_or_else(|| panic!("manifest の tokenAdapters に {name} がありません"));
        verify_source(&self.root, &self.commit, name, source)
    }
    fn text(&self, name: &str) -> String {
        String::from_utf8(self.bytes(name)).unwrap()
    }
    fn json(&self, name: &str) -> Value {
        serde_json::from_slice(&self.bytes(name)).unwrap()
    }
}

fn crlf(source: &str) -> String {
    source.replace("\r\n", "\n").replace('\n', "\r\n")
}

fn diagnostics(result: &Result<GrammarIr, Value>) -> Vec<Value> {
    match result {
        Ok(_) => vec![],
        Err(error) => error["diagnostics"].as_array().unwrap().clone(),
    }
}

/// 0 始まりの行の、行末（CR/LF を除く）までの CP 範囲。
fn line_span(source: &str, line: usize) -> [usize; 2] {
    let mut start = 0;
    for (index, text) in source.split('\n').enumerate() {
        let body = text.strip_suffix('\r').unwrap_or(text);
        if index == line {
            let start_cp = source[..start].chars().count();
            return [start_cp, start_cp + body.chars().count()];
        }
        start += text.len() + 1;
    }
    panic!("{line} 行目がありません");
}

#[test]
fn token_adapter_registrations_and_references_match_classic() {
    let fixtures = Fixtures::load();
    let table = fixtures.text("token-adapters/cases.tsv");
    let mut failures = Vec::new();
    let mut checked = 0;
    let mut used_differences = BTreeSet::new();
    for line in table.lines().filter(|line| !line.is_empty()) {
        let [file, structure, codes] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("cases.tsv: {line}");
        };
        let source = fixtures.text(&format!("token-adapters/{file}"));
        let classic = if codes == "-" { vec![] } else { codes.split(',').collect() };
        let difference = FRONT_DIFFERENCES.iter().find(|(name, ..)| *name == file);
        for (ending, text) in [("LF", source.clone()), ("CRLF", crlf(&source))] {
            checked += 1;
            let result = compile(&text);
            let observed = diagnostics(&result);
            let codes: Vec<&str> = observed.iter().map(|d| d["code"].as_str().unwrap()).collect();
            let expected: Vec<&str> = match difference {
                Some((_, ubnfc, _)) => {
                    used_differences.insert(file);
                    if *ubnfc == "-" { vec![] } else { vec![*ubnfc] }
                }
                None => classic.clone(),
            };
            if codes != expected {
                failures.push(format!(
                    "{file} {ending}: Classic {structure} {classic:?}、期待 {expected:?}、ubnfc {codes:?}"
                ));
                continue;
            }
            // 登録の診断は setting 全体、参照の診断は token 宣言全体を指す。
            for d in observed.iter().filter(|d| d["code"].as_str().unwrap().starts_with("P-ADAPTER-")) {
                let [start, end] = [0, 1].map(|i| d["span"][i].as_u64().unwrap() as usize);
                let spanned: String = text.chars().skip(start).take(end - start).collect();
                if !(spanned.starts_with("@tokenAdapter") || spanned.starts_with("token ")) {
                    failures.push(format!("{file} {ending}: 診断の範囲 {spanned:?}"));
                }
            }
            if structure == "passed" && difference.is_none() && result.is_err() {
                failures.push(format!("{file} {ending}: Classic は受理"));
            }
        }
    }
    assert_eq!(checked, 52, "cases.tsv の 26 文法を LF と CRLF で");
    assert_eq!(
        used_differences.len(),
        FRONT_DIFFERENCES.len(),
        "使われない差の記録があります"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn token_adapter_and_contract_diagnostics_match_classic_order() {
    let fixtures = Fixtures::load();
    let mut failures = Vec::new();
    let corpus = fixtures.json("token-adapters/diagnostics.json");
    assert_eq!(corpus.as_array().unwrap().len(), 46);
    for case in corpus.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let source = case["source"].as_str().unwrap();
        for (ending, text) in [("LF", source.to_owned()), ("CRLF", crlf(source))] {
            let expected: Vec<Value> = case["adapters"]
                .as_array()
                .unwrap()
                .iter()
                .chain(case["contracts"].as_array().unwrap())
                .map(|d| {
                    json!({
                        "code": d["code"], "message": d["subject"],
                        "span": line_span(&text, d["line"].as_u64().unwrap() as usize),
                    })
                })
                .collect();
            let result = compile(&text);
            let observed: Vec<Value> = diagnostics(&result)
                .into_iter()
                .filter(|d| {
                    let code = d["code"].as_str().unwrap();
                    code.starts_with("P-ADAPTER-") || code.starts_with("P-TOKEN-CONTRACT-")
                })
                .collect();
            if observed != expected {
                failures.push(format!(
                    "{name} {ending}:\n  Classic {}\n  ubnfc   {}",
                    json!(expected),
                    json!(diagnostics(&result))
                ));
            } else if expected.is_empty() && result.is_err() {
                failures.push(format!("{name} {ending}: Classic は受理、ubnfc {}", json!(diagnostics(&result))));
            }
        }
    }
    // 生成時の先頭のエラー。ADAPTER 参照は mapping・未定義参照・設定より先に報告する。
    let order = fixtures.json("token-adapters/generate-order.json");
    assert_eq!(order.as_array().unwrap().len(), 5);
    for case in order.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let source = case["source"].as_str().unwrap();
        for (ending, text) in [("LF", source.to_owned()), ("CRLF", crlf(source))] {
            let first = diagnostics(&compile(&text))
                .first()
                .map(|d| format!("{}: {}", d["code"].as_str().unwrap(), d["message"].as_str().unwrap()));
            if first.as_deref() != case["first"].as_str() {
                failures.push(format!("generate-order/{name} {ending}: Classic {} ubnfc {first:?}", case["first"]));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn feature_diagnostics_match_classic() {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json("feature-diagnostics/cases.json");
    assert_eq!(corpus.as_array().unwrap().len(), 31);
    let mut failures = Vec::new();
    for case in corpus.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let source = case["source"].as_str().unwrap();
        for (ending, text) in [("LF", source.to_owned()), ("CRLF", crlf(source))] {
            let observed = diagnostics(&compile(&text));
            let features: Vec<String> = observed
                .iter()
                .filter(|d| d["code"].as_str().unwrap().starts_with("E-FEATURE-"))
                .map(|d| format!("{}: {}", d["code"].as_str().unwrap(), d["message"].as_str().unwrap()))
                .collect();
            if json!(features) != case["features"] {
                failures.push(format!("{name} {ending}: features Classic {} ubnfc {features:?}", case["features"]));
            }
            // 先頭のエラーは adapter・contract・feature の系統だけ比べる。宣言的 token の
            // E-LEXICAL は ubnfc の既存の検査（D-063 など）で code と本文が別の対象。
            let classic_first = case["first"].as_str();
            let ours = observed
                .first()
                .map(|d| format!("{}: {}", d["code"].as_str().unwrap(), d["message"].as_str().unwrap()));
            match classic_first {
                None => {
                    if !observed.is_empty() {
                        failures.push(format!("{name} {ending}: Classic は受理、ubnfc {ours:?}"));
                    }
                }
                Some(first) if !first.starts_with("E-LEXICAL") => {
                    if ours.as_deref() != Some(first) {
                        failures.push(format!("{name} {ending}: first Classic {first} ubnfc {ours:?}"));
                    }
                }
                Some(_) => {}
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// custom adapter の provider。Classic の `TokenAdapterConformanceTest` の独立実装と同じく、
/// `😀` → `x` の順に読み、途中で失敗したら読んだ位置を失敗位置として返す。
fn rust_provider(function: &str) -> String {
    format!(
        r#"
pub fn {function}(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {{
    let rest = context.remaining();
    if !rest.starts_with('😀') {{
        return api::TokenAdapterResult::Mismatch {{ offset: 0, expected: "😀" }};
    }}
    if !rest['😀'.len_utf8()..].starts_with('x') {{
        return api::TokenAdapterResult::Mismatch {{ offset: 1, expected: "x" }};
    }}
    api::TokenAdapterResult::Match(2)
}}
"#
    )
}

fn java_provider(class: &str) -> (String, String) {
    let (package, name) = class.rsplit_once('.').unwrap();
    let source = format!(
        r#"package {package};

import target.api.TokenAdapter;

public final class {name} {{
    private {name}() {{}}
    public static TokenAdapter.Result parse(TokenAdapter.Context context) {{
        String rest = context.remaining();
        if (!rest.startsWith("😀")) return new TokenAdapter.Mismatch(0, "😀");
        if (!rest.startsWith("😀x")) return new TokenAdapter.Mismatch(1, "x");
        return new TokenAdapter.Match(2);
    }}
}}
"#
    );
    (format!("{}.java", class.replace('.', "/")), source)
}

/// custom adapter の provider を足して consumer を生成・compile する。
fn generate_with_providers(
    ir: &GrammarIr,
    folder: &Path,
    java: Option<&Path>,
) -> runner::Executable {
    let mut rust_functions = BTreeSet::new();
    let mut java_classes = BTreeSet::new();
    for token in &ir.semantics.tokens {
        if let ubnfc_front::ir::TokenSpec::Adapter {
            binding: ubnfc_front::ir::TokenAdapter::Custom { java_class, rust_function, .. },
            ..
        } = &token.spec
        {
            rust_functions.insert(rust_function.strip_prefix("crate::").unwrap().to_owned());
            java_classes.insert(java_class.clone());
        }
    }
    let serialized = to_canonical_json(ir);
    if rust_functions.is_empty() {
        return generate(&serialized, folder, java).unwrap_or_else(|e| panic!("生成: {e}"));
    }
    if let Some(classes) = java {
        let ir_path = folder.join("grammar.ir.json");
        fs::write(&ir_path, &serialized).unwrap();
        let sources = folder.join("artifact/src/main/java");
        successful(
            Command::new("java")
                .arg("-cp")
                .arg(classes)
                .args(["org.unlaxer.ubnfc.java.Main", "--ir"])
                .arg(&ir_path)
                .arg("--out")
                .arg(&sources)
                .args(["--package", "target", "--emit-driver"]),
            "Java 生成",
        );
        for class in &java_classes {
            let (path, source) = java_provider(class);
            let path = sources.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, source).unwrap();
        }
        return Runner {
            backend: Backend::Java,
            build_dir: folder.join("build"),
        }
        .build_with_java_generator(
            Artifact::Prebuilt {
                dir: folder.join("artifact"),
            },
            classes,
        )
        .unwrap_or_else(|e| panic!("Java compile: {e}"));
    }
    let loaded = ubnfc_front::ir::from_json(&serialized).expect("Rust IR loader");
    let generated = ubnfc_rust::emit(&loaded, &Default::default()).unwrap();
    generated.write_to(folder).unwrap();
    let root = folder.join("mod.rs");
    let mut text = fs::read_to_string(&root).unwrap();
    for function in &rust_functions {
        text.push_str(&rust_provider(function));
    }
    fs::write(&root, text).unwrap();
    let target = folder.join("target");
    successful(
        Command::new(env!("CARGO"))
            .current_dir(folder)
            .args(["build", "--offline", "--quiet", "--bin", "driver", "--target-dir"])
            .arg(&target),
        "生成 Rust consumer のコンパイル",
    );
    runner::Executable {
        program: target.join("debug/driver"),
        args: vec![],
        grammars: BTreeMap::new(),
    }
}

struct RuntimeGroup {
    label: String,
    source: String,
    cases: Vec<Value>,
    record: &'static str,
}

fn runtime_groups(fixtures: &Fixtures) -> Vec<RuntimeGroup> {
    let mut groups = Vec::new();
    let custom = fixtures.text("token-adapters/custom.ubnf");
    for fixture in fixtures.json("token-adapters/runtime.json").as_array().unwrap() {
        // Classic の TokenAdapterConformanceTest と同じ置換で文法を作る。
        let mut source = custom.replace(
            "Root ::= WORD @value;",
            &format!("Root ::= {};", fixture["body"].as_str().unwrap()),
        );
        if let Some(alias) = fixture["alias"].as_str() {
            source = source.replace("token WORD =", &format!("token {alias} ="));
        }
        if fixture.get("whitespace").is_some() {
            source = source.replace("grammar Custom {", "grammar Custom {\n @whitespace: javaStyle");
        }
        groups.push(RuntimeGroup {
            label: format!("token-adapters/{}", fixture["name"].as_str().unwrap()),
            source,
            cases: fixture["cases"].as_array().unwrap().clone(),
            record: "Value",
        });
    }
    for fixture in fixtures.json("tiny-string-token/corpus.json").as_array().unwrap() {
        let source = format!(
            "grammar TinyString {{ {}token STRING = ADAPTER('tinyexpression.string', version=1)\ntoken END = EOF\n{}\n@root @mapping(Value, params=[value]) Root ::= {}; }}",
            if fixture.get("whitespace").is_some() { "@whitespace: javaStyle " } else { "" },
            fixture["extra"].as_str().unwrap_or(""),
            fixture["body"].as_str().unwrap()
        );
        groups.push(RuntimeGroup {
            label: format!("tiny-string-token/{}", fixture["name"].as_str().unwrap()),
            source,
            cases: fixture["cases"].as_array().unwrap().clone(),
            record: "Value",
        });
    }
    for fixture in fixtures.json("tiny-code-fence/corpus.json").as_array().unwrap() {
        let params: Vec<&str> = fixture["params"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        let mapping = if params.is_empty() {
            "@mapping(Fence)".to_owned()
        } else {
            format!("@mapping(Fence, params=[{}])", params.join(", "))
        };
        let source = format!(
            "grammar TinyFence {{ {}token START = ADAPTER('tinyexpression.code-start', version=1)\n\
             token CLOSE = ADAPTER('tinyexpression.code-end', version=1)\n\
             token LONG = ADAPTER('tinyexpression.long-code-block', version=1)\n\
             token BODY = UNTIL('```')\ntoken CHAR = ANY\ntoken END = EOF\n{}\n@root {mapping} Root ::= {}; }}",
            if fixture.get("whitespace").is_some() { "@whitespace: javaStyle " } else { "" },
            fixture["extra"].as_str().unwrap_or(""),
            fixture["body"].as_str().unwrap()
        );
        groups.push(RuntimeGroup {
            label: format!("tiny-code-fence/{}", fixture["name"].as_str().unwrap()),
            source,
            cases: fixture["cases"].as_array().unwrap().clone(),
            record: "Fence",
        });
    }
    groups
}

fn observe_runtime(scratch: &Path, java: Option<&Path>, group: &RuntimeGroup) -> Vec<String> {
    let label = &group.label;
    let ir = compile(&group.source).unwrap_or_else(|e| panic!("{label}: {e}\n{}", group.source));
    let executable = generate_with_providers(&ir, scratch, java);
    let grammar = &ir
        .grammar_units
        .iter()
        .find(|u| u.id == ir.entry.grammar_id)
        .unwrap()
        .name;
    let mut requests = Vec::new();
    for case in &group.cases {
        for (_, flags) in MODES {
            let mut options = json!({"lexical": false, "scope": true});
            for (name, value) in flags {
                options[name] = json!(value);
            }
            requests.push(json!({
                "id": requests.len(), "grammar": grammar, "entry": null,
                "input": case["input"], "options": options,
            }));
        }
    }
    let responses = runner::exchange(&executable.program, &executable.args, &requests)
        .unwrap_or_else(|error| panic!("{label}: 実行: {error}"));
    let mut failures = Vec::new();
    if java.is_some() {
        // #93: Java の実行では同じ IR から Rust の consumer も作り、同じ要求への公開結果を比べる。
        // 診断は共有契約（04-cursor-and-diagnostics-contract.md）の kind・farthestOffset・
        // farthestExpected を比べる。主位置と primary expected は言語別（D-011 / D-014）、
        // 文法に現れない合成 parser の表示名は D-027 の言語別 hints なので除く。
        let path = scratch.join("rust");
        fs::create_dir(&path).unwrap();
        let rust = generate_with_providers(&ir, &path, None);
        let observed = runner::exchange(&rust.program, &rust.args, &requests)
            .unwrap_or_else(|error| panic!("{label}: Rust 実行: {error}"));
        let public = |response: &Value| {
            let diagnostics: Vec<Value> = response["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| {
                    let shared: Vec<&Value> = d["farthestExpected"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|label| {
                            let label = label.as_str().unwrap();
                            !label.ends_with("Parser")
                                && !matches!(label, "Repeat" | "OneOrMore" | "Bounded" | "Optional" | "__CaptureSite")
                        })
                        .collect();
                    json!([d["kind"], d["farthestOffset"], shared, d["origin"]])
                })
                .collect();
            json!([response["accepted"], response["allConsumed"], response["consumed"], response["matched"],
                response["ast"], response["mappingError"], diagnostics])
        };
        for (id, response) in &responses {
            if public(response) != public(&observed[id]) {
                failures.push(format!(
                    "{label} 要求 {id}: Java {} / Rust {}",
                    public(response),
                    public(&observed[id])
                ));
            }
        }
    }
    for (index, case) in group.cases.iter().enumerate() {
        let id = case["id"].as_str().map_or_else(|| index.to_string(), str::to_owned);
        // runtime.json は全入力を受理した行だけが span を持つ。
        let accepted = case["accepted"]
            .as_bool()
            .unwrap_or_else(|| case.get("span").is_some());
        let ast = if accepted {
            let fields = case
                .get("fields")
                .cloned()
                .unwrap_or_else(|| json!({"value": case["value"]}));
            json!({"type": group.record, "span": case["span"], "fields": fields})
        } else {
            Value::Null
        };
        let baseline = &responses[&(index * MODES.len())];
        for (mode, (mode_name, _)) in MODES.iter().enumerate() {
            let response = &responses[&(index * MODES.len() + mode)];
            assert!(response.get("error").is_none(), "{label}/{id}: {response}");
            let observed = json!([response["accepted"], response["consumed"], response["matched"]]);
            let mut cmp = Comparison::default();
            cmp.check("prefix", &case["prefix"], &observed);
            cmp.check("allConsumed", &json!(accepted), &response["allConsumed"]);
            cmp.check("ast", &ast, &response["ast"]);
            cmp.check("mappingError", &Value::Null, &response["mappingError"]);
            if mode > 0 {
                // 診断なしで再解析する経路（memo・最適化の on/off）でも主診断は同じ。
                cmp.check("diagnostics", &baseline["diagnostics"], &response["diagnostics"]);
            }
            if !cmp.0.is_empty() {
                failures.push(format!(
                    "{label}/{id} {mode_name}: {}",
                    serde_json::to_string(&cmp.0).unwrap()
                ));
            }
        }
    }
    failures
}

#[test]
fn token_adapter_runtime_matches_classic() {
    let fixtures = Fixtures::load();
    let groups = runtime_groups(&fixtures);
    // custom 5 文法 16 入力、文字列 7 文法 39 入力、fence 14 文法 86 入力（Classic の README の数）。
    assert_eq!(groups.len(), 26);
    assert_eq!(groups.iter().map(|g| g.cases.len()).sum::<usize>(), 16 + 39 + 86);
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    let backend = if java.is_some() { "java" } else { "rust" };
    let scratch = Scratch::new().unwrap();
    let next = AtomicUsize::new(0);
    let failures: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut failures = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(group) = groups.get(index) else { break };
                        let path = scratch.0.join(format!("adapter-{index}"));
                        fs::create_dir(&path).unwrap();
                        failures.extend(observe_runtime(&path, java.as_deref(), group));
                        fs::remove_dir_all(path).unwrap();
                    }
                    failures
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(failures.is_empty(), "{backend}: Classic と異なります\n{}", failures.join("\n"));
}
