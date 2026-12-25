//! 1 つの文書を範囲ごとに別の文法で読む LSP サーバー（#275）。決まりは Java の `RegionServer` と同じ。
//!
//! `RegionProvider` が返す範囲ごとに、範囲の文字列を 1 つの文書として子のサーバーに開かせる
//! （uri は `<文書の uri>#ubnfc-region-<番号>`）。子のサーバーは JSON-RPC の 1 通を受けて出す通を返す関数で、
//! 生成サーバーなら `Server::exchange`。同じ crate に入れた別の文法のモジュールのサーバーも同じ形で登録できる。
//! 子の応答の位置は文書全体の位置に直して返す。
//!
//! - 範囲は重なってよい。位置を指す要求は、その位置を含む（終わりの位置も含む）**最後の**範囲へ送る。
//!   範囲の外や、登録の無い文法の範囲では空の結果を返す。
//! - 文書全体の結果（診断・記号・折りたたみ・semantic tokens・inlay hint）は範囲の順に並べ、始まりが後の範囲の中
//!   （半開区間）にあるものは捨てる（範囲の終わりの位置の結果は自分のもの）。記号と折りたたみは位置の順に並べ直す。
//!   整形の編集は、後の範囲に重なるものを捨てる。
//! - 登録の無い文法の範囲には、範囲全体に警告を 1 つ出す（`code: "region"`）。
//! - 定義・参照・rename は範囲の中で閉じる。診断の `data` は子の値のまま。
use super::super::editor_json::{self, Json, ToJson};
use super::super::editor_support::Positions;
use super::super::messages::{self, Locale};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::rc::Rc;
use std::time::Duration;

const SUFFIX: &str = "#ubnfc-region-";
const INTERNAL_ERROR: i64 = -32603;
const METHOD_NOT_FOUND: i64 = -32601;

/// 範囲 1 つ（code point の半開区間）。`language` は `RegionServer::language` で登録した名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub start_cp: usize,
    pub end_cp: usize,
    pub language: String,
}
impl Region {
    pub fn new(start_cp: usize, end_cp: usize, language: impl Into<String>) -> Self {
        Self {
            start_cp,
            end_cp,
            language: language.into(),
        }
    }
}

/// 文書を「範囲と、その範囲を読む文法」の一覧に分ける口。後に並べた範囲が優先する
/// （外枠の範囲を先に、区画の範囲を後に並べる）。
pub trait RegionProvider {
    fn regions(&self, uri: &str, text: &str) -> Vec<Region>;
}
impl<F: Fn(&str, &str) -> Vec<Region>> RegionProvider for F {
    fn regions(&self, uri: &str, text: &str) -> Vec<Region> {
        self(uri, text)
    }
}

/// 区画の切り出し: `starts_section` が真を返す行（改行を含まない）の頭で文書を切る。最初の区画は文書の頭から
/// 始まる。各区画は、次の区画の頭（最後の区画は文書の終わり）の前にある改行の手前で終わる。
pub fn sections(text: &str, starts_section: impl Fn(&str) -> bool, language: &str) -> Vec<Region> {
    let chars: Vec<char> = text.chars().collect();
    let mut starts = vec![0];
    let mut ends = Vec::new();
    let (mut cp, mut line_start, mut previous_line_end) = (0, 0, 0);
    loop {
        let end = cp == chars.len();
        let c = chars.get(cp).copied();
        if end || c == Some('\n') || c == Some('\r') {
            let line: String = chars[line_start..cp].iter().collect();
            if line_start > 0 && starts_section(&line) {
                ends.push(previous_line_end);
                starts.push(line_start);
            }
            if end {
                break;
            }
            let line_end = cp;
            cp += 1;
            if c == Some('\r') && chars.get(cp) == Some(&'\n') {
                cp += 1;
            }
            previous_line_end = line_end;
            line_start = cp;
            continue;
        }
        cp += 1;
    }
    ends.push(if line_start == cp && line_start > 0 {
        previous_line_end
    } else {
        cp
    });
    starts
        .iter()
        .zip(ends)
        .map(|(&start, end)| Region::new(start, end.max(start), language))
        .collect()
}

/// JSON-RPC の 1 通を受け、出す通を返す子のサーバー。
pub type Language = Box<dyn FnMut(&str) -> Vec<String>>;

/// 行と UTF-16 の桁の座標（Java の `Positions` と同じ丸め）。
struct Coordinates {
    positions: Positions,
}
impl Coordinates {
    fn new(text: &str) -> Self {
        Self {
            positions: Positions::new(text),
        }
    }
    fn len(&self) -> usize {
        self.positions.len()
    }
    /// 位置 → code point。サロゲートペアの途中は次の code point に丸める。
    fn offset(&self, position: &Json) -> usize {
        self.positions
            .offset(number(position.get("line")), number(position.get("character")))
    }
    /// クライアントの位置 → code point。行の外の桁は行末に丸める（次の行の範囲へ送らない）。
    fn clamped(&self, position: &Json) -> usize {
        let line = number(position.get("line")).min(self.positions.lines() - 1);
        let character = number(position.get("character")).min(self.positions.width(line));
        self.offset(&point(line, character))
    }
    fn position(&self, cp: usize) -> (usize, usize) {
        self.positions.at(cp.min(self.len()))
    }
    fn json(&self, cp: usize) -> Json {
        let (line, character) = self.position(cp);
        point(line, character)
    }
    fn range(&self, start: usize, end: usize) -> Json {
        let start = start.min(self.len());
        Json::object([
            ("start", self.json(start)),
            ("end", self.json(end.min(self.len()).max(start))),
        ])
    }
}

/// 範囲 1 つ。`coordinates` は範囲の文字列の座標。
struct Child {
    start: usize,
    end: usize,
    language: String,
    uri: String,
    text: String,
    coordinates: Coordinates,
}

struct Document {
    uri: String,
    coordinates: Rc<Coordinates>,
    regions: Vec<Rc<Child>>,
    cover: Cover,
    /// 範囲の口が失敗した版か。
    failed: bool,
    diagnostics: BTreeMap<usize, Vec<Json>>,
}

/// 位置 → その位置を含む（半開区間）最後の範囲。診断ごとに全部の範囲を探さない（#280）。
struct Cover {
    /// 区切りの位置（昇順）と、そこから次の区切りまでを含む最後の範囲の番号。
    edges: Vec<(usize, Option<usize>)>,
}
impl Cover {
    fn new(regions: &[Rc<Child>]) -> Self {
        let mut starting: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (index, child) in regions.iter().enumerate() {
            starting.entry(child.start).or_default().push(index);
            starting.entry(child.end).or_default();
        }
        let mut open = std::collections::BinaryHeap::new();
        let edges = starting
            .into_iter()
            .map(|(edge, indexes)| {
                open.extend(indexes);
                while open.peek().is_some_and(|i: &usize| regions[*i].end <= edge) {
                    open.pop();
                }
                (edge, open.peek().copied())
            })
            .collect();
        Self { edges }
    }
    fn last(&self, cp: usize) -> Option<usize> {
        let found = self.edges.partition_point(|(edge, _)| *edge <= cp);
        self.edges[..found].last().and_then(|(_, index)| *index)
    }
}

/// 範囲の振り分けの文脈（文書の座標・範囲・文書の uri）。
struct Place<'a> {
    document: &'a Coordinates,
    child: &'a Child,
    uri: &'a str,
}

pub struct RegionServer {
    provider: Box<dyn RegionProvider>,
    languages: Vec<(String, Language)>,
    documents: BTreeMap<String, Document>,
    /// 子の uri → (文書の uri, 範囲の番号)。
    owners: BTreeMap<String, (String, usize)>,
    /// 届いたが、まだ範囲に分けていない版（文書の uri → 本文と版）。
    changes: BTreeMap<String, (String, Json)>,
    diagnostics_delay: Option<Duration>,
    next_id: u64,
    /// 編集者に見せる文の言語（`initialize` の `locale`、#272）。子にも同じ `initialize` を渡す。
    locale: Locale,
    shutdown: bool,
    pub exit_code: Option<i32>,
}

type Answer = Result<Json, (i64, String)>;

impl RegionServer {
    pub fn new(provider: impl RegionProvider + 'static) -> Self {
        Self {
            provider: Box::new(provider),
            languages: Vec::new(),
            documents: BTreeMap::new(),
            owners: BTreeMap::new(),
            changes: BTreeMap::new(),
            diagnostics_delay: None,
            next_id: 0,
            locale: Locale::default(),
            shutdown: false,
            exit_code: None,
        }
    }
    /// `serve_regions_stdio` で、変更が止まってから解析して診断を送るまでの待ち時間（#280）。0 なら変更ごとにすぐ送る。
    pub fn with_diagnostics_delay(mut self, delay: Duration) -> Self {
        self.diagnostics_delay = Some(delay);
        self
    }
    /// 文法 `name` のサーバーを登録する。初期化は登録の順に送り、能力は先に登録したものを優先して合わせる。
    pub fn language(
        mut self,
        name: impl Into<String>,
        server: impl FnMut(&str) -> Vec<String> + 'static,
    ) -> Self {
        let name = name.into();
        assert!(!self.known(&name), "文法の名前の重複: {name}");
        self.languages.push((name, Box::new(server)));
        self
    }
    /// 同じモジュールの生成サーバーを登録する。
    pub fn language_server(self, name: impl Into<String>, mut server: super::Server) -> Self {
        self.language(name, move |message: &str| server.exchange(message))
    }
    fn known(&self, name: &str) -> bool {
        self.languages.iter().any(|(n, _)| n == name)
    }

    /// 1 メッセージから生じる応答・通知。順序は決定的。
    pub fn handle(&mut self, request: &Json) -> Vec<Json> {
        let method = request
            .get("method")
            .and_then(|j| j.string().ok())
            .unwrap_or("")
            .to_owned();
        let empty = Json::Object(BTreeMap::new());
        let params = match request.get("params") {
            Some(p @ Json::Object(_)) => p.clone(),
            _ => empty,
        };
        // 開く・閉じる・全文の変更は、待っている版を上書きする。ほかは、待っている版を先に渡す。
        let uri = uri_of(&params).map(str::to_owned);
        if request.get("id").is_some() {
            uri.iter().for_each(|uri| self.apply(uri));
        } else if matches!(
            method.as_str(),
            "textDocument/didOpen" | "textDocument/didClose" | "textDocument/didChange"
        ) {
            uri.iter().for_each(|uri| drop(self.changes.remove(uri)));
        } else {
            let waiting: Vec<String> = self.changes.keys().cloned().collect();
            waiting.iter().for_each(|uri| self.apply(uri));
        }
        if let Some(id) = request.get("id") {
            let answer = self.request(&method, &params);
            let (key, value) = match answer {
                Ok(result) => ("result", result),
                Err((code, message)) => (
                    "error",
                    Json::object([
                        ("code", Json::Number(code.to_string())),
                        ("message", message.to_json()),
                    ]),
                ),
            };
            return vec![Json::object([
                ("jsonrpc", "2.0".to_json()),
                ("id", id.clone()),
                (key, value),
            ])];
        }
        if method == "exit" {
            self.exit_code = Some(if self.shutdown { 0 } else { 1 });
            return Vec::new();
        }
        self.notify(&method, &params)
    }

    // ---- 要求 ---------------------------------------------------------------

    fn request(&mut self, method: &str, params: &Json) -> Answer {
        match method {
            "initialize" => self.initialize(params),
            "shutdown" => {
                self.shutdown = true;
                let names: Vec<String> = self.languages.iter().map(|(n, _)| n.clone()).collect();
                for name in names {
                    self.call(&name, "shutdown", None)?;
                }
                Ok(Json::Null)
            }
            "textDocument/hover" => self.at(method, params, Json::Null, |place, result| {
                let mut hover = object(&result);
                if !matches!(result, Json::Object(_)) {
                    return result;
                }
                if let Some(range) = non_null(hover.get("range")) {
                    let mapped = place.range(range);
                    hover.insert("range".into(), mapped);
                }
                Json::Object(hover)
            }),
            "textDocument/completion" => {
                self.at(method, params, Json::Array(vec![]), |place, result| {
                    if let Json::Object(list) = &result {
                        let mut out = list.clone();
                        let items =
                            place.completion_items(list.get("items").unwrap_or(&Json::Null));
                        out.insert("items".into(), items);
                        return Json::Object(out);
                    }
                    place.completion_items(&result)
                })
            }
            "textDocument/definition" | "textDocument/references" => {
                self.at(method, params, Json::Array(vec![]), |place, result| {
                    place.locations(&result)
                })
            }
            "textDocument/signatureHelp" => self.at(method, params, Json::Null, |_, result| result),
            "textDocument/rename" => self.at(
                method,
                params,
                Json::object([("changes", Json::Object(BTreeMap::new()))]),
                |place, result| place.workspace_edit(&result),
            ),
            "textDocument/codeAction" => self.code_action(params),
            "textDocument/documentSymbol"
            | "textDocument/foldingRange"
            | "textDocument/inlayHint"
            | "textDocument/formatting" => self.gather(method, params),
            "textDocument/semanticTokens/full" => self.tokens(params),
            _ => Err((
                METHOD_NOT_FOUND,
                format!("Unsupported request method: {method}"),
            )),
        }
    }

    fn initialize(&mut self, params: &Json) -> Answer {
        self.locale = Locale::from_json(params.get("locale"));
        let names: Vec<String> = self.languages.iter().map(|(n, _)| n.clone()).collect();
        let mut first = None;
        let mut capabilities = BTreeMap::new();
        for name in names {
            let result = object(&self.call(&name, "initialize", Some(params.clone()))?);
            for (key, value) in object(result.get("capabilities").unwrap_or(&Json::Null)) {
                if value != Json::Null {
                    capabilities.entry(key).or_insert(value);
                }
            }
            first.get_or_insert(result);
        }
        let mut out = first.unwrap_or_default();
        out.insert("capabilities".into(), Json::Object(capabilities));
        Ok(Json::Object(out))
    }

    /// 文書の座標と、その位置の範囲（無い・登録の無い文法なら None）。
    fn locate(
        &self,
        params: &Json,
        cp_of: impl Fn(&Coordinates) -> usize,
    ) -> Option<(Rc<Coordinates>, Rc<Child>, String)> {
        let uri = uri_of(params)?;
        let document = self.documents.get(uri)?;
        let cp = cp_of(&document.coordinates);
        let child = region_at(document, cp)?;
        self.known(&child.language)
            .then(|| (document.coordinates.clone(), child, document.uri.clone()))
    }

    /// 位置を指す要求: その位置の範囲の子へ送り、応答の位置を直す。
    fn at(
        &mut self,
        method: &str,
        params: &Json,
        empty: Json,
        mapping: impl Fn(&Place<'_>, Json) -> Json,
    ) -> Answer {
        let position = params.get("position").cloned().unwrap_or(Json::Null);
        let Some((document, child, uri)) = self.locate(params, |d| d.clamped(&position)) else {
            return Ok(empty);
        };
        let place = Place {
            document: &document,
            child: &child,
            uri: &uri,
        };
        let mut forwarded = object(params);
        forwarded.insert(
            "textDocument".into(),
            Json::object([("uri", child.uri.to_json())]),
        );
        forwarded.insert("position".into(), place.to_child(&position));
        let result = self.call(&child.language, method, Some(Json::Object(forwarded)))?;
        Ok(mapping(&place, result))
    }

    fn code_action(&mut self, params: &Json) -> Answer {
        let requested = params.get("range").cloned().unwrap_or(Json::Null);
        let start = requested.get("start").cloned().unwrap_or(Json::Null);
        let Some((document, child, uri)) = self.locate(params, |d| d.clamped(&start)) else {
            return Ok(Json::Array(vec![]));
        };
        let place = Place {
            document: &document,
            child: &child,
            uri: &uri,
        };
        let end = document.clamped(requested.get("end").unwrap_or(&Json::Null));
        // 範囲の今の診断と同じもの（範囲・重さ・code・source・文・data）だけを子へ送る。文法を切り替える前の診断を、
        // 新しい文法の子が自分の診断と取り違えないため。
        let index = self.documents[&uri]
            .regions
            .iter()
            .position(|c| Rc::ptr_eq(c, &child))
            .unwrap_or(usize::MAX);
        let current: Vec<String> = self.documents[&uri]
            .diagnostics
            .get(&index)
            .into_iter()
            .flatten()
            .map(identity)
            .collect();
        let mut context = object(params.get("context").unwrap_or(&Json::Null));
        let mut diagnostics = Vec::new();
        for item in array(context.get("diagnostics")) {
            let row = object(item);
            let range = row.get("range").cloned().unwrap_or(Json::Null);
            let from = document.clamped(range.get("start").unwrap_or(&Json::Null));
            let to = document.clamped(range.get("end").unwrap_or(&Json::Null));
            if from < child.start || to > child.end {
                continue;
            }
            let local = place.diagnostic_to_child(row);
            if current.contains(&identity(&local)) {
                diagnostics.push(local);
            }
        }
        context.insert("diagnostics".into(), Json::Array(diagnostics));
        let mut forwarded = object(params);
        forwarded.insert(
            "textDocument".into(),
            Json::object([("uri", child.uri.to_json())]),
        );
        forwarded.insert(
            "range".into(),
            Json::object([
                ("start", place.to_child(&start)),
                ("end", place.to_child_cp(end.min(child.end))),
            ]),
        );
        forwarded.insert("context".into(), Json::Object(context));
        let result = self.call(
            &child.language,
            "textDocument/codeAction",
            Some(Json::Object(forwarded)),
        )?;
        let mut out = Vec::new();
        for item in array(Some(&result)) {
            let Json::Object(action) = item else {
                out.push(item.clone());
                continue;
            };
            let mut action = action.clone();
            if let Some(Json::Array(rows)) = action.get("diagnostics") {
                let mapped = rows
                    .iter()
                    .map(|row| place.diagnostic(object(row)))
                    .collect();
                action.insert("diagnostics".into(), Json::Array(mapped));
            }
            if let Some(edit) = non_null(action.get("edit")) {
                let mapped = place.workspace_edit(edit);
                action.insert("edit".into(), mapped);
            }
            out.push(Json::Object(action));
        }
        Ok(Json::Array(out))
    }

    /// 文書全体の要求に答える範囲（文書の座標、範囲の一覧、文書の uri）。
    fn regions_of(&self, params: &Json) -> Option<(Rc<Coordinates>, Vec<Rc<Child>>, String)> {
        let document = self.documents.get(uri_of(params)?)?;
        Some((
            document.coordinates.clone(),
            document.regions.clone(),
            document.uri.clone(),
        ))
    }

    /// 文書全体の要求: 範囲ごとに子へ送り、範囲の順に合わせる。
    fn gather(&mut self, method: &str, params: &Json) -> Answer {
        let Some((document, regions, uri)) = self.regions_of(params) else {
            return Ok(Json::Array(vec![]));
        };
        let (mut from, mut to) = (0, document.len());
        if method == "textDocument/inlayHint" {
            let requested = params.get("range").cloned().unwrap_or(Json::Null);
            from = document.clamped(requested.get("start").unwrap_or(&Json::Null));
            to = document.clamped(requested.get("end").unwrap_or(&Json::Null));
        }
        let mut out: Vec<BTreeMap<String, Json>> = Vec::new();
        for (index, child) in regions.iter().enumerate() {
            if !self.known(&child.language) {
                continue;
            }
            let place = Place {
                document: &document,
                child,
                uri: &uri,
            };
            let mut forwarded = object(params);
            forwarded.insert(
                "textDocument".into(),
                Json::object([("uri", child.uri.to_json())]),
            );
            if method == "textDocument/inlayHint" {
                if to < child.start || child.end < from {
                    continue;
                }
                forwarded.insert(
                    "range".into(),
                    Json::object([
                        ("start", place.to_child_cp(from.max(child.start))),
                        ("end", place.to_child_cp(to.min(child.end))),
                    ]),
                );
            }
            let Ok(result) = self.call(&child.language, method, Some(Json::Object(forwarded)))
            else {
                continue;
            };
            for item in array(Some(&result)) {
                let mut row = object(item);
                match method {
                    "textDocument/documentSymbol" => {
                        let mapped = place.symbol(&regions, index, row);
                        let cp = document.offset(&symbol_start(&mapped));
                        if !owned_by_later(&regions, index, cp) {
                            out.push(mapped);
                        }
                    }
                    "textDocument/foldingRange" => {
                        let start = place.line_point(&row, "startLine", "startCharacter");
                        let end = place.line_point(&row, "endLine", "endCharacter");
                        if owned_by_later(&regions, index, start) {
                            continue;
                        }
                        let (start_line, start_character) = document.position(start);
                        let (end_line, end_character) = document.position(end);
                        row.insert("startLine".into(), start_line.to_json());
                        if non_null(row.get("startCharacter")).is_some() {
                            row.insert("startCharacter".into(), start_character.to_json());
                        }
                        row.insert("endLine".into(), end_line.to_json());
                        if non_null(row.get("endCharacter")).is_some() {
                            row.insert("endCharacter".into(), end_character.to_json());
                        }
                        out.push(row);
                    }
                    "textDocument/inlayHint" => {
                        let cp = place.document_offset(row.get("position").unwrap_or(&Json::Null));
                        if cp < from || cp >= to || owned_by_later(&regions, index, cp) {
                            continue;
                        }
                        row.insert("position".into(), document.json(cp));
                        if let Some(Json::Array(edits)) = row.get("textEdits") {
                            let mapped = place.text_edits(edits);
                            row.insert("textEdits".into(), mapped);
                        }
                        if let Some(Json::Array(parts)) = row.get("label") {
                            let mapped = parts
                                .iter()
                                .map(|part| match part {
                                    Json::Object(label) => {
                                        let mut label = label.clone();
                                        if let Some(location) = non_null(label.get("location")) {
                                            let location = place.location(location);
                                            label.insert("location".into(), location);
                                        }
                                        Json::Object(label)
                                    }
                                    _ => part.clone(),
                                })
                                .collect();
                            row.insert("label".into(), Json::Array(mapped));
                        }
                        out.push(row);
                    }
                    _ => {
                        // formatting
                        let range = place.range(row.get("range").unwrap_or(&Json::Null));
                        let start = document.clamped(range.get("start").unwrap_or(&Json::Null));
                        let end = document.clamped(range.get("end").unwrap_or(&Json::Null));
                        if overlaps_later(&regions, index, start, end, false) {
                            continue;
                        }
                        row.insert("range".into(), range);
                        out.push(row);
                    }
                }
            }
        }
        // 記号と折りたたみは文書の順に並べる（同じ位置なら範囲の順）。
        if method == "textDocument/documentSymbol" {
            out.sort_by_key(|row| {
                let start = symbol_start(row);
                (number(start.get("line")), number(start.get("character")))
            });
        }
        if method == "textDocument/foldingRange" {
            out.sort_by_key(|row| {
                (
                    number(row.get("startLine")),
                    number(row.get("startCharacter")),
                    number(row.get("endLine")),
                    number(row.get("endCharacter")),
                )
            });
        }
        Ok(Json::Array(out.into_iter().map(Json::Object).collect()))
    }

    /// semantic tokens: 子の相対座標を絶対座標にして直し、文書の順に並べて相対座標に戻す。
    fn tokens(&mut self, params: &Json) -> Answer {
        let Some((document, regions, _)) = self.regions_of(params) else {
            return Ok(Json::object([("data", Json::Array(vec![]))]));
        };
        let mut all = Vec::new();
        for (index, child) in regions.iter().enumerate() {
            if !self.known(&child.language) {
                continue;
            }
            let mut forwarded = object(params);
            forwarded.insert(
                "textDocument".into(),
                Json::object([("uri", child.uri.to_json())]),
            );
            let Ok(result) = self.call(
                &child.language,
                "textDocument/semanticTokens/full",
                Some(Json::Object(forwarded)),
            ) else {
                continue;
            };
            let data: Vec<usize> = array(result.get("data"))
                .iter()
                .map(|v| number(Some(v)))
                .collect();
            let (mut line, mut character) = (0usize, 0usize);
            for start in (0..data.len() / 5).map(|n| n * 5) {
                let token = &data[start..start + 5];
                line = line.saturating_add(token[0]);
                character = if token[0] == 0 {
                    character.saturating_add(token[1])
                } else {
                    token[1]
                };
                // 後の範囲にかかる字句は捨てる（semantic tokens は重ねられない）。
                let cp = child.start + child.coordinates.offset(&point(line, character));
                let end = child.start
                    + child
                        .coordinates
                        .offset(&point(line, character.saturating_add(token[2])));
                if owned_by_later(&regions, index, cp)
                    || overlaps_later(&regions, index, cp, end, true)
                {
                    continue;
                }
                let (l, c) = document.position(cp);
                all.push((l, c, token[2], token[3], token[4]));
            }
        }
        all.sort_by_key(|t| (t.0, t.1));
        let mut out = Vec::new();
        let (mut line, mut character) = (0, 0);
        for (l, c, length, kind, modifiers) in all {
            out.push(l - line);
            out.push(if l == line { c - character } else { c });
            out.extend([length, kind, modifiers]);
            line = l;
            character = c;
        }
        Ok(Json::object([(
            "data",
            Json::Array(out.into_iter().map(|n| n.to_json()).collect()),
        )]))
    }

    // ---- 通知 ---------------------------------------------------------------

    fn notify(&mut self, method: &str, params: &Json) -> Vec<Json> {
        let names: Vec<String> = self.languages.iter().map(|(n, _)| n.clone()).collect();
        match method {
            "initialized" => {
                for name in names {
                    self.send(&name, message(None, method, Some(params.clone())));
                }
                Vec::new()
            }
            "textDocument/didOpen" => {
                let document = params.get("textDocument").unwrap_or(&Json::Null);
                self.update(
                    text(document.get("uri")),
                    text(document.get("text")),
                    document.get("version").cloned().unwrap_or(Json::Null),
                )
            }
            "textDocument/didChange" => {
                let changes = array(params.get("contentChanges"));
                let Some(last) = changes.last() else {
                    return Vec::new();
                };
                let document = params.get("textDocument").unwrap_or(&Json::Null);
                self.update(
                    text(document.get("uri")),
                    text(last.get("text")),
                    document.get("version").cloned().unwrap_or(Json::Null),
                )
            }
            "textDocument/didSave" => {
                let Some((_, regions, uri)) = self.regions_of(params) else {
                    return Vec::new();
                };
                for child in regions
                    .iter()
                    .filter(|c| self.known(&c.language))
                    .cloned()
                    .collect::<Vec<_>>()
                {
                    self.send(
                        &child.language,
                        message(None, method, Some(text_document(&child.uri))),
                    );
                }
                self.publish(&uri).into_iter().collect()
            }
            "textDocument/didClose" => {
                let Some(uri) = uri_of(params).map(str::to_owned) else {
                    return Vec::new();
                };
                let Some(document) = self.documents.remove(&uri) else {
                    return Vec::new();
                };
                for child in &document.regions {
                    self.owners.remove(&child.uri);
                    if self.known(&child.language) {
                        self.send(
                            &child.language,
                            message(None, method, Some(text_document(&child.uri))),
                        );
                    }
                }
                vec![publish(&uri, Vec::new())]
            }
            "workspace/didChangeConfiguration" | "workspace/didChangeWatchedFiles" => {
                for name in names {
                    self.send(&name, message(None, method, Some(params.clone())));
                }
                let uris: Vec<String> = self.documents.keys().cloned().collect();
                uris.iter().filter_map(|uri| self.publish(uri)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// 待っている版を子に渡す（診断はまだ送らない）。
    fn apply(&mut self, uri: &str) {
        if let Some((text, version)) = self.changes.remove(uri) {
            self.divide(uri, &text, version);
        }
    }

    fn update(&mut self, uri: Option<&str>, source: Option<&str>, version: Json) -> Vec<Json> {
        let (Some(uri), Some(text)) = (uri, source) else {
            return Vec::new();
        };
        self.divide(uri, text, version);
        self.publish(uri).into_iter().collect()
    }

    /// 範囲を数え直し、子の文書を開く・変える・閉じる。
    fn divide(&mut self, uri: &str, text: &str, version: Json) {
        // 口が panic したら、範囲は無いものとし、前の版の診断を残さずに「確かめられませんでした」を出す（#280）。
        let provider = &self.provider;
        let found =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| provider.regions(uri, text)));
        let failed = found.is_err();
        let found = found.unwrap_or_default();
        let coordinates = Rc::new(Coordinates::new(text));
        let chars: Vec<char> = text.chars().collect();
        let mut regions = Vec::new();
        for region in found {
            let start = inside(&chars, region.start_cp);
            let end = inside(&chars, region.end_cp);
            if end < start {
                continue;
            }
            let slice: String = chars[start..end].iter().collect();
            regions.push(Rc::new(Child {
                start,
                end,
                language: region.language,
                uri: format!("{uri}{SUFFIX}{}", regions.len()),
                coordinates: Coordinates::new(&slice),
                text: slice,
            }));
        }
        let cover = Cover::new(&regions);
        let previous = match self.documents.get_mut(uri) {
            Some(document) => {
                document.cover = cover;
                document.failed = failed;
                document.coordinates = coordinates;
                std::mem::replace(&mut document.regions, regions.clone())
            }
            None => {
                self.documents.insert(
                    uri.into(),
                    Document {
                        uri: uri.into(),
                        coordinates,
                        regions: regions.clone(),
                        cover,
                        failed,
                        diagnostics: BTreeMap::new(),
                    },
                );
                Vec::new()
            }
        };
        for (index, child) in regions.iter().enumerate() {
            let old = previous.get(index);
            self.owners.insert(child.uri.clone(), (uri.into(), index));
            // 子が新しい診断を返さなければ、範囲の診断は無い（前の中身の診断を残さない）。
            self.diagnostics(uri).remove(&index);
            if let Some(old) = old {
                if old.language == child.language && self.known(&child.language) {
                    let params = Json::object([
                        ("textDocument", versioned(&child.uri, &version)),
                        (
                            "contentChanges",
                            Json::Array(vec![Json::object([("text", child.text.to_json())])]),
                        ),
                    ]);
                    self.send(
                        &child.language,
                        message(None, "textDocument/didChange", Some(params)),
                    );
                    continue;
                }
                if self.known(&old.language) {
                    self.send(
                        &old.language,
                        message(None, "textDocument/didClose", Some(text_document(&old.uri))),
                    );
                }
            }
            self.diagnostics(uri).remove(&index);
            if self.known(&child.language) {
                let mut opened = object(&versioned(&child.uri, &version));
                opened.insert("languageId".into(), child.language.to_json());
                opened.insert("text".into(), child.text.to_json());
                let params = Json::object([("textDocument", Json::Object(opened))]);
                self.send(
                    &child.language,
                    message(None, "textDocument/didOpen", Some(params)),
                );
            }
        }
        for (index, old) in previous.iter().enumerate().skip(regions.len()) {
            self.owners.remove(&old.uri);
            self.diagnostics(uri).remove(&index);
            if self.known(&old.language) {
                self.send(
                    &old.language,
                    message(None, "textDocument/didClose", Some(text_document(&old.uri))),
                );
            }
        }
    }

    fn diagnostics(&mut self, uri: &str) -> &mut BTreeMap<usize, Vec<Json>> {
        &mut self.documents.get_mut(uri).expect("開いた文書").diagnostics
    }

    /// 範囲ごとの診断を文書の位置に直して 1 つにする。
    fn publish(&self, uri: &str) -> Option<Json> {
        let document = self.documents.get(uri)?;
        let mut out = Vec::new();
        if document.failed {
            out.push(super::unchecked(
                self.locale,
                &messages::REGIONS_FAILED,
                &[],
            ));
        }
        for (index, child) in document.regions.iter().enumerate() {
            if !self.known(&child.language) {
                out.push(Json::object([
                    ("range", document.coordinates.range(child.start, child.end)),
                    ("severity", 2usize.to_json()),
                    ("source", "ubnfc".to_json()),
                    ("code", "region".to_json()),
                    (
                        "message",
                        messages::REGION_UNKNOWN
                            .format(self.locale, &[&child.language])
                            .to_json(),
                    ),
                ]));
                continue;
            }
            let place = Place {
                document: &document.coordinates,
                child,
                uri,
            };
            for row in document.diagnostics.get(&index).into_iter().flatten() {
                let mapped = place.diagnostic(object(row));
                let start = mapped
                    .get("range")
                    .and_then(|r| r.get("start"))
                    .cloned()
                    .unwrap_or(Json::Null);
                // 確かめられなかった範囲は、先頭が後の範囲に覆われていても知らせる。
                let cp = document.coordinates.offset(&start);
                if text(mapped.get("code")) == Some("unchecked")
                    || cp >= child.end
                    || document.cover.last(cp).is_none_or(|last| last <= index)
                {
                    out.push(mapped);
                }
            }
        }
        Some(publish(uri, out))
    }

    // ---- 子との通信 ---------------------------------------------------------

    /// 子へ要求を送り、結果を返す。子が誤りを返したらその誤り。
    fn call(&mut self, language: &str, method: &str, params: Option<Json>) -> Answer {
        self.next_id += 1;
        let id = self.next_id;
        let mut response = None;
        for output in self.send(language, message(Some(id), method, params)) {
            if output.get("method").is_none()
                && output.get("id") == Some(&Json::Number(id.to_string()))
            {
                response = Some(output);
            }
        }
        let Some(response) = response else {
            return Err((
                INTERNAL_ERROR,
                messages::REGION_NO_RESPONSE.format(self.locale, &[language]),
            ));
        };
        match non_null(response.get("error")) {
            Some(error) => Err((
                error
                    .get("code")
                    .and_then(|c| match c {
                        Json::Number(n) => n.parse().ok(),
                        _ => None,
                    })
                    .unwrap_or(0),
                match error.get("message") {
                    Some(Json::String(s)) => s.clone(),
                    Some(other) => {
                        let mut s = String::new();
                        other.write(&mut s);
                        s
                    }
                    None => "null".into(),
                },
            )),
            None => Ok(response.get("result").cloned().unwrap_or(Json::Null)),
        }
    }

    /// 子へ 1 通を送り、出た通を返す。診断の通知は範囲ごとに覚える。
    fn send(&mut self, language: &str, message: Json) -> Vec<Json> {
        let mut body = String::new();
        message.write(&mut body);
        let Some((_, server)) = self.languages.iter_mut().find(|(n, _)| n == language) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        // 子が panic しても、ほかの範囲の開閉を続ける。
        let Ok(outputs) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| server(&body)))
        else {
            self.unchecked(language, &message);
            return out;
        };
        for output in outputs {
            let Ok(output) = editor_json::read(&output) else {
                self.unchecked(language, &message);
                continue;
            };
            if output.get("method").and_then(|m| m.string().ok())
                == Some("textDocument/publishDiagnostics")
            {
                let params = output.get("params").unwrap_or(&Json::Null);
                if let Some((uri, index)) = text(params.get("uri"))
                    .and_then(|u| self.owners.get(u))
                    .cloned()
                {
                    if let Some(document) = self.documents.get_mut(&uri) {
                        document
                            .diagnostics
                            .insert(index, array(params.get("diagnostics")).to_vec());
                    }
                }
                continue;
            }
            out.push(output);
        }
        out
    }

    /// 本文を渡した子が失敗した範囲を「確かめられませんでした」にする。
    fn unchecked(&mut self, language: &str, message: &Json) {
        if !matches!(
            text(message.get("method")),
            Some("textDocument/didOpen" | "textDocument/didChange")
        ) {
            return;
        }
        let owner = message
            .get("params")
            .and_then(uri_of)
            .and_then(|uri| self.owners.get(uri));
        let Some((uri, index)) = owner else {
            return;
        };
        if let Some(document) = self.documents.get_mut(uri) {
            let row = super::unchecked(self.locale, &messages::REGION_FAILED, &[language]);
            document.diagnostics.insert(*index, vec![row]);
        }
    }
}

impl super::schedule::Service for RegionServer {
    fn handle(&mut self, request: &Json) -> Vec<Json> {
        RegionServer::handle(self, request)
    }
    fn change(&mut self, params: &Json) {
        let document = params.get("textDocument").unwrap_or(&Json::Null);
        let source = array(params.get("contentChanges"))
            .last()
            .and_then(|change| text(change.get("text")));
        if let (Some(uri), Some(source)) = (text(document.get("uri")), source) {
            let version = document.get("version").cloned().unwrap_or(Json::Null);
            self.changes.insert(uri.into(), (source.into(), version));
        }
    }
    fn settle(&mut self, uri: &str) -> Vec<Json> {
        self.apply(uri);
        self.publish(uri).into_iter().collect()
    }
    fn exit_code(&self) -> Option<i32> {
        self.exit_code
    }
    fn end_code(&self) -> i32 {
        if self.shutdown {
            0
        } else {
            1
        }
    }
}

/// 生成 stdio ループで `RegionServer` を動かす。変更ごとにすぐ解析して診断を送る。
pub fn serve_regions(
    mut server: RegionServer,
    input: impl BufRead,
    output: impl Write,
) -> io::Result<i32> {
    super::schedule::immediate(&mut server, input, output)
}
/// 標準入出力で動かす。変更が続くあいだは待ち、最後の版だけを解析して診断を送る（#280）。
pub fn serve_regions_stdio(mut server: RegionServer) -> io::Result<i32> {
    let delay = server
        .diagnostics_delay
        .unwrap_or(super::DEFAULT_DIAGNOSTICS_DELAY);
    super::stdio(&mut server, delay)
}

// ---- 位置の写し -------------------------------------------------------------

/// その位置を含む最後の範囲（終わりの位置も含む）。
fn region_at(document: &Document, cp: usize) -> Option<Rc<Child>> {
    document
        .regions
        .iter()
        .rev()
        .find(|c| c.start <= cp && cp <= c.end)
        .cloned()
}

/// 範囲 `index` の結果の位置が、後の範囲の中（半開区間）にあるか。範囲の終わりの位置は自分の範囲のもの。
fn owned_by_later(regions: &[Rc<Child>], index: usize, cp: usize) -> bool {
    cp < regions[index].end
        && regions[index + 1..]
            .iter()
            .any(|c| c.start <= cp && cp < c.end)
}

/// 後の範囲に重なるか。空の範囲は、その位置を真に含むときだけ重なるとする。`skip_empty` なら空の範囲は見ない
/// （semantic tokens: 空の範囲は字を持たない）。整形では見る（空の範囲の子が同じ位置に挿入を返すと編集が重なる）。
fn overlaps_later(
    regions: &[Rc<Child>],
    index: usize,
    start: usize,
    end: usize,
    skip_empty: bool,
) -> bool {
    regions[index + 1..]
        .iter()
        .filter(|c| !skip_empty || c.start < c.end)
        .any(|c| {
            (start < c.end && c.start < end) || (start == end && c.start <= start && start < c.end)
        })
}

impl Place<'_> {
    fn document_offset(&self, position: &Json) -> usize {
        self.child.start + self.child.coordinates.offset(position)
    }
    fn to_document(&self, position: &Json) -> Json {
        self.document.json(self.document_offset(position))
    }
    fn to_child_cp(&self, cp: usize) -> Json {
        let local = cp.clamp(self.child.start, self.child.end) - self.child.start;
        self.child.coordinates.json(local)
    }
    fn to_child(&self, position: &Json) -> Json {
        self.to_child_cp(self.document.clamped(position))
    }
    /// 折りたたみの行と桁（桁が無ければ 0）→ 文書の code point。
    fn line_point(&self, row: &BTreeMap<String, Json>, line: &str, character: &str) -> usize {
        self.document_offset(&point(number(row.get(line)), number(row.get(character))))
    }
    fn range(&self, range: &Json) -> Json {
        let Json::Object(fields) = range else {
            return range.clone();
        };
        let mut out = fields.clone();
        out.insert(
            "start".into(),
            self.to_document(fields.get("start").unwrap_or(&Json::Null)),
        );
        out.insert(
            "end".into(),
            self.to_document(fields.get("end").unwrap_or(&Json::Null)),
        );
        Json::Object(out)
    }
    fn range_to_child(&self, range: &Json) -> Json {
        let Json::Object(fields) = range else {
            return range.clone();
        };
        let mut out = fields.clone();
        out.insert(
            "start".into(),
            self.to_child(fields.get("start").unwrap_or(&Json::Null)),
        );
        out.insert(
            "end".into(),
            self.to_child(fields.get("end").unwrap_or(&Json::Null)),
        );
        Json::Object(out)
    }
    fn diagnostic(&self, mut row: BTreeMap<String, Json>) -> Json {
        let range = self.range(row.get("range").unwrap_or(&Json::Null));
        row.insert("range".into(), range);
        if let Some(Json::Array(related)) = row.get("relatedInformation") {
            let mapped = related
                .iter()
                .map(|item| {
                    let mut info = object(item);
                    if let Some(location) = non_null(info.get("location")) {
                        let location = self.location(location);
                        info.insert("location".into(), location);
                    }
                    Json::Object(info)
                })
                .collect();
            row.insert("relatedInformation".into(), Json::Array(mapped));
        }
        Json::Object(row)
    }
    fn diagnostic_to_child(&self, mut row: BTreeMap<String, Json>) -> Json {
        let range = self.range_to_child(row.get("range").unwrap_or(&Json::Null));
        row.insert("range".into(), range);
        if let Some(Json::Array(related)) = row.get("relatedInformation") {
            let mapped = related
                .iter()
                .map(|item| {
                    let mut info = object(item);
                    let mut location = object(info.get("location").unwrap_or(&Json::Null));
                    if text(location.get("uri")) == Some(self.uri) {
                        location.insert("uri".into(), self.child.uri.to_json());
                        let range =
                            self.range_to_child(location.get("range").unwrap_or(&Json::Null));
                        location.insert("range".into(), range);
                        info.insert("location".into(), Json::Object(location));
                    }
                    Json::Object(info)
                })
                .collect();
            row.insert("relatedInformation".into(), Json::Array(mapped));
        }
        Json::Object(row)
    }
    fn location(&self, value: &Json) -> Json {
        let mut location = object(value);
        if text(location.get("uri")) == Some(self.child.uri.as_str()) {
            location.insert("uri".into(), self.uri.to_json());
            let range = self.range(location.get("range").unwrap_or(&Json::Null));
            location.insert("range".into(), range);
        }
        Json::Object(location)
    }
    fn locations(&self, result: &Json) -> Json {
        match result {
            Json::Object(_) => self.location(result),
            Json::Array(rows) => Json::Array(rows.iter().map(|row| self.location(row)).collect()),
            _ => result.clone(),
        }
    }
    fn completion_items(&self, items: &Json) -> Json {
        let Json::Array(rows) = items else {
            return items.clone();
        };
        Json::Array(
            rows.iter()
                .map(|row| {
                    let mut item = object(row);
                    if let Some(edit) = non_null(item.get("textEdit")) {
                        let mut edit = object(edit);
                        for key in ["range", "insert", "replace"] {
                            if let Some(range) = non_null(edit.get(key)) {
                                let mapped = self.range(range);
                                edit.insert(key.into(), mapped);
                            }
                        }
                        item.insert("textEdit".into(), Json::Object(edit));
                    }
                    if let Some(Json::Array(edits)) = item.get("additionalTextEdits") {
                        let mapped = self.text_edits(edits);
                        item.insert("additionalTextEdits".into(), mapped);
                    }
                    Json::Object(item)
                })
                .collect(),
        )
    }
    fn text_edits(&self, edits: &[Json]) -> Json {
        Json::Array(
            edits
                .iter()
                .map(|row| {
                    let mut edit = object(row);
                    let range = self.range(edit.get("range").unwrap_or(&Json::Null));
                    edit.insert("range".into(), range);
                    Json::Object(edit)
                })
                .collect(),
        )
    }
    fn workspace_edit(&self, value: &Json) -> Json {
        let Json::Object(edit) = value else {
            return value.clone();
        };
        let mut edit = edit.clone();
        if let Some(Json::Object(changes)) = edit.get("changes") {
            let mut out = BTreeMap::new();
            for (key, edits) in changes {
                if *key == self.child.uri {
                    out.insert(self.uri.to_owned(), self.text_edits(array(Some(edits))));
                } else {
                    out.insert(key.clone(), edits.clone());
                }
            }
            edit.insert("changes".into(), Json::Object(out));
        }
        if let Some(Json::Array(changes)) = edit.get("documentChanges") {
            let mut out = Vec::new();
            for row in changes {
                let mut change = object(row);
                let mut target = object(change.get("textDocument").unwrap_or(&Json::Null));
                if text(target.get("uri")) == Some(self.child.uri.as_str()) {
                    if let Some(Json::Array(edits)) = change.get("edits") {
                        let mapped = self.text_edits(edits);
                        target.insert("uri".into(), self.uri.to_json());
                        change.insert("textDocument".into(), Json::Object(target));
                        change.insert("edits".into(), mapped);
                    }
                }
                out.push(Json::Object(change));
            }
            edit.insert("documentChanges".into(), Json::Array(out));
        }
        Json::Object(edit)
    }
    /// 記号の位置を直す。入れ子の記号のうち、始まりが後の範囲の中にあるものは捨てる。
    fn symbol(
        &self,
        regions: &[Rc<Child>],
        index: usize,
        mut row: BTreeMap<String, Json>,
    ) -> BTreeMap<String, Json> {
        if let Some(location) = non_null(row.get("location")) {
            let mapped = self.location(location);
            row.insert("location".into(), mapped);
        }
        for key in ["range", "selectionRange"] {
            if let Some(range) = non_null(row.get(key)) {
                let mapped = self.range(range);
                row.insert(key.into(), mapped);
            }
        }
        if let Some(Json::Array(children)) = row.get("children") {
            let mapped = children
                .iter()
                .map(|item| self.symbol(regions, index, object(item)))
                .filter(|mapped| {
                    !owned_by_later(regions, index, self.document.offset(&symbol_start(mapped)))
                })
                .map(Json::Object)
                .collect();
            row.insert("children".into(), Json::Array(mapped));
        }
        row
    }
}

/// 記号の始まり（DocumentSymbol の range か、SymbolInformation の location の range）。
fn symbol_start(row: &BTreeMap<String, Json>) -> Json {
    let range = if row.contains_key("location") {
        row.get("location").and_then(|l| l.get("range"))
    } else {
        row.get("range")
    };
    range
        .and_then(|r| r.get("start"))
        .cloned()
        .unwrap_or(Json::Null)
}

// ---- JSON の値 --------------------------------------------------------------

fn message(id: Option<u64>, method: &str, params: Option<Json>) -> Json {
    let mut out = BTreeMap::from([
        ("jsonrpc".to_owned(), "2.0".to_json()),
        ("method".to_owned(), method.to_json()),
    ]);
    if let Some(id) = id {
        out.insert("id".into(), Json::Number(id.to_string()));
    }
    if let Some(params) = params {
        out.insert("params".into(), params);
    }
    Json::Object(out)
}

fn publish(uri: &str, diagnostics: Vec<Json>) -> Json {
    Json::object([
        ("jsonrpc", "2.0".to_json()),
        ("method", "textDocument/publishDiagnostics".to_json()),
        (
            "params",
            Json::object([
                ("uri", uri.to_json()),
                ("diagnostics", Json::Array(diagnostics)),
            ]),
        ),
    ])
}

fn text_document(uri: &str) -> Json {
    Json::object([("textDocument", Json::object([("uri", uri.to_json())]))])
}

fn versioned(uri: &str, version: &Json) -> Json {
    let mut out = BTreeMap::from([("uri".to_owned(), uri.to_json())]);
    if *version != Json::Null {
        out.insert("version".into(), version.clone());
    }
    Json::Object(out)
}

fn point(line: usize, character: usize) -> Json {
    Json::object([("line", line.to_json()), ("character", character.to_json())])
}

fn object(value: &Json) -> BTreeMap<String, Json> {
    match value {
        Json::Object(map) => map.clone(),
        _ => BTreeMap::new(),
    }
}

fn array(value: Option<&Json>) -> &[Json] {
    match value {
        Some(Json::Array(items)) => items,
        _ => &[],
    }
}

fn non_null(value: Option<&Json>) -> Option<&Json> {
    value.filter(|v| **v != Json::Null)
}

fn text(value: Option<&Json>) -> Option<&str> {
    value.and_then(|v| v.string().ok())
}

/// JSON の数（負・小数・数でないものは 0。Java の `Number.intValue` と同じく小数は切り捨て）。
fn number(value: Option<&Json>) -> usize {
    match value {
        Some(Json::Number(n)) => n
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0)
            .map_or(0, |v| v as usize),
        _ => 0,
    }
}

/// 範囲の端を文書の中へ丸め、CRLF の間に落ちた端は改行の後ろへ寄せる。
fn inside(chars: &[char], cp: usize) -> usize {
    let at = cp.min(chars.len());
    if at > 0 && at < chars.len() && chars[at - 1] == '\r' && chars[at] == '\n' {
        at + 1
    } else {
        at
    }
}

/// 診断を照合する値（範囲・重さ・code・source・文・data）。key の順と数の書き方によらない。
fn identity(diagnostic: &Json) -> String {
    fn canonical(value: &Json, out: &mut String) {
        match value {
            Json::Object(map) => {
                out.push('{');
                for (key, item) in map {
                    out.push_str(key);
                    out.push(':');
                    canonical(item, out);
                }
                out.push('}');
            }
            Json::Array(items) => {
                out.push('[');
                for item in items {
                    out.push(',');
                    canonical(item, out);
                }
                out.push(']');
            }
            Json::Number(n) => match n.parse::<i64>() {
                Ok(v) => out.push_str(&v.to_string()),
                Err(_) => out.push_str(n),
            },
            other => other.write(out),
        }
    }
    let mut out = String::new();
    for key in ["range", "severity", "code", "source", "message", "data"] {
        out.push_str(key);
        out.push('=');
        canonical(diagnostic.get(key).unwrap_or(&Json::Null), &mut out);
    }
    out
}

fn uri_of(params: &Json) -> Option<&str> {
    text(params.get("textDocument").and_then(|d| d.get("uri")))
}
