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
    bindings: &ubnfc_generated::ParseBindings,
) -> Result<ubnfc_generated::ParseResult, &'static str> {
    // 字句 scanner を使わない文法には、native の深さ再試行を持つ公開入口を使う。
    // custom ADAPTER の無い文法は parse bindings を読まない（#164）。
    let _ = bindings;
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
    // #164: custom ADAPTER の context が読む parse bindings（string → 順序付き string 列）。
    // 解析前に 1 度だけ固定し、prefix 解析と全入力解析の両方に同じ snapshot を渡す。
    let bindings = match options.get("bindings") {
        None | Some(Json::Null) => ubnfc_generated::ParseBindings::default(),
        Some(Json::Object(entries)) => {
            let mut values = std::collections::BTreeMap::new();
            for (key, list) in entries {
                let Json::Array(items) = list else { return Err("invalid bindings") };
                let items = items
                    .iter()
                    .map(|item| item.string().map(str::to_owned).map_err(|_| "invalid bindings"))
                    .collect::<Result<Vec<_>, _>>()?;
                values.insert(key.clone(), items);
            }
            ubnfc_generated::ParseBindings::new(values)
        }
        Some(_) => return Err("invalid bindings"),
    };
    // 位置ごとの字句 cache は既定 off。corpus 全体を cache 有効で回すための脱出口。
    let lexing_mode = match options.get("lexingMode").map(Json::string).transpose()? {
        None | Some("DIRECT") => ubnfc_generated::LexingMode::Direct,
        Some("TRIVIA_CACHE") => ubnfc_generated::LexingMode::TriviaCache,
        Some("TOKENS_LAZY") => ubnfc_generated::LexingMode::TokensLazy,
        Some("TOKENS_EAGER") => ubnfc_generated::LexingMode::TokensEager,
        _ => return Err("invalid lexingMode"),
    };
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
            lexing_mode,
            collect_lexemes: options.get("lexemes").map(Json::boolean).transpose()?.unwrap_or(false),
            preserve_trivia: options.get("preserveTrivia").map(Json::boolean).transpose()?.unwrap_or(true),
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
        &bindings,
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
            lexing_mode,
            collect_lexemes: options.get("lexemes").map(Json::boolean).transpose()?.unwrap_or(false),
            preserve_trivia: options.get("preserveTrivia").map(Json::boolean).transpose()?.unwrap_or(true),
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
        &bindings,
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
            DiagnosticKind::Name(kind) => kind,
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
        if let (DiagnosticKind::Name(_), Json::Object(fields)) = (d.kind, &mut row) {
            // #180: 名前の失敗は trim 後の名前の CP 範囲（Classic の nameSpan）を持つ。
            fields.insert("length".into(), d.length_cp.to_json());
        }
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
    if let Some(session) = &result.lexing {
        fields.insert("lexemes".into(), Json::Array(session.lexemes().iter().map(|part| Json::object([
            ("kind",Json::String(part.kind.into())),("name",Json::String(part.name.into())),
            ("span",part.span.to_json()),("text",Json::String(session.text(part).into()))
        ])).collect()));
        fields.insert("lexingSource".into(), Json::String(session.source().into()));
    }
    // #186: エディタ用の CST（`options.editorCst` を渡した要求だけ。既定の入口を解析する）。
    if let Some(request) = options.get("editorCst") {
        let diagnostics = matches!(request.get("diagnostics"), Some(Json::Bool(true)));
        let base = ParseOptions { memo, diagnostics, lexing_mode, max_depth, ..Default::default() };
        fields.insert("editorCst".into(), editor_cst(input, request, base)?);
    }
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

fn editor_cst(input: &str, request: &Json, base: ParseOptions) -> Result<Json, &'static str> {
    use ubnfc_generated::editor_cst::{parse_editor_cst_with, Options};
    let Some(Json::Array(completions)) = request.get("completions") else {
        return Err("invalid editorCst");
    };
    let completions = completions.iter().map(Json::string).collect::<Result<Vec<_>, _>>()?;
    let limit = |key: &str, default: usize| match request.get(key) {
        None => Ok(default),
        Some(Json::Number(n)) => n.parse().map_err(|_| "invalid editorCst"),
        Some(_) => Err("invalid editorCst"),
    };
    let defaults = Options::default();
    let options = Options {
        max_fragments: limit("maxFragments", defaults.max_fragments)?,
        max_attempts: limit("maxAttempts", defaults.max_attempts)?,
    };
    json::read(&parse_editor_cst_with(input, &completions, options, base)?.canonical_json())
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
