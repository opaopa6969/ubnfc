//! `@import alias from 'pkg:ID'`（Classic の明示 package 依存。unlaxer-parser
//! `docs/ubnf-packages.md`、#401）を、ubnfc の import 解決へ載せる。
//!
//! Classic と同じく、package の取得は行わない。grammar と同じディレクトリの
//! `ubnf.json`（manifest）と `ubnf.lock.json`（lock）を読み、lock が固定した
//! artifact の SHA-256 を照合してから entry の `.ubnf` を返す。
//!
//! - 同梱物は std/layout と固定版の言語 profile `lang/java`・`lang/typescript`・`lang/rust`（Classic と byte 同一）。
//! - source の種類（`builtin:` / `local:` / `https:`）によらず、Classic と同じく
//!   `.ubnf-cache/packages/<sha256>.json` を読み、内容の SHA-256 が lock と一致するときだけ使う
//!   （D-125。`unlaxer deps resolve` は `builtin:` の artifact も cache に書く）。
//! - 検査の順・上限・診断の本文（`E-PACKAGE: …`）は Classic の read-only loader と同じ。
//!
//! resolve は `pkg:ID` を仮想パス `<grammar のディレクトリ>/.ubnf-packages/ID` に写し、
//! pipeline の loader（[`loader`]）がその仮想パスを上の手順で読む。IR の `sources[]` には
//! この論理パスと entry の本文の SHA-256 が載る。
//!
//! package 内の相対 import と推移的依存も、検証済み artifact の files / dependencies
//! だけから読む。生成時の取得や、artifact の外へ出る相対 import は行わない。

use std::io;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

/// 仮想パスの目印になるディレクトリ名。実在のディレクトリは要らない。
pub const VIRTUAL_DIR: &str = ".ubnf-packages";

/// ubnfc に同梱する artifact（`builtin:` source）。Classic の
/// `unlaxer-dsl/src/main/resources/ubnf-packages/` と byte 同一。
/// 固定版の言語 profile（`lang/*@0.1.0`、Classic `docs/language-profiles.md`）は、
/// Classic の `builtin:` source と同じ artifact を pin の raw SHA-256 で照合して読む（#181）。
const BUILTIN: &[(&str, &str, &str)] = &[
    (
        "std/layout",
        "1.0.0",
        include_str!("../packages/std-layout-1.0.0.json"),
    ),
    (
        "lang/java",
        "0.1.0",
        include_str!("../packages/lang-java-0.1.0.json"),
    ),
    (
        "lang/typescript",
        "0.1.0",
        include_str!("../packages/lang-typescript-0.1.0.json"),
    ),
    (
        "lang/rust",
        "0.1.0",
        include_str!("../packages/lang-rust-0.1.0.json"),
    ),
];

/// `pkg:ID` の import を仮想パスに写す。`pkg:` で始まらなければ `None`。
/// ID の検査（Classic の `id`）に通らなければ `Err`。
pub fn virtual_path(dir: &Path, import: &str) -> Option<Result<PathBuf, String>> {
    let name = import.strip_prefix("pkg:")?;
    Some(id(name).map(|()| {
        let mut path = dir.join(VIRTUAL_DIR);
        for segment in name.split('/') {
            path.push(segment);
        }
        path
    }))
}

/// text loader を包み、仮想パスを package として読む。それ以外の path は `base` に渡す。
pub fn loader<'a>(
    base: &'a dyn Fn(&Path) -> io::Result<String>,
) -> impl Fn(&Path) -> io::Result<String> + 'a {
    move |path| match split(path) {
        Some((dir, id)) => read(&dir, &id, base),
        None => base(path),
    }
}

/// `std::fs::read_to_string` に package の仮想パスの読み込みを足したもの。
/// `resolve::resolve` を直接呼ぶ側（pipeline を通らない側）が使う。
pub fn read_to_string(path: &Path) -> io::Result<String> {
    let base = |p: &Path| std::fs::read_to_string(p);
    match split(path) {
        Some((dir, id)) => read(&dir, &id, &base),
        None => base(path),
    }
}

/// raw bytes の SHA-256（小文字 16 進）。lock・cache の照合と同じ関数。
pub fn sha256(bytes: &[u8]) -> String {
    crate::lower::sha256(bytes)
}

/// package の仮想パスか。
pub fn is_virtual(path: &Path) -> bool {
    split(path).is_some()
}

/// 仮想パスを（grammar のディレクトリ, package ID）に分ける。
fn split(path: &Path) -> Option<(PathBuf, String)> {
    let components: Vec<_> = path.components().collect();
    let at = components
        .iter()
        .position(|c| matches!(c, Component::Normal(s) if *s == VIRTUAL_DIR))?;
    let dir: PathBuf = components[..at].iter().collect();
    let id = components[at + 1..]
        .iter()
        .map(|c| c.as_os_str().to_str())
        .collect::<Option<Vec<_>>>()?
        .join("/");
    Some((dir, id))
}

// 以下の検査と診断は Classic（unlaxer-parser `rust/unlaxer-generator/src/packages.rs`、
// pin d3ea73e8）の read-only loader の写し。JSON は Gson STRICT 互換の入力専用木
// （`value` / `json` / `text`、Classic と同じ）で読む。#182。

mod json;
mod text;
mod value;

use value::{Object, Value as Doc};

/// manifest・lock・artifact 1 件の上限（UTF-8 の byte 数）。
const MAX_BYTES: usize = 8 * 1024 * 1024;
/// 1 回の読み込みで検証する cache artifact の合計の上限。
const MAX_LOCAL_BYTES: usize = 64 * 1024 * 1024;
const RESOLVE: &str = "run unlaxer deps resolve --manifest ubnf.json";

fn error(message: impl std::fmt::Display) -> String {
    format!("E-PACKAGE: {message}")
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn object<'a>(value: &'a Doc, name: &str) -> Result<&'a Object, String> {
    value
        .as_object()
        .ok_or_else(|| error(format!("expected object: {name}")))
}

fn string<'a>(value: &'a Doc, name: &str) -> Result<&'a str, String> {
    value[name]
        .as_str()
        .ok_or_else(|| error(format!("expected string: {name}")))
}

fn versioned(value: &Doc) -> Result<(), String> {
    if !matches!(&value["schemaVersion"], Doc::Number(number) if number.as_str() == "1") {
        return Err(error("unsupported schemaVersion"));
    }
    Ok(())
}

fn id(value: &str) -> Result<(), String> {
    if value.split('/').any(|part| {
        part.is_empty()
            || !part.as_bytes()[0].is_ascii_alphabetic()
            || !part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    }) {
        return Err(error("invalid package ID"));
    }
    Ok(())
}

fn version(value: &str) -> Result<(), String> {
    let (number, suffix) = value
        .split_once('-')
        .map_or((value, None), |(a, b)| (a, Some(b)));
    if number.split('.').count() != 3
        || number
            .split('.')
            .any(|v| v.is_empty() || !v.bytes().all(|c| c.is_ascii_digit()))
        || suffix.is_some_and(|s| {
            s.is_empty()
                || !s
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c))
        })
    {
        return Err(error("exact package version required"));
    }
    Ok(())
}

fn file(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.chars().any(char::is_control)
        || value.contains(['\\', ':'])
        || value.starts_with('/')
    {
        return Err(error("invalid package file path"));
    }
    if value.split('/').any(|v| matches!(v, "" | "." | "..")) {
        return Err(error("package file path escapes boundary"));
    }
    Ok(())
}

fn parse_document(bytes: &[u8], artifact: bool) -> Result<Doc, String> {
    if bytes.len() > MAX_BYTES {
        return Err(error("artifact exceeds 8 MiB"));
    }
    let value = json::parse(bytes, artifact)?;
    object(&value, "document")?;
    Ok(value)
}

fn dependencies(value: &Doc) -> Result<(), String> {
    for (name, dependency) in object(value, "dependencies")? {
        id(name.ascii_candidate())?;
        object(dependency, "dependency")?;
        version(string(dependency, "version")?)?;
        if !dependency["source"].is_string() {
            return Err(error("expected string: source"));
        }
    }
    Ok(())
}

fn artifact(bytes: &[u8]) -> Result<Doc, String> {
    if bytes.len() > MAX_BYTES {
        return Err(error("artifact exceeds 8 MiB"));
    }
    std::str::from_utf8(bytes).map_err(|_| error("invalid UTF-8 artifact"))?;
    let value = parse_document(bytes, true)?;
    versioned(&value)?;
    id(string(&value, "id")?)?;
    version(string(&value, "version")?)?;
    let files = object(&value["files"], "files")?;
    if files.is_empty() || files.len() > 128 {
        return Err(error("package requires 1..128 files"));
    }
    for (name, content) in files {
        name.validate_file()?;
        if !content.is_string() {
            return Err(error("package file must contain source text"));
        }
    }
    let entry = value["entry"]
        .as_text()
        .ok_or_else(|| error("expected string: entry"))?;
    entry.validate_file()?;
    if !entry.ends_with_ubnf() || !files.contains_text(entry) {
        return Err(error("missing UBNF package entry"));
    }
    dependencies(&value["dependencies"])?;
    Ok(value)
}

fn references(value: &Doc) -> Result<Doc, String> {
    let mut result = Vec::new();
    for (name, dependency) in object(value, "dependencies")? {
        result.push((
            name.clone(),
            Doc::String(string(dependency, "version")?.into()),
        ));
    }
    Ok(Doc::Object(Object::from_entries(result)))
}

fn sha(value: &Doc) -> Result<&str, String> {
    let sha = string(value, "sha256")?;
    if sha.len() != 64
        || !sha
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err(error("invalid locked SHA-256"));
    }
    Ok(sha)
}

fn audit(lock: &Doc) -> Result<(), String> {
    let packages = object(&lock["packages"], "packages")?;
    if packages.len() > 128 {
        return Err(error("package count exceeds 128"));
    }
    for (name, pinned) in packages {
        id(name.ascii_candidate())?;
        object(pinned, "locked package")?;
        if name.ascii_candidate() != string(pinned, "id")? {
            return Err(error("locked package ID mismatch"));
        }
        version(string(pinned, "version")?)?;
        sha(pinned)?;
        for (name, required) in object(&pinned["dependencies"], "dependencies")? {
            id(name.ascii_candidate())?;
            version(
                required
                    .as_str()
                    .ok_or_else(|| error("invalid locked dependency version"))?,
            )?;
            object(&packages[name.ascii_candidate()], "locked dependency")?;
            if Some(string(&packages[name.ascii_candidate()], "version")?) != required.as_str() {
                return Err(error("locked transitive version mismatch"));
            }
        }
    }
    for (name, required) in object(&lock["roots"], "roots")? {
        object(&packages[name.ascii_candidate()], "locked root")?;
        if Some(string(&packages[name.ascii_candidate()], "version")?) != required.as_str() {
            return Err(error("locked root version mismatch"));
        }
    }
    let mut done = std::collections::BTreeSet::new();
    for name in packages.keys() {
        audit_node(
            name.ascii_candidate(),
            packages,
            &mut std::collections::BTreeSet::new(),
            &mut done,
        )?;
    }
    Ok(())
}

fn audit_node(
    name: &str,
    packages: &Object,
    visiting: &mut std::collections::BTreeSet<String>,
    done: &mut std::collections::BTreeSet<String>,
) -> Result<(), String> {
    if !visiting.insert(name.into()) {
        return Err(error(format!("cyclic package dependency: {name}")));
    }
    if visiting.len() > 64 {
        return Err(error("package dependency depth exceeds 64"));
    }
    if done.insert(name.into()) {
        for child in object(&packages[name]["dependencies"], "dependencies")?.keys() {
            audit_node(child.ascii_candidate(), packages, visiting, done)?;
        }
    }
    visiting.remove(name);
    Ok(())
}

/// manifest・lock・cache の raw bytes を読む。text loader（editor の buffer や試験の
/// in-memory loader）を先に使い、UTF-8 でない実ファイルだけ bytes で読み直す。
/// 種類・大きさは Classic と同じく読む前に見る（見られない環境では読んだ後に見る）。
fn read_bytes(
    base: &dyn Fn(&Path) -> io::Result<String>,
    path: &Path,
    missing: &str,
    not_regular: &str,
    too_large: &str,
    unreadable: &str,
) -> Result<Vec<u8>, String> {
    if let Ok(metadata) = std::fs::metadata(path) {
        if !metadata.is_file() {
            return Err(not_regular.into());
        }
        if metadata.len() > MAX_BYTES as u64 {
            return Err(too_large.into());
        }
    }
    let bytes = match base(path) {
        Ok(text) => text.into_bytes(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(missing.into()),
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            std::fs::read(path).map_err(|_| unreadable.to_owned())?
        }
        Err(_) => return Err(unreadable.into()),
    };
    if bytes.len() > MAX_BYTES {
        return Err(too_large.into());
    }
    Ok(bytes)
}

fn read_document(
    base: &dyn Fn(&Path) -> io::Result<String>,
    path: &Path,
    subject: &str,
) -> Result<Vec<u8>, String> {
    read_bytes(
        base,
        path,
        &error(format!("missing {subject}; {RESOLVE}")),
        &error(format!("{subject} is not a regular file")),
        &error(format!("{subject} exceeds 8 MiB")),
        &error(format!("cannot read {subject}")),
    )
}

/// 1 回の読み込みの検証済み状態（Classic の `Resolver` の lock / artifacts）。
struct Session<'a> {
    dir: &'a Path,
    base: &'a dyn Fn(&Path) -> io::Result<String>,
    lock: Doc,
    artifacts: std::collections::BTreeMap<String, Doc>,
    loaded_bytes: usize,
}

impl<'a> Session<'a> {
    /// lock の I/O（無い lock を含む）→ manifest の検証 → lock の JSON の順（Classic と同じ）。
    fn open(dir: &'a Path, base: &'a dyn Fn(&Path) -> io::Result<String>) -> Result<Self, String> {
        let bytes = read_document(base, &dir.join("ubnf.lock.json"), "lock")?;
        let configuration = read_document(base, &dir.join("ubnf.json"), "manifest")?;
        let configuration = parse_document(&configuration, false)?;
        versioned(&configuration)?;
        dependencies(&configuration["dependencies"])?;
        let lock = parse_document(&bytes, false)?;
        versioned(&lock)?;
        object(&lock["roots"], "roots")?;
        if lock["roots"] != references(&configuration["dependencies"])? {
            return Err(error(format!("stale lock; {RESOLVE}")));
        }
        audit(&lock)?;
        Ok(Self {
            dir,
            base,
            lock,
            artifacts: Default::default(),
            loaded_bytes: 0,
        })
    }

    fn pinned(&self, name: &str) -> Result<Doc, String> {
        let value = self.lock["packages"][name].clone();
        object(&value, "locked package")?;
        if string(&value, "id")? != name {
            return Err(error("locked package ID mismatch"));
        }
        version(string(&value, "version")?)?;
        sha(&value)?;
        Ok(value)
    }

    /// cache の artifact を SHA-256・内容・lock との一致まで検証し、推移依存も読む。
    fn loaded(&mut self, name: &str) -> Result<Doc, String> {
        if let Some(value) = self.artifacts.get(name) {
            return Ok(value.clone());
        }
        let pinned = self.pinned(name)?;
        let sha = sha(&pinned)?.to_owned();
        let missing = error(format!("missing artifact; {RESOLVE}"));
        let bytes = read_bytes(
            self.base,
            &self
                .dir
                .join(".ubnf-cache/packages")
                .join(format!("{sha}.json")),
            &missing,
            &missing,
            &error("artifact exceeds 8 MiB"),
            &error("cannot read artifact"),
        )?;
        self.loaded_bytes += bytes.len();
        if self.loaded_bytes > MAX_LOCAL_BYTES {
            return Err(error("package graph exceeds cache limits"));
        }
        if crate::lower::sha256(&bytes) != sha {
            return Err(error(format!("artifact hash mismatch: {name}")));
        }
        let value = artifact(&bytes)?;
        if string(&value, "id")? != name
            || string(&value, "version")? != string(&pinned, "version")?
        {
            return Err(error(format!(
                "artifact identity differs from lock: {name}"
            )));
        }
        let actual = references(&value["dependencies"])?;
        if actual != pinned["dependencies"] {
            return Err(error("artifact dependencies differ from lock"));
        }
        for (name, version) in object(&actual, "dependencies")? {
            if version != &self.pinned(name.ascii_candidate())?["version"] {
                return Err(error("locked transitive version mismatch"));
            }
        }
        for name in object(&actual, "dependencies")?.keys() {
            self.loaded(name.ascii_candidate())?;
        }
        self.artifacts.insert(name.into(), value.clone());
        Ok(value)
    }
}

/// package 内の import を、同じ artifact の相対 member または明示依存へ写す。
/// marker は package ID と区別し、entry の実パスは検証済み artifact から求める。
pub fn import_path(path: &Path, import: &str) -> Option<Result<PathBuf, String>> {
    let (root, descriptor) = split(path)?;
    let (owner, member) = descriptor
        .split_once("/.entry-relative/")
        .unwrap_or((&descriptor, "__entry__"));
    if let Some(name) = import.strip_prefix("pkg:") {
        return Some(
            id(name).map(|()| root.join(VIRTUAL_DIR).join(owner).join(".deps").join(name)),
        );
    }
    let relative = Path::new(import);
    if relative.is_absolute() {
        return Some(Err(error("relative import escapes package boundary")));
    }
    let mut member_path = Path::new(member)
        .parent()
        .unwrap_or(Path::new(""))
        .to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(value) => member_path.push(value),
            Component::CurDir => {}
            Component::ParentDir => {
                // entry が入れ子の場合の ../ は、検証済み entry の位置を読むまで保留する。
                if member_path.file_name().is_some_and(|name| name != ":up") {
                    member_path.pop();
                } else {
                    member_path.push(":up");
                }
            }
            _ => return Some(Err(error("relative import escapes package boundary"))),
        }
    }
    Some(Ok(root
        .join(VIRTUAL_DIR)
        .join(owner)
        .join(".entry-relative")
        .join(member_path)))
}

/// manifest → lock → artifact を照合する（Classic の `Resolver::import_path` と `read`）。
/// 依存の source は取得時だけの情報であり、`builtin:` も含めて lock が固定した
/// raw bytes の cache だけを読み、外部へ取得しない。
fn read(
    dir: &Path,
    descriptor: &str,
    base: &dyn Fn(&Path) -> io::Result<String>,
) -> io::Result<String> {
    read_package(dir, descriptor, base).map_err(invalid)
}

fn read_package(
    dir: &Path,
    descriptor: &str,
    base: &dyn Fn(&Path) -> io::Result<String>,
) -> Result<String, String> {
    let (chain, member) = descriptor
        .split_once("/.entry-relative/")
        .map_or((descriptor, None), |(c, m)| (c, Some(m)));
    let mut session = Session::open(dir, base)?;
    // 根の grammar は lock の roots、package の中は持ち主の固定済み依存だけを import できる。
    let mut allowed = session.lock["roots"].clone();
    let mut value = Doc::Null;
    for name in chain.split("/.deps/") {
        id(name)?;
        if allowed.get(name).is_none() {
            return Err(error(format!("undeclared package dependency: {name}")));
        }
        value = session.loaded(name)?;
        allowed = session.pinned(name)?["dependencies"].clone();
    }
    let entry = value["entry"]
        .as_text()
        .ok_or_else(|| error("expected string: entry"))?
        .path_text()?;
    let mut file = PathBuf::from(entry);
    if let Some(member) = member {
        file.pop();
        for component in Path::new(member).components() {
            match component {
                Component::Normal(name) if name == ":up" => {
                    if !file.pop() {
                        return Err(error("relative import escapes package boundary"));
                    }
                }
                Component::Normal(name) => file.push(name),
                _ => return Err(error("relative import escapes package boundary")),
            }
        }
    }
    let relative = file.to_string_lossy().replace('\\', "/");
    let text = value["files"][relative.as_str()].as_text();
    if text.is_some_and(|text| text.as_str().is_none()) {
        return Err(error("package source contains unpaired UTF-16 surrogate"));
    }
    text.and_then(|text| text.as_str())
        .map(str::to_owned)
        .ok_or_else(|| error(format!("missing package file: {relative}")))
}

/// grammar が直接 import した std/layout 1.0.0 の `SPACES_AND_COMMENTS` を、`@whitespace` に
/// 書ける profile 名（`alias.SPACES_AND_COMMENTS`）として返す。
///
/// std/layout の `SPACES_AND_COMMENTS` は javaStyle と同じ区切り集合（ASCII space と
/// TAB〜CR、`//` から CR / LF の直前まで、`/*` から最初の `*/` まで。未閉鎖の block comment
/// は trivia として成功しない）であり、Classic も javaStyle の 11 文法・24 入力を明示 import に
/// 置き換えて同値を確かめている（unlaxer-parser `docs/ubnf-packages.md`）。そこで ubnfc は
/// 同梱物と**構文木が同一の** import だけを javaStyle として扱う。その他の宣言的 token は
/// javaStyle に読み替えず、Delimiter::Lexical で原来の program を走査する。
pub fn whitespace_profiles(
    resolved: &crate::resolve::ResolvedGrammar,
    grammar: &crate::resolve::Grammar,
) -> std::collections::BTreeSet<String> {
    let Some(builtin) = BUILTIN
        .iter()
        .find(|(id, version, _)| *id == "std/layout" && *version == "1.0.0")
        .and_then(|(_, _, text)| entry_text(text))
        .and_then(|text| crate::syntax::parse_file(&text).ok())
        .and_then(|mut file| {
            // resolve が持つ unit の AST は脱糖後なので、同梱物も同じ手順を通して比べる。
            crate::desugar::file(&mut file, &mut Vec::new());
            file.grammars.into_iter().next()
        })
    else {
        return Default::default();
    };
    resolved
        .imports
        .iter()
        .filter(|edge| edge.grammar == grammar.id && edge.from == grammar.unit)
        .filter(|edge| {
            resolved
                .units
                .iter()
                .find(|unit| unit.id == edge.to)
                .is_some_and(|unit| {
                    split(&unit.path).is_some_and(|(_, id)| id == "std/layout")
                        && strip_spans(&unit.ast) == strip_spans(&builtin)
                })
        })
        .map(|edge| format!("{}.SPACES_AND_COMMENTS", edge.alias))
        .collect()
}

fn entry_text(artifact: &str) -> Option<String> {
    let envelope: Value = serde_json::from_str(artifact).ok()?;
    let entry = envelope.get("entry")?.as_str()?;
    Some(envelope.get("files")?.get(entry)?.as_str()?.to_owned())
}

/// 構文木の比較から位置を除く（同じ本文なら span も同じだが、比較の意図を明示する）。
fn strip_spans(grammar: &crate::syntax::ast::GrammarDecl) -> String {
    let mut value = serde_json::to_value(grammar).unwrap_or(Value::Null);
    fn walk(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.remove("span");
                map.values_mut().for_each(walk);
            }
            Value::Array(items) => items.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut value);
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const STD_SHA: &str = "2701f6884ea6c712d28c76ec3d340c3b27fca4575846239bd0854933205f4b67";

    fn files(entries: &[(&str, String)]) -> BTreeMap<PathBuf, String> {
        entries
            .iter()
            .map(|(p, t)| (PathBuf::from(p), t.clone()))
            .collect()
    }

    fn manifest(source: &str) -> String {
        format!(
            r#"{{"schemaVersion":1,"dependencies":{{"std/layout":{{"version":"1.0.0","source":"{source}"}}}}}}"#
        )
    }

    fn lock(sha: &str) -> String {
        format!(
            r#"{{"packages":{{"std/layout":{{"dependencies":{{}},"id":"std/layout","sha256":"{sha}","version":"1.0.0"}}}},"roots":{{"std/layout":"1.0.0"}},"schemaVersion":1}}"#
        )
    }

    fn run(fs: &BTreeMap<PathBuf, String>) -> io::Result<String> {
        let base = |p: &Path| {
            fs.get(p)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, p.display().to_string()))
        };
        let path = virtual_path(Path::new("/g"), "pkg:std/layout")
            .unwrap()
            .unwrap();
        let wrapped = loader(&base);
        let result = wrapped(&path);
        result
    }

    #[test]
    fn builtin_std_layout_matches_classic_bytes() {
        assert_eq!(crate::lower::sha256(BUILTIN[0].2.as_bytes()), STD_SHA);
        // builtin も Classic と同じく `deps resolve` が書いた cache から読む（D-125）。
        let cache = format!("/g/.ubnf-cache/packages/{STD_SHA}.json");
        let fs = files(&[
            ("/g/ubnf.json", manifest("builtin:std/layout@1.0.0")),
            ("/g/ubnf.lock.json", lock(STD_SHA)),
        ]);
        assert!(run(&fs)
            .unwrap_err()
            .to_string()
            .starts_with("E-PACKAGE: missing artifact; run unlaxer deps resolve"));
        let fs = files(&[
            ("/g/ubnf.json", manifest("builtin:std/layout@1.0.0")),
            ("/g/ubnf.lock.json", lock(STD_SHA)),
            (&cache, BUILTIN[0].2.to_owned()),
        ]);
        let text = run(&fs).unwrap();
        assert!(text.starts_with("grammar StandardLayout {"));
        assert!(
            text.contains("token SPACES_AND_COMMENTS ::= SPACES | LINE_COMMENT | BLOCK_COMMENT;")
        );
    }

    #[test]
    fn local_source_reads_the_hash_checked_cache() {
        let artifact = BUILTIN[0].2.to_owned();
        let fs = files(&[
            ("/g/ubnf.json", manifest("local:packages/layout.json")),
            ("/g/ubnf.lock.json", lock(STD_SHA)),
            (
                &format!("/g/.ubnf-cache/packages/{STD_SHA}.json"),
                artifact.clone(),
            ),
        ]);
        assert!(run(&fs).unwrap().contains("StandardLayout"));
        // 改変した cache は拒否する。
        let tampered = artifact.replace("'//'", "'#'");
        let fs = files(&[
            ("/g/ubnf.json", manifest("local:packages/layout.json")),
            ("/g/ubnf.lock.json", lock(STD_SHA)),
            (&format!("/g/.ubnf-cache/packages/{STD_SHA}.json"), tampered),
        ]);
        assert_eq!(
            run(&fs).unwrap_err().to_string(),
            "E-PACKAGE: artifact hash mismatch: std/layout"
        );
    }

    /// 文法を開く・compile する経路は通信しない（tinyexpression #249）: `https:` の source でも
    /// cache が無ければ取得せず、`deps resolve` を促す診断で止まる。cache があればそれだけを読む。
    #[test]
    fn https_source_never_fetches_and_reads_only_the_cache() {
        let source = "https://packages.invalid/std-layout-1.0.0.json";
        let fs = files(&[
            ("/g/ubnf.json", manifest(source)),
            ("/g/ubnf.lock.json", lock(STD_SHA)),
        ]);
        assert!(run(&fs)
            .unwrap_err()
            .to_string()
            .starts_with("E-PACKAGE: missing artifact; run unlaxer deps resolve"));
        let fs = files(&[
            ("/g/ubnf.json", manifest(source)),
            ("/g/ubnf.lock.json", lock(STD_SHA)),
            (
                &format!("/g/.ubnf-cache/packages/{STD_SHA}.json"),
                BUILTIN[0].2.to_owned(),
            ),
        ]);
        assert!(run(&fs).unwrap().contains("StandardLayout"));
    }

    #[test]
    fn missing_lock_stale_lock_and_bad_ids_are_rejected() {
        let fs = files(&[("/g/ubnf.json", manifest("builtin:std/layout@1.0.0"))]);
        assert_eq!(
            run(&fs).unwrap_err().to_string(),
            "E-PACKAGE: missing lock; run unlaxer deps resolve --manifest ubnf.json"
        );
        let stale = lock(STD_SHA).replace(
            r#""roots":{"std/layout":"1.0.0"}"#,
            r#""roots":{"std/layout":"0.9.0"}"#,
        );
        let fs = files(&[
            ("/g/ubnf.json", manifest("builtin:std/layout@1.0.0")),
            ("/g/ubnf.lock.json", stale),
        ]);
        assert!(run(&fs).unwrap_err().to_string().contains("stale"));
        let fs = files(&[
            ("/g/ubnf.json", manifest("builtin:std/layout@1.0.0")),
            ("/g/ubnf.lock.json", lock(&"0".repeat(64))),
            (
                &format!("/g/.ubnf-cache/packages/{}.json", "0".repeat(64)),
                BUILTIN[0].2.to_owned(),
            ),
        ]);
        assert_eq!(
            run(&fs).unwrap_err().to_string(),
            "E-PACKAGE: artifact hash mismatch: std/layout"
        );
        for bad in ["pkg:", "pkg:std//layout", "pkg:../x", "pkg:a\\b", "pkg:c:d"] {
            assert!(
                virtual_path(Path::new("/g"), bad).unwrap().is_err(),
                "{bad}"
            );
        }
        assert!(virtual_path(Path::new("/g"), "lexical/x.ubnf").is_none());
    }
    #[test]
    fn package_members_use_the_entry_directory_and_cannot_escape_the_artifact() {
        let artifact = serde_json::json!({"schemaVersion":1,"id":"team/layout","version":"1.0.0",
            "entry":"nested/layout.ubnf","files":{"nested/layout.ubnf":"entry","gap.ubnf":"gap"},"dependencies":{}}).to_string();
        let sha = crate::lower::sha256(artifact.as_bytes());
        let manifest = r#"{"schemaVersion":1,"dependencies":{"team/layout":{"version":"1.0.0","source":"local:layout.json"}}}"#;
        let lock = serde_json::json!({"schemaVersion":1,"roots":{"team/layout":"1.0.0"},"packages":{"team/layout":{
            "id":"team/layout","version":"1.0.0","sha256":sha,"dependencies":{}}}}).to_string();
        let fs = files(&[
            ("/g/ubnf.json", manifest.into()),
            ("/g/ubnf.lock.json", lock),
            (&format!("/g/.ubnf-cache/packages/{sha}.json"), artifact),
        ]);
        let base = |p: &Path| {
            fs.get(p)
                .cloned()
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, p.display().to_string()))
        };
        let load = loader(&base);
        let entry = virtual_path(Path::new("/g"), "pkg:team/layout")
            .unwrap()
            .unwrap();
        assert_eq!(load(&entry).unwrap(), "entry");
        let gap = import_path(&entry, "../gap.ubnf").unwrap().unwrap();
        assert_eq!(load(&gap).unwrap(), "gap");
        let outside = import_path(&entry, "../../outside.ubnf").unwrap().unwrap();
        assert_eq!(
            load(&outside).unwrap_err().to_string(),
            "E-PACKAGE: relative import escapes package boundary"
        );
        let undeclared = import_path(&entry, "pkg:other/layout").unwrap().unwrap();
        assert_eq!(
            load(&undeclared).unwrap_err().to_string(),
            "E-PACKAGE: undeclared package dependency: other/layout"
        );
    }
}
