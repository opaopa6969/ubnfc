use ubnfc_generated::{
    editor::*,
    editor_json::{Json, ToJson},
};
struct Schema;
impl CompletionProvider for Schema {
    fn identifiers(&self, _: &str, _: usize) -> Vec<String> {
        vec!["customer".into(), "count".into(), "customer".into()]
    }
}
impl Validator for Schema {
    fn validate(&self, _: &str, _: &ubnfc_generated::ParseResult) -> Vec<SemanticDiagnostic> {
        vec![SemanticDiagnostic {
            start_cp: 3,
            end_cp: 4,
            message: "スキーマの検査".into(),
            severity: 2,
        }]
    }
}
impl HoverProvider for Schema {
    fn documentation(&self, _: &str, _: usize) -> Option<String> {
        Some("スキーマの説明".into())
    }
}
#[test]
fn semantic_extensions_and_json_errors() {
    let editor = Editor {
        validator: Some(&Schema),
        completion_provider: Some(&Schema),
        hover_provider: Some(&Schema),
    };
    let Json::Array(items) = editor.completions("cu", 2) else {
        panic!()
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].get("label"), Some(&"customer".to_json()));
    let Json::Array(items) = editor.diagnostics("/* 😀 */") else {
        panic!()
    };
    let row = items.last().unwrap();
    assert_eq!(
        row.get("rangeCp"),
        Some(&vec![3usize, 4].as_slice().to_json())
    );
    assert_eq!(
        row.get("range")
            .unwrap()
            .get("end")
            .unwrap()
            .get("character"),
        Some(&5usize.to_json())
    );
    assert!(editor
        .hover("", 0)
        .get("contents")
        .unwrap()
        .get("value")
        .unwrap()
        .string()
        .unwrap()
        .contains("スキーマの説明"));
    // 口を注入した Editor の JSON 境界（#268）。既定の request には口が無い。
    let request = r#"{"method":"hover","text":"","cursor":0}"#;
    assert!(editor.request(request).contains("スキーマの説明"));
    assert!(!ubnfc_generated::editor::request(request).contains("スキーマの説明"));
    assert!(editor
        .request(r#"{"method":"diagnostics","text":"/* 😀 */"}"#)
        .contains("スキーマの検査"));
    // 説明の文の言語（#272）。無い・知らない言語なら日本語。
    for (locale, message) in [
        ("", "構文エラー"),
        (r#","locale":"fr""#, "構文エラー"),
        (r#","locale":"en-US""#, "Syntax error"),
    ] {
        let request = format!(r#"{{"method":"diagnostics","text":"\u0001"{locale}}}"#);
        let rows = ubnfc_generated::editor::request(&request);
        assert!(rows.contains(message), "{request}: {rows}");
    }
    for request in [
        "{",
        r#"{"method":"hover","text":"","cursor":-1}"#,
        r#"{"method":"hover","text":"","cursor":1.5}"#,
        r#"{"method":"unknown","text":""}"#,
        r#"{"method":"diagnostics","text":null}"#,
    ] {
        assert!(ubnfc_generated::editor::request(request).contains("error"));
    }
    assert_eq!(hover("", usize::MAX), Json::Null);
}
