// JSON 専用ライブラリ（Rust 側 = serde_json / simd-json）の判定と計測（issue #68）。
//
//   family_jsonlib check <file>...
//       1 行 1 ファイルで TSV: path<TAB>accept|reject<TAB>理由
//   family_jsonlib check-simd <file>...
//       同上を simd-json（`to_tape`）で行う
//   family_jsonlib bench <ignored|value|simd-tape|simd-borrowed|simd-owned> <file>...
//       CSV は bench_util.rs の共通形式（ubnfc Rust 側と同じ計測部を使う）
//   family_jsonlib loop <mode> <反復数> <file>
//       計時せずに回すだけ（命令数の採取用。benchmarks/c/insn_count.c）
//
// モード:
//   ignored … `serde_json::from_str::<serde::de::IgnoredAny>`。**何も作らない**（認識相当）。
//   value   … `serde_json::from_str::<serde_json::Value>`。**木（span なし）**。
//   simd-tape     … `simd_json::to_tape`。平らな tape（数値は変換、文字列は unescape 済み）。木は作らない。
//                   simd-json には「読み飛ばすだけ」の入口が無いので、これが最も軽い形。
//   simd-borrowed … `simd_json::to_borrowed_value`。**木（span なし）**。escape の無い文字列は入力を借りる。
//   simd-owned    … `simd_json::to_owned_value`。**木（span なし）**。文字列も所有する。
//   simd-json は入力の buffer を書き換えるので、毎回、使い回しの buffer へ入力を写してから渡す。
//   この写し（memcpy 1 回）は計時と命令数に含む。SIMD の選択は既定の実行時判定のまま。
//
// 判定の作法:
//   - 入力は byte 列を**厳密な** UTF-8 として復号する（ubnfc Rust 側の driver と同じ）。
//     復号できないものは `not-utf8` として拒否する。
//   - `from_str` は末尾に空白以外が残っていれば `trailing characters` で落ちる（＝
//     「1 つの JSON 値を読み切る」判定になっていて、他の実装と揃う）。
//   - serde_json の既定は寛容 feature を持たない（`arbitrary_precision` 等の Cargo feature は
//     使っていない）ので、Jackson / Gson のような「既定 / 厳格 / 寛容」の 3 本立ては無い。
//
// 版と sha256 は benchmarks/jsonlib/Cargo.{toml,lock} で固定する。
include!("bench_util.rs");

#[global_allocator]
static ALLOC: Counting = Counting;

fn read(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read-error:{e}"))?;
    String::from_utf8(bytes).map_err(|_| "not-utf8".to_owned())
}

type Parse = fn(&str) -> Result<(), String>;

thread_local! {
    static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// simd-json 用に、入力を使い回しの buffer へ写して渡す。
fn with_copy<R>(text: &str, f: impl FnOnce(&mut [u8]) -> R) -> R {
    SCRATCH.with_borrow_mut(|buffer| {
        buffer.clear();
        buffer.extend_from_slice(text.as_bytes());
        f(buffer)
    })
}

fn parse_simd_tape(text: &str) -> Result<(), String> {
    with_copy(text, |b| {
        simd_json::to_tape(b)
            .map(|t| drop(std::hint::black_box(t)))
            .map_err(|e| e.to_string())
    })
}

fn parse_simd_borrowed(text: &str) -> Result<(), String> {
    with_copy(text, |b| {
        simd_json::to_borrowed_value(b)
            .map(|v| drop(std::hint::black_box(v)))
            .map_err(|e| e.to_string())
    })
}

fn parse_simd_owned(text: &str) -> Result<(), String> {
    with_copy(text, |b| {
        simd_json::to_owned_value(b)
            .map(|v| drop(std::hint::black_box(v)))
            .map_err(|e| e.to_string())
    })
}

/// mode → (実装名, CSV の mode 列, 関数)。
fn mode_of(mode: &str) -> (&'static str, &'static str, Parse) {
    match mode {
        "ignored" => ("serde_json", "IgnoredAny(何も作らない)", parse_ignored),
        "value" => (
            "serde_json",
            "serde_json::Value(木・span なし)",
            parse_value,
        ),
        "simd-tape" => ("simd-json", "tape(平らな列・span なし)", parse_simd_tape),
        "simd-borrowed" => (
            "simd-json",
            "BorrowedValue(木・span なし)",
            parse_simd_borrowed,
        ),
        "simd-owned" => ("simd-json", "OwnedValue(木・span なし)", parse_simd_owned),
        other => {
            eprintln!("unknown mode: {other}");
            std::process::exit(2);
        }
    }
}

fn parse_ignored(text: &str) -> Result<(), String> {
    serde_json::from_str::<serde::de::IgnoredAny>(text)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn parse_value(text: &str) -> Result<(), String> {
    serde_json::from_str::<serde_json::Value>(text)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: family_jsonlib check <file>... | family_jsonlib bench <mode> <file>... | family_jsonlib loop <mode> <n> <file>");
        std::process::exit(2);
    }
    if args[0] == "check" || args[0] == "check-simd" {
        let judge: Parse = if args[0] == "check" {
            parse_ignored
        } else {
            parse_simd_tape
        };
        let mut out = String::new();
        for path in &args[1..] {
            let (verdict, reason) = match read(path) {
                Err(reason) => ("reject", reason),
                Ok(text) => match judge(&text) {
                    Ok(()) => ("accept", String::new()),
                    Err(e) => ("reject", e.replace(['\n', '\t'], " ")),
                },
            };
            out.push_str(&format!("{path}\t{verdict}\t{reason}\n"));
        }
        print!("{out}");
        return;
    }
    if args[0] == "loop" && args.len() == 4 {
        let (_, _, parse) = mode_of(&args[1]);
        let n: usize = args[2].parse().expect("反復数");
        let text = read(&args[3]).unwrap_or_else(|e| panic!("{e}"));
        for _ in 0..n {
            parse(std::hint::black_box(text.as_str())).expect("受理できない");
        }
        return;
    }
    if args[0] != "bench" || args.len() < 3 {
        eprintln!("bad arguments");
        std::process::exit(2);
    }
    let (name_of_impl, mode, parse) = mode_of(&args[1]);
    header();
    for path in &args[2..] {
        let text = read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let bytes = text.len();
        parse(&text).unwrap_or_else(|e| panic!("{path} を受理できない: {e}"));
        let name = std::path::Path::new(path)
            .file_name()
            .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
        row("jsonlib", name_of_impl, &name, bytes, mode, || {
            let r = parse(std::hint::black_box(text.as_str()));
            std::hint::black_box(r).ok();
        });
    }
}
