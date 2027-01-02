#[cfg(test)]
mod event_demand {
    macro_rules! compare {
        ($grammar:ident, $inputs:expr) => {{
            use crate::$grammar::{parse_with_options, ParseOptions, Statistics};
            let mut counts = Vec::new();
            for input in $inputs {
                let input: &str = input.as_ref();
                for mask in 0..32 {
                    let options = ParseOptions {
                        ll1: false,
                        value_spans: true,
                        ast_tree: true,
                        scan: mask & 1 != 0,
                        factor: mask & 2 != 0,
                        memo: mask & 4 != 0,
                        diagnostics: mask & 8 != 0,
                        predict: mask & 16 != 0,
                        ..Default::default()
                    };
                    let slim = parse_with_options(input, options);
                    let full = parse_with_options(input, ParseOptions { occurrences: true, ..options });
                    counts.push((slim.ok, slim.statistics.recipes, full.statistics.recipes));
                    assert!(slim.statistics.recipes <= full.statistics.recipes);
                    let meaning = |mut result: crate::$grammar::ParseResult| {
                        // 計数と、求めたときだけ出る出現表を除いて丸ごと比べる。
                        result.statistics = Statistics::default();
                        result.captures.clear();
                        format!("{result:?}")
                    };
                    assert_eq!(meaning(slim), meaning(full), "{input:?} mask={mask}");
                }
            }
            counts
        }};
    }

    #[test]
    fn every_kind_of_reader_sees_the_same_values() {
        let parts = [
            "let a = 1", "let a = -2", "let b : 'q r'", "let c = ((( 'x' )))", "call f()", "call f(1, 'é', -3)",
            "[a 'b c' d]", "[]", "<!z 'hidden'>", "<'plain'>", "'top'", "; #m ;", "#n", "// コメント\n", "let", "(", "'",
        ];
        let mut inputs = vec![String::new()];
        for a in parts {
            for b in parts {
                inputs.push(format!("{a} ; {b}"));
                inputs.push(format!("{a}\n{b} end '終'"));
            }
        }
        let counts = compare!(probe, &inputs);
        assert!(counts.iter().filter(|c| c.0).count() > 3000, "受理する入力が足りない");
        assert!(counts.iter().any(|c| c.0 && c.1 < c.2), "省ける event がある");
    }

    #[test]
    fn json_records_less_than_half_of_the_events() {
        let inputs = [
            r#"{"a": [1, -2.5e3, "x\ty", true], "é😀": {"b": null, "c": []}, "": [{}, "", false]}"#,
            "[1 , 2 , 3]", "{", "[1,]", "  \"é\"  ", "01",
        ];
        for (ok, slim, full) in compare!(json, inputs) {
            assert!(!ok || slim * 2 < full, "event が半分以下でない: {slim} / {full}");
        }
    }
}
