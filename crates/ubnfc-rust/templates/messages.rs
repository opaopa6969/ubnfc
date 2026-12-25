//! LSP とエディタ関数が編集者に見せる文（#272、D-176）。Java の `Messages` と同じ鍵・同じ文で、
//! どちらも生成器の 1 つの一覧（`templates/messages.txt`）から埋め込む。
//!
//! 言語は LSP の `initialize` の `locale` で選ぶ。無い・知らない言語なら日本語。

/// 文の言語。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
    #[default]
    Ja,
    En,
}
impl Locale {
    /// 言語タグ（`en`・`en-US` など）から選ぶ。大文字と小文字は区別しない。
    pub fn from_tag(tag: Option<&str>) -> Self {
        let language = tag.and_then(|tag| tag.split(['-', '_']).next());
        if language.is_some_and(|language| language.eq_ignore_ascii_case("en")) {
            Self::En
        } else {
            Self::Ja
        }
    }
    /// JSON の `locale` から選ぶ。文字列でなければ無いものとして扱う。
    pub fn from_json(value: Option<&super::editor_json::Json>) -> Self {
        Self::from_tag(value.and_then(|value| value.string().ok()))
    }
}

/// 1 つの文。`{0}` `{1}` … は引数の場所。
pub struct Message {
    ja: &'static str,
    en: &'static str,
}
impl Message {
    /// 選んだ言語の文。引数の場所はそのまま。
    pub fn text(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::Ja => self.ja,
            Locale::En => self.en,
        }
    }
    /// 引数を入れた文。引数の中の `{0}` は置き換えない。
    pub fn format(&self, locale: Locale, args: &[&str]) -> String {
        let mut parts = self.text(locale).split('{');
        let mut out = parts.next().unwrap_or("").to_owned();
        for part in parts {
            // 一覧の `{` は必ず `{番号}` の形（生成器の試験が確かめる）。
            let (index, rest) = part.split_once('}').unwrap_or(("", part));
            out.push_str(index.parse().ok().and_then(|i: usize| args.get(i)).unwrap_or(&""));
            out.push_str(rest);
        }
        out
    }
}

/// 生成パーサーの scope 診断の文を、選んだ言語で書く。パーサーの API は日本語の文だけを返すので、
/// `UNDEFINED_SYMBOL` の形なら名前を取り出して書き直す。知らない形の文はそのまま返す。
pub fn scope(locale: Locale, message: &str) -> String {
    let (head, tail) = UNDEFINED_SYMBOL.ja.split_once("{0}").unwrap_or_default();
    match message.strip_prefix(head).and_then(|rest| rest.strip_suffix(tail)) {
        Some(name) if !head.is_empty() => UNDEFINED_SYMBOL.format(locale, &[name]),
        _ => message.to_owned(),
    }
}

