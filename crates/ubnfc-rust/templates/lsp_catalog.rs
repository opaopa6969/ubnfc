//! D-102: 明示設定した canonical v1 カタログを公開 capture 出現表と照合する。
use super::super::editor_support::Positions;
use super::super::messages::{self, Locale, Message};
use super::{java_blank, java_whitespace, navigation, Json, ToJson};
use std::{collections::{BTreeMap, HashSet}, fs, io, path::PathBuf};

struct Binding {
    path: PathBuf,
    context: Option<String>,
}
struct Entry {
    head: String,
    suffix: usize,
}
/// 綴りの一致は集合で引く（値の数 × 一覧の長さにしない、#280）。
#[derive(Default)]
struct Names {
    exact: HashSet<String>,
    prefixes: Vec<Entry>,
}
impl Names {
    fn contains(&self, text: &str) -> bool {
        self.exact.contains(text)
            || self.prefixes.iter().any(|entry| {
                // Java String.length と同じく接尾辞長は UTF-16 code unit。
                text.strip_prefix(&entry.head)
                    .is_some_and(|s| s.encode_utf16().count() >= entry.suffix)
            })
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
    pub fn diagnostics(&self, text: &str, positions: &Positions, locale: Locale) -> Vec<Json> {
        if self.invalid {
            return vec![problem(
                positions,
                "catalog-config",
                messages::CATALOG_CONFIG.text(locale),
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
                        positions,
                        code,
                        &message.format(locale, &[context]),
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
                if !names.contains(value) {
                    let prefix = !index.primary_ok;
                    let mut message = messages::CATALOG_UNKNOWN.format(locale, &[value, context]);
                    if prefix {
                        message = messages::BEFORE_ERROR.format(locale, &[&message]);
                    }
                    out.push(problem(
                        positions,
                        if prefix {
                            "catalog-prefix"
                        } else {
                            "catalog-unknown"
                        },
                        &message,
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
type Failure = (&'static str, Message);
const INVALID: Failure = ("catalog-invalid", messages::CATALOG_INVALID);
fn io_error(error: io::Error) -> Failure {
    if error.kind() == io::ErrorKind::NotFound {
        ("catalog-missing", messages::CATALOG_MISSING)
    } else {
        ("catalog-io", messages::CATALOG_IO)
    }
}
fn read(binding: &Binding) -> Result<Names, Failure> {
    if fs::metadata(&binding.path).map_err(io_error)?.len() > 1_048_576 {
        return Err(INVALID);
    }
    let text = fs::read_to_string(&binding.path).map_err(io_error)?;
    let mut lines = text.split(['\r', '\n']);
    if lines.next() != Some("tinyexpression-catalog-v1") {
        return Err(INVALID);
    }
    let mut names = Names::default();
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
            let head = fields[1].trim_matches(java_whitespace);
            match suffix {
                Some(suffix) => names.prefixes.push(Entry {
                    head: format!("{head}{}", fields[2]),
                    suffix,
                }),
                None => {
                    names.exact.insert(head.into());
                }
            }
        }
    }
    Ok(names)
}
fn problem(positions: &Positions, code: &str, message: &str, span: [usize; 2]) -> Json {
    Json::object([
        ("range", positions.range(span[0], span[1])),
        ("source", "ubnfc-catalog".to_json()),
        ("severity", 2usize.to_json()),
        ("code", code.to_json()),
        ("message", message.to_json()),
    ])
}
