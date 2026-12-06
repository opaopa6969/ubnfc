use std::io::{self, BufRead, Write};
use ubnfc_generated::parse_entry_with_options;
use ubnfc_generated::rt::scope::{Decl, Diagnostic as ScopeDiagnostic, Reference, ScopeStore};
use ubnfc_generated::{ast::*, DiagnosticKind, ParseOptions, Severity};
#[path = "driver_json.rs"]
mod json;
use json::{Json, ToJson};

fn required<'a>(value: &'a Json, key: &str) -> Result<&'a Json, &'static str> {
    value.get(key).ok_or("missing request field")
}
#[cfg(feature = "scanners")]
#[path = "scanners.rs"]
mod scanners;

fn parse_registered(
    grammar: &str,
    entry: Option<&str>,
    input: &str,
    options: ParseOptions,
) -> Result<ubnfc_generated::ParseResult, &'static str> {
    // 字句 scanner を使わない文法には、native の深さ再試行を持つ公開入口を使う。
    if EXTERN_CLASSES.is_empty() {
        return parse_entry_with_options(grammar, entry, input, options);
    }
    #[cfg(feature = "scanners")]
    {
        let mut registry = scanners::Registry::new(EXTERN_CLASSES)?;
        scanner_parser::parse_entry_with_scanner(grammar, entry, input, options, &mut registry)
    }
    #[cfg(not(feature = "scanners"))]
    {
        Err("Extern scanner 未登録: scanners feature が必要です")
    }
}
fn execute(request: &Json) -> Result<Json, &'static str> {
    let id = required(request, "id")?.clone();
    let grammar = required(request, "grammar")?.string()?;
    let entry = match required(request, "entry")? {
        Json::Null => None,
        other => Some(other.string()?),
    };
    let input = required(request, "input")?.string()?;
    let options = required(request, "options")?;
    let lexical = required(options, "lexical")?.boolean()?;
    let scope = required(options, "scope")?.boolean()?;
    // D-072 の A/B 用の任意キー。`options.scan` があるときは「fast mode で走らせて
    // 一括走査だけを切り替える」という意味にする（走査は fast mode でしか効かず、
    // 出現表を要求すると畳まないため、診断と出現表を外して同じ条件で 2 度測る）。
    // 既定（キーが無い）は従来どおり診断ありで、走査経路には入らない。
    let scan_ab = match options.get("scan") {
        Some(value) => Some(value.boolean()?),
        None => None,
    };
    let ll1_ab = match options.get("ll1") {
        Some(value) => Some(value.boolean()?),
        None => None,
    };
    let scan = scan_ab.unwrap_or(true);
    // 各最適化を独立に比較する。scan A/B の両側では LL(1) を外す。
    let ll1 = ll1_ab.unwrap_or(scan_ab.is_none());
    let ab = scan_ab.is_some() || ll1_ab.is_some();
    let diagnostics = !ab;
    let lexical = lexical && !ab;
    let memo = match options.get("memo") {
        Some(value) => value.boolean()?,
        None => ParseOptions::default().memo,
    };
    let observations = request.get("observations").unwrap_or(&Json::Null);
    let family = observations.get("family").and_then(|v| v.string().ok());
    let max_depth = match options.get("maxDepth") {
        Some(Json::Number(n)) => {
            let depth: i32 = n.parse().map_err(|_| "invalid maxDepth")?;
            if depth < 1 {
                return Err("maxDepth must be positive");
            }
            depth as usize
        }
        None => ParseOptions::default().max_depth,
        _ => return Err("invalid maxDepth"),
    };
    // 位置ごとの字句 cache は既定 off。corpus 全体を cache 有効で回すための脱出口。
    let lexical_cache = std::env::var_os("UBNFC_LEXICAL_CACHE").is_some_and(|v| v != "0");
    let prefix = parse_registered(
        grammar,
        entry,
        input,
        ParseOptions {
            build_ast: false,
            require_eof: false,
            lexical,
            lexical_cache,
            max_depth,
            scan,
            ll1,
            // driver は成功時も hints（投機的失敗）を出すので、診断を明示的に要求する。
            diagnostics,
            memo,
            // prefix parse の出現は `lexical` のときだけ観測に出る。`lexical: true` が
            // 出現表の要求を含むので（D-035）、ここで別に要求する必要はない。value span は使わない。
            ..Default::default()
        },
    )?;
    let result = parse_registered(
        grammar,
        entry,
        input,
        ParseOptions {
            build_ast: true,
            require_eof: true,
            lexical,
            lexical_cache,
            max_depth,
            scan,
            ll1,
            diagnostics,
            memo,
            // AST が出たときは必ず texts / nodes / valueSpans を出すので value span を要求する。
            // 出現表は `lexical` のときだけ観測に出る（D-035。`lexical: true` が要求を含む）。
            value_spans: true,
            ..Default::default()
        },
    )?;
    let ast = result.ast.as_ref().map_or(Json::Null, ToJson::to_json);
    let (value, evaluation_error) =
        match evaluate(&ast, family, result.ast.as_ref().is_some_and(operator_ast)) {
            Ok(value) => (value, false),
            Err(_) if family.is_some() => (None, true),
            Err(error) => return Err(error),
        };
    let mut mapping = Json::Null;
    let mut mapping_failure = None;
    let mut diagnostics = Vec::new();
    for d in &result.diagnostics {
        let kind = match d.kind {
            DiagnosticKind::Syntax => "syntax",
            DiagnosticKind::Resource => "resource",
            DiagnosticKind::Commit => "commit",
            DiagnosticKind::Label => "label",
            DiagnosticKind::Ambiguity => "ambiguity",
            DiagnosticKind::EmptyChoice => "empty_choice",
            DiagnosticKind::Recovery => "recovery",
            DiagnosticKind::TrailingInput => "trailing_input",
            DiagnosticKind::Mapping => {
                // D-028: メッセージは生成側が組み立てたものをそのまま返す（driver は他言語の例外名を足さない）。
                mapping = d.message.as_deref().to_json();
                if let Some(message) = d.message.as_deref() {
                    let public_message = message
                        .strip_prefix("java.lang.IllegalArgumentException: ")
                        .unwrap_or(message);
                    mapping_failure = Some(Json::object([
                        ("span", [d.offset_cp, d.offset_cp + d.length_cp].to_json()),
                        ("message", public_message.to_json()),
                    ]));
                }
                continue;
            }
        };
        let mut row = Json::object([
            ("kind", kind.to_json()),
            ("origin", "Mapper.diagnose".to_json()),
            ("offset", d.offset_cp.to_json()),
            ("expected", d.expected.to_json()),
            ("farthestOffset", d.farthest_cp.to_json()),
            ("farthestExpected", d.farthest_expected.to_json()),
            ("deepestRule", d.deepest_rule.to_json()),
            ("rulePath", d.rule_path.to_json()),
        ]);
        if let Some(id) = d.recovery_id {
            if let Json::Object(fields) = &mut row {
                fields.insert("length".into(), d.length_cp.to_json());
                fields.insert("severity".into(), "ERROR".to_json());
                fields.insert("origin".into(), "recovery".to_json());
                fields.insert("ruleId".into(), result.recoveries[id].rule_id.to_json());
                fields.insert("recoveryId".into(), id.to_json());
            }
        }
        diagnostics.push(row);
    }
    for d in &result.scope_diagnostics {
        let severity = severity_name(d.severity);
        diagnostics.push(Json::object([
            ("kind", severity.to_json()),
            ("origin", "ScopeStore".to_json()),
            ("offset", d.offset.to_json()),
            ("expected", Json::Array(vec![])),
            ("message", d.msg.to_json()),
            ("length", d.len.to_json()),
            ("severity", severity.to_json()),
        ]));
    }
    let mut response = Json::object([
        ("id", id),
        ("accepted", Json::Bool(prefix.ok)),
        ("allConsumed", Json::Bool(result.ok)),
        ("consumed", prefix.consumed_cp.to_json()),
        ("matched", prefix.matched_cp.to_json()),
        // D-024: allConsumed は全入力解析の成否。prefix 側の consumed からは導けないので、
        // 全入力解析のカーソルも別キーで公開する。
        ("fullConsumed", result.consumed_cp.to_json()),
        ("fullMatched", result.matched_cp.to_json()),
        ("ast", ast.clone()),
        ("diagnostics", Json::Array(diagnostics)),
        ("mappingError", mapping),
        (
            // D-025: wire のキーと要素は両 driver で同一。skippedSpan / syncPattern は
            // span・syncSpan・mode から導ける（Session.java:630-632 と同じ定義）。
            "recoveries",
            Json::Array(
                result
                    .recoveries
                    .iter()
                    .map(|r| {
                        let skipped = match r.sync_span {
                            Some(sync) if r.mode != "SKIP" => [r.span[0], r.span[1].min(sync[0])],
                            _ => r.span,
                        };
                        Json::object([
                            ("ruleId", r.rule_id.to_json()),
                            ("mode", r.mode.to_json()),
                            ("span", r.span.to_json()),
                            (
                                "syncPattern",
                                r.sync_span.map(|s| slice(input, s)).to_json(),
                            ),
                            ("skippedSpan", skipped.to_json()),
                            ("syncSpan", r.sync_span.map_or(Json::Null, |s| s.to_json())),
                            ("captureOccurrences", r.capture_occurrence_ids.to_json()),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "parsedStatus",
            if prefix.ok { "succeeded" } else { "failed" }.to_json(),
        ),
        (
            "catalogs",
            Json::Array(
                ubnfc_generated::metadata::CATALOGS
                    .iter()
                    .map(|c| {
                        Json::object([
                            ("rule", c.rule.to_json()),
                            ("context", c.context.to_json()),
                            ("captures", c.captures.to_json()),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "hints",
            Json::Array(
                result
                    .hints
                    .iter()
                    .map(|d| {
                        Json::object([
                            ("offset", d.offset_cp.to_json()),
                            ("expected", d.expected.to_json()),
                            ("deepestRule", d.deepest_rule.to_json()),
                            ("rulePath", d.rule_path.to_json()),
                        ])
                    })
                    .collect(),
            ),
        ),
    ]);
    let Json::Object(fields) = &mut response else {
        unreachable!()
    };
    // 構文成功でも、AST がなければ評価対象はない。mapping 失敗は別のキーで公開する。
    if let Some(value) = value {
        if ast != Json::Null || !result.ok {
            fields.insert("value".into(), value);
        }
    }
    if let Some(failure) = mapping_failure {
        fields.insert("mappingFailure".into(), failure);
    }
    if evaluation_error {
        fields.insert("evaluationError".into(), Json::Bool(true));
    }
    // #172: nested capture の境界の木（Classic の `boundary` と同じ形）。無い文法では出さない。
    if !result.capture_boundaries.is_empty() {
        fn boundary(b: &ubnfc_generated::CaptureBoundary, input: &str) -> Json {
            Json::object([
                ("name", b.name.to_json()),
                ("kind", b.kind.to_json()),
                ("span", b.span.to_json()),
                ("text", slice(input, b.span).to_json()),
                ("children", Json::Array(b.children.iter().map(|c| boundary(c, input)).collect())),
            ])
        }
        fields.insert(
            "captureBoundaries".into(),
            Json::Array(result.capture_boundaries.iter().map(|b| boundary(b, input)).collect()),
        );
    }
    if ast != Json::Null {
        fields.insert(
            "texts".into(),
            Json::Array(
                result
                    .value_spans
                    .iter()
                    .filter_map(|v| {
                        let text = v.text.as_ref()?;
                        result.ast.as_ref().filter(|ast| legacy_text(ast, &v.path))?;
                        Some(Json::Array(vec![
                            v.span[0].to_json(),
                            v.span[1].to_json(),
                            text.to_json(),
                        ]))
                    })
                    .collect(),
            ),
        );
        fields.insert(
            "nodes".into(),
            Json::Array(
                result
                    .value_spans
                    .iter()
                    .filter_map(|v| {
                        let node = at_path(&ast, &v.path)?;
                        if !matches!(
                            node.get("type").and_then(|v| v.string().ok()),
                            Some("Leaf" | "Other" | "OtherLeaf")
                        ) {
                            return None;
                        }
                        let fields = node.get("fields")?;
                        let text = fields.get("text").or_else(|| fields.get("value"))?;
                        text.string().ok()?;
                        Some(Json::Array(vec![
                            v.span[0].to_json(),
                            v.span[1].to_json(),
                            text.clone(),
                        ]))
                    })
                    .collect(),
            ),
        );
        let mut selected = Vec::new();
        for key in ["valueSpanField", "valueSpanListField"] {
            if let Some(name) = observations.get(key).and_then(|v| v.string().ok()) {
                let path = format!("/fields/{}", name.replace('~', "~0").replace('/', "~1"));
                selected.extend(
                    result
                        .value_spans
                        .iter()
                        .filter(|v| {
                            v.path == path
                                || v.path
                                    .strip_prefix(&(path.clone() + "/"))
                                    .is_some_and(|suffix| suffix.parse::<usize>().is_ok())
                        })
                        .map(|v| v.span.to_json()),
                );
            }
        }
        if observations.get("captureNames").is_some()
            || observations.get("valueSpanField").is_some()
        {
            fields.insert("valueSpans".into(), Json::Array(selected.clone()));
            fields.insert("retainedValueSpans".into(), Json::Array(selected));
        }
    }
    if lexical {
        let (occurrences, catalog_occurrences) = if result.ok {
            (occurrences(&result), catalog_occurrences(&result))
        } else {
            (Json::Array(vec![]), Json::Array(vec![]))
        };
        fields.insert("occurrences".into(), occurrences);
        fields.insert("catalogOccurrences".into(), catalog_occurrences);
        // OracleCollector.java:171-174: full parse が失敗しても prefix の
        // 完了順・重複・binding と code point span/text をそのまま観測する。
        fields.insert(
            "prefixCaptures".into(),
            captures(&prefix, input, false, true),
        );
        fields.insert(
            "lexical".into(),
            Json::Array(
                result
                    .lexical
                    .iter()
                    .chain(&result.tokens)
                    .map(|l| {
                        Json::object([
                            ("occurrenceId", l.occurrence_id.to_json()),
                            ("parentOccurrenceId", l.parent_occurrence_id.to_json()),
                            ("ruleId", l.rule_id.to_json()),
                            ("exprId", l.expr_id.to_json()),
                            ("span", l.span.to_json()),
                            ("completionOrder", l.completion_order.to_json()),
                        ])
                    })
                    .collect(),
            ),
        );
        fields.insert(
            "captures".into(),
            captures(
                &result,
                input,
                observations.get("captureNames").is_some(),
                matches!(family, Some("oracle" | "evolution")),
            ),
        );
    }
    if scope {
        fields.insert("scopeDepth".into(), result.scope.depth.to_json());
        let mut store = ScopeStore::new();
        let checkpoint = store.checkpoint();
        let mut resolutions = Vec::new();
        let mut events = Vec::new();
        for event in &result.scope.events {
            let action = match event.action {
                "enter" => {
                    store.enter();
                    "enter"
                }
                "leave" => {
                    store.leave();
                    "leave"
                }
                "clear" => {
                    store.clear_diagnostics();
                    "clear"
                }
                "declare" => {
                    store.declare(event.name.as_deref().unwrap_or_default(), event.offset_cp);
                    "declare"
                }
                "use" => {
                    let name = event.name.as_deref().unwrap_or_default();
                    let target = symbol(store.resolve(name));
                    store.add_reference(name, event.offset_cp, event.length_cp);
                    if target == Json::Null {
                        store.add_diagnostic(
                            &format!("未定義のシンボル: '{name}'"),
                            event.offset_cp,
                            event.length_cp,
                            Severity::Warning,
                        );
                    }
                    resolutions.push(Json::object([
                        ("name", name.to_json()),
                        ("offset", event.offset_cp.to_json()),
                        ("length", event.length_cp.to_json()),
                        ("symbol", target),
                    ]));
                    "reference"
                }
                action => action,
            };
            events.push(Json::object([
                ("order", event.order.to_json()),
                ("action", action.to_json()),
                ("mode", event.mode.to_json()),
                ("name", event.name.to_json()),
                ("offset", event.offset_cp.to_json()),
                ("length", event.length_cp.to_json()),
            ]));
        }
        let scope_declarations = Json::Array(
            result
                .declarations
                .iter()
                .map(|d| symbol(Some(d)))
                .collect(),
        );
        let references = scope_references(&result.references);
        let diagnostics = scope_diagnostics(&result.scope_diagnostics);
        let mut scope_fields = std::collections::BTreeMap::from([
            ("depth".into(), result.scope.depth.to_json()),
            ("mode".into(), result.scope.mode.to_json()),
            ("events".into(), Json::Array(events)),
            ("declarations".into(), scope_declarations.clone()),
            ("references".into(), references.clone()),
            ("diagnostics".into(), diagnostics),
            ("resolutions".into(), Json::Array(resolutions)),
        ]);
        let queries = observations.get("queries");
        if let Some(Json::Array(queries)) = queries {
            scope_fields.insert("resolved".into(), resolve_queries(&store, queries));
        }
        fields.insert("scope".into(), Json::Object(scope_fields));
        if matches!(observations.get("parentRollback"), Some(Json::Bool(true))) {
            store.restore(checkpoint);
            let mut rolled = std::collections::BTreeMap::from([
                ("depth".into(), store.depth().to_json()),
                (
                    "declarations".into(),
                    Json::Array(
                        store
                            .all_declarations()
                            .iter()
                            .map(|d| symbol(Some(d)))
                            .collect(),
                    ),
                ),
                ("references".into(), scope_references(store.references())),
                ("diagnostics".into(), scope_diagnostics(store.diagnostics())),
            ]);
            if let Some(Json::Array(queries)) = queries {
                rolled.insert("resolved".into(), resolve_queries(&store, queries));
            }
            fields.insert(
                "rollback".into(),
                Json::object([
                    ("cursor", [0usize, 0].to_json()),
                    ("scope", Json::Object(rolled)),
                ]),
            );
        }
        fields.insert("declarations".into(), scope_declarations);
        fields.insert("references".into(), references);
    }
    Ok(response)
}
fn scope_references(references: &[Reference]) -> Json {
    Json::Array(
        references
            .iter()
            .map(|reference| {
                Json::object([
                    ("name", reference.name.to_json()),
                    ("offset", reference.offset.to_json()),
                    ("length", reference.len.to_json()),
                ])
            })
            .collect(),
    )
}

fn scope_diagnostics(diagnostics: &[ScopeDiagnostic]) -> Json {
    Json::Array(
        diagnostics
            .iter()
            .map(|d| {
                Json::object([
                    ("message", d.msg.to_json()),
                    ("offset", d.offset.to_json()),
                    ("length", d.len.to_json()),
                    ("severity", severity_name(d.severity).to_json()),
                ])
            })
            .collect(),
    )
}

fn symbol(declaration: Option<&Decl>) -> Json {
    declaration.map_or(Json::Null, |d| {
        Json::object([
            ("name", d.name.to_json()),
            ("sourceOffset", d.offset_cp.to_json()),
        ])
    })
}

fn resolve_queries(store: &ScopeStore, queries: &[Json]) -> Json {
    Json::Array(
        queries
            .iter()
            .map(|q| {
                Json::object([
                    ("query", q.clone()),
                    (
                        "symbol",
                        symbol(q.string().ok().and_then(|name| store.resolve(name))),
                    ),
                ])
            })
            .collect(),
    )
}

fn occurrences(result: &ubnfc_generated::ParseResult) -> Json {
    let mut rows: Vec<_> = result
        .lexical
        .iter()
        .map(|row| (row, "rule"))
        .chain(result.tokens.iter().map(|row| (row, "token")))
        .collect();
    rows.sort_by_key(|(row, _)| row.completion_order);
    let mut ids = vec![0; rows.len()];
    for (id, (row, _)) in rows.iter().enumerate() {
        ids[row.occurrence_id] = id;
    }
    Json::Array(
        rows.iter()
            .enumerate()
            .map(|(id, (row, kind))| {
                Json::object([
                    ("occurrenceId", id.to_json()),
                    (
                        "parentOccurrenceId",
                        row.parent_occurrence_id.map(|parent| ids[parent]).to_json(),
                    ),
                    ("kind", kind.to_json()),
                    ("ruleId", row.rule_id.to_json()),
                    ("exprId", row.expr_id.to_json()),
                    ("span", row.span.to_json()),
                ])
            })
            .collect(),
    )
}

fn catalog_occurrences(result: &ubnfc_generated::ParseResult) -> Json {
    let contexts: std::collections::BTreeMap<_, _> = ubnfc_generated::metadata::CATALOGS
        .iter()
        .flat_map(|catalog| catalog.site_ids.iter().map(|site| (*site, catalog.context)))
        .collect();
    Json::Array(
        result
            .captures
            .iter()
            .filter_map(|capture| {
                let context = contexts.get(capture.site_id)?;
                Some(Json::object([
                    ("context", context.to_json()),
                    ("siteId", capture.site_id.to_json()),
                    ("captureOccurrenceId", capture.occurrence_id.to_json()),
                    ("name", capture.name.to_json()),
                    ("span", capture.span.to_json()),
                ]))
            })
            .collect(),
    )
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "ERROR",
        Severity::Warning => "WARNING",
        Severity::Info => "INFO",
        Severity::Hint => "HINT",
    }
}
/// code point の半開区間を入力から切り出す。
fn slice(input: &str, span: [usize; 2]) -> String {
    input
        .chars()
        .skip(span[0])
        .take(span[1] - span[0])
        .collect()
}
fn at_path<'a>(mut value: &'a Json, path: &str) -> Option<&'a Json> {
    for part in path.split('/').skip(1) {
        value = match value {
            Json::Array(items) => items.get(part.parse::<usize>().ok()?)?,
            _ => value.get(&part.replace("~1", "/").replace("~0", "~"))?,
        };
    }
    Some(value)
}
fn captures(
    result: &ubnfc_generated::ParseResult,
    input: &str,
    rule_order: bool,
    bindings: bool,
) -> Json {
    let mut captures: Vec<_> = result.captures.iter().collect();
    if rule_order {
        captures.sort_by_key(|c| c.rule_completion_order);
    }
    Json::Array(
        captures
            .into_iter()
            .map(|c| {
                let text: String = input
                    .chars()
                    .skip(c.span[0])
                    .take(c.span[1] - c.span[0])
                    .collect();
                let mut row = Json::object([
                    ("name", c.name.to_json()),
                    ("span", c.span.to_json()),
                    ("text", text.to_json()),
                ]);
                if bindings {
                    if let Json::Object(fields) = &mut row {
                        fields.insert(
                            "binding".into(),
                            CAPTURE_BINDINGS
                                .iter()
                                .find(|(id, _)| *id == c.site_id)
                                .map_or(Json::Null, |(_, binding)| binding.to_json()),
                        );
                    }
                }
                row
            })
            .collect(),
    )
}
fn values(value: &Json) -> &[Json] {
    match value {
        Json::Null => &[],
        Json::Array(items) => items,
        _ => std::slice::from_ref(value),
    }
}
fn tagged(value: &Json) -> Result<String, &'static str> {
    if let Json::String(text) = value {
        return Ok(format!("T:{text}"));
    }
    let fields = value.get("fields").ok_or("unsupported semantic value")?;
    let text = fields
        .get("text")
        .or_else(|| fields.get("value"))
        .ok_or("missing semantic text")?;
    match value.get("type").and_then(|v| v.string().ok()) {
        Some("Leaf") => Ok(format!("L:{}", text.string()?)),
        Some("Other" | "OtherLeaf") => Ok(format!("O:{}", text.string()?)),
        Some("Value" | "Shared") => tagged(text),
        _ => Err("unsupported semantic value"),
    }
}
fn tags(value: &Json) -> Result<String, &'static str> {
    values(value)
        .iter()
        .map(tagged)
        .collect::<Result<Vec<_>, _>>()
        .map(|v| v.join(","))
}
fn evaluate(
    ast: &Json,
    family: Option<&str>,
    operator: bool,
) -> Result<Option<Json>, &'static str> {
    if *ast == Json::Null {
        return Ok(Some(Json::Null));
    }
    let Some(fields) = ast.get("fields") else {
        return Ok(None);
    };
    let field = |name| fields.get(name).unwrap_or(&Json::Null);
    if family == Some("semantic-cardinality") && fields.get("values").is_some() {
        return Ok(Some(tags(field("values"))?.to_json()));
    }
    if family == Some("mixed-values") {
        if fields.get("head").is_some()
            && fields.get("maybe").is_some()
            && fields.get("items").is_some()
        {
            return Ok(Some(
                format!(
                    "{}|{}|{}",
                    tagged(field("head"))?,
                    if *field("maybe") == Json::Null {
                        "-".into()
                    } else {
                        tagged(field("maybe"))?
                    },
                    tags(field("items"))?
                )
                .to_json(),
            ));
        }
        if fields.get("value").is_some() {
            return Ok(Some(tagged(field("value"))?.to_json()));
        }
    }
    if family == Some("cardinality") && fields.get("flags").is_some() {
        let mut total = if *field("head") == Json::Null {
            0.0
        } else {
            numeric(field("head"))?.ok_or("invalid head")?
        };
        for item in values(field("values")) {
            total += numeric(item)?.ok_or("invalid item")?;
        }
        total += if *field("tail") == Json::Null {
            0.0
        } else {
            1.0
        };
        total += values(field("flags")).len() as f64;
        return Ok(finite(total)?.map(|n| Json::Number(format!("{n:?}"))));
    }
    if operator
        || matches!(
            ast.get("type").and_then(|v| v.string().ok()),
            Some("Number" | "Literal" | "Binary" | "Power" | "Negation" | "Conditional")
        )
        || matches!(
            family,
            Some("right-associative" | "associative" | "evolution")
        )
    {
        return Ok(numeric(ast)?.map(|n| Json::Number(format!("{n:?}"))));
    }
    Ok(None)
}
fn finite(value: f64) -> Result<Option<f64>, &'static str> {
    if value.is_finite() {
        Ok(Some(value))
    } else {
        Err("non-finite evaluation value")
    }
}
// Java driver と同じ範囲。入力ではなく AST の数値葉と left/op/right を評価する。
fn numeric(value: &Json) -> Result<Option<f64>, &'static str> {
    match value {
        Json::Number(n) => return finite(n.parse().map_err(|_| "invalid number")?),
        Json::String(s) => {
            let s = s.trim();
            let end = s
                .find(|c: char| !c.is_ascii_digit() && !matches!(c, '+' | '-' | '.' | 'e' | 'E'))
                .unwrap_or(s.len());
            let mut rest = s[end..].trim_start();
            while !rest.is_empty() {
                if let Some(comment) = rest.strip_prefix("//") {
                    rest = comment
                        .find('\n')
                        .map_or("", |i| comment[i + 1..].trim_start());
                } else if let Some(comment) = rest.strip_prefix("/*") {
                    let Some(i) = comment.find("*/") else {
                        return Ok(None);
                    };
                    rest = comment[i + 2..].trim_start();
                } else {
                    return Ok(None);
                }
            }
            return match s[..end].parse::<f64>() {
                Ok(n) => finite(n),
                Err(_) => Ok(None),
            };
        }
        _ => {}
    }
    let Some(Json::Object(fields)) = value.get("fields") else {
        return Ok(None);
    };
    if value.get("type").and_then(|v| v.string().ok()) == Some("Negation") {
        return fields
            .get("value")
            .map_or(Ok(None), numeric)
            .map(|v| v.map(|v| -v));
    }
    if value.get("type").and_then(|v| v.string().ok()) == Some("Conditional") {
        let Some(condition) = fields.get("condition").map_or(Ok(None), numeric)? else {
            return Ok(None);
        };
        return fields
            .get(if condition != 0.0 {
                "thenExpr"
            } else {
                "elseExpr"
            })
            .map_or(Ok(None), numeric);
    }
    if fields.len() == 1 {
        return fields.get("value").map_or(Ok(None), numeric);
    }
    let (Some(left), Some(ops), Some(rights)) =
        (fields.get("left"), fields.get("op"), fields.get("right"))
    else {
        return Ok(None);
    };
    let (ops, rights) = (values(ops), values(rights));
    if fields.len() != 3 {
        return Ok(None);
    }
    if *left == Json::Null && rights.is_empty() && ops.len() == 1 {
        return numeric(&ops[0]);
    }
    if ops.len() != rights.len() {
        return Ok(None);
    }
    let Some(mut left) = numeric(left)? else {
        return Ok(None);
    };
    for (op, right) in ops.iter().zip(rights) {
        let (Ok(op), Some(right)) = (op.string(), numeric(right)?) else {
            return Ok(None);
        };
        left = match op.trim() {
            "+" => left + right,
            "-" => left - right,
            "*" => left * right,
            "/" => left / right,
            "^" => left.powf(right),
            _ => return Ok(None),
        };
        finite(left)?;
    }
    Ok(Some(left))
}
fn main() -> io::Result<()> {
    #[cfg(feature = "scanners")]
    scanners::Registry::new(EXTERN_CLASSES).map_err(io::Error::other)?;
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let request = json::read(&line);
        let id = request
            .as_ref()
            .ok()
            .and_then(|r| r.get("id"))
            .cloned()
            .unwrap_or(Json::Null);
        let response = request
            .and_then(|r| execute(&r))
            .unwrap_or_else(|error| Json::object([("id", id), ("error", error.to_json())]));
        let mut text = String::new();
        response.write(&mut text);
        writeln!(stdout, "{text}")?;
        stdout.flush()?;
    }
    Ok(())
}

#[cfg(feature="scanners")] use ubnfc_generated::{api, ast, rt};
#[cfg(feature="scanners")] #[path="../../runtime.rs"] #[allow(dead_code)] mod runtime;
#[cfg(feature="scanners")] mod scanner_parser {
//! IR の expression/rule ごとの静的関数。c=consumed, m=matchOnly。
#![allow(dead_code, unused_mut)]
use super::api::*;
use super::runtime::*;
#[allow(unused_imports)]
use super::rt::{diag::Diag,memo::Key};
pub fn parse(text:&str)->ParseResult {parse_with_options(text,ParseOptions::default())}
// issue #35 / D-070: 既定呼出しは呼出し元 thread の上で保守的な native stack 番兵
// （NATIVE_STACK_SENTINEL_BYTES、呼出し元が明示的に小さい stack で呼んでも安全な値）の
// まま解析する。番兵に max_depth より先に当たった（＝呼出し元の stack が小さいだけで、
// 論理上限にはまだ余裕がある）ときだけ、max_depth から見積もった十分な stack を持つ
// 専用 thread で 1 度だけ解析し直す。外部 TokenScanner を受け取る parse_with_scanner は
// 任意の状態を持つ scanner を thread 境界へ渡せないためこの対象外（既知の制約）。
pub fn parse_with_options(text:&str,options:ParseOptions)->ParseResult {
let (result,stack_exhausted)=parse_with_options_budget(text,options,NATIVE_STACK_SENTINEL_BYTES);
if result.ok || !stack_exhausted {return result;}
parse_with_options_escalated(text,options)
}
// issue #65 / D-070 wasm: wasm32 には OS スレッドの stack size 制御が無く
// （`wasm32-unknown-unknown` は既定で `std::thread` 自体を欠く）、この escalation は
// コンパイルできない。生成物は依存ゼロ・std のみのままにするため wasm32 では
// escalation を丸ごとコンパイル対象から外し、番兵budget（NATIVE_STACK_SENTINEL_BYTES）
// の結果、つまり既に "maximum parse depth exceeded" が入った診断へそのまま fallback する
// （crash しない。D-070 の契約どおり）。
#[cfg(not(target_arch = "wasm32"))]
fn parse_with_options_escalated(text:&str,options:ParseOptions)->ParseResult {
let budget=escalated_stack_budget(options.max_depth);
let stack_bytes=escalated_thread_stack_bytes(options.max_depth);
std::thread::scope(|scope| {
std::thread::Builder::new().stack_size(stack_bytes)
.spawn_scoped(scope, move || parse_with_options_budget(text,options,budget).0)
.expect("spawn escalated parser thread")
.join()
.unwrap_or_else(|payload| std::panic::resume_unwind(payload))
})
}
#[cfg(target_arch = "wasm32")]
fn parse_with_options_escalated(text:&str,options:ParseOptions)->ParseResult {
parse_with_options_budget(text,options,NATIVE_STACK_SENTINEL_BYTES).0
}
fn parse_with_options_budget(text:&str,options:ParseOptions,budget:usize)->(ParseResult,bool) {
parse_with_scanner_budget(text,options,&mut RejectExtern,budget)
}
pub fn parse_with_scanner(text:&str,options:ParseOptions,scanner:&mut dyn TokenScanner)->ParseResult {
parse_with_scanner_budget(text,options,scanner,NATIVE_STACK_SENTINEL_BYTES).0
}
fn parse_with_scanner_budget(text:&str,options:ParseOptions,scanner:&mut dyn TokenScanner,budget:usize)->(ParseResult,bool) {
// 診断は const DIAG で単相化する（D-036）。要求されていれば診断 session で 1 度だけ走り、
// そうでなければ fast session で走って、診断が要る結果のときだけ診断 session で解析し直す（D-023）。
if options.diagnostics {
let mut parser=Session::<true>::new(text,options,scanner,budget);
let step=parser.r0_c(State::default());
let stack_exhausted=parser.stack_sentinel_tripped();
return (parser.finish(step),stack_exhausted);
}
let mut parser=Session::<false>::new(text,options,&mut *scanner,budget);
let step=parser.r0_c(State::default());
let stack_exhausted=parser.stack_sentinel_tripped();
let (result,escalate)=parser.finish_checked(step);
if !escalate {return (result,stack_exhausted);}
let diag_options=ParseOptions{diagnostics:true,..options};
let mut parser=Session::<true>::new(text,diag_options,scanner,budget);
let step=parser.r0_c(State::default());
let stack_exhausted=stack_exhausted || parser.stack_sentinel_tripped();
(parser.finish(step),stack_exhausted)
}
fn entry_step<const DIAG: bool>(parser:&mut Session<'_,DIAG>,grammar:&str,entry:Option<&str>)->Result<Step,&'static str> {
Ok(match (grammar,entry) {
("OptionalList",None)=>parser.r0_c(State::default()),
("OptionalList",Some("Root"))=>parser.r0_c(State::default()),
_=>return Err("unsupported grammar or entry"),})}
// D-070: `parse_entry_budget` / `parse_entry_escalated` は `parse_entry_with_options` より
// 前に置く。driver.rs の scanner_hook / examples/p4-rust の build.rs はこの関数を
// テキストごと切り出して `parse_entry_with_scanner` へ改名するので、その範囲に
// この 2 つを含めない（含めると全文を丸ごと差し込む方の写しと二重定義になる）。
fn parse_entry_budget(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions,scanner:&mut dyn TokenScanner,budget:usize)->Result<(ParseResult,bool),&'static str> {
if options.diagnostics {
let mut parser=Session::<true>::new(text,options,scanner,budget);
let step=entry_step(&mut parser,grammar,entry)?;
let stack_exhausted=parser.stack_sentinel_tripped();
return Ok((parser.finish(step),stack_exhausted));
}
let mut parser=Session::<false>::new(text,options,scanner,budget);
let step=entry_step(&mut parser,grammar,entry)?;
let stack_exhausted=parser.stack_sentinel_tripped();
let (result,escalate)=parser.finish_checked(step);
if !escalate {return Ok((result,stack_exhausted));}
let diag_options=ParseOptions{diagnostics:true,..options};
let mut parser=Session::<true>::new(text,diag_options,scanner,budget);
let step=entry_step(&mut parser,grammar,entry)?;
let stack_exhausted=stack_exhausted || parser.stack_sentinel_tripped();
Ok((parser.finish(step),stack_exhausted))
}
// issue #35 / D-070: native stack 番兵に max_depth より先へ当たった（＝呼出し元 thread の
// stack が小さいだけ）ときだけ、max_depth から見積もった十分な stack を持つ専用 thread で
// 1 度だけ解析し直す。RejectExtern は状態を持たないので thread をまたいで再構築してよい。
#[cfg(not(target_arch = "wasm32"))]
fn parse_entry_escalated(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions)->Result<ParseResult,&'static str> {
let budget=escalated_stack_budget(options.max_depth);
let stack_bytes=escalated_thread_stack_bytes(options.max_depth);
std::thread::scope(|scope| {
std::thread::Builder::new().stack_size(stack_bytes)
.spawn_scoped(scope, move || {
let mut scanner=RejectExtern;
parse_entry_budget(grammar,entry,text,options,&mut scanner,budget)
})
.expect("spawn escalated parser thread")
.join()
.unwrap_or_else(|payload| std::panic::resume_unwind(payload))
}).map(|(result,_)| result)
}
// issue #65 / D-070 wasm: wasm32 では escalation を丸ごとコンパイル対象から外し、番兵
// budget（NATIVE_STACK_SENTINEL_BYTES）での再解析結果、つまり既に "maximum parse depth
// exceeded" が入った診断へそのまま fallback する（crash しない。D-070 の契約どおり）。
#[cfg(target_arch = "wasm32")]
fn parse_entry_escalated(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions)->Result<ParseResult,&'static str> {
let mut scanner=RejectExtern;
parse_entry_budget(grammar,entry,text,options,&mut scanner,NATIVE_STACK_SENTINEL_BYTES).map(|(result,_)| result)
}
pub fn parse_entry_with_options(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions)->Result<ParseResult,&'static str> {
let mut scanner=RejectExtern;
let (result,stack_exhausted)=parse_entry_budget(grammar,entry,text,options,&mut scanner,NATIVE_STACK_SENTINEL_BYTES)?;
if result.ok || !stack_exhausted {return Ok(result);}
/*STACK_ESCALATION*/parse_entry_escalated(grammar,entry,text,options)/*STACK_ESCALATION*/
}
impl<const DIAG: bool> Session<'_, DIAG> {
fn ll1_scan(&self,i:usize,p:usize)->Option<Option<usize>> {let _=(i,p);None}
fn r0_c(&mut self,state:State)->Step { if let Some(limit)=self.enter_rule(state) {return limit;}self.statistics.rule_evaluations+=1;let mark=self.mark();
let mut out=self.e0_c(state);
if out.ok {
let end=out.state.consumed;
out.events=self.event(Event::Rule {rule:0,span:[state.consumed,end],child:out.events,caps:(0,0)});
} else { self.restore(mark); }
if !out.ok {self.display_failures(state.consumed.max(state.matched),&["RootParser"]);}
self.depth-=1;out.diag=self.diag_rule(0,out.diag);out
}
fn e0_c(&mut self,state:State)->Step {
if self.options.ll1 && !DIAG && self.can_replay(0) && !self.options.wants_ast() && !self.options.lexical && !self.options.occurrences && !state.invert && state.matched==state.consumed {
if let Some(end)=self.ll1_run(0,state.consumed,|i,p|self.ll1_scan(i,p)) {let mut next=state;next.reset=false;if end>state.consumed {next.advance::<false>(end-state.consumed);}return Step::yes(next);}
}
let mut out=self.b0_c(state);
if out.ok {
} else {self.display_failures(state.consumed.max(state.matched),&[]);}
out
}
fn b0_c(&mut self,mut state:State)->Step {
state.reset=false;
let mut out=Step::yes(state);
out.state=state.begin();
let child=self.e1_c(out.state);out=self.combine(out,child);if !out.ok {out.state=state;return out;}
out.state=if out.ok {state.commit(out.state)} else {state};
out
}
fn e1_c(&mut self,state:State)->Step {
let mut out=self.b1_c(state);
if out.ok {
out.events=self.event(Event::Nest{kind:1,span:[state.consumed,out.state.consumed],child:out.events});
out.events=self.event(Event::Capture {site:0,span:[state.consumed,out.state.consumed],child:out.events,token_extent:false});
} else {self.display_failures(state.consumed.max(state.matched),&["Optional", "__CaptureSite"]);}
out
}
fn b1_c(&mut self,mut state:State)->Step {
let mut out=Step::yes(state);
out.state=state.begin();
let mut count=0usize;loop {let mark=self.mark();let before=out.state;
let mut child=self.e2_c(out.state);out.diag=self.diag_join(out.diag,child.diag);out.state=child.state;if !child.ok {self.restore(mark);break;}
out.events=self.join(out.events,child.events);count+=1;
if before.position::<false>()==out.state.position::<false>() {break;}
if count>=1 {break;}
}
let _=count;
if count>1 {out.ok=false;out.state=state;let d=self.diag_fail(state.position::<false>(),"expression");out.diag=self.diag_join(out.diag,d);}
out.state=if out.ok {state.commit(out.state)} else {state};
out
}
fn e2_c(&mut self,state:State)->Step {
let mut out=self.b2_c(state);
if out.ok {
} else {self.display_failures(state.consumed.max(state.matched),&[]);}
out
}
fn b2_c(&mut self,mut state:State)->Step {
state.reset=false;
let mut out=Step::yes(state);
out.state=state.begin();
let child=self.e3_c(out.state);out=self.combine(out,child);if !out.ok {out.state=state;return out;}
out.state=if out.ok {state.commit(out.state)} else {state};
out
}
fn e3_c(&mut self,state:State)->Step {
let mut out=self.b3_c(state);
if out.ok {
out.events=self.event(Event::Nest{kind:2,span:[state.consumed,out.state.consumed],child:out.events});
} else {self.display_failures(state.consumed.max(state.matched),&["'a'"]);}
out
}
fn b3_c(&mut self,mut state:State)->Step {
let mut out=Step::yes(state);
out.state=state.begin();
let mut count=0usize;loop {let mark=self.mark();let before=out.state;
let mut child=self.e4_c(out.state);out.diag=self.diag_join(out.diag,child.diag);out.state=child.state;if !child.ok {self.restore(mark);break;}
out.events=self.join(out.events,child.events);count+=1;
if before.position::<false>()==out.state.position::<false>() {break;}
}
let _=count;
if false {out.ok=false;out.state=state;let d=self.diag_fail(state.position::<false>(),"expression");out.diag=self.diag_join(out.diag,d);}
out.state=if out.ok {state.commit(out.state)} else {state};
out
}
fn e4_c(&mut self,state:State)->Step {
let mut out=self.b4_c(state);
if out.ok {
} else {self.display_failures(state.consumed.max(state.matched),&["'a'"]);}
out
}
fn b4_c(&mut self,mut state:State)->Step {
state.reset=false;
let mut out=Step::yes(state);
out.state=state.begin();
let child=self.e5_c(out.state);out=self.combine(out,child);if !out.ok {out.state=state;return out;}
out.state=if out.ok {state.commit(out.state)} else {state};
out
}
fn e5_c(&mut self,state:State)->Step {
let mut out=self.b5_c(state);self.display_reach(out.state.consumed.max(out.state.matched));
if out.ok {
out.events=self.relabel_token(out.events,5,0);
out.events=self.event(Event::Nest{kind:0,span:[state.consumed,out.state.consumed],child:out.events});
} else {self.display_failures(state.consumed.max(state.matched),&["'a'"]);}
out
}
fn b5_c(&mut self,mut state:State)->Step {
let mut out=Step::yes(state);
out=self.literal::<false>(out.state,"a",true,0,false,"a");
if !out.ok {self.display_fail(state.consumed.max(state.matched),"'a'");}
out
}
fn trivia_0<const MATCH:bool>(&mut self,state:State)->Step {
self.display_reach(state.consumed.max(state.matched));let mut out=Step::yes(state);loop {let before=out.state.position::<MATCH>();
if true {self.display_failures(out.state.consumed.max(out.state.matched),&[]);break;}
if out.state.position::<MATCH>()==before {break;}}
self.display_reach(out.state.consumed.max(out.state.matched));out}
fn skip_0<const MATCH:bool>(&self,state:State)->State {state}
}
pub fn parse_entry_with_scanner(grammar:&str,entry:Option<&str>,text:&str,options:ParseOptions,scanner:&mut dyn TokenScanner)->Result<ParseResult,&'static str> {
let (result,stack_exhausted)=parse_entry_budget(grammar,entry,text,options,&mut *scanner,NATIVE_STACK_SENTINEL_BYTES)?;
if result.ok || !stack_exhausted {return Ok(result);}
Ok(result)
}
}
const EXTERN_CLASSES: &[(&str,&str)] = &[
];

impl ToJson for Ast { fn to_json(&self)->Json { match self { Self::Text(s)=>s.to_json(),Self::Null=>Json::Null,
Self::g_OptionalListAST_2e_Root(node)=>Json::object([("type", "Root".to_json()),("span",node.span.to_json()),("fields",Json::object(vec![
("value",node.g_value.to_json()),
] as Vec<(&str,Json)>))]),
}}}
fn legacy_text(ast: &Ast, path: &str) -> bool {
    if path.is_empty() { return matches!(ast, Ast::Text(_)); }
    let Some(path) = path.strip_prefix("/fields/") else { return false; };
    let (field, rest) = path.split_once('/').unwrap_or((path, ""));
    let _ = (field, rest);
    match ast {
        _ => false,
    }
}
fn operator_ast(ast:&Ast)->bool {
let _=ast;false
}
const CAPTURE_BINDINGS: &[(&str,&str)] = &[
("expr:classic.ubnf:123:132:body/0/optional/capture/0","Root:0"),
];
