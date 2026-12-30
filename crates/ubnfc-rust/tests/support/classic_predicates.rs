//! #179: `@predicate` と host 登録の純粋な述語の固定 Classic fixture を、通常の Rust テストと
//! Maven（`UBNFC_CLASSIC_JAVA_CLASSES`）から同じ手順で比べる。
//!
//! - `semantic-predicate/invalid.json`: 生成前検査の最初の code（LF と CRLF）。ubnfc に無い字句 profile
//!   （`@lexicalContext`・`@tokenStream`・`@comment`）の検査が先に立つ行は、ubnfc の拒否 code を表で固定する。
//! - `semantic-predicate/corpus.json`: 8 文法 38 入力の受理・prefix・AST・callback が見た候補（text と CP 範囲）・
//!   失敗の種類・位置・expected を、生成した consumer で各モードについて比べる。
//! - `semantic-predicate/full.tsv`: Classic の全入力の表のうち UBNF で書ける行（`UBNF:`）の候補と成否。
//!
//! 述語は driver の `options.predicates`（名前 → spec）で渡し、spec は Classic の
//! `SemanticPredicateConformanceTest` と同じ host の callback（`driver_predicate` / `DriverPredicate`）が解釈する。

use super::adapters::{backend_and_java, crlf, exchange_both, Fixtures, Providers};
use super::*;

/// Classic の Rust probe の `evaluate`（`SemanticPredicateConformanceTest`）と同じ host の callback。
const HOST_RUST: &str = r#"
/// #179 の driver が `options.predicates` の spec を解釈する host の callback（テスト用）。
pub fn driver_predicate(spec: &str, candidate: &api::PredicateCandidate<'_>) -> Result<bool, api::PredicateError> {
    fn digits(text: &str) -> Option<u64> {
        (!text.is_empty() && text.len() <= 18 && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().unwrap())
    }
    fn evaluate(rule: &str, text: &str) -> Result<bool, api::PredicateError> {
        let (kind, arguments) = rule.split_once(':').unwrap_or((rule, ""));
        match kind {
            "const" => Ok(arguments == "true"),
            "range" => {
                let (low, high) = arguments.split_once(':').unwrap();
                Ok(digits(text).is_some_and(|value| value >= low.parse().unwrap() && value <= high.parse().unwrap()))
            }
            "rangeStripped" => evaluate(&format!("range:{arguments}"), text.trim()),
            "oneOf" => Ok(arguments.split('|').any(|value| value == text)),
            "ordered" => {
                let (low, high) = text.strip_suffix('!').unwrap_or(text).split_once('-').unwrap();
                Ok(matches!((digits(low), digits(high)), (Some(low), Some(high)) if low <= high))
            }
            "even" => Ok(digits(text).is_some_and(|value| value % 2 == 0)),
            "error" => Err(api::PredicateError),
            "panic" => panic!("probe panic"),
            _ => unreachable!("{rule}"),
        }
    }
    evaluate(spec, candidate.text)
}
"#;

const HOST_JAVA: &str = r#"package target;

import java.util.List;
import target.api.SemanticPredicates;

/** #179 の driver が options.predicates の spec を解釈する host の callback（テスト用）。 */
public final class DriverPredicate {
    private DriverPredicate() {}
    public static boolean test(String rule, SemanticPredicates.Candidate candidate) {
        return evaluate(rule, candidate.text());
    }
    private static boolean evaluate(String rule, String text) {
        String[] parts = rule.split(":", 2);
        String arguments = parts.length > 1 ? parts[1] : "";
        switch (parts[0]) {
            case "const": return Boolean.parseBoolean(arguments);
            case "range": {
                String[] bounds = arguments.split(":");
                Long value = digits(text);
                return value != null && value >= Long.parseLong(bounds[0]) && value <= Long.parseLong(bounds[1]);
            }
            case "rangeStripped": return evaluate("range:" + arguments, text.strip());
            case "oneOf": return List.of(arguments.split("\\|")).contains(text);
            case "ordered": {
                String[] sides = text.replaceAll("!$", "").split("-", 2);
                Long low = digits(sides[0]);
                Long high = digits(sides[1]);
                return low != null && high != null && low <= high;
            }
            case "even": {
                Long value = digits(text);
                return value != null && value % 2 == 0;
            }
            case "error": throw new IllegalArgumentException("application detail");
            case "panic": throw new IllegalStateException("probe panic");
            default: throw new AssertionError(rule);
        }
    }
    private static Long digits(String text) {
        if (text.isEmpty() || text.length() > 18 || !text.chars().allMatch(c -> c >= '0' && c <= '9')) return null;
        return Long.parseLong(text);
    }
}
"#;

fn no_adapter(_: &str) -> String {
    unreachable!("述語の文法に custom ADAPTER はありません")
}
fn no_adapter_java(_: &str) -> (String, String) {
    unreachable!("述語の文法に custom ADAPTER はありません")
}
const HOST: Providers = Providers {
    rust: no_adapter,
    java: no_adapter_java,
    host_rust: HOST_RUST,
    host_java: &[("target/DriverPredicate.java", HOST_JAVA)],
};

/// ubnfc に無い字句 profile の検査が Classic で先に立つ行（Classic の code → ubnfc の code）。
/// どちらも生成前に拒否し、述語の拒否より前の段で止まることは同じ（`@lexicalContext` は #178 で一致した）。
const PROFILE_FIRST: [(&str, &str, &str); 4] = [
    (
        "invalid-token-stream-setting-precedes-predicate-refusal",
        "E-TOKEN-STREAM-SETTING",
        "E-PREDICATE-COMBINATION",
    ),
    (
        "token-stream-version-precedes-predicate-refusal",
        "E-TOKEN-STREAM-VERSION",
        "E-PREDICATE-COMBINATION",
    ),
    (
        "nullable-token-stream-token-precedes-predicate-refusal",
        "E-TOKEN-STREAM-TOKEN",
        "E-PREDICATE-COMBINATION",
    ),
    (
        "invalid-comment-setting-precedes-invalid-predicate-name",
        "E-COMMENT-SETTING",
        "E-PREDICATE-NAME",
    ),
];

#[test]
fn semantic_predicate_invalid_grammars_match_classic() {
    let fixtures = Fixtures::load();
    let groups = fixtures.json("semantic-predicate/invalid.json");
    let groups = groups.as_array().unwrap();
    assert_eq!(groups.len(), 24);
    let mut failures = Vec::new();
    for group in groups {
        let name = group["name"].as_str().unwrap();
        let source = group["grammar"].as_str().unwrap();
        let expected = match PROFILE_FIRST
            .iter()
            .find(|(row, classic, _)| *row == name && group["code"] == *classic)
        {
            Some((_, _, ubnfc)) => ubnfc.to_string(),
            None => group["code"].as_str().unwrap().to_owned(),
        };
        for (label, text) in [("LF", source.to_owned()), ("CRLF", crlf(source))] {
            let (code, message) = match compile(&text) {
                Ok(_) => ("accepted".to_owned(), String::new()),
                Err(error) => (
                    error["diagnostics"][0]["code"].as_str().unwrap().to_owned(),
                    error["diagnostics"][0]["message"]
                        .as_str()
                        .unwrap_or("")
                        .to_owned(),
                ),
            };
            if code != expected {
                failures.push(format!(
                    "{name} {label}: Classic {} / ubnfc {code}: {message}",
                    group["code"]
                ));
            } else if expected == group["code"]
                && group["nativeMessage"] != message.as_str()
                && expected.starts_with("E-PREDICATE-")
            {
                failures.push(format!(
                    "{name} {label}: Classic {} / ubnfc {message}",
                    group["nativeMessage"]
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// IR の predicate を書き換えると、両 backend の IR 検証が拒否する（生成前検査を迂回させない）。
#[test]
fn tampered_predicate_ir_is_rejected_by_both_backends() {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json("semantic-predicate/corpus.json");
    let ir = compile(corpus[0]["grammar"].as_str().unwrap()).unwrap();
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (case, name) in [("leading-digit", "1bad"), ("non-ascii", "é"), ("empty", "")] {
        let mut tampered = ir.clone();
        let rule = tampered
            .semantics
            .rules
            .iter_mut()
            .find(|r| r.annotations.iter().any(|a| a.name == "predicate"))
            .unwrap();
        let annotation = rule
            .annotations
            .iter_mut()
            .find(|a| a.name == "predicate")
            .unwrap();
        annotation.arguments.insert(
            "name".into(),
            ubnfc_front::ir::JsonValue::String(name.into()),
        );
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

/// 全入力解析の主診断（`Mapper.diagnose`）。
fn primary(response: &Value) -> Option<&Value> {
    response["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["origin"] == "Mapper.diagnose")
}

/// callback が見た候補（Classic の oracle と同じく重複を除き、開始・終わり・text の順）。
fn candidates(response: &Value) -> Value {
    let mut seen: Vec<(u64, u64, String)> = response["predicateCandidates"]
        .as_array()
        .unwrap_or_else(|| panic!("predicateCandidates がありません: {response}"))
        .iter()
        .map(|c| {
            (
                c[1].as_u64().unwrap(),
                c[2].as_u64().unwrap(),
                c[0].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    seen.sort();
    seen.dedup();
    Value::Array(
        seen.into_iter()
            .map(|(start, end, text)| json!([text, start, end]))
            .collect(),
    )
}

/// 要求を作って生成 consumer に送り、Java の実行では Rust consumer とも比べる。
fn run_group(
    scratch: &Path,
    java: Option<&Path>,
    label: &str,
    ir: &GrammarIr,
    entry: Option<&str>,
    inputs: &[(Value, Value)],
) -> (BTreeMap<usize, Value>, Vec<String>) {
    let grammar = &ir.grammar_units[0].name;
    let mut requests = Vec::new();
    for (input, predicates) in inputs {
        for (_, flags) in MODES {
            let mut options = json!({"lexical": false, "scope": true, "predicates": predicates});
            for (flag, value) in flags {
                options[flag] = json!(value);
            }
            requests.push(json!({"id": requests.len(), "grammar": grammar, "entry": entry, "input": input, "options": options}));
        }
    }
    let path = scratch.join(label);
    fs::create_dir(&path).unwrap();
    let result = exchange_both(&path, java, ir, HOST, label, &requests);
    fs::remove_dir_all(path).unwrap();
    result
}

#[test]
fn semantic_predicate_corpus_matches_classic() {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json("semantic-predicate/corpus.json");
    let groups = corpus.as_array().unwrap();
    assert_eq!(groups.len(), 8);
    assert_eq!(
        groups
            .iter()
            .map(|g| g["cases"].as_array().unwrap().len())
            .sum::<usize>(),
        38
    );
    let (backend, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        let ir =
            compile(group["grammar"].as_str().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let cases = group["cases"].as_array().unwrap();
        let inputs: Vec<(Value, Value)> = cases
            .iter()
            .map(|c| (c["input"].clone(), c["bindings"].clone()))
            .collect();
        let (responses, mismatched) = run_group(
            &scratch.0,
            java.as_deref(),
            &format!("corpus-{index}"),
            &ir,
            None,
            &inputs,
        );
        failures.extend(mismatched);
        for (n, case) in cases.iter().enumerate() {
            for (mode, (mode_name, _)) in MODES.iter().enumerate() {
                let response = &responses[&(n * MODES.len() + mode)];
                assert!(response.get("error").is_none(), "{name}: {response}");
                let mut cmp = Comparison::default();
                cmp.check("accepted", &case["accepted"], &response["allConsumed"]);
                cmp.check(
                    "prefix",
                    &case["prefix"],
                    &json!([
                        response["accepted"],
                        response["consumed"],
                        response["matched"]
                    ]),
                );
                cmp.check("candidates", &case["candidates"], &candidates(response));
                cmp.check("mappingError", &Value::Null, &response["mappingError"]);
                if let Some(ast) = case.get("ast") {
                    cmp.check("ast", ast, &response["ast"]);
                }
                let diagnostic = primary(response);
                if let Some(want) = case.get("diagnostic") {
                    // Classic の expected は 1 つの文字列。主診断の expected にそれが含まれるかを見る。
                    let observed = diagnostic.map_or(Value::Null, |d| {
                        let contains = d["expected"].as_array().is_some_and(|all| all.contains(&want["expected"]));
                        json!({"kind": d["kind"], "offset": d["offset"],
                            "expected": if contains { want["expected"].clone() } else { d["expected"].clone() }})
                    });
                    cmp.check("diagnostic", want, &observed);
                } else {
                    cmp.check(
                        "diagnostic",
                        &Value::Null,
                        diagnostic.unwrap_or(&Value::Null),
                    );
                }
                if !cmp.0.is_empty() {
                    failures.push(format!(
                        "{name}/{} {mode_name}: {}",
                        case["id"].as_str().unwrap(),
                        serde_json::to_string(&cmp.0).unwrap()
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{backend}: Classic と異なります\n{}",
        failures.join("\n")
    );
}

/// `full.tsv` の `UBNF:` の行。`"😀\r\n" X 'c'` を `"😀\r\nc"` で解析し、X は `@predicate R ::= shape` の規則。
/// callback は `oneOf:c` とその補集合で、候補が "c" のときだけ（補集合では "c" でないときだけ）受理する。
#[test]
fn semantic_predicate_full_input_ubnf_rows_match_classic() {
    let fixtures = Fixtures::load();
    let table = fixtures.text("semantic-predicate/full.tsv");
    let rows: Vec<Vec<&str>> = table
        .lines()
        .filter(|line| line.starts_with("UBNF:"))
        .map(|line| line.split('\t').collect())
        .collect();
    assert_eq!(rows.len(), 2);
    let (backend, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let body = match row[0] {
            "UBNF:Choice[LA,z]" => "C_AHEAD | 'z'",
            "UBNF:Chain[LA]" => "C_AHEAD",
            other => panic!("未知の行: {other}"),
        };
        let source = format!(
            "grammar Full {{\n  @ubnf: v2\n  @package: org.example.semanticpredicate\n  token C_AHEAD = LOOKAHEAD('c')\n\
  @root\n  Start ::= '😀\\r\\n' R 'c';\n  @predicate('p')\n  R ::= {body};\n}}\n"
        );
        let ir = compile(&source).unwrap_or_else(|e| panic!("{e}\n{source}"));
        // 候補 "c" の行は oneOf:c で受理、補集合（const:false 相当の oneOf:z）で拒否。空の候補はその逆。
        let inputs = [
            (json!("😀\r\nc"), json!({"p": "oneOf:c"})),
            (json!("😀\r\nc"), json!({"p": "oneOf:"})),
        ];
        // root に mapping の無い文法の AST の表し方は言語別の既存差（`exchange_both`）。この表は候補と成否を
        // 比べるので、入口を明示して AST を共有契約から外す。
        let (responses, mismatched) = run_group(
            &scratch.0,
            java.as_deref(),
            &format!("full-{index}"),
            &ir,
            Some("Start"),
            &inputs,
        );
        failures.extend(mismatched);
        let (text, start) = row[1].split_once('@').unwrap();
        let text = if text == "~" { "" } else { text };
        let start: u64 = start.parse().unwrap();
        let want = json!([[text, start, start + text.chars().count() as u64]]);
        for (n, accepting) in [(0, text == "c"), (1, text.is_empty())] {
            for (mode, (mode_name, _)) in MODES.iter().enumerate() {
                let response = &responses[&(n * MODES.len() + mode)];
                let mut cmp = Comparison::default();
                cmp.check("accepted", &json!(accepting), &response["allConsumed"]);
                cmp.check("candidates", &want, &candidates(response));
                if !cmp.0.is_empty() {
                    failures.push(format!(
                        "{} #{n} {mode_name}: {}",
                        row[0],
                        serde_json::to_string(&cmp.0).unwrap()
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{backend}: Classic と異なります\n{}",
        failures.join("\n")
    );
}
