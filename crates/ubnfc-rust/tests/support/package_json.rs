//! Classic `scripts/ubnf_package_json.py` の `setup()` の写し（#182）。
//!
//! fixture は単独サロゲートの escape を含むので serde_json では読めない。文字列を UTF-16 の
//! 単位で保つ小さな JSON 木で読み、Python の `json.dumps` と同じ byte 列を書く。

use std::{fs, path::Path};

#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(String),
    Str(Vec<u16>),
    Arr(Vec<J>),
    Obj(Vec<(Vec<u16>, J)>),
}

pub fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

impl J {
    pub fn s(text: &str) -> Self {
        J::Str(units(text))
    }

    pub fn get(&self, key: &str) -> Option<&J> {
        let key = units(key);
        match self {
            J::Obj(members) => members.iter().find(|(k, _)| *k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, key: &[u16]) -> Option<&mut J> {
        match self {
            J::Obj(members) => members.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Python の `dict[key] = value`（既存の key は位置を保って置き換え、無ければ末尾）。
    pub fn set(&mut self, key: &[u16], value: J) {
        let J::Obj(members) = self else {
            panic!("object へ代入していません")
        };
        if let Some(slot) = members.iter_mut().find(|(k, _)| k == key) {
            slot.1 = value;
        } else {
            members.push((key.to_vec(), value));
        }
    }

    pub fn pop(&mut self, key: &[u16]) -> J {
        let J::Obj(members) = self else {
            panic!("object から取り出していません")
        };
        let at = members.iter().position(|(k, _)| k == key).unwrap();
        members.remove(at).1
    }

    pub fn str(&self) -> Option<String> {
        match self {
            J::Str(u) => String::from_utf16(u).ok(),
            _ => None,
        }
    }

    pub fn members(&self) -> &[(Vec<u16>, J)] {
        match self {
            J::Obj(members) => members,
            _ => &[],
        }
    }
}

pub fn parse(text: &[u8]) -> J {
    let mut parser = Parser { b: text, i: 0 };
    let value = parser.value();
    parser.ws();
    assert_eq!(parser.i, text.len(), "JSON の後ろに余りがあります");
    value
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\r' | b'\n') {
            self.i += 1;
        }
    }

    fn value(&mut self) -> J {
        self.ws();
        match self.b[self.i] {
            b'{' => {
                self.i += 1;
                let mut members = Vec::new();
                self.ws();
                if self.b[self.i] == b'}' {
                    self.i += 1;
                    return J::Obj(members);
                }
                loop {
                    self.ws();
                    let key = self.string();
                    self.ws();
                    assert_eq!(self.b[self.i], b':');
                    self.i += 1;
                    let value = self.value();
                    // Python の dict と同じく、重複 key は最初の位置に最後の値。
                    if let Some(slot) = members
                        .iter_mut()
                        .find(|(k, _): &&mut (Vec<u16>, J)| *k == key)
                    {
                        slot.1 = value;
                    } else {
                        members.push((key, value));
                    }
                    self.ws();
                    match self.b[self.i] {
                        b',' => self.i += 1,
                        b'}' => {
                            self.i += 1;
                            return J::Obj(members);
                        }
                        other => panic!("JSON object: {}", other as char),
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                self.ws();
                if self.b[self.i] == b']' {
                    self.i += 1;
                    return J::Arr(items);
                }
                loop {
                    items.push(self.value());
                    self.ws();
                    match self.b[self.i] {
                        b',' => self.i += 1,
                        b']' => {
                            self.i += 1;
                            return J::Arr(items);
                        }
                        other => panic!("JSON array: {}", other as char),
                    }
                }
            }
            b'"' => J::Str(self.string()),
            b'n' => self.word("null", J::Null),
            b't' => self.word("true", J::Bool(true)),
            b'f' => self.word("false", J::Bool(false)),
            _ => {
                let start = self.i;
                while self.i < self.b.len()
                    && matches!(
                        self.b[self.i],
                        b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
                    )
                {
                    self.i += 1;
                }
                let text = std::str::from_utf8(&self.b[start..self.i]).unwrap();
                assert!(text.parse::<i64>().is_ok(), "整数以外の数値: {text}");
                J::Num(text.into())
            }
        }
    }

    fn word(&mut self, word: &str, value: J) -> J {
        assert!(self.b[self.i..].starts_with(word.as_bytes()));
        self.i += word.len();
        value
    }

    fn string(&mut self) -> Vec<u16> {
        assert_eq!(self.b[self.i], b'"');
        self.i += 1;
        let mut out = Vec::new();
        loop {
            match self.b[self.i] {
                b'"' => {
                    self.i += 1;
                    return out;
                }
                b'\\' => {
                    let escape = self.b[self.i + 1];
                    self.i += 2;
                    match escape {
                        b'"' => out.push(0x22),
                        b'\\' => out.push(0x5c),
                        b'/' => out.push(0x2f),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0c),
                        b'n' => out.push(0x0a),
                        b'r' => out.push(0x0d),
                        b't' => out.push(0x09),
                        b'u' => {
                            let hex = std::str::from_utf8(&self.b[self.i..self.i + 4]).unwrap();
                            out.push(u16::from_str_radix(hex, 16).unwrap());
                            self.i += 4;
                        }
                        other => panic!("JSON escape: {}", other as char),
                    }
                }
                _ => {
                    let rest = std::str::from_utf8(&self.b[self.i..]).unwrap_or_else(|e| {
                        std::str::from_utf8(&self.b[self.i..self.i + e.valid_up_to()]).unwrap()
                    });
                    let c = rest.chars().next().unwrap();
                    out.extend_from_slice(c.encode_utf16(&mut [0; 2]));
                    self.i += c.len_utf8();
                }
            }
        }
    }
}

/// `json.dumps(value, ensure_ascii=..., separators=(',', ':'), sort_keys=...)`。
pub fn encode(value: &J, ascii: bool, sort: bool) -> Vec<u8> {
    let mut out = String::new();
    write(value, ascii, sort, &mut out);
    out.into_bytes()
}

fn write(value: &J, ascii: bool, sort: bool, out: &mut String) {
    match value {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Num(n) => out.push_str(n),
        J::Str(u) => write_string(u, ascii, out),
        J::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(item, ascii, sort, out);
            }
            out.push(']');
        }
        J::Obj(members) => {
            let mut ordered: Vec<_> = members.iter().collect();
            if sort {
                ordered.sort_by(|a, b| {
                    char::decode_utf16(a.0.iter().copied())
                        .map(|c| c.map_or(0xd800, u32::from))
                        .cmp(
                            char::decode_utf16(b.0.iter().copied())
                                .map(|c| c.map_or(0xd800, u32::from)),
                        )
                });
            }
            out.push('{');
            for (i, (key, value)) in ordered.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(key, ascii, out);
                out.push(':');
                write(value, ascii, sort, out);
            }
            out.push('}');
        }
    }
}

fn write_string(units: &[u16], ascii: bool, out: &mut String) {
    out.push('"');
    for c in char::decode_utf16(units.iter().copied()) {
        match c {
            Ok('"') => out.push_str("\\\""),
            Ok('\\') => out.push_str("\\\\"),
            Ok('\n') => out.push_str("\\n"),
            Ok('\r') => out.push_str("\\r"),
            Ok('\t') => out.push_str("\\t"),
            Ok('\u{8}') => out.push_str("\\b"),
            Ok('\u{c}') => out.push_str("\\f"),
            Ok(c) if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            Ok(c) if !ascii || (' '..='~').contains(&c) => out.push(c),
            Ok(c) => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            Err(lone) => {
                assert!(ascii, "単独サロゲートは ensure_ascii=False で書けません");
                out.push_str(&format!("\\u{:04x}", lone.unpaired_surrogate()));
            }
        }
    }
    out.push('"');
}

fn ascii(value: &J) -> Vec<u8> {
    encode(value, true, false)
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn replace(haystack: &[u8], from: &[u8], to: &[u8], count: Option<usize>) -> Vec<u8> {
    let mut out = Vec::with_capacity(haystack.len());
    let (mut i, mut done) = (0, 0);
    while i < haystack.len() {
        if count.is_none_or(|n| done < n) && haystack[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
            done += 1;
        } else {
            out.push(haystack[i]);
            i += 1;
        }
    }
    out
}

fn occurrences(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|w| *w == needle)
        .count()
}

pub struct Case {
    pub grammar: std::path::PathBuf,
    pub source: String,
    pub declaration: String,
}

fn lock_bytes(blobs: &[(String, Vec<u8>)], roots: &J, digest: &dyn Fn(&[u8]) -> String) -> Vec<u8> {
    let mut packages = J::Obj(Vec::new());
    for (name, data) in blobs {
        let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
        let document = parse(data);
        let dependencies = J::Obj(
            document
                .get("dependencies")
                .unwrap()
                .members()
                .iter()
                .map(|(k, v)| (k.clone(), v.get("version").unwrap().clone()))
                .collect(),
        );
        packages.set(
            &units(name),
            J::Obj(vec![
                (units("id"), J::s(name)),
                (units("version"), document.get("version").unwrap().clone()),
                (units("sha256"), J::s(&digest(data))),
                (units("dependencies"), dependencies),
            ]),
        );
    }
    let lock = J::Obj(vec![
        (units("schemaVersion"), J::Num("1".into())),
        (units("roots"), roots.clone()),
        (units("packages"), packages),
    ]);
    let mut bytes = encode(&lock, false, true);
    bytes.push(b'\n');
    bytes
}

fn set_blob(blobs: &mut Vec<(String, Vec<u8>)>, name: &str, data: Vec<u8>) {
    if let Some(slot) = blobs.iter_mut().find(|(n, _)| n == name) {
        slot.1 = data;
    } else {
        blobs.push((name.into(), data));
    }
}

/// `setup(folder, case)` と同じファイルを `folder` に書く。
pub fn setup(folder: &Path, case: &J, standard: &[u8], digest: &dyn Fn(&[u8]) -> String) -> Case {
    let origin = "https://localhost:1";
    let mut case = case.clone();
    if let Some(J::Arr(edits)) = case.get_mut(&units("edits")) {
        for edit in edits {
            if let Some(J::Str(value)) = edit.get_mut(&units("value")) {
                let (from, to) = (units("$ORIGIN"), units(origin));
                let mut out = Vec::with_capacity(value.len());
                let mut i = 0;
                while i < value.len() {
                    if value[i..].starts_with(&from) {
                        out.extend_from_slice(&to);
                        i += from.len();
                    } else {
                        out.push(value[i]);
                        i += 1;
                    }
                }
                *value = out;
            }
        }
    }
    fs::create_dir_all(folder).unwrap();
    let flag = |name: &str| case.get(name) == Some(&J::Bool(true));
    let transitive = flag("transitive");
    let package = case.get("package").and_then(J::str).unwrap_or_else(|| {
        if transitive {
            "team/parent"
        } else {
            "std/layout"
        }
        .into()
    });
    let parent = J::Obj(vec![
        (units("schemaVersion"), J::Num("1".into())),
        (units("id"), J::s(&package)),
        (units("version"), J::s("1.0.0")),
        (units("entry"), J::s("parent.ubnf")),
        (
            units("files"),
            J::Obj(vec![(
                units("parent.ubnf"),
                J::s("grammar Parent { @ubnf: v2 token P ::= 'p'; }"),
            )]),
        ),
        (
            units("dependencies"),
            J::Obj(vec![(
                units("std/layout"),
                J::Obj(vec![
                    (units("version"), J::s("1.0.0")),
                    (units("source"), J::s("local:../artifact.json")),
                ]),
            )]),
        ),
    ]);
    let mut primary = if transitive {
        ascii(&parent)
    } else {
        standard.to_vec()
    };
    let manifest_default = J::Obj(vec![
        (units("schemaVersion"), J::Num("1".into())),
        (
            units("dependencies"),
            J::Obj(vec![(
                units(&package),
                J::Obj(vec![
                    (units("version"), J::s("1.0.0")),
                    (
                        units("source"),
                        J::s(if transitive {
                            "local:nested/parent.json"
                        } else {
                            "local:artifact.json"
                        }),
                    ),
                ]),
            )]),
        ),
    ]);
    let mut blobs: Vec<(String, Vec<u8>)> = vec![("std/layout".into(), standard.to_vec())];
    if transitive {
        set_blob(&mut blobs, &package, primary.clone());
    }
    let additional = case
        .get("additionalArtifacts")
        .cloned()
        .unwrap_or(J::Obj(Vec::new()));
    if !additional.members().is_empty() {
        blobs.clear();
    }
    for (_, document) in additional.members() {
        set_blob(
            &mut blobs,
            &document.get("id").unwrap().str().unwrap(),
            ascii(document),
        );
    }
    let manifest = case.get("manifest").cloned().unwrap_or(manifest_default);
    let roots = J::Obj(
        manifest
            .get("dependencies")
            .unwrap()
            .members()
            .iter()
            .map(|(k, v)| (k.clone(), v.get("version").unwrap().clone()))
            .collect(),
    );
    let mut lock = lock_bytes(&blobs, &roots, digest);
    let subject = case.get("subject").unwrap().str().unwrap();
    let mut document = match subject.as_str() {
        "manifest" => manifest.clone(),
        "lock" => parse(&lock),
        "artifact" => parse(primary.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&primary)),
        other => panic!("subject: {other}"),
    };
    let rename = flag("rename");
    if let Some(J::Arr(edits)) = case.get("edits") {
        for edit in edits {
            let J::Arr(path) = edit.get("path").unwrap() else {
                panic!()
            };
            let mut field = &mut document;
            for key in &path[..path.len() - 1] {
                let J::Str(key) = key else { panic!() };
                if field.get_mut(key).is_none() {
                    field.set(key, J::Obj(Vec::new()));
                }
                field = field.get_mut(key).unwrap();
            }
            let J::Str(key) = path.last().unwrap() else {
                panic!()
            };
            let value = edit.get("value").unwrap().clone();
            if rename {
                let J::Str(new_key) = value else { panic!() };
                let moved = field.pop(key);
                field.set(&new_key, moved);
            } else {
                field.set(key, value);
            }
        }
    }
    if let Some(schema) = case.get("schema") {
        document.set(&units("schemaVersion"), schema.clone());
    }
    let raw_edits = match case.get("rawEdits") {
        Some(J::Arr(items)) => items.clone(),
        _ => Vec::new(),
    };
    for (index, edit) in raw_edits.iter().enumerate() {
        let J::Arr(path) = edit.get("path").unwrap() else {
            panic!()
        };
        let mut field = &mut document;
        for key in &path[..path.len() - 1] {
            let J::Str(key) = key else { panic!() };
            field = field.get_mut(key).unwrap();
        }
        let J::Str(key) = path.last().unwrap() else {
            panic!()
        };
        field.set(key, J::s(&format!("__raw_package_member_{index}__")));
    }
    let mut raw = if let Some(bytes) = case.get("bytesHex").and_then(J::str) {
        hex(&bytes)
    } else {
        let mut raw = hex(&case.get("prefixHex").and_then(J::str).unwrap_or_default());
        raw.extend(ascii(&document));
        raw.extend(
            case.get("suffix")
                .and_then(J::str)
                .unwrap_or_default()
                .into_bytes(),
        );
        raw
    };
    for (index, edit) in raw_edits.iter().enumerate() {
        let marker = ascii(&J::s(&format!("__raw_package_member_{index}__")));
        assert_eq!(occurrences(&raw, &marker), 1);
        let mut replacement = if let Some(nesting) = edit.get("nesting") {
            let (opening, closing): (&[u8], &[u8]) =
                if nesting.get("shape").and_then(J::str).as_deref() == Some("array") {
                    (b"[", b"]")
                } else {
                    (b"{\"x\":", b"}")
                };
            let leaf = nesting
                .get("leaf")
                .and_then(J::str)
                .unwrap_or_else(|| "0".into())
                .into_bytes();
            let number = |name: &str| match nesting.get(name) {
                Some(J::Num(n)) => Some(n.parse::<i64>().unwrap()),
                _ => None,
            };
            let fill = number("fillBytes");
            let pair = (opening.len() + closing.len()) as i64;
            let budget =
                fill.unwrap_or(0) - raw.len() as i64 + marker.len() as i64 - leaf.len() as i64;
            let depth = number("depth").unwrap_or_else(|| budget.div_euclid(pair));
            let mut out = Vec::new();
            for _ in 0..depth {
                out.extend_from_slice(opening);
            }
            out.extend_from_slice(&leaf);
            for _ in 0..depth {
                out.extend_from_slice(closing);
            }
            if fill.is_some() {
                out.extend(std::iter::repeat_n(
                    b' ',
                    (budget - depth * pair).max(0) as usize,
                ));
            }
            out
        } else {
            edit.get("json").unwrap().str().unwrap().into_bytes()
        };
        replacement.extend(
            edit.get("after")
                .and_then(J::str)
                .unwrap_or_default()
                .into_bytes(),
        );
        raw = replace(&raw, &marker, &replacement, None);
    }
    if flag("interiorBom") {
        raw = replace(&raw, b",", b",\xef\xbb\xbf", Some(1));
    }
    if flag("uppercase") {
        raw = replace(&raw, b"\\ud800", b"\\uD800", None);
    }
    if flag("escapedKeys") {
        raw = replace(&raw, b"\"source\"", b"\"so\\u0075rce\"", None);
        raw = replace(&raw, b"local:", b"lo\\u0063al:", None);
    }
    if flag("duplicateSource") {
        raw = replace(
            &raw,
            b"\"source\":",
            b"\"source\":\"local:art\\ud800ifact.json\",\"source\":",
            None,
        );
    }
    let manifest_bytes = if subject == "manifest" {
        raw.clone()
    } else {
        ascii(&manifest)
    };
    let hash_mismatch = flag("hashMismatch");
    if subject == "artifact" {
        set_blob(&mut blobs, &package, raw.clone());
        primary = raw.clone();
        let mut pinned = parse(&lock);
        let digest_value = digest(if hash_mismatch { standard } else { &raw });
        pinned
            .get_mut(&units("packages"))
            .unwrap()
            .get_mut(&units(&package))
            .unwrap()
            .set(&units("sha256"), J::s(&digest_value));
        lock = ascii(&pinned);
    } else if subject == "lock" {
        lock = raw.clone();
    }
    fs::write(folder.join("ubnf.json"), &manifest_bytes).unwrap();
    let local = if transitive {
        standard.to_vec()
    } else {
        primary.clone()
    };
    fs::write(folder.join("artifact.json"), &local).unwrap();
    fs::write(folder.join("art😀ifact.json"), &local).unwrap();
    fs::create_dir(folder.join("nested")).unwrap();
    fs::write(folder.join("nested/parent.json"), &primary).unwrap();
    for (name, document) in additional.members() {
        let path = folder.join(String::from_utf16(name).unwrap());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, ascii(document)).unwrap();
    }
    let cache = folder.join(".ubnf-cache/packages");
    fs::create_dir_all(&cache).unwrap();
    let corrupt: Vec<String> = match case.get("corruptCache") {
        Some(J::Arr(items)) => items.iter().filter_map(J::str).collect(),
        _ => Vec::new(),
    };
    for (name, data) in &blobs {
        let sha = digest(if *name == package && hash_mismatch {
            standard
        } else {
            data
        });
        let mut bytes = data.clone();
        if corrupt.contains(name) {
            bytes.push(b' ');
        }
        fs::write(cache.join(format!("{sha}.json")), bytes).unwrap();
    }
    fs::write(folder.join("ubnf.lock.json"), &lock).unwrap();
    let declaration = format!("@import layout from 'pkg:{package}'");
    let reference = case
        .get("rootReference")
        .and_then(J::str)
        .unwrap_or_else(|| "'a'".into());
    let source = format!(
        "grammar Main {{ // 😀\r\n {declaration}\r\n @ubnf: v2\r\n @root @mapping(Value) Start ::= {reference};\r\n}}"
    );
    let grammar = folder.join("main space 😀.ubnf");
    fs::write(&grammar, &source).unwrap();
    Case {
        grammar,
        source,
        declaration,
    }
}
