//! Classic 由来の観測を、生成 driver の wire 形式と比較する。

use serde_json::{json, Value};
use std::collections::BTreeMap;

pub type Differences = BTreeMap<String, BTreeMap<String, Value>>;

#[derive(Default)]
pub struct Comparison(pub BTreeMap<String, Value>);

impl Comparison {
    pub fn check(&mut self, name: impl Into<String>, expected: &Value, actual: &Value) {
        if expected != actual {
            self.0
                .insert(name.into(), json!({"classic": expected, "ubnfc": actual}));
        }
    }
}

/// 拒否だけを並べた表（`{id, grammar, code, startCP, endCP}`）を、名前付き文法の拒否の形へ揃える。
/// 位置の無い `{name, grammar, code, nativeMessage}`（unique-longest）は、Classic の試験と同じく
/// 「その code が診断に含まれる」ことを比べる（`anyOf`）。
pub fn normalize_group(group: Value) -> Value {
    if group.get("nativeMessage").is_some() && group.get("cases").is_none() {
        return json!({
            "name": group["name"],
            "grammar": group["grammar"],
            "status": "reject",
            "error": {"stage": "frontend", "code": group["code"], "anyOf": true},
        });
    }
    if group.get("name").is_some() || group.get("code").is_none() {
        return group;
    }
    json!({
        "name": group["id"],
        "grammar": group["grammar"],
        "status": "reject",
        "error": {"stage": "frontend", "code": group["code"], "start": group["startCP"], "end": group["endCP"]},
    })
}

pub fn expected_front(group: &Value) -> Value {
    if group["status"] == "reject" {
        group["error"].clone()
    } else {
        json!({"stage": "generated"})
    }
}

/// Classic の frontend は構文解析と名前解決の共通段階。ubnfc の細分類は実測値に残す。
pub fn front_matches(source: &str, classic: &Value, actual: &Value) -> bool {
    if classic["anyOf"] == true {
        return matches!(
            actual["stage"].as_str(),
            Some("syntax" | "resolve" | "validate")
        ) && actual["diagnostics"]
            .as_array()
            .is_some_and(|all| all.iter().any(|d| d["code"] == classic["code"]));
    }
    let stage = match actual["stage"].as_str().unwrap() {
        "syntax" | "resolve" => "frontend",
        stage => stage,
    };
    if classic["stage"] != stage {
        return false;
    }
    let Some([diagnostic]) = actual["diagnostics"].as_array().map(Vec::as_slice) else {
        return false;
    };
    if classic["code"] != diagnostic["code"]
        || classic
            .get("message")
            .is_some_and(|message| message != &diagnostic["message"])
    {
        return false;
    }
    let Some(start) = classic.get("start") else {
        return true;
    };
    if start != &diagnostic["span"][0] || classic["end"] != diagnostic["span"][1] {
        return false;
    }
    if classic.get("line").is_none() {
        return true;
    }
    let cp = start.as_u64().unwrap() as usize;
    let byte = source
        .char_indices()
        .nth(cp)
        .map_or(source.len(), |(byte, _)| byte);
    let (line, column) = ubnfc_front::syntax::SourceMap::new(source).line_col(byte);
    classic["line"] == line && classic["column"] == column
}

pub fn input(row: &Value) -> &str {
    row.get("input").unwrap_or(&row[0]).as_str().unwrap()
}

/// 項目が提供されている場合だけ比較する。配列の順番および AST の全フィールドを保持する。
fn declared(cmp: &mut Comparison, name: &str, expected: &Value, actual: &Value) {
    if let Some(value) = expected.get(name) {
        cmp.check(name, value, &actual[name]);
    }
}

fn diagnostic(cmp: &mut Comparison, expected: &Value, actual: &Value) {
    let diagnostics = actual["diagnostics"].as_array().unwrap();
    let primary = diagnostics
        .iter()
        .find(|entry| entry["origin"] == "Mapper.diagnose");
    if expected.is_null() {
        cmp.check("diagnostic", expected, primary.unwrap_or(&Value::Null));
    } else if let Some(object) = expected.as_object() {
        let observed = object
            .keys()
            .map(|key| {
                (
                    key.clone(),
                    primary
                        .and_then(|d| d.get(key))
                        .cloned()
                        .unwrap_or(Value::Null),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        cmp.check("diagnostic", expected, &Value::Object(observed));
    } else {
        cmp.check(
            "diagnostic",
            expected,
            &json!([primary.map(|d| &d["kind"]), primary.map(|d| &d["offset"])]),
        );
    }
}

fn check_status(row: &Value, actual: &Value, cmp: &mut Comparison) {
    let expected = &row["expected"];
    match expected["status"].as_str().unwrap() {
        "ok" => {
            cmp.check("allConsumed", &json!(true), &actual["allConsumed"]);
            cmp.check("ast", &expected["value"], &actual["ast"]);
            cmp.check("mappingError", &Value::Null, &actual["mappingError"]);
        }
        "syntax" => {
            cmp.check("allConsumed", &json!(false), &actual["allConsumed"]);
            cmp.check("ast", &Value::Null, &actual["ast"]);
            cmp.check("mappingError", &Value::Null, &actual["mappingError"]);
            let observed = actual["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["origin"] == "Mapper.diagnose")
                .map(|d| &d["offset"]);
            cmp.check(
                "diagnosticOffset",
                &expected["offset"],
                observed.unwrap_or(&Value::Null),
            );
        }
        "limit" => {
            let limit = actual["diagnostics"].as_array().unwrap().iter().any(|d| {
                d["expected"].as_array().is_some_and(|labels| {
                    labels.iter().any(|label| {
                        label
                            .as_str()
                            .is_some_and(|label| label.starts_with("maximum parse depth exceeded"))
                    })
                })
            });
            cmp.check("resourceLimit", &json!(true), &json!(limit));
        }
        status => panic!("未定義の fixture status: {status}"),
    }
}

pub fn compare(
    family: &str,
    group: &str,
    row: &Value,
    actual: &Value,
    java: bool,
    cmp: &mut Comparison,
) {
    if row.get("expected").is_some() {
        check_status(row, actual, cmp);
        return;
    }
    if let Some(prefix) = row.get("prefix") {
        cmp.check(
            "prefix",
            prefix,
            &json!([actual["accepted"], actual["consumed"], actual["matched"]]),
        );
    }
    let unique = matches!(family, "unique-longest" | "ambiguity-boundaries");
    if let Some(want) = if java {
        row.get("javaDiagnostic")
    } else {
        None
    }
    .or_else(|| row.get("diagnostic"))
    .filter(|_| !unique)
    {
        diagnostic(cmp, want, actual);
    }
    if family != "owned-capture" {
        declared(cmp, "ast", row, actual);
    }
    match family {
        "empty-literal" | "error-elements" => {
            cmp.check(
                "allConsumed",
                &json!(row["diagnostic"].is_null()),
                &actual["allConsumed"],
            );
            cmp.check("mappingError", &Value::Null, &actual["mappingError"]);
        }
        "zero-repeat" => {
            cmp.check("allConsumed", &row["accepted"], &actual["allConsumed"]);
            let expected = if row["accepted"] == true {
                json!({"type": "Value", "span": [0, row["valueEnd"]], "fields": {"item": {
                    "type": "Item", "span": [0, row["itemEnd"]], "fields": {}
                }}})
            } else {
                Value::Null
            };
            cmp.check("ast", &expected, &actual["ast"]);
            cmp.check("mappingError", &Value::Null, &actual["mappingError"]);
        }
        "numeric-captures" => numeric_capture(row, actual, cmp),
        "unique-longest" | "ambiguity-boundaries" => {
            // D-129: Classic の表は expected を 1 つの文字列で持つ。全入力解析の主診断の expected に
            // その文字列が含まれるかを、種類・位置とあわせて比べる。
            cmp.check("allConsumed", &row["accepted"], &actual["allConsumed"]);
            cmp.check("mappingError", &Value::Null, &actual["mappingError"]);
            let primary = actual["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["origin"] == "Mapper.diagnose");
            let observed = primary.map_or(Value::Null, |d| {
                let want = &row["diagnostic"]["expected"];
                let contains = d["expected"].as_array().is_some_and(|all| all.contains(want));
                json!({"kind": d["kind"], "offset": d["offset"], "expected": if contains { want.clone() } else { d["expected"].clone() }})
            });
            let expected = row.get("diagnostic").cloned().unwrap_or(Value::Null);
            cmp.check("diagnostic", &expected, &observed);
        }
        "owned-capture" => {
            // Classic の success は root の prefix 成功。全入力の受理は消費位置が入力長に届いたとき。
            // ubnfc の driver は AST を全入力解析でだけ返す（D-024）ので、prefix 成功の AST は照合しない。
            let length = input(row).chars().count();
            let whole = row["success"] == true && row["consumed"] == json!(length);
            cmp.check("accepted", &row["success"], &actual["accepted"]);
            cmp.check("allConsumed", &json!(whole), &actual["allConsumed"]);
            for field in ["consumed", "matched"] {
                cmp.check(field, &row[field], &actual[field]);
            }
            let ast = if whole { &row["ast"] } else { &Value::Null };
            cmp.check("ast", ast, &actual["ast"]);
            cmp.check("mappingError", &Value::Null, &actual["mappingError"]);
            if row["resource"] == true {
                let limit = actual["diagnostics"].as_array().unwrap().iter().any(|d| {
                    d["expected"].as_array().is_some_and(|labels| {
                        labels.iter().any(|label| {
                            label.as_str().is_some_and(|text| {
                                text.starts_with("maximum parse depth exceeded")
                            })
                        })
                    })
                });
                cmp.check("resourceLimit", &json!(true), &json!(limit));
            }
        }
        "cut-labeled-failure" | "auto-commit" => {
            // Classic の diagnose と同じ優先順位で、全入力解析の結果を 1 つの outcome に畳む（D-127）。
            let diagnostics = actual["diagnostics"].as_array().unwrap();
            let raised = diagnostics
                .iter()
                .find(|d| d["kind"] == "commit" || d["kind"] == "label");
            let recovery = diagnostics.iter().find(|d| d["origin"] == "recovery");
            let observed = if let Some(d) = raised {
                json!({"outcome": d["kind"], "offset": d["offset"], "message": d["expected"][0]})
            } else if let Some(d) = recovery {
                json!({"outcome": "recovery", "offset": d["offset"]})
            } else if actual["allConsumed"] == true {
                json!({"outcome": "success"})
            } else {
                json!({"outcome": "syntax"})
            };
            let mut expected = json!({"outcome": row["outcome"]});
            for key in ["offset", "message"] {
                if let Some(value) = row.get(key) {
                    expected[key] = value.clone();
                }
            }
            cmp.check("outcome", &expected, &observed);
        }
        "global-comment" | "rule-trivia" => {
            cmp.check("allConsumed", &row["accepted"], &actual["allConsumed"]);
        }
        "recovery" => {
            let spans: Vec<_> = actual["recoveries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| &r["span"])
                .collect();
            cmp.check("recoveries", &row["recoveries"], &json!(spans));
            if let Some(detail) = row.get("failureDetail") {
                diagnostic(cmp, detail, actual);
            }
        }
        "capture-equality" | "skip-mapping" => {
            cmp.check("allConsumed", &row["syntax"], &actual["allConsumed"]);
            let mapping = if actual["mappingError"].is_null() {
                if actual["allConsumed"] == true {
                    "ok"
                } else {
                    "none"
                }
            } else {
                "failure"
            };
            cmp.check("mapping", &row["mapping"], &json!(mapping));
        }
        "common-fields" => {
            cmp.check("allConsumed", &json!(true), &actual["allConsumed"]);
            cmp.check("astSpan", &row[2], &actual["ast"]["span"]);
            common_fields(group, row, actual, cmp);
        }
        "family-projection" => {
            // 先頭は通常 parse で選ばれる候補。Preferred AST の再選択は #189。
            let accepted = row.get("candidates").is_some();
            cmp.check("allConsumed", &json!(accepted), &actual["allConsumed"]);
            if accepted {
                let candidate = &row["candidates"][0];
                let leaf = |item: &Value| {
                    json!({
                        "type": item[0], "span": [item[2], item[3]], "fields": {"text": item[4]},
                    })
                };
                let expected = match group {
                    "SharedRecord" => json!({
                        "type": candidate[0], "span": [candidate[2], candidate[3]],
                        "fields": {"left": leaf(&row["candidates"][1]), "right": leaf(&row["candidates"][2])},
                    }),
                    "CapturedFamily" => json!({
                        "type": candidate[0], "span": [candidate[2], candidate[3]],
                        "fields": {"value": leaf(&row["candidates"][1])},
                    }),
                    _ => leaf(candidate),
                };
                cmp.check("ast", &expected, &actual["ast"]);
            }
        }
        _ => panic!("未定義の fixture 系統: {family}"),
    }
    let state = row.get("state").unwrap_or(row);
    for field in ["declarations", "references", "diagnostics"] {
        if let Some(expected) = state.get(field) {
            let actual_field = &actual["scope"][field];
            if expected.is_number() {
                cmp.check(
                    format!("scope/{field}"),
                    expected,
                    &json!(actual_field.as_array().unwrap().len()),
                );
            } else {
                cmp.check(format!("scope/{field}"), expected, actual_field);
            }
        }
    }
    if row["parentRollback"] == true {
        let rollback = &actual["rollback"];
        cmp.check("rollback/cursor", &json!([0, 0]), &rollback["cursor"]);
        for field in ["declarations", "references", "diagnostics"] {
            cmp.check(
                format!("rollback/{field}"),
                &json!([]),
                &rollback["scope"][field],
            );
        }
    }
}

// この corpus は typed accessor の結果を列に記録する。AST 上の値を同じ列に投影し、
// mixed enum は fixture の literal ごとの出現区間も照合する。
fn common_fields(group: &str, row: &Value, actual: &Value, cmp: &mut Comparison) {
    let expected = row[1].as_str().unwrap();
    let fields = &actual["ast"]["fields"];
    let absent = |value: &Value| value.as_str().unwrap_or("-").to_owned();
    let list = |key: &str| {
        fields[key]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
    };
    let value = match group {
        "Flat" | "Dotted" | "Nested" => format!(
            "{}|{}|{}|{}",
            absent(&fields["text"]),
            absent(&fields["maybe"]),
            list("many").len(),
            absent(&fields["mode"])
        ),
        "Nodes" => absent(&fields["child"]["fields"]["value"]),
        "NodeContainers" => format!(
            "{}|{}",
            absent(&fields["maybe"]["fields"]["value"]),
            list("many").len()
        ),
        "EnumContainers" => {
            let many: Vec<_> = list("many").iter().map(absent).collect();
            format!("{}|[{}]", absent(&fields["maybe"]), many.join(", "))
        }
        "Numeric" => {
            // Classic の accessor は i32。D-074 による型の差も、同じフィールドで固定する。
            let classic = expected.parse::<i32>().unwrap() - 1;
            cmp.check("numericCapture", &json!(classic), &fields["value"]);
            return;
        }
        "MixedFields" | "DottedMixedFields" | "SharedMixedFields" => {
            let mixed = |value: &Value| {
                if value.is_object() {
                    return format!("node:{}", absent(&value["fields"]["text"]));
                }
                match value.as_str() {
                    Some("ON") => "Mode:on",
                    Some("😀") => "Mode:😀",
                    Some("HOT") => "Heat:hot",
                    Some("text") => "text:text",
                    None => "-",
                    Some(other) => other,
                }
                .to_owned()
            };
            let value = format!(
                "{}|{}|{}",
                mixed(&fields["value"]),
                mixed(&fields["maybe"]),
                list("many").iter().map(mixed).collect::<Vec<_>>().join(",")
            );
            let mut spans = Vec::new();
            for field in ["value", "maybe", "many"] {
                for (index, capture) in actual["captures"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|capture| capture["name"] == field)
                    .enumerate()
                {
                    if matches!(capture["text"].as_str(), Some("on" | "😀" | "hot")) {
                        spans.push(json!([
                            field,
                            index,
                            capture["span"][0],
                            capture["span"][1]
                        ]));
                    }
                }
            }
            cmp.check("enumOccurrenceSpans", &row[3], &json!(spans));
            value
        }
        other => panic!("未定義の common-field case: {other}"),
    };
    cmp.check("commonFields", &json!(expected), &json!(value));
}

fn numeric_capture(row: &Value, actual: &Value, cmp: &mut Comparison) {
    let input = input(row);
    let status = row[1].as_str().unwrap();
    let full_syntax = status != "parse";
    cmp.check("allConsumed", &json!(full_syntax), &actual["allConsumed"]);
    cmp.check("mappingError", &Value::Null, &actual["mappingError"]);
    let expected = if full_syntax {
        // D-074: Classic は i32 へ変換し、範囲外・小数・指数は mapping で拒否する。
        // ubnfc は構文が受理した範囲の字句を保存する。
        let lexeme = input
            .strip_prefix('😀')
            .unwrap()
            .strip_suffix(';')
            .unwrap()
            .trim();
        match status {
            "ok" => assert_eq!(lexeme.parse::<i32>().unwrap().to_string(), row[2]),
            "map" => assert!(lexeme.parse::<i32>().is_err(), "{input}"),
            other => panic!("未定義の数値 fixture status: {other}"),
        }
        diagnostic(cmp, &Value::Null, actual);
        json!({"type": "Item", "span": row[3], "fields": {"value": lexeme}})
    } else {
        // 数値 corpus の parse 行には診断がない。両 backend 共通の公開 kind/CP を照合する。
        let (kind, offset) = match input {
            "😀1;tail" => ("trailing_input", 3),
            "😀12;" | "😀-Infinity;" => ("syntax", 2),
            _ => ("syntax", 1),
        };
        diagnostic(cmp, &json!([kind, offset]), actual);
        Value::Null
    };
    cmp.check("ast", &expected, &actual["ast"]);
}
