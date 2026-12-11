use super::*;
pub(super) fn settings(settings: &[a::GlobalSetting]) -> Settings {
    let mut out = Settings {
        comment: None,
        interleave: None,
        whitespace: None,
    };
    for setting in settings {
        match setting {
            a::GlobalSetting::String { key, value, .. } if key == "whitespace" => {
                out.whitespace = Some(style(value))
            }
            a::GlobalSetting::String { key, value, .. } if key == "interleave" => {
                out.interleave = Some(value.clone())
            }
            a::GlobalSetting::Block { key, entries, .. } if key == "comment" => {
                let get = |key| {
                    entries
                        .iter()
                        .find(|e| e.key == key)
                        .map(|e| e.value.clone())
                };
                // `block: '(* *)'`（open と close を空白で区切った 1 値）は
                // blockOpen/blockClose と同じ IR 表現へ写す（D-018 comment-trivia、
                // corpus/oracle/comment-block.json）。明示の blockOpen/blockClose が優先。
                let block = get("block").and_then(|v| {
                    let mut parts = v.split_whitespace();
                    match (parts.next(), parts.next(), parts.next()) {
                        (Some(open), Some(close), None) => {
                            Some((open.to_string(), close.to_string()))
                        }
                        _ => None,
                    }
                });
                out.comment = Some(CommentSettings {
                    line: get("line"),
                    block_open: get("blockOpen").or_else(|| block.as_ref().map(|b| b.0.clone())),
                    block_close: get("blockClose").or_else(|| block.as_ref().map(|b| b.1.clone())),
                });
            }
            _ => {}
        }
    }
    out
}
fn style(value: &str) -> SettingsWhitespace {
    if value.trim().eq_ignore_ascii_case("none") {
        SettingsWhitespace::None
    } else if value.trim().eq_ignore_ascii_case("javaStyle") {
        SettingsWhitespace::JavaStyle
    } else {
        SettingsWhitespace::Named(value.trim().into())
    }
}
pub(super) fn policy(cx: &mut Context<'_>, grammar: &r::Grammar, rule: &r::ResolvedRule) -> String {
    let token_stream = grammar.settings.iter().any(|s| matches!(s, a::GlobalSetting::String {key, ..} | a::GlobalSetting::Block {key, ..} if key == "tokenStream"))
        || crate::lexical_contexts::grammar_enabled(grammar);
    let profiles = crate::packages::whitespace_profiles(cx.grammar, grammar);
    let profile_style = |s: &str| {
        if profiles.contains(s) {
            SettingsWhitespace::JavaStyle
        } else {
            style(s)
        }
    };
    let mut raw = settings(&grammar.settings);
    if let Some(SettingsWhitespace::Named(s)) = &raw.whitespace {
        raw.whitespace = Some(profile_style(s));
    }
    let whitespace = rule.annotations.iter().find_map(|a| match a {
        a::Annotation::Whitespace { style: s, .. } => Some(s.as_deref().unwrap_or("javaStyle")),
        _ => None,
    });
    let interleave = rule.annotations.iter().find_map(|a| match a {
        a::Annotation::Interleave { profile, .. } => Some(profile.clone()),
        _ => None,
    });
    if let Some(s) = whitespace {
        raw.whitespace = Some(profile_style(s));
    }
    if let Some(p) = &interleave {
        raw.interleave = Some(p.clone());
    }
    let enabled = whitespace
        .map(|s| profile_style(s) != SettingsWhitespace::None)
        .unwrap_or_else(|| {
            interleave.is_some()
                || raw
                    .whitespace
                    .as_ref()
                    .is_some_and(|s| *s != SettingsWhitespace::None)
                || raw.interleave.is_some()
                || raw
                    .comment
                    .as_ref()
                    .is_some_and(|c| c.line.is_some() || c.block_open.is_some())
        });
    // Java の delimiter クラスは grammar で共有する。別 rule が javaStyle を
    // 要求していると comment-only rule でも同じ集合を使う。
    let full=settings(&grammar.settings).whitespace.as_ref().is_some_and(|s| *s==SettingsWhitespace::JavaStyle || matches!(s, SettingsWhitespace::Named(n) if profiles.contains(n)))||grammar.rules.iter().any(|r|r.annotations.iter().any(|a|matches!(a,a::Annotation::Interleave {..})||matches!(a,a::Annotation::Whitespace {style:s,..} if s.as_deref().is_none_or(|s|profile_style(s)==SettingsWhitespace::JavaStyle))))||raw.interleave.is_some();
    let mut delimiters = vec![];
    let named = match &raw.whitespace {
        Some(SettingsWhitespace::Named(name)) => grammar
            .tokens
            .iter()
            .find(|t| t.name == *name)
            .and_then(|t| match &t.value {
                r::ResolvedTokenValue::Declarative { expression } => {
                    Some((expression.clone(), t.name.clone()))
                }
                _ => None,
            }),
        _ => None,
    };
    if enabled {
        if let Some((expression, label)) = named {
            delimiters.push(Delimiter::Lexical { expression, label });
        } else {
            if full {
                delimiters.push(Delimiter::Characters {
                    code_points: vec![9, 10, 11, 12, 13, 32],
                });
            }
            if full {
                delimiters.push(Delimiter::LineComment {
                    open: "//".into(),
                    line_end_profile: DelimiterLineCommentLineEndProfile,
                });
                delimiters.push(Delimiter::BlockComment {
                    open: "/*".into(),
                    close: "*/".into(),
                });
            }
            // D-018 comment-trivia (2)(3): 明示 @comment の line / block は値どおりの区切りを
            // javaStyle の既定集合へ追加する（置換しない。同一の区切りは重複除去）。
            // javaStyle 相当がなければ明示コメントだけを有効にする。旧 Java が line の値を
            // 読まずに `//` を登録していた挙動（D-017 疑義 9）は再現しない。
            let mut push = |d: Delimiter| {
                if !delimiters.contains(&d) {
                    delimiters.push(d);
                }
            };
            if let Some(c) = &raw.comment {
                if let Some(line) = c.line.as_deref().filter(|s| !s.is_empty()) {
                    push(Delimiter::LineComment {
                        open: line.into(),
                        line_end_profile: DelimiterLineCommentLineEndProfile,
                    });
                }
                if let (Some(open), Some(close)) = (&c.block_open, &c.block_close) {
                    if !open.is_empty() && !close.is_empty() {
                        push(Delimiter::BlockComment {
                            open: open.clone(),
                            close: close.clone(),
                        });
                    }
                }
            }
        }
    }
    if let Some(p) = cx
        .out
        .semantics
        .trivia
        .policies
        .iter()
        .find(|p| p.token_stream == token_stream && p.raw_settings == raw && p.effective_delimiter_set == delimiters)
    {
        return p.id.clone();
    }
    let base = if enabled {
        "trivia:javaStyle"
    } else {
        "trivia:none"
    };
    let id = if cx
        .out
        .semantics
        .trivia
        .policies
        .iter()
        .any(|p| p.id == base)
    {
        format!("{base}:{}", cx.sid(rule.id))
    } else {
        base.into()
    };
    cx.out.semantics.trivia.policies.push(TriviaPolicy {
        token_stream,
        id: id.clone(),
        raw_settings: raw,
        effective_delimiter_set: delimiters,
        precedence: TriviaPolicyPrecedence,
    });
    id
}
pub(super) fn insert(
    cx: &mut Context<'_>,
    policy: &str,
    id: &ExprId,
    at: BoundaryAt,
    index: Option<u64>,
) {
    if cx
        .out
        .semantics
        .trivia
        .policies
        .iter()
        .any(|p| p.id == policy && !p.effective_delimiter_set.is_empty())
    {
        cx.out
            .semantics
            .trivia
            .insertion_plan
            .push(TriviaInsertion {
                policy_id: policy.into(),
                boundary: Boundary {
                    at,
                    child_index: index,
                    owner_expr_id: id.clone(),
                },
            });
    }
}
pub(super) fn chain(cx: &mut Context<'_>, policy: &str, id: &ExprId, n: usize) {
    insert(cx, policy, id, BoundaryAt::Entry, None);
    for i in 0..n {
        insert(cx, policy, id, BoundaryAt::AfterChild, Some(i as u64));
    }
}
