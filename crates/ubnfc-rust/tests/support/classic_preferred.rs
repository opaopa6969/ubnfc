//! #189: 写像された候補の snapshot を、固定 Classic の候補の表（`candidates` / `select` を持つ 5 つの表）と
//! 比べる。通常の Rust テストと Maven（`UBNFC_CLASSIC_JAVA_CLASSES`）から同じ手順で動く。
//!
//! 表の `candidates` は、木の preorder の [単純名, 深さ, 開始 CP, 終わり CP, 評価値]、`select` は
//! `select("Item")` の番号、`default` は名前を指定しない選択の番号（省略は 0）。

use super::adapters::{backend_and_java, crlf, Fixtures};
use super::*;

/// 23 文法は preferred-ast、残りは候補の深さを持つ結合演算子・family の表。
const CORPORA: [(&str, usize); 5] = [
    ("preferred-ast", 23),
    ("associative-projection", 21),
    ("associative-delimiters", 7),
    ("associative-nullable-delimiters", 6),
    ("family-projection", 9),
];
/// D-074（数値の capture は原文の字句）による既決の差。Classic は Java の int・Rust の i32 への変換で写像に
/// 失敗する（`stage: map`）。ubnfc は字句を値にするので候補を 1 つ作る。
const NUMERIC_TEXT: [(&str, &str); 1] = [("preferred-ast/NumericFailure", "😀2147483648")];
/// Classic の `eval` が節点の値でなく計算の結果を返すため、評価値を比べない文法。
const COMPUTED: [&str; 3] = [
    "associative-projection/AutomaticSpine",
    "associative-projection/DirectMappedOperands",
    "associative-projection/NestedLiteralOperand",
];
/// #230: 写像された規則と混ざる literal の左 operand。Classic は文字列のまま、ubnfc は leafFallback で包む
/// （`B(a,…)` が `B(L:a,…)`）。#189 の前からの差。
const LITERAL_LEAF: &str = "associative-projection/MixedRightOperands";
/// Classic の既定の優先名を指定しない選択と同じになる名前（Java の `isBlank` と、無い名前）。
const BLANK: [&str; 4] = ["", " ", "\u{2003}", "Missing"];
const MAPPED_MODES: [(&str, &[(&str, bool)]); 3] = [
    ("default", &[]),
    ("memo-off", &[("memo", false)]),
    ("fast", &[("scan", true)]),
];

fn snapshots_ir(source: &str) -> Result<GrammarIr, PipelineError> {
    pipeline::compile_preferred(
        "/virtual/classic.ubnf",
        &|path| {
            (path == Path::new("/virtual/classic.ubnf"))
                .then(|| source.to_owned())
                .ok_or_else(|| io::ErrorKind::NotFound.into())
        },
        false,
    )
    .map(|compiled| compiled.ir)
}

/// Classic の `eval` と同じ綴りの評価値。決まらなければ `None`。
fn evaluation(label: &str, ast: &Value) -> Option<String> {
    let Value::Object(_) = ast else {
        return ast.as_str().map(str::to_owned);
    };
    let fields = ast["fields"].as_object()?;
    let item = |v: &Value| evaluation(label, v);
    if let Some(op) = fields.get("op") {
        let list = |v: &Value| {
            v.as_array()
                .unwrap()
                .iter()
                .map(item)
                .collect::<Option<Vec<_>>>()
                .map(|v| v.join("|"))
        };
        if fields["left"].is_null() {
            return Some(format!("L:{}", list(op)?));
        }
        let name = ast["type"].as_str()?.rsplit('.').next()?;
        return Some(format!(
            "{}({},{},{})",
            &name[..1],
            item(&fields["left"])?,
            list(op)?,
            list(&fields["right"])?
        ));
    }
    if fields.len() == 1 {
        let value = item(fields.values().next()?)?;
        let prefix = if label.contains("/Mixed") && label.ends_with("Spine") {
            "F:"
        } else {
            ""
        };
        return Some(format!("{prefix}{value}"));
    }
    fields.is_empty().then(|| "empty".to_owned())
}

struct Row {
    label: String,
    mode: String,
    grammar: String,
    entry: Option<String>,
    input: String,
    limits: Value,
    expected: Value,
}

/// 要求の表を 1 つの consumer で動かし、`check` に渡す。
fn exchange(executable: &runner::Executable, rows: &[(Row, Value)]) -> Vec<Value> {
    let requests: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(id, (row, options))| {
            let mut options = options.clone();
            options["lexical"] = json!(false);
            options["scope"] = json!(false);
            let mut mapped = row.limits.clone();
            mapped["select"] = json!([null, BLANK[0], BLANK[1], BLANK[2], BLANK[3], "Item"]);
            options["mapped"] = mapped;
            json!({"id": id, "grammar": row.grammar, "entry": row.entry, "input": row.input,
                "options": options, "observations": {}})
        })
        .collect();
    let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
    assert_eq!(responses.len(), rows.len(), "全要求への応答が必要");
    responses
        .into_iter()
        .zip(rows)
        .map(|((_, response), (row, _))| {
            assert!(
                response.get("error").is_none(),
                "{} {:?}: {response}",
                row.label,
                row.input
            );
            response
        })
        .collect()
}

/// 1 文法ぶんの比較の結果。
#[derive(Default)]
struct Outcome {
    failures: Vec<String>,
    compared: usize,
    numeric: usize,
}

#[test]
fn preferred_candidates_match_classic() {
    let fixtures = Fixtures::load();
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut groups = Vec::new();
    for (corpus, count) in CORPORA {
        let table = fixtures.json(&format!("{corpus}/cases.json"));
        let rows = table.as_array().unwrap();
        assert_eq!(rows.len(), count, "{corpus}");
        groups.extend(rows.iter().map(|group| (corpus, group.clone())));
    }
    // 文法ごとに consumer を compile するので、4 本で分ける。結果は文法の順にまとめる。
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut outcomes: Vec<(usize, Outcome)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((corpus, group)) = groups.get(index) else {
                            return done;
                        };
                        let folder = scratch.0.join(index.to_string());
                        fs::create_dir(&folder).unwrap();
                        done.push((index, compare(corpus, group, &folder, java.as_deref())));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    outcomes.sort_by_key(|(index, _)| *index);
    assert_eq!(outcomes.len(), groups.len());
    assert_eq!(
        outcomes.iter().map(|(_, o)| o.numeric).sum::<usize>(),
        MAPPED_MODES.len()
    );
    let compared: usize = outcomes.iter().map(|(_, o)| o.compared).sum();
    let failures: Vec<_> = outcomes.into_iter().flat_map(|(_, o)| o.failures).collect();
    assert!(
        failures.is_empty(),
        "{} / {compared} 件\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn compare(corpus: &str, group: &Value, folder: &Path, java: Option<&Path>) -> Outcome {
    let mut out = Outcome::default();
    let name = group["name"].as_str().unwrap();
    let label = format!("{corpus}/{name}");
    let source = group["grammar"].as_str().unwrap();
    let ir = snapshots_ir(source).unwrap_or_else(|e| panic!("{label}: {e}"));
    let executable = match generate(&to_canonical_json(&ir), folder, java) {
        Ok(executable) => executable,
        Err(error) => {
            out.failures.push(format!("{label}: 生成 {error}"));
            return out;
        }
    };
    let lexing: &[&str] = if source.contains("@tokenStream") {
        &["DIRECT", "TRIVIA_CACHE", "TOKENS_LAZY", "TOKENS_EAGER"]
    } else {
        &["DIRECT"]
    };
    let mut rows = Vec::new();
    for lexing in lexing {
        for (mode, flags) in MAPPED_MODES {
            for case in group["cases"].as_array().unwrap() {
                let mut options = json!({"lexingMode": lexing});
                if group["bindings"] == true {
                    options["bindings"] = json!({"ubnf.name.names.version": ["v1"],
                        "ubnf.name.names.type": ["T"], "ubnf.name.names.value": []});
                }
                for (key, value) in flags {
                    options[key] = json!(value);
                }
                rows.push((
                    Row {
                        label: label.clone(),
                        mode: format!("{lexing} {mode}"),
                        grammar: name.to_owned(),
                        entry: None,
                        input: case["input"].as_str().unwrap().to_owned(),
                        limits: json!({}),
                        expected: case.clone(),
                    },
                    options,
                ));
            }
        }
    }
    let responses = exchange(&executable, &rows);
    let mut previous: Option<Value> = None;
    for ((row, _), response) in rows.iter().zip(&responses) {
        out.compared += 1;
        let mapped = &response["mapped"];
        let failures = &mut out.failures;
        let mut check = |what: &str, actual: Value, expected: Value| {
            if actual != expected {
                failures.push(format!(
                    "{} {:?} {}: {what} Classic {expected} / ubnfc {actual}",
                    row.label, row.input, row.mode
                ));
            }
        };
        // 前の snapshot は、後の解析のあとも変わらない。
        if let Some(previous) = previous.replace(mapped.clone()) {
            check("retained", response["mappedRetained"].clone(), previous);
        }
        if NUMERIC_TEXT.contains(&(row.label.as_str(), row.input.as_str())) {
            assert_eq!(row.expected["stage"], "map");
            out.numeric += 1;
            check(
                "D-074",
                mapped["candidates"][0]["ast"]["fields"]["value"].clone(),
                json!("2147483648"),
            );
            continue;
        }
        if let Some(stage) = row.expected.get("stage") {
            check("stage", mapped["stage"].clone(), stage.clone());
            continue;
        }
        let Some(candidates) = mapped["candidates"].as_array() else {
            check(
                "candidates",
                mapped.clone(),
                row.expected["candidates"].clone(),
            );
            continue;
        };
        let text: Vec<char> = row.input.chars().collect();
        let mut observed = Vec::new();
        let mut expected = Vec::new();
        for (index, want) in row.expected["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            let found = candidates.get(index).cloned().unwrap_or(Value::Null);
            observed.push(json!([
                found["name"],
                found["depth"],
                found["span"][0],
                found["span"][1]
            ]));
            expected.push(json!([want[0], want[1], want[2], want[3]]));
            let [start, end] = [2, 3].map(|i| want[i].as_u64().unwrap() as usize);
            check(
                "text",
                found["text"].clone(),
                json!(text[start..end].iter().collect::<String>()),
            );
            if found["ast"].is_object() {
                check(
                    "ast.span",
                    found["ast"]["span"].clone(),
                    found["span"].clone(),
                );
                let last = |v: &Value| v.as_str().map(|n| n.rsplit('.').next().unwrap().to_owned());
                check(
                    "ast.type",
                    json!(last(&found["ast"]["type"])),
                    found["name"].clone(),
                );
            }
            let value = want[4].as_str().unwrap();
            if COMPUTED.contains(&row.label.as_str()) || value == "pair" {
                continue;
            }
            let actual = match value.strip_prefix("items=") {
                Some(_) => found["ast"]["fields"]["items"]
                    .as_array()
                    .map(|v| format!("items={}", v.len())),
                None => evaluation(&row.label, &found["ast"]),
            };
            let actual = actual.map(|v| {
                if row.label.ends_with("/RootEnum") {
                    v.to_uppercase()
                } else {
                    v
                }
            });
            let value = if row.label == LITERAL_LEAF {
                value.replace("(a,", "(L:a,")
            } else {
                value.to_owned()
            };
            check("eval", json!(actual), json!(value));
        }
        if candidates.len() != expected.len() {
            observed.push(json!(candidates.len()));
        }
        check("candidates", json!(observed), json!(expected));
        let default = row.expected.get("default").cloned().unwrap_or(json!(0));
        check("default", mapped["default"].clone(), default.clone());
        let mut select = vec![default; 5];
        select.push(row.expected["select"].clone());
        check("select", mapped["select"].clone(), json!(select));
    }
    out
}

/// 再帰する候補の文法。`Item` の深さは `R` から 3、`Item` の中の `R` は 4。
const NESTED: &str = "grammar Nested { @whitespace: javaStyle @root @mapping(List, params=[items]) R ::= '(' { Item @items } ')'; \
    @mapping(Item, params=[value, inner]) Item ::= 'x' @value [ ':' R @inner ]; }";

/// 上限（ちょうどは成功、1 つ小さいと失敗）・規則を入口にした snapshot・CRLF・空と不完全な入力。候補の
/// 深さは、全部の mode で同じ。範囲は通常の AST と同じで、省略できる要素の前の空白を含む。
#[test]
fn preferred_limits_entries_and_newlines() {
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let ir = snapshots_ir(NESTED).unwrap();
    let executable = generate(&to_canonical_json(&ir), &scratch.0, java.as_deref()).unwrap();
    let nested = json!([
        ["List", 0, 0, 9],
        ["Item", 3, 1, 3],
        ["Item", 3, 3, 8],
        ["List", 7, 5, 8],
        ["Item", 10, 6, 7]
    ]);
    let limit = json!("limit");
    let parse = json!("parse");
    // (entry, 入力, 上限, 候補か段)。projection の作業量は 1 + 2 + 2 + 3 + 4。
    let cases = [
        (None, "(x x:(x))".to_owned(), json!({}), nested.clone()),
        (
            None,
            "(x x:(x))".to_owned(),
            json!({"candidates": 5, "projectionWork": 12}),
            nested,
        ),
        (
            None,
            "(x x:(x))".to_owned(),
            json!({"candidates": 4}),
            limit.clone(),
        ),
        (
            None,
            "(x x:(x))".to_owned(),
            json!({"projectionWork": 11}),
            limit.clone(),
        ),
        (
            None,
            "()".to_owned(),
            json!({"candidates": 0}),
            limit.clone(),
        ),
        (None, "()".to_owned(), json!({"projectionWork": 0}), limit),
        (None, "()".to_owned(), json!({}), json!([["List", 0, 0, 2]])),
        (
            None,
            crlf("(x\nx)"),
            json!({}),
            json!([["List", 0, 0, 6], ["Item", 3, 1, 4], ["Item", 3, 4, 5]]),
        ),
        (
            Some("Item"),
            "x:(x)".to_owned(),
            json!({}),
            json!([["Item", 0, 0, 5], ["List", 4, 2, 5], ["Item", 7, 3, 4]]),
        ),
        (
            Some("R"),
            "(x)".to_owned(),
            json!({}),
            json!([["List", 0, 0, 3], ["Item", 3, 1, 2]]),
        ),
        (None, String::new(), json!({}), parse.clone()),
        (None, "(x".to_owned(), json!({}), parse.clone()),
        (None, "(x))".to_owned(), json!({}), parse.clone()),
        (Some("Item"), "(x)".to_owned(), json!({}), parse),
    ];
    let mut rows = Vec::new();
    for (mode, flags) in MAPPED_MODES {
        for (entry, input, limits, expected) in &cases {
            let mut options = json!({"lexingMode": "DIRECT"});
            for (key, value) in flags {
                options[key] = json!(value);
            }
            rows.push((
                Row {
                    label: "nested".to_owned(),
                    mode: mode.to_owned(),
                    grammar: "Nested".to_owned(),
                    entry: entry.map(str::to_owned),
                    input: input.clone(),
                    limits: limits.clone(),
                    expected: expected.clone(),
                },
                options,
            ));
        }
    }
    let mut failures = Vec::new();
    for ((row, _), response) in rows.iter().zip(exchange(&executable, &rows)) {
        let mapped = &response["mapped"];
        let actual = match mapped["candidates"].as_array() {
            Some(found) => found
                .iter()
                .map(|c| json!([c["name"], c["depth"], c["span"][0], c["span"][1]]))
                .collect(),
            None => mapped["stage"].clone(),
        };
        if actual != row.expected {
            failures.push(format!(
                "{:?} {:?} {} {}: 期待 {} / 実際 {mapped}",
                row.entry, row.input, row.mode, row.limits, row.expected
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// 候補 snapshot を使わない要求の応答は、通常の生成物と同じ（成功・失敗・診断・AST・字句）。
#[test]
fn preferred_generation_keeps_ordinary_results() {
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut requests = Vec::new();
    for (_, flags) in MODES {
        for input in ["(x x:(x))", "()", "", "(x", "(x))", "(x\r\nx:y)"] {
            for entry in [None, Some("Item")] {
                let mut options = json!({"lexical": true, "scope": false, "lexingMode": "DIRECT"});
                for (key, value) in flags {
                    options[key] = json!(value);
                }
                requests.push(json!({"id": requests.len(), "grammar": "Nested", "entry": entry, "input": input,
                    "options": options, "observations": {}}));
            }
        }
    }
    let [plain, preferred] = [
        ("plain", compile(NESTED).unwrap()),
        ("preferred", snapshots_ir(NESTED).unwrap()),
    ]
    .map(|(name, ir)| {
        let folder = scratch.0.join(name);
        fs::create_dir(&folder).unwrap();
        let executable = generate(&to_canonical_json(&ir), &folder, java.as_deref()).unwrap();
        let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
        responses.into_values().collect::<Vec<_>>()
    });
    assert_eq!(plain.len(), requests.len());
    for ((request, plain), preferred) in requests.iter().zip(plain).zip(preferred) {
        for (key, value) in plain.as_object().unwrap() {
            assert_eq!(preferred.get(key), Some(value), "{key} {request}");
        }
        assert_eq!(plain, preferred, "{request}");
    }
}

/// 呼出し位置・候補の表を書き換えた IR は、両 backend の IR 検証が拒否する。ubnfc は外から CST を渡す
/// 入口を持たないので、Classic の「別の文法・不正な CST の拒否」に当たる検査はこの表だけ。
#[test]
fn tampered_preferred_projections_are_rejected_by_both_backends() {
    use ubnfc_front::ir::RequiredFeature;
    let source = "grammar G { @root @mapping(P, params=[items]) R ::= { A } @items; \
        @mapping(I, params=[text]) A ::= 'a' @text; @skip S ::= 's'; }";
    let ir = snapshots_ir(source).unwrap();
    type Tamper = fn(&mut GrammarIr);
    fn projection(ir: &mut GrammarIr) -> &mut ubnfc_front::ir::SourceProjection {
        ir.semantics.source_projection.as_mut().unwrap()
    }
    let cases: [(&str, Tamper); 8] = [
        ("feature", |ir| {
            ir.required_features
                .retain(|f| *f != RequiredFeature::PreferredSnapshots)
        }),
        ("fingerprint", |ir| {
            projection(ir).fingerprint = "0".repeat(16)
        }),
        ("missing", |ir| projection(ir).call_sites.clear()),
        ("zero", |ir| projection(ir).call_sites[0].depth = 0),
        ("deep", |ir| {
            projection(ir).call_sites[0].sole_depth = Some(4097)
        }),
        ("duplicate", |ir| {
            let site = projection(ir).call_sites[0].clone();
            projection(ir).call_sites.push(site);
        }),
        ("order", |ir| projection(ir).candidate_rules.reverse()),
        ("skip", |ir| {
            let skipped = ir
                .semantics
                .rules
                .iter()
                .find(|r| r.skip)
                .unwrap()
                .symbol_id
                .clone();
            projection(ir)
                .candidate_rules
                .push(ubnfc_front::ir::SourceCandidate {
                    name: None,
                    rule_id: skipped,
                });
        }),
    ];
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (case, tamper) in cases {
        let mut tampered = ir.clone();
        tamper(&mut tampered);
        if case != "fingerprint" {
            // fingerprint だけで落ちないように合わせる。
            let projection = projection(&mut tampered);
            projection.fingerprint = projection.expected_fingerprint();
        }
        let serialized = serde_json::to_string(&tampered).unwrap();
        let accepted = ubnfc_front::ir::from_json(&serialized)
            .is_ok_and(|ir| ubnfc_rust::emit(&ir, &Default::default()).is_ok());
        if accepted {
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
