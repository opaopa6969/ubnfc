// scripts/semantic-model-oracle.py が固定 Classic の loader・生成 parser・runtime と同じ crate に組み込む。
// 入力（model-cases.json）の各 case を Classic で実行し、expected を埋めて出力する。
use serde_json::{json, Value};
use unlaxer_runtime::{editor_cst, semantic::SemanticModel, semantic_rules as rules, Span};

fn span(s: Span) -> Value {
    json!([s.start, s.end])
}
fn analysis(result: &rules::Analysis) -> Value {
    let mut report = json!({
        "status": result.status().name(),
        "diagnostics": result.diagnostics().iter().map(|d| json!([d.code, d.span.start, d.span.end, d.rule, d.uri, d.version])).collect::<Vec<_>>(),
    });
    if let Some(model) = result.model() {
        let data = model.data();
        report["types"] = json!(data.types.iter().map(|t| json!([t.id, format!("{:?}", t.kind).to_uppercase(), t.supertypes,
            t.fields.iter().map(|f| json!([f.name, f.type_id, span(f.span)])).collect::<Vec<_>>(), span(t.span)])).collect::<Vec<_>>());
        report["scopes"] = json!(data.scopes.iter().map(|s| json!([s.id, s.parent, span(s.span)])).collect::<Vec<_>>());
        report["symbols"] = json!(data.symbols.iter().map(|s| json!([s.id, s.name, s.type_id, s.scope, span(s.declaration), s.visible_from])).collect::<Vec<_>>());
        report["signatures"] = json!(data.signatures.iter().map(|s| json!([s.id, s.name, s.parameters, s.result, span(s.span)])).collect::<Vec<_>>());
        report["calls"] = json!(data.calls.iter().map(|c| json!([c.id, c.signatures, c.arguments.iter().map(|a| json!([a.type_id, span(a.span)])).collect::<Vec<_>>(), span(c.span)])).collect::<Vec<_>>());
        report["sites"] = json!(result.sites().iter().map(|s| json!([s.call, s.argument, span(s.span)])).collect::<Vec<_>>());
        if data.types.len() <= 6 {
            report["assignable"] = json!(relations(model));
        }
    }
    report
}
/// 宣言順の全ての型の組の nominal な型関係（UNKNOWN を含む）。
fn relations(model: &SemanticModel) -> Vec<Value> {
    let names: Vec<&str> = model.data().types.iter().map(|t| t.id.as_str()).chain(["?"]).collect();
    names.iter().flat_map(|a| names.iter().map(move |b| json!([a, b, model.is_assignable(a, b).unwrap().name()]))).collect()
}
/// 照会の結果。実引数の中でなければ null、拒否はコードの文字列。
fn query(result: &rules::Analysis, uri: &str, version: i64, cursor: usize, prefix: &str) -> Value {
    let value = match rules::query(result, uri, version, cursor, prefix) {
        Err(code) => return json!(code),
        Ok(None) => return Value::Null,
        Ok(Some(value)) => value,
    };
    let candidates: Vec<_> = value.resolution.candidates.iter().map(|c| {
        let constraints: Vec<_> = c.constraints.iter().map(|r| json!([r.role, r.actual.name(), r.expected.name(), span(r.span), r.decision.status.name(), r.decision.rule])).collect();
        json!([c.signature, c.status.name(), constraints])
    }).collect();
    json!({
        "resolution": [value.resolution.state.name(), value.resolution.uri, value.resolution.version, candidates],
        "expected": value.expected.iter().map(|t| t.name()).collect::<Vec<_>>(),
        "completions": value.completions.iter().map(|c| json!([c.value.id, c.value.name, c.value.type_ref.name(), span(c.value.span), c.decision.status.name(), c.decision.rule])).collect::<Vec<_>>(),
        "edit": span(value.edit),
    })
}
/// 照会する位置: case の指定、各実引数の始め・終わり・最初の 1 文字・全体、文書の端と、拒否の例。
fn queries(result: &rules::Analysis, source: &str, case: &Value) -> Vec<Value> {
    let chars: Vec<char> = source.chars().collect();
    let mut inputs = vec![];
    if let Some(query) = case["query"].as_array() {
        inputs.push(("memory:rules", 7, query[0].as_u64().unwrap() as usize, query[1].as_str().unwrap().to_owned()));
    }
    for site in result.sites().iter().take(2) {
        let text = |end: usize| chars[site.span.start..end].iter().collect::<String>();
        for (cursor, prefix) in [(site.span.start, String::new()), (site.span.end, String::new()),
            ((site.span.start + 1).min(site.span.end), text((site.span.start + 1).min(site.span.end))), (site.span.end, text(site.span.end))] {
            inputs.push(("memory:rules", 7, cursor, prefix));
        }
    }
    if let Some(site) = result.sites().first() {
        inputs.push(("memory:rules", 7, site.span.start, chars[site.span.start - 1].to_string()));
        inputs.push(("memory:rules", 7, site.span.end, "😀".into()));
        inputs.push(("memory:rules", 6, site.span.start, String::new()));
        inputs.push(("memory:other", 7, site.span.start, String::new()));
    }
    inputs.push(("memory:rules", 7, 0, String::new()));
    if case["query"].is_array() {
        inputs.push(("memory:rules", 7, 0, "x".repeat(chars.len() + 1)));
        inputs.push(("memory:rules", 7, chars.len() + 1, String::new()));
    }
    let mut seen = std::collections::HashSet::new();
    inputs.into_iter().filter(|input| seen.insert(input.clone()))
        .map(|(uri, version, cursor, prefix)| json!([uri, version, cursor, prefix, query(result, uri, version, cursor, &prefix)])).collect()
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let dir = std::path::Path::new(&args[1]);
    let mut groups: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("model-cases.json")).unwrap()).unwrap();
    for group in groups.as_array_mut().unwrap() {
        let name = group["name"].as_str().unwrap().to_owned();
        let text = match group["grammarFile"].as_str() {
            Some(file) => std::fs::read_to_string(dir.join(file)).unwrap(),
            None => group["grammar"].as_str().unwrap().to_owned(),
        };
        let grammar = unlaxer_ubnf::parse(&text).unwrap().grammars.remove(0);
        let programs = group["programs"].clone();
        for case in group["cases"].as_array_mut().unwrap() {
            let source = case["source"].as_str().unwrap().to_owned();
            let fragments: Vec<String> = case["fragments"].as_array().map(|v| v.iter().map(|f| f.as_str().unwrap().to_owned()).collect())
                .unwrap_or_else(|| ["?", ")", ";", "}", "a", ":", "{"].map(str::to_owned).to_vec());
            let fragments: Vec<&str> = fragments.iter().map(String::as_str).collect();
            let limit = |key: &str, default: usize| case[key].as_u64().map_or(default, |n| n as usize);
            let options = editor_cst::Options { max_fragments: limit("maxFragments", 4), max_attempts: limit("maxAttempts", 256) };
            let cst = parse(&name, &source, &fragments, options).unwrap();
            let mut expected = json!({"cst": serde_json::from_str::<Value>(&cst.canonical_json()).unwrap()});
            let mut results = serde_json::Map::new();
            for program_name in case["programs"].as_array().unwrap() {
                let program_name = program_name.as_str().unwrap();
                let program = loader::load(&programs[program_name].to_string(), &grammar).unwrap_or_else(|e| panic!("{name}/{program_name}: {e}"));
                let mut current = loader::inventory(&grammar).unwrap();
                if let Some(drift) = case["dropField"].as_array() {
                    current.nodes.get_mut(drift[0].as_str().unwrap()).unwrap().fields.remove(drift[1].as_str().unwrap());
                }
                let result = rules::analyze(&program, &current, "memory:rules", 7, &cst).unwrap();
                let mut report = analysis(&result);
                report["queries"] = json!(queries(&result, &source, case));
                results.insert(program_name.to_owned(), report);
            }
            expected["analysis"] = Value::Object(results);
            case["expected"] = expected;
        }
    }
    println!("{}", serde_json::to_string(&groups).unwrap());
}
