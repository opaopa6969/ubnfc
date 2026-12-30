//! Classic と共通の入力（`fixtures/spec-corpus/README.md`）を、手書きと自己ホストの両 frontend で読む（#301）。
use serde_json::Value;
use ubnfc_front::syntax::{self, ast::UbnfFile, Span};

fn cases(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// 両 frontend の AST は全 field・全 span が一致する。
fn parse(source: &str) -> UbnfFile {
    let manual = syntax::parse_file(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    let generated = ubnfc_selfhost::parse_file(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    assert_eq!(generated, manual, "{source}");
    manual
}

#[test]
fn tokens_after_rules_keep_declaration_order_and_source_positions() {
    let cases = cases(include_str!(
        "../../../fixtures/spec-corpus/token-declaration-order/cases.json"
    ));
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), 5);
    for case in cases {
        for ending in ["\n", "\r\n"] {
            let [source, grouped] =
                ["source", "grouped"].map(|key| case[key].as_str().unwrap().replace('\n', ending));
            // 一覧ごとに、宣言の原文の並びが同じ。
            let declarations = |text: &str| {
                parse(text)
                    .grammars
                    .iter()
                    .map(|g| {
                        let at = |span: Span| text[span.start..span.end].to_owned();
                        (
                            g.name.clone(),
                            g.tokens.iter().map(|t| at(t.span)).collect::<Vec<_>>(),
                            g.rules.iter().map(|r| at(r.span)).collect::<Vec<_>>(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(declarations(&source), declarations(&grouped), "{case}");
            // 位置は移動前の実際の宣言の位置。
            let file = parse(&source);
            let grammar = &file.grammars[0];
            assert!(
                grammar.rules[0].span.start < grammar.tokens[0].span.start,
                "{case}"
            );
        }
    }
}

#[test]
fn setting_and_import_order_is_still_fixed() {
    for (source, at) in [
        (
            "grammar G { @ubnf: v2 @import a from 'b' R ::= 'x'; }",
            "from",
        ),
        ("grammar G { R ::= 'x'; @import a from 'b' }", "from"),
        ("grammar G { R ::= 'x'; @whitespace: none }", ": none"),
        (
            "grammar G { @ubnf: v2 token X ::= 'x'; @whitespace: none R ::= X; }",
            ": none",
        ),
        ("grammar G { token T=ANY; R ::= T; }", "; R"),
        ("grammar G { R ::= 'x'; token T ANY }", "ANY"),
    ] {
        let manual = syntax::parse_file(source).unwrap_err().span;
        assert_eq!(manual.start, source.find(at).unwrap(), "{source}");
        let generated = ubnfc_selfhost::parse_file(source).unwrap_err();
        assert!(generated.span().is_some(), "{source}");
    }
}

#[test]
fn shared_block_comment_cases_match() {
    let cases = cases(include_str!(
        "../../../fixtures/spec-corpus/ubnf-block-comments/cases.json"
    ));
    // 1 件目は `'+' @typeof(x) Item` を含み、自己記述文法はこの `typeof` を capture 名として読む
    // （コメントと関係のない既知の差、docs/design/05-selfhost.md）。受理だけを確かめる。
    // 2 件目の引数付き規則は自己記述文法に無いので、手書き frontend だけで読む。
    let accept = cases["accept"].as_array().unwrap();
    for source in accept {
        syntax::parse_file(source.as_str().unwrap()).unwrap();
    }
    ubnfc_selfhost::parse_file(accept[0].as_str().unwrap()).unwrap();
    let mut checked = 0;
    for case in cases["reject"].as_array().unwrap() {
        // REGEX の廃止は構文でなく検証の診断なので、構文解析は通る（ubnfc の既存の形）。
        if case["id"] == "retired" {
            continue;
        }
        let source = case["source"].as_str().unwrap();
        let offset = case["offset"].as_u64().unwrap() as usize;
        let byte = source.char_indices().nth(offset).unwrap().0;
        let error = syntax::parse_file(source).unwrap_err();
        assert_eq!(error.span.start, byte, "{case}");
        let error = ubnfc_selfhost::parse_file(source).unwrap_err();
        // `/* /* */ */` の余った `*/` だけは、生成 frontend が直前の空白を指す。
        let expected = byte - usize::from(case["id"] == "not-nested");
        assert_eq!(error.span().map(|s| s.start), Some(expected), "{case}");
        checked += 1;
    }
    assert_eq!(checked, 9);
}
