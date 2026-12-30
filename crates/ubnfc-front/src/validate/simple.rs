//! Classic の Simple 注釈の警告（unlaxer-parser #715、`rust/unlaxer-generator/src/simple_annotations.rs`）。
//!
//! 本文・候補・順序は Classic と同じ。`@autoCommit` が文法を解析するとき（#170）、Classic の
//! `excludesAutoCommit` と同じく、その規則を解析から外すという本文にする。

pub(crate) const IGNORED: &str = "W-ANNOTATION-IGNORED";

/// Classic の専用注釈の keyword（`KEYWORDS`）。候補はこの順、続いて [`FUNCTIONAL`] から選ぶ。
const KEYWORDS: [&str; 23] = [
    "root",
    "mapping",
    "eval",
    "whitespace",
    "interleave",
    "lexicalContext",
    "backref",
    "scopeTree",
    "declares",
    "catalog",
    "leftAssoc",
    "rightAssoc",
    "longestChoice",
    "uniqueLongestChoice",
    "predicate",
    "namePredicate",
    "predictiveChoice",
    "precedence",
    "doc",
    "recovery",
    "skip",
    "commonField",
    "enum",
];

/// Classic の Simple 注釈のうち機能を持つもの。
const FUNCTIONAL: [&str; 2] = ["nestedCaptures", "autoCommit"];

/// ubnfc だけの専用注釈（D-047）。plain form の本文は keyword と同じにするが、
/// Classic と同じ候補を返すよう候補の探索には加えない。
const UBNFC_KEYWORDS: [&str; 2] = ["symbolRef", "sameText"];

/// 引数が要る keyword（Classic の `ARGUMENTS` と ubnfc だけの専用注釈）。
const ARGUMENTS: [&str; 16] = [
    "mapping",
    "eval",
    "interleave",
    "lexicalContext",
    "backref",
    "scopeTree",
    "declares",
    "catalog",
    "predicate",
    "namePredicate",
    "precedence",
    "doc",
    "recovery",
    "commonField",
    "symbolRef",
    "sameText",
];

pub(crate) fn is_keyword(name: &str) -> bool {
    KEYWORDS.contains(&name) || UBNFC_KEYWORDS.contains(&name)
}

pub(crate) fn takes_arguments(name: &str) -> bool {
    ARGUMENTS.contains(&name)
}

/// `W-ANNOTATION-IGNORED: <rule>: ...`（Classic の `Warning::message` と同じ 3 種類）。
pub(crate) fn message(rule: &str, name: &str, excludes: bool) -> String {
    let effect = if excludes {
        format!(
            "is not used by the generator, but it excludes rule {rule} from @autoCommit analysis"
        )
    } else {
        "has no effect".to_owned()
    };
    let text = if is_keyword(name) {
        let arguments = if takes_arguments(name) { "(...)" } else { "" };
        format!(
            "@{name} is a plain annotation here and {effect}; write @{name}{arguments} with no space after '@'"
        )
    } else if let Some(known) = suggestion(name) {
        format!("unknown annotation @{name} {effect}; did you mean @{known}?")
    } else {
        format!("unknown annotation @{name} {effect}")
    };
    format!("{IGNORED}: {rule}: {text}")
}

/// 近い既知名。keyword そのものはその名前。それ以外は ASCII 小文字化した後の
/// optimal string alignment 距離が最小で `max(1, code point 数 / 3)` 以下の名前（同距離は先の名前）。
pub(crate) fn suggestion(name: &str) -> Option<&'static str> {
    if let Some(keyword) = KEYWORDS
        .iter()
        .chain(UBNFC_KEYWORDS.iter())
        .find(|keyword| **keyword == name)
    {
        return Some(keyword);
    }
    if FUNCTIONAL.contains(&name) {
        return None;
    }
    let typed: Vec<char> = name.chars().map(|c| c.to_ascii_lowercase()).collect();
    let limit = (typed.len() / 3).max(1);
    let mut best: Option<(usize, &'static str)> = None;
    for known in KEYWORDS.iter().chain(FUNCTIONAL.iter()) {
        let candidate: Vec<char> = known.chars().map(|c| c.to_ascii_lowercase()).collect();
        let d = distance(&typed, &candidate);
        if d <= limit && best.is_none_or(|(least, _)| d < least) {
            best = Some((d, known));
        }
    }
    best.map(|(_, known)| known)
}

/// 挿入・削除・置換・隣接 2 文字の入れ替えを数える optimal string alignment 距離。
fn distance(a: &[char], b: &[char]) -> usize {
    let mut rows = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut value = (rows[i - 1][j] + 1)
                .min(rows[i][j - 1] + 1)
                .min(rows[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                value = value.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = value;
        }
    }
    rows[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_follow_the_classic_examples() {
        assert_eq!(suggestion("LeftAssoc"), Some("leftAssoc"));
        assert_eq!(suggestion("presedence"), Some("precedence"));
        assert_eq!(suggestion("nestedCpatures"), Some("nestedCaptures"));
        assert_eq!(suggestion("rooted"), Some("root"));
        assert_eq!(suggestion("foo"), None);
    }
}
