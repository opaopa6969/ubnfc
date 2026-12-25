use std::{env, path::PathBuf, process::ExitCode};
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1).peekable();
    let (mut ir, mut out) = (None, None);
    let mut emit_driver = true;
    let mut emit_lsp = false;
    let mut emit_dap = false;
    let mut emit_editor = false;
    let mut emit_editor_cst = false;
    let mut driver_seen = false;
    let (mut support_module, mut support_out) = (None, None);
    let mut declaration_contexts = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--ir" if ir.is_none() => ir = args.next().map(PathBuf::from),
            "--out" if out.is_none() => out = args.next().map(PathBuf::from),
            "--support-module" if support_module.is_none() => {
                support_module = Some(
                    args.next()
                        .ok_or("--support-module requires a Rust module path")?,
                )
            }
            "--support-out" if support_out.is_none() => {
                support_out = Some(
                    args.next()
                        .map(PathBuf::from)
                        .ok_or("--support-out requires a directory")?,
                )
            }
            "--emit-driver" | "--no-emit-driver" if !driver_seen => {
                driver_seen = true;
                emit_driver = arg == "--emit-driver";
                if emit_driver && args.peek().is_some_and(|s| !s.starts_with("--")) {
                    emit_driver = match args.next().as_deref() {
                        Some("true") => true,
                        Some("false") => false,
                        _ => return Err("--emit-driver requires true or false".into()),
                    };
                }
            }
            "--emit-editor" if !emit_editor => emit_editor = true,
            "--emit-editor-cst" if !emit_editor_cst => emit_editor_cst = true,
            "--emit-dap" if !emit_dap => emit_dap = true,
            "--emit-lsp" if !emit_lsp => emit_lsp = true,
            "--declaration-context" => declaration_contexts.push(
                args.next()
                    .ok_or("--declaration-context requires Rule=context[,context]")?,
            ),
            "--help" | "-h" => {
                println!("ubnfc-rust --ir grammar.ir.json --out DIR [--emit-driver [true|false]] [--no-emit-driver] [--emit-lsp] [--emit-dap] [--emit-editor] [--emit-editor-cst] [--declaration-context Rule=context[,context]]... [--support-module PATH [--support-out DIR]]\n  --declaration-context Rule=context[,context]  宣言の補完種別（--emit-lsp と一緒に。反復指定可。catalog の context を使う。Java の同名の引数と同じ）\n  --support-module PATH  共通部分（rt）を共有するモジュールの path（#270。例 crate::ubnfc_support）。出力はモジュールとして取り込む形になり、Cargo.toml と bin は出さない\n  --support-out DIR      共通部分そのもの（mod.rs と rt/）を書く場所。別の版の共通部分が既にあれば、何も書かずに止まる");
                return Ok(());
            }
            _ => return Err(format!("unknown or duplicate argument: {arg}").into()),
        }
    }
    if support_out.is_some() && support_module.is_none() {
        return Err("--support-out requires --support-module".into());
    }
    let ir = ir.ok_or("--ir is required")?;
    let out = out.ok_or("--out is required")?;
    let grammar = ubnfc_front::ir::from_json(&std::fs::read_to_string(ir)?)?;
    let generated = ubnfc_rust::emit(
        &grammar,
        &ubnfc_rust::EmitOptions {
            emit_driver,
            emit_lsp,
            emit_dap,
            emit_editor,
            emit_editor_cst,
            support_module,
            declaration_contexts,
            ..Default::default()
        },
    )?;
    if let Some(directory) = support_out {
        // 共通部分が別の版と混ざるなら、文法の出力も書かずに止まる。
        ubnfc_rust::write_support(directory)?;
    }
    generated.write_to(out)?;
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
