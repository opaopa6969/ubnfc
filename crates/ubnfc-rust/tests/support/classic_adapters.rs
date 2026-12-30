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
const FRONT_DIFFERENCES: [(&str, &str, &str); 4] = [
    (
        "custom-memo.ubnf",
        "E-MEMO-SAFE-TOKEN-KIND",
        "D-133: custom adapter の @memoSafeToken は Classic と同じく拒否する。ubnfc の code は既存の memoSafeToken 検査",
    ),
    (
        "adapter-name-collision.ubnf",
        "-",
        "D-133: ubnfc は token ごとに Java class を生成しないので、生成 class 名の衝突（P-STRUCTURE）が起きない",
    ),
    (
        "adapter-short-name-collision.ubnf",
        "-",
        "D-133: 同上（adapter wrapper が別 token の短名 class を隠す問題が無い）",
    ),
    (
        "adapter-short-name-reversed.ubnf",
        "-",
        "D-133: 同上",
    ),
];

pub(crate) struct Fixtures {
    root: PathBuf,
    commit: String,
    files: serde_json::Map<String, Value>,
}

impl Fixtures {
    pub(crate) fn load() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/classic");
        let manifest: Value =
            serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
        Fixtures {
            commit: manifest["commit"].as_str().unwrap().to_owned(),
            // #164 は owned-capture/cases.json（manifest の files）の非入力 source の行も読む。
            // #180 の名前述語（namePredicates）も同じ表から読む。
            files: manifest["tokenAdapters"]
                .as_object()
                .unwrap()
                .iter()
                .chain(manifest["files"].as_object().unwrap())
                .chain(manifest["namePredicates"].as_object().unwrap())
                .chain(manifest["semanticPredicates"].as_object().unwrap())
                .chain(manifest["embeddedGrammars"].as_object().unwrap())
                .chain(manifest["sharedLanguageCalls"].as_object().unwrap())
                .chain(manifest["contextualLexing"].as_object().unwrap())
                .chain(manifest["associativeDelimiters"].as_object().unwrap())
                .chain(manifest["preferredSnapshots"].as_object().unwrap())
                .map(|(name, source)| (name.clone(), source.clone()))
                .collect(),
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
    pub(crate) fn text(&self, name: &str) -> String {
        String::from_utf8(self.bytes(name)).unwrap()
    }
    pub(crate) fn json(&self, name: &str) -> Value {
        serde_json::from_slice(&self.bytes(name)).unwrap()
    }
}

pub(crate) fn crlf(source: &str) -> String {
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
        let classic = if codes == "-" {
            vec![]
        } else {
            codes.split(',').collect()
        };
        let difference = FRONT_DIFFERENCES.iter().find(|(name, ..)| *name == file);
        for (ending, text) in [("LF", source.clone()), ("CRLF", crlf(&source))] {
            checked += 1;
            let result = compile(&text);
            let observed = diagnostics(&result);
            let codes: Vec<&str> = observed
                .iter()
                .map(|d| d["code"].as_str().unwrap())
                .collect();
            let expected: Vec<&str> = match difference {
                Some((_, ubnfc, _)) => {
                    used_differences.insert(file);
                    if *ubnfc == "-" {
                        vec![]
                    } else {
                        vec![*ubnfc]
                    }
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
            for d in observed
                .iter()
                .filter(|d| d["code"].as_str().unwrap().starts_with("P-ADAPTER-"))
            {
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
                failures.push(format!(
                    "{name} {ending}: Classic は受理、ubnfc {}",
                    json!(diagnostics(&result))
                ));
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
            let first = diagnostics(&compile(&text)).first().map(|d| {
                format!(
                    "{}: {}",
                    d["code"].as_str().unwrap(),
                    d["message"].as_str().unwrap()
                )
            });
            if first.as_deref() != case["first"].as_str() {
                failures.push(format!(
                    "generate-order/{name} {ending}: Classic {} ubnfc {first:?}",
                    case["first"]
                ));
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
                .map(|d| {
                    format!(
                        "{}: {}",
                        d["code"].as_str().unwrap(),
                        d["message"].as_str().unwrap()
                    )
                })
                .collect();
            if json!(features) != case["features"] {
                failures.push(format!(
                    "{name} {ending}: features Classic {} ubnfc {features:?}",
                    case["features"]
                ));
            }
            // 先頭のエラーは adapter・contract・feature の系統だけ比べる。宣言的 token の
            // E-LEXICAL は ubnfc の既存の検査（D-063 など）で code と本文が別の対象。
            let classic_first = case["first"].as_str();
            let ours = observed.first().map(|d| {
                format!(
                    "{}: {}",
                    d["code"].as_str().unwrap(),
                    d["message"].as_str().unwrap()
                )
            });
            match classic_first {
                None => {
                    if !observed.is_empty() {
                        failures.push(format!("{name} {ending}: Classic は受理、ubnfc {ours:?}"));
                    }
                }
                Some(first) if !first.starts_with("E-LEXICAL") => {
                    if ours.as_deref() != Some(first) {
                        failures.push(format!(
                            "{name} {ending}: first Classic {first} ubnfc {ours:?}"
                        ));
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

/// 入力を消費せず `bb` を生成する provider（Classic の `OwnedGeneratedTokenParser` と同じ）。
/// `nested-separated-captures` の生成された区切り（#173）に使う。
fn generated_rust(function: &str) -> String {
    format!(
        r#"
pub fn {function}(_context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {{
    api::TokenAdapterResult::Generated {{ text: "bb".to_owned() }}
}}
"#
    )
}

fn generated_java(class: &str) -> (String, String) {
    let (package, name) = class.rsplit_once('.').unwrap();
    let source = format!(
        r#"package {package};

import target.api.TokenAdapter;

public final class {name} {{
    private {name}() {{}}
    public static TokenAdapter.Result parse(TokenAdapter.Context context) {{
        return new TokenAdapter.Generated("bb");
    }}
}}
"#
    );
    (format!("{}.java", class.replace('.', "/")), source)
}

pub(crate) const GENERATED_BB: Providers = Providers {
    rust: generated_rust,
    java: generated_java,
    host_rust: "",
    host_java: &[],
};

/// custom adapter の provider の作り方（Rust の関数名・Java の class 名 → source）。
#[derive(Clone, Copy)]
pub(crate) struct Providers {
    pub(crate) rust: fn(&str) -> String,
    pub(crate) java: fn(&str) -> (String, String),
    /// consumer の root に足す host の Rust（#179 の `driver_predicate`）。空なら足さない。
    pub(crate) host_rust: &'static str,
    /// consumer に足す host の Java（package からの path と source）。
    pub(crate) host_java: &'static [(&'static str, &'static str)],
}
pub(crate) const SMILE_X: Providers = Providers {
    rust: rust_provider,
    java: java_provider,
    host_rust: "",
    host_java: &[],
};

/// custom adapter の provider を足して consumer を生成・compile する。
pub(crate) fn generate_with_providers(
    ir: &GrammarIr,
    folder: &Path,
    java: Option<&Path>,
    providers: Providers,
) -> runner::Executable {
    let mut rust_functions = BTreeSet::new();
    let mut java_classes = BTreeSet::new();
    for token in &ir.semantics.tokens {
        if let ubnfc_front::ir::TokenSpec::Adapter {
            binding:
                ubnfc_front::ir::TokenAdapter::Custom {
                    java_class,
                    rust_function,
                    ..
                },
            ..
        } = &token.spec
        {
            rust_functions.insert(rust_function.strip_prefix("crate::").unwrap().to_owned());
            java_classes.insert(java_class.clone());
        }
    }
    let serialized = to_canonical_json(ir);
    if rust_functions.is_empty() && providers.host_rust.is_empty() {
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
        let host = providers
            .host_java
            .iter()
            .map(|(path, source)| ((*path).to_owned(), (*source).to_owned()));
        for (path, source) in java_classes
            .iter()
            .map(|class| (providers.java)(class))
            .chain(host)
        {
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
        text.push_str(&(providers.rust)(function));
    }
    text.push_str(providers.host_rust);
    fs::write(&root, text).unwrap();
    let target = folder.join("target");
    successful(
        Command::new(env!("CARGO"))
            .current_dir(folder)
            .args([
                "build",
                "--offline",
                "--quiet",
                "--bin",
                "driver",
                "--target-dir",
            ])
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
    for fixture in fixtures
        .json("token-adapters/runtime.json")
        .as_array()
        .unwrap()
    {
        // Classic の TokenAdapterConformanceTest と同じ置換で文法を作る。
        let mut source = custom.replace(
            "Root ::= WORD @value;",
            &format!("Root ::= {};", fixture["body"].as_str().unwrap()),
        );
        if let Some(alias) = fixture["alias"].as_str() {
            source = source.replace("token WORD =", &format!("token {alias} ="));
        }
        if fixture.get("whitespace").is_some() {
            source = source.replace(
                "grammar Custom {",
                "grammar Custom {\n @whitespace: javaStyle",
            );
        }
        groups.push(RuntimeGroup {
            label: format!("token-adapters/{}", fixture["name"].as_str().unwrap()),
            source,
            cases: fixture["cases"].as_array().unwrap().clone(),
            record: "Value",
        });
    }
    for fixture in fixtures
        .json("tiny-string-token/corpus.json")
        .as_array()
        .unwrap()
    {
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
    for fixture in fixtures
        .json("tiny-code-fence/corpus.json")
        .as_array()
        .unwrap()
    {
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

/// 両 backend の公開結果のうち共有契約の部分（#93）。診断は 04-cursor-and-diagnostics-contract.md の
/// kind・farthestOffset・farthestExpected を比べ、主位置と primary expected（言語別、D-011 / D-014）と、
/// 文法に現れない合成 parser の表示名（D-027 の言語別 hints）は除く。
fn shared_contract(response: &Value) -> Value {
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
                        && !matches!(
                            label,
                            "Repeat" | "OneOrMore" | "Bounded" | "Optional" | "__CaptureSite"
                        )
                })
                .collect();
            json!([d["kind"], d["farthestOffset"], shared, d["origin"]])
        })
        .collect();
    json!([
        response["accepted"],
        response["allConsumed"],
        response["consumed"],
        response["matched"],
        response["ast"],
        response["mappingError"],
        diagnostics
    ])
}

fn observe_runtime(scratch: &Path, java: Option<&Path>, group: &RuntimeGroup) -> Vec<String> {
    let label = &group.label;
    let ir = compile(&group.source).unwrap_or_else(|e| panic!("{label}: {e}\n{}", group.source));
    let executable = generate_with_providers(&ir, scratch, java, SMILE_X);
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
        let rust = generate_with_providers(&ir, &path, None, SMILE_X);
        let observed = runner::exchange(&rust.program, &rust.args, &requests)
            .unwrap_or_else(|error| panic!("{label}: Rust 実行: {error}"));
        let public = shared_contract;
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
        let id = case["id"]
            .as_str()
            .map_or_else(|| index.to_string(), str::to_owned);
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
            let observed = json!([
                response["accepted"],
                response["consumed"],
                response["matched"]
            ]);
            let mut cmp = Comparison::default();
            cmp.check("prefix", &case["prefix"], &observed);
            cmp.check("allConsumed", &json!(accepted), &response["allConsumed"]);
            cmp.check("ast", &ast, &response["ast"]);
            cmp.check("mappingError", &Value::Null, &response["mappingError"]);
            if mode > 0 {
                // 診断なしで再解析する経路（memo・最適化の on/off）でも主診断は同じ。
                cmp.check(
                    "diagnostics",
                    &baseline["diagnostics"],
                    &response["diagnostics"],
                );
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
    assert_eq!(
        groups.iter().map(|g| g.cases.len()).sum::<usize>(),
        16 + 39 + 86
    );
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
                        let Some(group) = groups.get(index) else {
                            break;
                        };
                        let path = scratch.0.join(format!("adapter-{index}"));
                        fs::create_dir(&path).unwrap();
                        failures.extend(observe_runtime(&path, java.as_deref(), group));
                        fs::remove_dir_all(path).unwrap();
                    }
                    failures
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    assert!(
        failures.is_empty(),
        "{backend}: Classic と異なります\n{}",
        failures.join("\n")
    );
}

// ---- #164: parse bindings と返却 source -------------------------------------------------

/// Classic の examples/parse-composition の辞書 provider（Rust 版・Java 版と同じ手順）。
/// `region`（無ければ default）の `words.<region>` を順に見て、最初に残りの接頭辞になる
/// 空でない語を消費する。
fn dictionary_rust(function: &str) -> String {
    format!(
        r#"
pub fn {function}(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {{
    let region = context.binding_values("region").first().map(String::as_str).unwrap_or("default");
    let words = context.binding_values(&format!("words.{{region}}"));
    match words.iter().find(|word| !word.is_empty() && context.remaining().starts_with(word.as_str())) {{
        Some(word) => api::TokenAdapterResult::Match(word.chars().count()),
        None => api::TokenAdapterResult::Mismatch {{ offset: 0, expected: "dictionary word" }},
    }}
}}
"#
    )
}

fn dictionary_java(class: &str) -> (String, String) {
    let (package, name) = class.rsplit_once('.').unwrap();
    let source = format!(
        r#"package {package};

import java.util.List;
import target.api.TokenAdapter;

public final class {name} {{
    private {name}() {{}}
    public static TokenAdapter.Result parse(TokenAdapter.Context context) {{
        List<String> regions = context.bindingValues("region");
        String region = regions.isEmpty() ? "default" : regions.get(0);
        for (String word : context.bindingValues("words." + region)) {{
            if (!word.isEmpty() && context.remaining().startsWith(word)) {{
                return new TokenAdapter.Match(word.codePointCount(0, word.length()));
            }}
        }}
        return new TokenAdapter.Mismatch(0, "dictionary word");
    }}
}}
"#
    );
    (format!("{}.java", class.replace('.', "/")), source)
}

/// Classic の OwnedCaptureConformanceTest の provider。生成は入口に幅 0 の "bb"、投影は
/// CP 1 が "b" のときだけ入力を 1 CP 消費し、値は論理範囲 [1,3) の "bb"。
fn noninput_rust(function: &str) -> String {
    let body = if function == "generated_token" {
        r#"api::TokenAdapterResult::Generated { text: "bb".into() }"#
    } else {
        r#"if context.source().chars().nth(1) != Some('b') {
        return api::TokenAdapterResult::Mismatch { offset: 0, expected: "projected source" };
    }
    api::TokenAdapterResult::Projected { length: 1, text: "bb".into(), span: [1, 3] }"#
    };
    format!(
        "\n#[allow(unused_variables)]\npub fn {function}(context: api::TokenAdapterContext<'_>) -> api::TokenAdapterResult {{\n    {body}\n}}\n"
    )
}

fn noninput_java(class: &str) -> (String, String) {
    let (package, name) = class.rsplit_once('.').unwrap();
    let body = if name.contains("Generated") {
        r#"return new TokenAdapter.Generated("bb");"#
    } else {
        r#"if (context.source().codePointCount(0, context.source().length()) < 2
            || context.source().codePointAt(context.source().offsetByCodePoints(0, 1)) != 'b') {
            return new TokenAdapter.Mismatch(0, "projected source");
        }
        return new TokenAdapter.Projected(1, "bb", 1, 3);"#
    };
    let source = format!(
        "package {package};\n\nimport target.api.TokenAdapter;\n\npublic final class {name} {{\n    private {name}() {{}}\n    public static TokenAdapter.Result parse(TokenAdapter.Context context) {{\n        {body}\n    }}\n}}\n"
    );
    (format!("{}.java", class.replace('.', "/")), source)
}

/// 生成 consumer に要求を送る。Java の実行では同じ IR の Rust consumer にも送り、
/// 共有契約（受理・両カーソル・AST・mapping・診断の kind / farthest）を比べる（#93）。
pub(crate) fn exchange_both(
    scratch: &Path,
    java: Option<&Path>,
    ir: &GrammarIr,
    providers: Providers,
    label: &str,
    requests: &[Value],
) -> (BTreeMap<usize, Value>, Vec<String>) {
    let executable = generate_with_providers(ir, scratch, java, providers);
    let responses = runner::exchange(&executable.program, &executable.args, requests)
        .unwrap_or_else(|error| panic!("{label}: 実行: {error}"));
    let mut failures = Vec::new();
    if java.is_some() {
        let path = scratch.join("rust");
        fs::create_dir(&path).unwrap();
        let rust = generate_with_providers(ir, &path, None, providers);
        let observed = runner::exchange(&rust.program, &rust.args, requests)
            .unwrap_or_else(|error| panic!("{label}: Rust 実行: {error}"));
        // mapping の無い入口（Probe）の AST・値 span の表現は言語別の既存差なので、入口が root の要求だけ比べる。
        let public = |id: usize, response: &Value| {
            let mut shared = shared_contract(response);
            if requests[id]["entry"].is_null() {
                shared
                    .as_array_mut()
                    .unwrap()
                    .push(response["valueSpans"].clone());
            } else {
                shared[4] = Value::Null;
            }
            shared
        };
        for (id, response) in &responses {
            if public(*id, response) != public(*id, &observed[id]) {
                failures.push(format!(
                    "{label} 要求 {id}: Java {} / Rust {}",
                    public(*id, response),
                    public(*id, &observed[id])
                ));
            }
        }
    }
    (responses, failures)
}

pub(crate) fn backend_and_java() -> (&'static str, Option<PathBuf>) {
    let java = std::env::var_os("UBNFC_CLASSIC_JAVA_CLASSES").map(PathBuf::from);
    (if java.is_some() { "java" } else { "rust" }, java)
}

#[test]
fn parse_bindings_runtime_matches_classic() {
    let fixtures = Fixtures::load();
    let dictionary = fixtures.text("parse-bindings/dictionary.ubnf");
    let corpus = fixtures.json("parse-bindings/runtime.json");
    let groups = corpus.as_array().unwrap();
    // Classic の docs/parse-composition.md の「18例」（4 文法）。
    assert_eq!(groups.len(), 4);
    assert_eq!(
        groups
            .iter()
            .map(|g| g["cases"].as_array().unwrap().len())
            .sum::<usize>(),
        18
    );
    let (backend, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        // Classic の ParseBindingsConformanceTest と同じ置換。`ahead`（NOT(adapter) を入口で
        // 評価した結果）は、UBNF の規則に否定先読みが無いので、adapter だけの規則 Probe を入口に
        // した受理の否定として観測する（NOT は成否にかかわらず消費せず、両カーソルは 0 のまま）。
        let source = dictionary
            .replace(
                "WORD @value END;",
                &format!("{};", group["body"].as_str().unwrap()),
            )
            .trim_end()
            .strip_suffix('}')
            .unwrap()
            .to_owned()
            + "  Probe ::= WORD;\n}\n";
        let ir = compile(&source).unwrap_or_else(|e| panic!("{name}: {e}\n{source}"));
        let grammar = &ir.grammar_units[0].name;
        let mut cases = group["cases"].as_array().unwrap().clone();
        if name == "dictionary" {
            // ubnfc の補足（Classic の実行結果ではない）: fixture に無い CRLF を語の中に含む入力。
            // 期待値は Classic の契約（語の CP 長だけ消費し、値は原文の CP 範囲）から書き起こした。
            cases.push(json!({
                "name": "ubnfc-crlf-word", "input": "a\r\n𠮷",
                "bindings": {"words.default": ["a\r\n𠮷"], "tags.a\r\n𠮷": ["crlf"]},
                "expected": {"ahead": [false, 0, 0], "prefix": [true, 4, 4],
                    "ast": {"type": "Value", "span": [0, 4], "fields": {"value": "a\r\n𠮷"}},
                    "values": [{"raw": "a\r\n𠮷", "normalized": "a\r\n𠮷", "tags": ["crlf"], "span": [0, 4]}]},
            }));
        }
        let cases = &cases;
        let mut requests = Vec::new();
        for case in cases {
            for entry in [Value::Null, json!("Probe")] {
                for (_, flags) in MODES {
                    let mut options =
                        json!({"lexical": false, "scope": true, "bindings": case["bindings"]});
                    for (flag, value) in flags {
                        options[flag] = json!(value);
                    }
                    requests.push(json!({
                        "id": requests.len(), "grammar": grammar, "entry": entry,
                        "input": case["input"], "options": options,
                        "observations": {"valueSpanField": "value"},
                    }));
                }
            }
        }
        let path = scratch.0.join(format!("bindings-{index}"));
        fs::create_dir(&path).unwrap();
        let (responses, mismatched) = exchange_both(
            &path,
            java.as_deref(),
            &ir,
            Providers {
                rust: dictionary_rust,
                java: dictionary_java,
                host_rust: "",
                host_java: &[],
            },
            name,
            &requests,
        );
        failures.extend(mismatched);
        for (n, case) in cases.iter().enumerate() {
            let expected = &case["expected"];
            let input: Vec<char> = case["input"].as_str().unwrap().chars().collect();
            let lookup = |key: String| -> Vec<Value> {
                case["bindings"]
                    .get(&key)
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
            };
            for (mode, (mode_name, _)) in MODES.iter().enumerate() {
                let root = &responses[&(n * 2 * MODES.len() + mode)];
                let ahead = &responses[&((n * 2 + 1) * MODES.len() + mode)];
                assert!(root.get("error").is_none(), "{name}: {root}");
                // 値はホスト側で AST の値 span と同じ snapshot から作る（Classic の captures と同じ）。
                let values: Vec<Value> = root["valueSpans"]
                    .as_array()
                    .map(|spans| {
                        spans
                            .iter()
                            .map(|span| {
                                let [start, end] = [span[0].as_u64().unwrap() as usize, span[1].as_u64().unwrap() as usize];
                                let raw: String = input[start..end].iter().collect();
                                let normalized = lookup(format!("normalized.{raw}")).first().cloned().unwrap_or(json!(raw));
                                json!({"raw": raw, "normalized": normalized, "tags": lookup(format!("tags.{raw}")), "span": [start, end]})
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let mut cmp = Comparison::default();
                let probe = ahead["accepted"].as_bool().unwrap();
                cmp.check("ahead", &expected["ahead"], &json!([!probe, 0, 0]));
                if !probe {
                    cmp.check(
                        "ahead-cursor",
                        &json!([0, 0]),
                        &json!([ahead["consumed"], ahead["matched"]]),
                    );
                }
                cmp.check(
                    "prefix",
                    &expected["prefix"],
                    &json!([root["accepted"], root["consumed"], root["matched"]]),
                );
                cmp.check("ast", &expected["ast"], &root["ast"]);
                cmp.check("values", &expected["values"], &json!(values));
                cmp.check("mappingError", &Value::Null, &root["mappingError"]);
                if !cmp.0.is_empty() {
                    failures.push(format!(
                        "{name}/{} {mode_name}: {}",
                        case["name"].as_str().unwrap(),
                        serde_json::to_string(&cmp.0).unwrap()
                    ));
                }
            }
        }
        fs::remove_dir_all(path).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{backend}: Classic と異なります\n{}",
        failures.join("\n")
    );
}

/// owned-capture/cases.json のうち投影・生成 source を返す ADAPTER の 24 文法（#164 の `*-without-owned` 6 文法と
/// #166 の残り）。provider は Classic の `OwnedProjectedTokenParser` / `OwnedGeneratedTokenParser` と同じ値を返す。
/// - owned capture（CAPTURE）は子の結果の source（生成・投影の text）を束縛し、SAME_AS はその text を入力で照合する。
/// - AST field は値に入力由来の source を要求し、投影・生成 source を拾うと論理開始で `original input source` の構文失敗。
/// - `@nestedCaptures` の 6 文法は ubnfc に無い注釈（D-085 の `E-ANNOTATION-UNSUPPORTED`）なので front の拒否を確かめる。
/// 束縛の由来（INPUT / PROJECTED / GENERATED と anchor）は ubnfc の公開 API に無いので、受理・両カーソル・AST・失敗位置で見る。
#[test]
fn owned_capture_sources_match_classic() {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json("owned-capture/cases.json");
    let groups: Vec<&Value> = corpus
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["grammar"].as_str().unwrap().contains("ADAPTER('owned."))
        .collect();
    assert_eq!(groups.len(), 24);
    let (backend, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        let source = group["grammar"].as_str().unwrap();
        let ir = compile(source).unwrap_or_else(|e| panic!("{name}: {e}\n{source}"));
        let grammar = &ir.grammar_units[0].name;
        let cases = group["cases"].as_array().unwrap();
        // Classic の AST は prefix 解析の結果。入力の一部だけを受理する行（nested の省略が「無い」側へ
        // 進む行）は、受理した prefix だけを入力にした全入力解析の AST と比べる。
        let prefix_of = |case: &Value| -> Option<String> {
            let input = case["input"].as_str().unwrap();
            let consumed = case["consumed"].as_u64().unwrap() as usize;
            (case["success"] == json!(true) && consumed < input.chars().count())
                .then(|| input.chars().take(consumed).collect())
        };
        let mut requests = Vec::new();
        for input in cases
            .iter()
            .map(|c| c["input"].clone())
            .chain(cases.iter().filter_map(|c| prefix_of(c).map(Value::from)))
        {
            for (_, flags) in MODES {
                let mut options = json!({"lexical": false, "scope": true});
                for (flag, value) in flags {
                    options[flag] = json!(value);
                }
                requests.push(json!({
                    "id": requests.len(), "grammar": grammar, "entry": null,
                    "input": input, "options": options,
                }));
            }
        }
        let path = scratch.0.join(format!("noninput-{index}"));
        fs::create_dir(&path).unwrap();
        let (responses, mismatched) = exchange_both(
            &path,
            java.as_deref(),
            &ir,
            Providers {
                rust: noninput_rust,
                java: noninput_java,
                host_rust: "",
                host_java: &[],
            },
            name,
            &requests,
        );
        failures.extend(mismatched);
        let mut prefixes = cases.len();
        for (n, case) in cases.iter().enumerate() {
            let prefix = prefix_of(case).map(|_| {
                prefixes += 1;
                prefixes - 1
            });
            for (mode, (mode_name, _)) in MODES.iter().enumerate() {
                let response = &responses[&(n * MODES.len() + mode)];
                assert!(response.get("error").is_none(), "{name}: {response}");
                let mut cmp = Comparison::default();
                cmp.check(
                    "prefix",
                    &json!([case["success"], case["consumed"], case["matched"]]),
                    &json!([
                        response["accepted"],
                        response["consumed"],
                        response["matched"]
                    ]),
                );
                // AST は全入力解析の結果。prefix だけを受理する行は、全入力解析が AST を持たないことと、
                // prefix を入力にした解析の AST を比べる。
                let ast = case.get("ast").unwrap_or(&Value::Null);
                if let Some(p) = prefix {
                    cmp.check("ast", &Value::Null, &response["ast"]);
                    cmp.check(
                        "prefixAst",
                        ast,
                        &responses[&(p * MODES.len() + mode)]["ast"],
                    );
                } else {
                    cmp.check("ast", ast, &response["ast"]);
                }
                cmp.check("mappingError", &Value::Null, &response["mappingError"]);
                if let Some(offset) = case.get("failureOffset") {
                    let diagnostic = &response["diagnostics"][0];
                    cmp.check(
                        "failure",
                        &json!(["syntax", offset, true]),
                        &json!([
                            diagnostic["kind"],
                            diagnostic["offset"],
                            diagnostic["expected"]
                                .as_array()
                                .is_some_and(|e| e.iter().any(|e| e == "original input source"))
                        ]),
                    );
                }
                if !cmp.0.is_empty() {
                    failures.push(format!(
                        "{name} {mode_name}: {}",
                        serde_json::to_string(&cmp.0).unwrap()
                    ));
                }
            }
        }
        fs::remove_dir_all(path).unwrap();
    }
    assert!(
        failures.is_empty(),
        "{backend}: Classic と異なります\n{}",
        failures.join("\n")
    );
}
