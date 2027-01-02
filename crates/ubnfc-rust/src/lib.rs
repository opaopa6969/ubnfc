//! Grammar IR v1 から、外部 runtime に依存しない Rust モジュールを生成する。
mod ast;
mod dap;
mod demand;
mod diagnostics;
mod direct;
mod driver;
mod editor;
mod emit;
mod evaluator;
mod expressions;
mod factor;
mod lexical;
mod ll1;
mod mapped;
mod mapping;
mod metadata;
mod predict;
mod scan;
mod tokens;
mod tree;
mod validate;

use std::{collections::BTreeMap, fmt, path::Path};
use ubnfc_front::ir::GrammarIr;

#[derive(Clone, Debug)]
pub struct EmitOptions {
    /// rustfmt は呼ばず、決定的なソースを返す。呼び出し側が必要に応じて整形する。
    pub documentation: Option<String>,
    /// JSON Lines driver を生成する（既定 true）。
    pub emit_driver: bool,
    /// stdio LSP を生成する（既定 false）。
    pub emit_lsp: bool,
    /// stdio DAP を生成する（既定 false）。LSP の生成も有効にする。
    pub emit_dap: bool,
    /// エディタ関数と wasm C ABI を生成する（既定 false）。
    pub emit_editor: bool,
    /// エディタ用の CST（文末の補完つき）を生成する（既定 false）。driver を生成するときは必ず付く。
    pub emit_editor_cst: bool,
    /// 複数の文法が共有する共通部分（`rt`）のモジュールの path（#270。例 `crate::ubnfc_support`）。
    /// 付けると、文法の出力は `rt` を持たず、`mod.rs` がこの path の `rt` を使い、版の印をコンパイル時に照合する。
    /// 出力はモジュールとして取り込む前提になるので、crate として使うための `Cargo.toml` と `src/bin/*` は出さない。
    /// 共通部分そのものは [`support`] / [`write_support`] で出す。既定は無し（従来どおり文法ごとに `rt` を出す）。
    pub support_module: Option<String>,
    /// 宣言規則の補完の種別（#276。Java の `--declaration-context` と同じ `Rule=context[,context]` を並べる）。
    /// 規則は scope の `declare` を持つ規則、context は catalog の context。LSP だけの対応で、parser・IR・AST の
    /// 契約は変えない。指定すると、LSP の補完はカーソルの位置で試した catalog の context に合う宣言だけを出し、
    /// `field` を含む宣言規則の同名の宣言は定義の候補として残る。空（既定）なら生成物は指定のない従来のまま。
    pub declaration_contexts: Vec<String>,
}

impl Default for EmitOptions {
    fn default() -> Self {
        Self {
            documentation: None,
            emit_driver: true,
            emit_lsp: false,
            emit_dap: false,
            emit_editor: false,
            emit_editor_cst: false,
            support_module: None,
            declaration_contexts: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedCrate {
    /// out をモジュールディレクトリとして利用する。crate root にも mod.rs を指定できる。
    pub files: BTreeMap<String, String>,
}
impl GeneratedCrate {
    pub fn write_to(&self, directory: impl AsRef<Path>) -> std::io::Result<()> {
        for (name, source) in &self.files {
            let path = directory.as_ref().join(name);
            std::fs::create_dir_all(path.parent().expect("generated relative path"))?;
            std::fs::write(path, source)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmitError {
    InvalidIr(String),
    Unsupported {
        feature: String,
        detail: String,
    },
    ResourceLimit {
        resource: &'static str,
        limit: usize,
    },
    /// 生成の指定（[`EmitOptions`]）が正しくない。
    InvalidOption(String),
}
impl fmt::Display for EmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIr(message) => write!(f, "invalid Grammar IR: {message}"),
            Self::Unsupported { feature, detail } => {
                write!(f, "unsupported IR feature {feature}: {detail}")
            }
            Self::ResourceLimit { resource, limit } => {
                write!(f, "generation resource limit: {resource} ({limit})")
            }
            Self::InvalidOption(message) => write!(f, "invalid option: {message}"),
        }
    }
}
impl std::error::Error for EmitError {}

/// #270: 複数の文法が共有する共通部分（`mod.rs` と `rt/*.rs`）。文法によらず、同じ ubnfc なら同じ bytes。
/// `mod.rs` は版の印 `UBNFC_SUPPORT_FINGERPRINT` を持ち、[`EmitOptions::support_module`] で生成した文法がコンパイル時に照合する。
pub fn support() -> GeneratedCrate {
    emit::support()
}

/// 共通部分の版の印（[`support`] の `mod.rs` の `UBNFC_SUPPORT_FINGERPRINT` と同じ値）。
pub fn support_fingerprint() -> String {
    emit::support_fingerprint()
}

/// #270: 共通部分を `directory` に書く。既にあるファイルが違う bytes なら、別の版の ubnfc の共通部分なので、
/// 何も書かずに `InvalidData` の誤りを返す（黙って混ぜない）。同じ bytes のファイルは書き直さない。
pub fn write_support(directory: impl AsRef<Path>) -> std::io::Result<()> {
    let directory = directory.as_ref();
    let support = support();
    let mut differing = Vec::new();
    for (name, source) in &support.files {
        let path = directory.join(name);
        if path.is_file() && std::fs::read_to_string(&path).ok().as_deref() != Some(source.as_str())
        {
            differing.push(name.clone());
        }
    }
    if let Some(first) = differing.first() {
        let existing = std::fs::read_to_string(directory.join("mod.rs"))
            .ok()
            .and_then(|text| {
                let needle = "UBNFC_SUPPORT_FINGERPRINT: &str = \"";
                let start = text.find(needle)? + needle.len();
                text[start..].split('"').next().map(str::to_owned)
            })
            .unwrap_or_else(|| "印なし（#270 より前の ubnfc か、手で書き換えたもの）".to_owned());
        let more = if differing.len() > 1 {
            format!(" ほか {} 個", differing.len() - 1)
        } else {
            String::new()
        };
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "共通部分 {} が、別の版の ubnfc で生成されたものと混ざります（既にある版の印: {existing}、この ubnfc の版の印: {}、違うファイル: {first}{more}）。共通部分の出力先を消してから、同じ版の ubnfc で全部の文法を生成し直してください。何も書いていません。",
                directory.display(),
                support_fingerprint()
            ),
        ));
    }
    for (name, source) in &support.files {
        let path = directory.join(name);
        if path.is_file() && std::fs::read_to_string(&path).ok().as_deref() == Some(source.as_str())
        {
            continue;
        }
        std::fs::create_dir_all(path.parent().expect("generated relative path"))?;
        std::fs::write(path, source)?;
    }
    Ok(())
}

pub fn emit(ir: &GrammarIr, options: &EmitOptions) -> Result<GeneratedCrate, EmitError> {
    validate::budget(ir)?;
    validate::validate(ir)?;
    emit::generate(ir, options)
}

mod token_stream;
