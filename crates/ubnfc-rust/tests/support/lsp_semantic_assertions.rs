//! 意味の口（#268）の補完の候補を、共通 fixture の全位置で確かめる。
//! fixture の期待値は Java と Rust の両方が返す応答なので、ここで両方の候補を確かめたことになる。
use ubnfc_generated::{
    editor_json::{read, Json},
    lsp::offset,
    parse_with_options, ParseOptions,
};
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
/// 解析が誤りなしで進んだ位置（code point）。回復なしで成功すれば usize::MAX。
fn reach(text: &str) -> usize {
    let parsed = parse_with_options(
        text,
        ParseOptions {
            build_ast: false,
            ..Default::default()
        },
    );
    if parsed.ok && parsed.recoveries.is_empty() {
        return usize::MAX;
    }
    parsed
        .diagnostics
        .first()
        .map_or(0, |d| d.offset_cp.max(d.farthest_cp))
}
fn text_of<'a>(value: Option<&'a Json>) -> &'a str {
    value.and_then(|j| j.string().ok()).unwrap_or("")
}
#[test]
fn completion_candidates_fit_where_they_are_offered() {
    let fixture = read(include_str!("semantic.json")).unwrap();
    let Some(Json::Array(sessions)) = fixture.get("sessions") else {
        panic!("sessions が無い")
    };
    let (mut checked, mut provided) = (0, 0);
    for session in sessions {
        let Some(Json::Array(rows)) = session.get("exchanges") else {
            panic!("exchanges が無い")
        };
        let mut text = String::new();
        for row in rows {
            let request = row.get("request").unwrap();
            let params = request.get("params").unwrap_or(&Json::Null);
            match text_of(request.get("method")) {
                "textDocument/didOpen" => {
                    text = text_of(params.get("textDocument").and_then(|d| d.get("text"))).into()
                }
                "textDocument/didChange" => {
                    if let Some(Json::Array(changes)) = params.get("contentChanges") {
                        text = text_of(changes.last().and_then(|c| c.get("text"))).into();
                    }
                }
                "textDocument/completion" => {
                    let chars: Vec<char> = text.chars().collect();
                    let cursor = offset(&text, params.get("position").unwrap());
                    let mut start = cursor;
                    while start > 0 && word(chars[start - 1]) {
                        start -= 1;
                    }
                    let prefix: String = chars[start..cursor].iter().collect();
                    let Some(Json::Array(expected)) = row.get("expected") else {
                        panic!("expected が無い")
                    };
                    let Some(Json::Array(items)) = expected[0].get("result") else {
                        panic!("補完の応答が配列でない: {row:?}")
                    };
                    let head: String = chars[..start].iter().collect();
                    let head_reaches = reach(&head) >= start;
                    for item in items {
                        let label = text_of(item.get("label"));
                        let from_provider = text_of(item.get("detail")) == "識別子";
                        // 前半が手前で止まる位置では、生成した候補（手前の位置の終端）を出さない（#284）。
                        assert!(
                            head_reaches || from_provider,
                            "{text:?} の {cursor} は前半が手前で止まるのに {label:?} が出る"
                        );
                        // 直前の語とくっつかない。置き換える語の前は語の字でなく、候補はその語の続き。
                        assert!(start == 0 || !word(chars[start - 1]));
                        assert!(
                            label.to_lowercase().starts_with(&prefix.to_lowercase()),
                            "{text:?} の {cursor} で {label:?} は {prefix:?} の続きでない"
                        );
                        // その場に書いても誤りにならない。書いた全文の解析が候補の終わりより手前で止まらない。
                        let written = chars[..start].iter().collect::<String>()
                            + label
                            + &chars[cursor..].iter().collect::<String>();
                        assert!(
                            reach(&written) >= start + label.chars().count(),
                            "{text:?} の {cursor} に {label:?} を書くと誤りになる: {written:?}"
                        );
                        checked += 1;
                        provided += usize::from(from_provider);
                    }
                }
                _ => {}
            }
        }
    }
    // 生成した候補と言語側の候補の両方を確かめたこと。
    assert!(checked > 60 && provided > 20, "{checked} {provided}");
}
