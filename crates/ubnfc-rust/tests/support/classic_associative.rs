//! #190・#191: 区切りを持つ左結合の固定 Classic fixture を、通常の Rust テストと
//! Maven（`UBNFC_CLASSIC_JAVA_CLASSES`）から同じ手順で比べる。
//!
//! Classic の表は「写像した節点ごとの型・CP 範囲・評価値」と「失敗の最遠の位置」を持つ。評価値は
//! `型の頭文字(left,op の | 区切り,right の | 区切り)`、合成した literal の葉は `L:literal` で、
//! ここでは AST の全 field から同じ文字列を組み立てて比べる（数値の capture は D-074 の原文字列）。

use super::adapters::{backend_and_java, crlf, Fixtures};
use super::*;

const TOKEN_MODES: [&str; 4] = ["DIRECT", "TRIVIA_CACHE", "TOKENS_LAZY", "TOKENS_EAGER"];
const DIAGNOSTICS_OFF: (&str, &[(&str, bool)]) = ("diagnostics-off", &[("diagnostics", false)]);

fn value(node: &Value) -> String {
    match node {
        Value::String(text) => text.clone(),
        Value::Object(_) => {
            let fields = &node["fields"];
            let list = |name: &str| {
                fields[name]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(value)
                    .collect::<Vec<_>>()
            };
            if fields["left"].is_null() {
                assert!(list("right").is_empty(), "{node}");
                return format!("L:{}", list("op").join("|"));
            }
            format!(
                "{}({},{},{})",
                &node["type"].as_str().unwrap()[..1],
                value(&fields["left"]),
                list("op").join("|"),
                list("right").join("|")
            )
        }
        other => panic!("結合演算子の値ではありません: {other}"),
    }
}

/// 合成した葉を除く写像の節点を、原文の順（親が先）に並べる。
fn nodes(node: &Value, out: &mut Vec<Value>) {
    match node {
        Value::Array(items) => items.iter().for_each(|item| nodes(item, out)),
        Value::Object(_) if !node["fields"]["left"].is_null() => {
            out.push(json!([
                node["type"],
                node["span"][0],
                node["span"][1],
                value(node)
            ]));
            nodes(&node["fields"]["left"], out);
            nodes(&node["fields"]["right"], out);
        }
        _ => {}
    }
}

fn corpus_matches(directory: &str, grammars: usize, inputs: usize) {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json(&format!("{directory}/cases.json"));
    let groups = corpus.as_array().unwrap();
    let count = groups
        .iter()
        .map(|g| g["cases"].as_array().unwrap().len())
        .sum::<usize>();
    assert_eq!((groups.len(), count), (grammars, inputs));
    groups_match(groups);
}

fn groups_match(groups: &[Value]) {
    let (_, java) = backend_and_java();
    let scratch = Scratch::new().unwrap();
    let mut failures = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let name = group["name"].as_str().unwrap();
        let source = group["grammar"].as_str().unwrap();
        let ir = compile(source).unwrap_or_else(|e| panic!("{name}: {e}"));
        let folder = scratch.0.join(index.to_string());
        fs::create_dir(&folder).unwrap();
        let executable = generate(&to_canonical_json(&ir), &folder, java.as_deref()).unwrap();
        // 空入力は Classic の表に無い。どの文法も left を必ず読むので先頭で失敗する。
        let empty = json!({"input": "", "stage": "parse", "parseCp": 0, "primaryCp": 0});
        let rows: Vec<_> = group["cases"]
            .as_array()
            .unwrap()
            .iter()
            .chain([&empty])
            .collect();
        let modes: &[&str] = if source.contains("@tokenStream") {
            &TOKEN_MODES
        } else {
            &["DIRECT"]
        };
        let mut requests = Vec::new();
        let mut scenarios = Vec::new();
        for mode in modes {
            for (optimization, flags) in MODES.into_iter().chain([DIAGNOSTICS_OFF]) {
                for row in &rows {
                    let mut options = json!({"lexical": true, "scope": false});
                    if modes.len() > 1 {
                        options["lexingMode"] = json!(mode);
                    }
                    for (key, value) in flags {
                        options[key] = json!(value);
                    }
                    requests.push(json!({"id": requests.len(), "grammar": name, "entry": null,
                        "input": row["input"], "options": options, "observations": {}}));
                    scenarios.push((mode, optimization, row));
                }
            }
        }
        let responses = runner::exchange(&executable.program, &executable.args, &requests).unwrap();
        assert_eq!(
            responses.len(),
            requests.len(),
            "{name}: 全要求への応答が必要"
        );
        for ((mode, optimization, row), (_, response)) in scenarios.into_iter().zip(&responses) {
            let mut check = |what: &str, actual: Value, expected: &Value| {
                if actual != *expected {
                    failures.push(format!("{name} {} {mode} {optimization}: {what} Classic {expected} / ubnfc {actual}", row["input"]));
                }
            };
            let accepted = row["stage"] != "parse";
            check(
                "accepted",
                response["allConsumed"].clone(),
                &json!(accepted),
            );
            if accepted {
                let mut observed = Vec::new();
                nodes(&response["ast"], &mut observed);
                let expected: Vec<_> = row["candidates"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| json!([c[0], c[2], c[3], c[4]]))
                    .collect();
                check("ast", json!(observed), &json!(expected));
            } else {
                let diagnostic = &response["diagnostics"][0];
                // Classic の定義: primaryCp は主位置、parseCp は主位置と記録済みの失敗の大きいほう
                // （余剰入力で止まったときは消費の終わりより前の失敗だけが記録されていることがある）。
                let offset = diagnostic["offset"].as_u64().unwrap();
                let farthest = diagnostic["farthestOffset"].as_u64().unwrap().max(offset);
                for (what, observed) in [("parseCp", farthest), ("primaryCp", offset)] {
                    if let Some(expected) = row.get(what) {
                        check(what, json!(observed), expected);
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} 件\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// 拒否の表。Classic の Java / native 生成器の本文は code を持たないので、拒否する段階と code を固定する。
fn invalid_shapes_are_rejected(directory: &str, expected: &[(&str, &str)]) {
    let fixtures = Fixtures::load();
    let corpus = fixtures.json(&format!("{directory}/invalid-cases.json"));
    let mut observed = Vec::new();
    for group in corpus.as_array().unwrap() {
        for source in [
            group["grammar"].as_str().unwrap().to_owned(),
            crlf(group["grammar"].as_str().unwrap()),
        ] {
            let error = compile(&source).expect_err("Classic は生成前に拒否する");
            observed.push((
                group["name"].as_str().unwrap().to_owned(),
                error["diagnostics"][0]["code"].as_str().unwrap().to_owned(),
            ));
        }
    }
    let expected: Vec<_> = expected
        .iter()
        .flat_map(|(n, c)| {
            [
                ((*n).to_owned(), (*c).to_owned()),
                ((*n).to_owned(), (*c).to_owned()),
            ]
        })
        .collect();
    assert_eq!(observed, expected);
}

#[test]
fn associative_delimiters_match_classic() {
    corpus_matches("associative-delimiters", 7, 27);
}

#[test]
fn associative_delimiter_shapes_are_rejected_like_classic() {
    invalid_shapes_are_rejected(
        "associative-delimiters",
        &[("CapturedTailDelimiter", "E-MAPPING-UNLISTED-CAPTURE")],
    );
}

/// 区切りは実行する式に残り、最適化の段（正規形だけ）には載らない。
#[test]
fn associative_delimiters_stay_in_the_executed_expressions() {
    let body = |prefix: &str, suffix: &str| {
        format!(
            "grammar G {{ @package: p @whitespace: none @root @mapping(B, params=[left,op,right]) @leftAssoc @precedence(level=1) \
             R ::= {prefix} Item @left {{ Op @op Item @right }} {suffix}; Item ::= 'a'; Op ::= '+'; }}"
        )
    };
    let operators = |source: &str| {
        let ir = compile(source).unwrap();
        let literals = ir
            .semantics
            .expressions
            .iter()
            .filter(|e| matches!(e.node, ubnfc_front::ir::ExprNode::Literal { .. }))
            .count();
        (
            ir.semantics
                .rules
                .iter()
                .filter(|r| r.operator.is_some())
                .count(),
            literals,
        )
    };
    assert_eq!(operators(&body("", "")), (1, 2));
    assert_eq!(operators(&body("'('", "')'")), (0, 4));
}

#[test]
fn associative_nullable_delimiters_match_classic() {
    corpus_matches("associative-nullable-delimiters", 6, 27);
}

#[test]
fn associative_nullable_delimiter_shapes_are_rejected_like_classic() {
    invalid_shapes_are_rejected(
        "associative-nullable-delimiters",
        &[
            ("TwoSemanticRepeats", "E-LOWER-OPERATOR-SHAPE"),
            ("UnboundSemanticPrefix", "E-MAPPING-UNLISTED-CAPTURE"),
        ],
    );
}

/// Classic の表に無い区切りの巻戻し: literal の列が途中まで一致して失敗したら、区切りの前の位置に戻る。
#[test]
fn partially_matched_nullable_delimiters_roll_back() {
    let grammar = "grammar Rollback { @package: p @whitespace: none @root @mapping(Binary, params=[left,op,right]) \
        @leftAssoc @precedence(level=10) Root ::= ['<' '!'] '<' @left { { ',' ';' } '+' @op [ ':' '=' ] ':' @right }; }";
    groups_match(&[json!({"name": "Rollback", "grammar": grammar, "cases": [
        {"input": "<", "candidates": [["Binary", 0, 0, 1, "B(<,,)"]]},
        {"input": "<!<", "candidates": [["Binary", 0, 0, 3, "B(<,,)"]]},
        {"input": "<,;,;+:=:", "candidates": [["Binary", 0, 0, 9, "B(<,+,:)"]]},
        {"input": "<+:", "candidates": [["Binary", 0, 0, 3, "B(<,+,:)"]]},
        {"input": "<,;,+:", "stage": "parse", "primaryCp": 1, "parseCp": 4},
        {"input": "<!", "stage": "parse", "primaryCp": 2, "parseCp": 2},
    ]})]);
}

/// 開放しない形: 一般の helper・選択・入れ子の区切り、捕捉の無い反復の重なり、正規形でない右結合。
#[test]
fn general_associative_delimiters_stay_rejected() {
    let code = |assoc: &str, body: &str| {
        let source = format!(
            "grammar G {{ @package: p @whitespace: none @root @mapping(B, params=[left,op,right]) {assoc} @precedence(level=1) \
             R ::= {body}; Open ::= '('; }}"
        );
        match compile(&source) {
            Ok(_) => "accepted".to_owned(),
            Err(error) => error["diagnostics"][0]["code"].as_str().unwrap().to_owned(),
        }
    };
    let tail = "'a' @left { '+' @op 'a' @right }";
    for (prefix, expected) in [
        ("", "accepted"),
        ("['(' '<']", "accepted"),
        ("{ '(' }", "accepted"),
        ("Open", "E-LOWER-OPERATOR-SHAPE"),
        ("[Open]", "E-LOWER-OPERATOR-SHAPE"),
        ("('(' | '<')", "E-LOWER-OPERATOR-SHAPE"),
        ("['(' | '<']", "E-LOWER-OPERATOR-SHAPE"),
        ("['(' ['<']]", "E-LOWER-OPERATOR-SHAPE"),
        ("{ ['('] '<' }", "E-LOWER-OPERATOR-SHAPE"),
        ("'('+", "E-LOWER-OPERATOR-SHAPE"),
    ] {
        assert_eq!(
            code("@leftAssoc", &format!("{prefix} {tail}")),
            expected,
            "{prefix}"
        );
    }
    assert_eq!(
        code("@rightAssoc", "['('] 'a' @left { '+' @op R @right }"),
        "E-RIGHTASSOC-NONCANONICAL"
    );
}
