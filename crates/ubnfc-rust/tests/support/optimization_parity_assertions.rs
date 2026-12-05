#[cfg(test)]
mod optimization_parity {
    use super::*;
    use serde_json::{json, Value};

    fn observe(result: &ParseResult) -> Value {
        json!({
            "accepted": result.ok, "consumed": result.consumed_cp, "matched": result.matched_cp,
            "ast": result.ast.as_ref().map(|ast| ast.canonical_value()),
            "declarations": result.declarations.iter().map(|d| json!([d.name, d.offset_cp])).collect::<Vec<_>>(),
            "references": result.references.iter().map(|r| json!([r.name, r.offset, r.len])).collect::<Vec<_>>(),
            "scopeDiagnostics": result.scope_diagnostics.iter().map(|d| json!([d.msg, d.offset, d.len, format!("{:?}", d.severity).to_uppercase()])).collect::<Vec<_>>(),
            "diagnostics": result.diagnostics.iter().map(|d| json!({
                "kind": match d.kind { DiagnosticKind::Syntax => "syntax", DiagnosticKind::TrailingInput => "trailing_input", _ => "other" },
                "farthest": d.farthest_cp, "expected": d.farthest_expected
            })).collect::<Vec<_>>()
        })
    }

    fn meaning(mut result: ParseResult) -> ParseResult {
        // 計数だけは非共有の実装観測。それ以外は言語内で丸ごと比較する。
        result.statistics = Statistics::default();
        result
    }

    #[test]
    fn every_combination_keeps_ast_scope_and_diagnostics() {
        let cases: Value = serde_json::from_str(include_str!("../cases.json")).unwrap();
        let mut saw_cache = false;
        let mut saw_memo = false;
        for build_ast in [false, true] {
            for occurrences in [false, true] {
                for diagnostics in [false, true] {
                    for row in cases.as_array().unwrap() {
                        let input = row["input"].as_str().unwrap();
                        let mut expected = row.clone();
                        expected.as_object_mut().unwrap().remove("input");
                        if !build_ast {
                            expected["ast"] = Value::Null;
                        }
                        let mut baseline = None;
                        for mask in 0..32 {
                            let options = ParseOptions {
                                build_ast,
                                occurrences,
                                diagnostics,
                                scan: false,
                                ll1: false,
                                predict: mask & 1 != 0,
                                factor: mask & 2 != 0,
                                memo: mask & 4 != 0,
                                lexical_cache: mask & 8 != 0,
                                reuse_buffers: mask & 16 != 0,
                                ..Default::default()
                            };
                            // 同一 thread で異なる入力を挟む。pool 再利用が前回の内容を漏らさない。
                            for _ in 0..2 {
                                let _ = parse_with_options("!", options);
                                let result = parse_with_options(input, options);
                                assert_eq!(observe(&result), expected, "{input} mask={mask}");
                                let stats = result.statistics;
                                assert!(stats.rule_evaluations > 0);
                                if !options.memo {
                                    assert_eq!(stats.memo_hits, 0);
                                    assert_eq!(stats.memo_entries, 0);
                                }
                                if !options.lexical_cache {
                                    assert_eq!((stats.lexical_runs, stats.lexical_probes), (0, 0));
                                } else {
                                    assert!(stats.lexical_runs <= stats.lexical_probes);
                                    saw_cache |= stats.lexical_runs > 0;
                                }
                                if !build_ast {
                                    assert_eq!(stats.ast_nodes, 0);
                                }
                                saw_memo |= stats.memo_hits > 0;
                                let result = meaning(result);
                                if let Some(reference) = &baseline {
                                    assert_eq!(&result, reference, "{input} mask={mask}");
                                } else {
                                    baseline = Some(result);
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(saw_cache, "fixture が lexical cache を実際に使用する");
        assert!(saw_memo, "fixture が memo hit を実際に発生させる");
    }

    #[test]
    fn statistics_belong_to_the_returned_attempt_and_not_the_pool() {
        let options = ParseOptions {
            scan: false,
            ll1: false,
            lexical_cache: true,
            ..Default::default()
        };
        for reuse_buffers in [false, true] {
            let options = ParseOptions {
                reuse_buffers,
                ..options
            };
            let first = parse_with_options("ab:ab", options);
            let _ = parse_with_options("😀:😀", options);
            let again = parse_with_options("ab:ab", options);
            assert_eq!(first.statistics, again.statistics);
            let fast_failure = parse_with_options("ab:", options);
            let diagnosed = parse_with_options(
                "ab:",
                ParseOptions {
                    diagnostics: true,
                    ..options
                },
            );
            assert!(!fast_failure.ok);
            // 診断用に再解析した場合も 2 回分を合算しない。
            assert_eq!(fast_failure.statistics, diagnosed.statistics);
            assert_eq!(meaning(fast_failure), meaning(diagnosed));
        }
        let base = ParseOptions {
            memo: false,
            predict: false,
            factor: false,
            scan: false,
            ll1: false,
            ..Default::default()
        };
        let unfactored = parse_with_options("ab:ab", base);
        let factored = parse_with_options(
            "ab:ab",
            ParseOptions {
                factor: true,
                ..base
            },
        );
        assert!(factored.statistics.rule_evaluations < unfactored.statistics.rule_evaluations);
        assert_eq!(meaning(factored), meaning(unfactored));
    }
}
