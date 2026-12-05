//! D-102: 明示設定した canonical v1 カタログを公開 capture 出現表と照合する。
use super::{java_blank, java_whitespace, navigation, range, Json, ToJson};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

struct Binding {
    path: PathBuf,
    context: Option<String>,
}
struct Entry {
    head: String,
    suffix: Option<usize>,
}
impl Entry {
    fn matches(&self, text: &str) -> bool {
        match self.suffix {
            // Java String.length と同じく接尾辞長は UTF-16 code unit。
            Some(min) => text
                .strip_prefix(&self.head)
                .is_some_and(|s| s.encode_utf16().count() >= min),
            None => text == self.head,
        }
    }
}
#[derive(Default)]
pub struct Catalogs {
    paths: BTreeMap<String, Binding>,
    invalid: bool,
}
impl Catalogs {
    pub fn configure(&mut self, settings: &Json) {
        match bindings(settings) {
            Some(paths) => {
                self.paths = paths;
                self.invalid = false;
            }
            None => {
                self.paths.clear();
                self.invalid = true;
            }
        }
    }
    pub fn diagnostics(&self, text: &str) -> Vec<Json> {
        if self.invalid {
            return vec![problem(
                text,
                "catalog-config",
                "catalogs は context と .tecatalog の絶対パスの対応表で指定してください",
                [0, 0],
            )];
        }
        if self.paths.is_empty() {
            return vec![];
        }
        let index = navigation::Index::new(text);
        let chars: Vec<_> = text.chars().collect();
        let mut out = Vec::new();
        let mut paths: Vec<_> = self.paths.iter().collect();
        // Java TreeMap の文字列順。補助面文字を含む設定名でも同じ順に通知する。
        paths.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
        for (context, binding) in paths {
            let names = match read(binding) {
                Ok(names) => names,
                Err((code, message)) => {
                    out.push(problem(
                        text,
                        code,
                        &format!("{message}: {context}"),
                        [0, 0],
                    ));
                    continue;
                }
            };
            if !index.parsed.ok {
                continue;
            }
            for capture in &index.parsed.captures {
                if !super::super::metadata::CATALOGS
                    .iter()
                    .any(|c| c.context == context && c.site_ids.contains(&capture.site_id))
                {
                    continue;
                }
                let value: String = chars[capture.span[0]..capture.span[1]].iter().collect();
                let value = value.trim_matches(java_whitespace);
                if !names.iter().any(|name| name.matches(value)) {
                    let prefix = !index.primary_ok;
                    out.push(problem(
                        text,
                        if prefix {
                            "catalog-prefix"
                        } else {
                            "catalog-unknown"
                        },
                        &format!(
                            "カタログにない値: {value}（{context}）{}",
                            if prefix {
                                "（構文エラーより前の範囲だけを見た結果）"
                            } else {
                                ""
                            }
                        ),
                        capture.span,
                    ));
                }
            }
        }
        out
    }
}
fn bindings(settings: &Json) -> Option<BTreeMap<String, Binding>> {
    let mut paths = BTreeMap::new();
    if matches!(settings, Json::Null) {
        return Some(paths);
    }
    let Json::Object(settings) = settings else {
        return None;
    };
    let Some(catalogs) = settings.get("catalogs") else {
        return Some(paths);
    };
    if matches!(catalogs, Json::Null) {
        return Some(paths);
    }
    let Json::Object(catalogs) = catalogs else {
        return None;
    };
    for (key, value) in catalogs {
        // Java の Gson.toJsonTree(settings) は object の null フィールドを省く。
        if matches!(value, Json::Null) {
            continue;
        }
        let (path, context) = if let Json::Object(object) = value {
            let context = match object.get("context") {
                None | Some(Json::Null) => None,
                Some(Json::String(context)) => Some(context.clone()),
                _ => return None,
            };
            (object.get("path")?.string().ok()?, context)
        } else {
            (value.string().ok()?, None)
        };
        let parsed = PathBuf::from(path);
        if !parsed.is_absolute() || !path.ends_with(".tecatalog") || path.contains('\0') {
            return None;
        }
        paths.insert(
            key.clone(),
            Binding {
                path: super::validation::normalize(&parsed),
                context,
            },
        );
    }
    Some(paths)
}
type Failure = (&'static str, &'static str);
const INVALID: Failure = ("catalog-invalid", "カタログの内容が不正です");
fn io_error(error: io::Error) -> Failure {
    if error.kind() == io::ErrorKind::NotFound {
        ("catalog-missing", "カタログが見つかりません")
    } else {
        ("catalog-io", "カタログを読めません")
    }
}
fn read(binding: &Binding) -> Result<Vec<Entry>, Failure> {
    if fs::metadata(&binding.path).map_err(io_error)?.len() > 1_048_576 {
        return Err(INVALID);
    }
    let text = fs::read_to_string(&binding.path).map_err(io_error)?;
    let mut lines = text.split(['\r', '\n']);
    if lines.next() != Some("tinyexpression-catalog-v1") {
        return Err(INVALID);
    }
    let mut entries = Vec::new();
    for line in lines {
        if java_blank(line) || line.starts_with('#') {
            continue;
        }
        let fields: Vec<_> = line.split('|').collect();
        let prefix = fields[0] == "prefixWithSuffix";
        if fields.len() < 3
            || java_blank(fields[1])
            || if prefix {
                fields.len() != 6
            } else {
                fields[0] != "exact" || fields.len() > 4
            }
        {
            return Err(INVALID);
        }
        let context = if prefix {
            fields[5]
        } else if fields.len() == 4 {
            fields[3]
        } else {
            ""
        }
        .trim_matches(java_whitespace);
        let suffix = if prefix {
            let min: i32 = fields[3].parse().map_err(|_| INVALID)?;
            if min < 0 {
                return Err(INVALID);
            }
            Some(min as usize)
        } else {
            None
        };
        if binding
            .context
            .as_ref()
            .is_none_or(|filter| java_blank(context) || context == filter)
        {
            entries.push(Entry {
                head: format!(
                    "{}{}",
                    fields[1].trim_matches(java_whitespace),
                    if prefix { fields[2] } else { "" }
                ),
                suffix,
            });
        }
    }
    Ok(entries)
}
fn problem(text: &str, code: &str, message: &str, span: [usize; 2]) -> Json {
    Json::object([
        ("range", range(text, span[0], span[1])),
        ("source", "ubnfc-catalog".to_json()),
        ("severity", 2usize.to_json()),
        ("code", code.to_json()),
        ("message", message.to_json()),
    ])
}
