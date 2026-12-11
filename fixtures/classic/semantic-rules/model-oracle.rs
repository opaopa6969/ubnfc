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
                results.insert(program_name.to_owned(), analysis(&result));
            }
            expected["analysis"] = Value::Object(results);
            case["expected"] = expected;
        }
    }
    println!("{}", serde_json::to_string(&groups).unwrap());
}
