#[cfg(test)]
mod extern_parity {
    use super::*;
    struct Scanner {
        // Send でない状態も借用 scanner 入口で扱える。
        calls: std::rc::Rc<std::cell::Cell<usize>>,
    }
    impl TokenScanner for Scanner {
        fn scan(
            &mut self,
            id: &str,
            input: &str,
            state: State,
            _: bool,
            _: &rt::scope::ScopeStore,
        ) -> ScanResult {
            assert_eq!(id, "ExternProbe::SCAN");
            assert_eq!(state.consumed, 0);
            self.calls.set(self.calls.get() + 1);
            let ok = input.starts_with('\'');
            let end = if ok {
                input.rfind('\'').unwrap() + 1
            } else {
                0
            };
            ScanResult {
                ok,
                consumed_end: end,
                matched_end: end,
                value_span: if ok { [1, end - 1] } else { [0, 0] },
                diagnostics: if ok {
                    vec![]
                } else {
                    vec![ScanDiagnostic {
                        offset: input.len(),
                        expected: "SCAN",
                    }]
                },
                effects: if ok {
                    vec![ScanEffect::Declare {
                        name: "value".into(),
                        offset_cp: 1,
                    }]
                } else {
                    vec![]
                },
            }
        }
    }
    #[test]
    fn observations() {
        let cases: serde_json::Value = serde_json::from_str(include_str!("../cases.json")).unwrap();
        for row in cases.as_array().unwrap() {
            let input = row["input"].as_str().unwrap();
            for memo in [false, true] {
                for diagnostics in [false, true] {
                    let mut scanner = Scanner {
                        calls: Default::default(),
                    };
                    let result = parse_with_scanner(
                        input,
                        ParseOptions {
                            memo,
                            diagnostics,
                            factor: false,
                            occurrences: true,
                            value_spans: true,
                            ..Default::default()
                        },
                        &mut scanner,
                    );
                    assert_eq!(result.ok, row["accepted"].as_bool().unwrap());
                    assert_eq!(result.consumed_cp as u64, row["consumed"].as_u64().unwrap());
                    assert_eq!(result.matched_cp as u64, row["matched"].as_u64().unwrap());
                    assert_eq!(
                        scanner.calls.get() as u64,
                        row["calls"].as_u64().unwrap()
                            * if !result.ok && !diagnostics { 2 } else { 1 }
                    );
                    assert_eq!(
                        result.declarations.len() as u64,
                        row["declarations"].as_u64().unwrap()
                    );
                    if result.ok {
                        assert_eq!(serde_json::json!(result.captures[0].span), row["capture"]);
                        assert_eq!(
                            input.rfind('\'').unwrap() as u64 + 1,
                            row["scannerEndUtf8"].as_u64().unwrap()
                        );
                        assert_eq!(result.declarations[0].name, "value");
                        assert_eq!(result.declarations[0].offset_cp, 1);
                        assert!(result.value_spans.iter().any(|v| v.path == "/fields/text"
                            && serde_json::json!(v.span) == row["valueSpan"]));
                        let Some(Ast::g_ExternProbeAST_2e_Item(item)) = &result.ast else {
                            panic!("Item が必要");
                        };
                        assert_eq!(item.g_text, row["text"].as_str().unwrap());
                    } else {
                        let diag = &result.diagnostics[0];
                        assert_eq!(diag.farthest_cp as u64, row["farthest"].as_u64().unwrap());
                        assert_eq!(serde_json::json!(diag.farthest_expected), row["expected"]);
                    }
                }
            }
        }
        // Java は登録エラー。Rust は既定 RejectExtern が構文失敗を返す。
        let missing = parse_with_options(
            "'😀'y",
            ParseOptions {
                diagnostics: true,
                ..Default::default()
            },
        );
        assert!(!missing.ok);
        assert_eq!(missing.diagnostics[0].kind, DiagnosticKind::Syntax);
        assert_eq!(missing.consumed_cp, 0);
    }
}
