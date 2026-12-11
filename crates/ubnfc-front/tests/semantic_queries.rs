//! #188: 照会の cache と、複数文書の宣言の索引を、固定 Classic の表（実行結果とは独立の期待値）と比べる。
//! 生成 parser の CST からの照会は、ubnfc-rust の semantic_models_match_classic が比べる。
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use ubnfc_front::semantic_rules::model::*;
use ubnfc_front::semantic_rules::project::{self, ProjectSymbolIndex};
use ubnfc_front::semantic_rules::query_cache::*;
use ubnfc_front::semantic_rules::Span;

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}
fn number(value: &Value) -> usize {
    value.as_u64().unwrap() as usize
}
fn span(value: &Value) -> Span {
    Span {
        start: number(&value[0]),
        end: number(&value[1]),
    }
}
fn list<T>(value: &Value, build: impl Fn(&Value) -> T) -> Vec<T> {
    value.as_array().unwrap().iter().map(build).collect()
}

struct Probe(Arc<Mutex<Cancellation>>);
impl Executor for Probe {
    fn execute(&self, key: &Key, context: &mut dyn Context) -> Result<String, Failure> {
        let mut query = |kind: &str, id: &str| context.query(Key::new(kind, id, "")?);
        match key.kind.as_str() {
            "read" => Ok(context
                .input(&key.identity)?
                .map_or("<missing>".into(), |input| input.value)),
            "join" => {
                let values: Result<Vec<_>, _> = key
                    .identity
                    .split(',')
                    .map(|id| query("read", id))
                    .collect();
                Ok(values?.join("|"))
            }
            "cancel" => {
                query("read", &key.identity)?;
                self.0.lock().unwrap().cancel();
                Ok("discard".into())
            }
            "cycle" => context.query(key.clone()),
            "caught" => {
                let _ = query("cycle", &key.identity);
                Ok("must not mask error".into())
            }
            "chain" => match key.identity.parse::<usize>().unwrap() {
                0 => Ok("end".into()),
                n => query("chain", &(n - 1).to_string()),
            },
            other => panic!("{other}"),
        }
    }
}
fn database(token: &Arc<Mutex<Cancellation>>, limits: Limits) -> SemanticQueries {
    let probe: Arc<dyn Executor> = Arc::new(Probe(token.clone()));
    let kinds = ["read", "join", "cancel", "cycle", "caught", "chain"];
    let executors = kinds.map(|kind| (kind.to_owned(), probe.clone()));
    SemanticQueries::new("project", limits, executors.into()).unwrap()
}
fn limits(
    entries: usize,
    bytes: usize,
    inputs: usize,
    steps: usize,
    dependencies: usize,
) -> Limits {
    Limits {
        entries,
        bytes,
        inputs,
        steps,
        dependencies,
    }
}
fn input(uri: &str, version: i64, value: &str) -> Input {
    Input {
        uri: uri.into(),
        version,
        value: value.into(),
    }
}

#[test]
fn query_steps_match_classic() {
    let standard = limits(32, 65536, 32, 256, 32);
    let token = Arc::new(Mutex::new(Cancellation::default()));
    let mut db = database(&token, standard);
    let mut saved: BTreeMap<String, (QueryResult, Cancellation)> = BTreeMap::new();
    let mut previous: BTreeMap<String, Input> = BTreeMap::new();
    let corpus: Value = serde_json::from_str(include_str!(
        "../../../fixtures/classic/semantic-rules/query-steps.json"
    ))
    .unwrap();
    let steps = corpus["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 29);
    for step in steps {
        let before = db.stats();
        let save = step["save"].as_str();
        let outcome = match step["op"].as_str().unwrap() {
            "update" => {
                let version = step["version"].as_i64().unwrap();
                let next: BTreeMap<_, _> = step["inputs"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(key, value)| {
                        let value = value.as_str().unwrap();
                        let kept = previous.get(key).filter(|old| old.value == value);
                        let next = kept.cloned();
                        let uri = format!("file:///{key}");
                        (
                            key.clone(),
                            next.unwrap_or_else(|| input(&uri, version, value)),
                        )
                    })
                    .collect();
                db.update(version, next.clone()).map(|()| {
                    previous = next;
                    "updated".to_owned()
                })
            }
            op @ ("query" | "cancelBefore") => {
                let cancellation = Cancellation::default();
                *token.lock().unwrap() = cancellation.clone();
                if op == "cancelBefore" {
                    cancellation.cancel();
                }
                let key = Key::new(
                    &text(&step["kind"]),
                    &text(&step["id"]),
                    &text(&step["args"]),
                );
                let result = match step["version"].as_i64() {
                    Some(version) => db.evaluate_at(version, key.unwrap(), cancellation.clone()),
                    None => db.evaluate(key.unwrap(), cancellation.clone()),
                };
                result.map(|result| {
                    let value = result.value().to_owned();
                    if let Some(name) = save {
                        saved.insert(name.into(), (result, cancellation));
                    }
                    value
                })
            }
            "accept" => db.accept(&saved[save.unwrap()].0).map(str::to_owned),
            "cancelResult" => {
                let (result, cancellation) = &saved[save.unwrap()];
                cancellation.cancel();
                db.accept(result).map(str::to_owned)
            }
            "foreign" => {
                let mut foreign = database(&token, standard);
                foreign.update(2, previous.clone()).unwrap();
                foreign.accept(&saved[save.unwrap()].0).map(str::to_owned)
            }
            "close" => {
                db.close();
                let stats = db.stats();
                Ok(format!(
                    "{}/{}/{}",
                    stats.entries,
                    stats.bytes,
                    db.retained_inputs()
                ))
            }
            other => panic!("{other}"),
        };
        let after = db.stats();
        assert_eq!(
            (
                outcome.unwrap_or_else(|failure| failure.name().into()),
                after.hits - before.hits,
                after.evaluated - before.evaluated
            ),
            (
                text(&step["expected"]),
                step["hits"].as_u64().unwrap_or(0),
                step["evaluated"].as_u64().unwrap_or(0)
            ),
            "{step}"
        );
    }
}

#[test]
fn query_cache_stays_bounded_and_keeps_the_snapshot() {
    let token = Arc::new(Mutex::new(Cancellation::default()));
    let one = || BTreeMap::from([("a".to_owned(), input("file:a", 1, "😀"))]);
    let read = || Key::new("read", "a", "").unwrap();
    let mut db = database(&token, limits(4, 1024, 2, 256, 8));
    db.update(1, one()).unwrap();
    let result = db.evaluate(read(), Cancellation::default()).unwrap();
    // 同じ文書の版のまま本文だけ変わる入力と、上限を超える入力は、前の snapshot を残して拒否する。
    let changed = BTreeMap::from([("a".to_owned(), input("file:a", 1, "changed"))]);
    assert_eq!(db.update(2, changed), Err(Failure::Stale));
    assert_eq!(db.accept(&result), Ok("😀"));
    let three = ["a", "b", "c"].map(|id| (id.to_owned(), input(id, 1, "")));
    assert_eq!(db.update(2, three.into()), Err(Failure::Limit));
    assert_eq!(db.accept(&result), Ok("😀"));
    for limits in [limits(0, 1024, 2, 256, 8), limits(4, 1, 2, 256, 8)] {
        let mut db = database(&token, limits);
        db.update(1, one()).unwrap();
        for _ in 0..2 {
            assert_eq!(
                db.evaluate(read(), Cancellation::default())
                    .unwrap()
                    .value(),
                "😀"
            );
        }
        assert_eq!((db.stats().evaluated, db.stats().entries), (2, 0));
    }
    for limits in [limits(4, 1024, 2, 256, 1), limits(4, 1024, 2, 1, 8)] {
        let mut db = database(&token, limits);
        db.update(1, BTreeMap::new()).unwrap();
        let join = Key::new("join", "a,b", "").unwrap();
        assert_eq!(
            db.evaluate(join, Cancellation::default()).err(),
            Some(Failure::Limit)
        );
        assert_eq!(db.stats().entries, 0);
    }
    let mut db = database(&token, limits(4, 512, 4, 256, 32));
    for version in 0..1000 {
        let a = input("file:a", version, &version.to_string());
        let inputs = [
            ("a".to_owned(), a),
            ("b".to_owned(), input("file:b", 0, "B")),
        ];
        db.update(version, inputs.into()).unwrap();
        for _ in 0..2 {
            let join = Key::new("join", "a,b", "").unwrap();
            let result = db.evaluate(join, Cancellation::default()).unwrap();
            assert_eq!(db.accept(&result), Ok(format!("{version}|B").as_str()));
        }
    }
    for id in 0..1000 {
        let key = Key::new("read", "a", &id.to_string()).unwrap();
        assert_eq!(
            db.evaluate(key, Cancellation::default()).unwrap().value(),
            "999"
        );
    }
    let s = db.stats();
    assert_eq!(
        (
            s.evaluated,
            s.hits,
            s.entries,
            s.maximum_entries,
            s.maximum_bytes
        ),
        (3001, 1999, 4, 4, 464)
    );
    db.close();
    assert_eq!(
        (db.stats().entries, db.stats().bytes, db.retained_inputs()),
        (0, 0, 0)
    );
}

fn model(value: &Value) -> Result<SemanticModel, ModelError> {
    let data = ModelData {
        types: list(&value["types"], |t| Type {
            id: text(&t["id"]),
            kind: match t["kind"].as_str().unwrap() {
                "BUILTIN" => TypeKind::Builtin,
                "INTERFACE" => TypeKind::Interface,
                "RECORD" => TypeKind::Record,
                other => panic!("{other}"),
            },
            supertypes: list(&t["supertypes"], text),
            fields: list(&t["fields"], |f| Field {
                name: text(&f["name"]),
                type_id: text(&f["type"]),
                span: span(&f["span"]),
            }),
            span: span(&t["span"]),
        }),
        scopes: list(&value["scopes"], |s| Scope {
            id: text(&s["id"]),
            parent: s["parent"].as_str().map(str::to_owned),
            span: span(&s["span"]),
        }),
        symbols: list(&value["symbols"], |s| Symbol {
            id: text(&s["id"]),
            name: text(&s["name"]),
            type_id: text(&s["type"]),
            scope: text(&s["scope"]),
            declaration: span(&s["declaration"]),
            visible_from: number(&s["visibleFrom"]),
        }),
        signatures: vec![],
        calls: vec![],
    };
    for key in ["signatures", "calls"] {
        assert_eq!(value[key], json!([]));
    }
    let version = value["version"].as_i64().unwrap();
    SemanticModel::new(text(&value["uri"]), version, text(&value["source"]), data)
}
fn modules(value: &Value) -> Result<Vec<project::Module>, ModelError> {
    let modules = value.as_array().unwrap().iter().map(|m| {
        Ok(project::Module {
            id: text(&m["id"]),
            model: model(&m["model"])?,
            exports: list(&m["exports"], text).into_iter().collect(),
            imports: list(&m["imports"], |i| project::Import {
                name: text(&i["name"]),
                target: project::ModuleRef {
                    dependency: text(&i["target"]["dependency"]),
                    module: text(&i["target"]["module"]),
                },
                symbol: text(&i["symbol"]),
                scope: text(&i["scope"]),
                span: span(&i["span"]),
                visible_from: number(&i["visibleFrom"]),
            }),
        })
    });
    modules.collect()
}
fn index(value: &Value) -> Result<Result<ProjectSymbolIndex, project::ProjectError>, ModelError> {
    let dependencies = value["dependencies"].as_array().unwrap().iter().map(|d| {
        Ok(project::Dependency {
            id: text(&d["id"]),
            version: text(&d["version"]),
            sha256: text(&d["sha256"]),
            modules: modules(&d["modules"])?,
        })
    });
    let dependencies = dependencies.collect::<Result<_, _>>()?;
    let version = value["version"].as_i64().unwrap();
    let modules = modules(&value["modules"])?;
    Ok(ProjectSymbolIndex::new(
        text(&value["id"]),
        version,
        modules,
        dependencies,
    ))
}
fn bounds(span: Span) -> Value {
    json!([span.start, span.end])
}
fn diagnostic(d: &project::Diagnostic) -> Value {
    json!({"code": d.code, "uri": d.uri, "span": bounds(d.span)})
}
fn candidate(c: &project::Candidate) -> Value {
    let (d, i) = (&c.definition, &c.definition.identity);
    json!({"name": c.name, "type": c.type_id, "definition": {
        "identity": {"project": i.project, "dependency": i.dependency, "dependencyVersion": i.dependency_version, "module": i.module, "symbol": i.symbol},
        "uri": d.uri, "version": d.version, "span": bounds(d.span)}})
}
fn project_query(p: &ProjectSymbolIndex, q: &Value) -> Result<Value, project::ProjectError> {
    let at = || {
        let version = |key: &str| q[key].as_i64().unwrap();
        (
            text(&q["module"]),
            version("projectVersion"),
            version("documentVersion"),
            number(&q["cursor"]),
        )
    };
    Ok(match q["op"].as_str().unwrap() {
        "resolve" => {
            let (module, project, document, cursor) = at();
            let b = p.resolve(
                &module,
                project,
                document,
                cursor,
                q["name"].as_str().unwrap(),
            )?;
            json!({"name": b.name, "status": b.status(),
                "candidates": b.candidates.iter().map(candidate).collect::<Vec<_>>(),
                "diagnostics": b.diagnostics.iter().map(diagnostic).collect::<Vec<_>>()})
        }
        "complete" => {
            let (module, project, document, cursor) = at();
            let (prefix, expected) = (text(&q["prefix"]), text(&q["expectedType"]));
            let found = p.complete(&module, project, document, cursor, &prefix, &expected)?;
            found
                .iter()
                .map(|c| {
                    json!({"candidate": candidate(&c.candidate), "compatibility": c.compatibility.name(), "reason": c.reason,
                        "edit": {"uri": c.edit.uri, "version": c.edit.version, "span": bounds(c.edit.span), "text": c.edit.text}})
                })
                .collect()
        }
        "diagnostics" => p.diagnostics().iter().map(diagnostic).collect(),
        "assign" => {
            let (actual, expected) = (text(&q["actual"]), text(&q["expectedType"]));
            json!(p.is_assignable(&actual, &expected)?.name())
        }
        other => panic!("{other}"),
    })
}

#[test]
fn project_symbols_match_classic() {
    let corpus: Value = serde_json::from_str(include_str!(
        "../../../fixtures/classic/semantic-rules/project-symbols.json"
    ))
    .unwrap();
    let error = |e: project::ProjectError| json!({"error": diagnostic(&e.0)});
    let cases = corpus["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 23);
    for case in cases {
        let mut value = corpus["project"].clone();
        if let Some(overrides) = case["overrides"].as_object() {
            for (key, replacement) in overrides {
                value[key] = replacement.clone();
            }
        }
        let original = match index(&value).unwrap() {
            Ok(index) => index,
            Err(e) => {
                assert_eq!(error(e), case["error"], "{}", case["name"]);
                continue;
            }
        };
        assert!(case.get("error").is_none(), "{}", case["name"]);
        let mut current = original.clone();
        for query in case["queries"].as_array().unwrap() {
            let actual = if query["op"] == "replace" {
                let next = modules(&query["modules"]).unwrap();
                current
                    .with_modules(query["version"].as_i64().unwrap(), next)
                    .map(|next| {
                        current = next;
                        json!(current.version())
                    })
            } else {
                let old = query.get("original").is_some();
                project_query(if old { &original } else { &current }, query)
            };
            let actual = actual.unwrap_or_else(error);
            assert_eq!(
                actual, query["expected"],
                "{} {}",
                case["name"], query["op"]
            );
        }
    }
}

struct Edits(Vec<Value>);
impl Executor for Edits {
    fn execute(&self, key: &Key, context: &mut dyn Context) -> Result<String, Failure> {
        if key.kind == "snapshot" {
            return Ok(context.input(&key.identity)?.unwrap().value);
        }
        let mut snapshot = |id: &str| {
            let value = context.query(Key::new("snapshot", id, "")?)?;
            Ok(value.parse::<usize>().unwrap())
        };
        let (id, origin) = (snapshot("semantic")?, snapshot("region")?);
        let p = match index(&self.0[id]["project"]) {
            Ok(p) => p.unwrap(),
            Err(e) => return Ok(format!("{}@{}-{}", e.code, e.span.start, e.span.end)),
        };
        let document = p.modules()[0].model.version();
        let found = p.complete("main", p.version(), document, 4, "ac", "IAccessor");
        let found = found.unwrap().into_iter().map(|c| {
            let Span { start, end } = c.edit.span;
            let host = format!("host:{}-{}", origin + start, origin + end);
            let (name, compatibility) = (c.candidate.name, c.compatibility.name());
            format!("{name}:{compatibility}:{}:{start}-{end}:{host}", c.edit.uri)
        });
        Ok(found.collect::<Vec<_>>().join(";"))
    }
}

#[test]
fn edits_match_classic_and_fresh_snapshots() {
    let corpus: Value = serde_json::from_str(include_str!(
        "../../../fixtures/classic/semantic-rules/query-edits.json"
    ))
    .unwrap();
    let states = corpus["states"].as_array().unwrap();
    assert_eq!(states.len(), 12);
    let edits: Arc<dyn Executor> = Arc::new(Edits(states.clone()));
    let database = || {
        let executors = ["snapshot", "complete"].map(|kind| (kind.to_owned(), edits.clone()));
        SemanticQueries::new("query-project", limits(4, 4096, 4, 32, 8), executors.into()).unwrap()
    };
    let root = Key::new("complete", "main", "4:ac:IAccessor").unwrap();
    let mut db = database();
    let mut old: Option<QueryResult> = None;
    for (id, state) in states.iter().enumerate() {
        let version = id as i64 + 1;
        let origin = state["origin"].to_string();
        let inputs = BTreeMap::from([
            (
                "semantic".to_owned(),
                input("ast:project", version, &id.to_string()),
            ),
            ("region".to_owned(), input("map:region", version, &origin)),
        ]);
        db.update(version, inputs.clone()).unwrap();
        if let Some(old) = &old {
            assert!(!db.is_current(old));
            assert_eq!(db.accept(old), Err(Failure::Stale));
        }
        let result = db.evaluate(root.clone(), Cancellation::default()).unwrap();
        let value = db.accept(&result).unwrap().to_owned();
        assert_eq!(value, text(&state["expected"]), "{}", state["name"]);
        let mut fresh = database();
        fresh.update(version, inputs).unwrap();
        let rebuilt = fresh
            .evaluate(root.clone(), Cancellation::default())
            .unwrap();
        assert_eq!(fresh.accept(&rebuilt), Ok(value.as_str()));
        let evaluated = db.stats().evaluated;
        let again = db.evaluate(root.clone(), Cancellation::default()).unwrap();
        assert_eq!(
            (again.value(), db.stats().evaluated),
            (value.as_str(), evaluated)
        );
        old = Some(result);
    }
}
