#!/usr/bin/env python3
"""生成した P4 サーバに既存の pure scanner を結線する（生成器の既定は変えない）。"""
from pathlib import Path
import sys

root = Path(__file__).resolve().parent.parent
out = Path(sys.argv[1])
module = out / 'mod.rs'
text = module.read_text()
export = 'pub use parser::{parse,parse_with_options,parse_with_scanner,parse_entry_with_options};'
assert text.count(export) == 1, '生成器の公開入口が変わったため結線を見直してください'
text = text.replace(export, 'pub use parser::{parse,parse_with_scanner,parse_entry_with_options};')
# 既存 P4 ライブラリと同じ登録。scanner 本体は複製して再利用する。
source = (root / 'examples/p4-rust/src/lib.rs').read_text()
start = source.index('pub const EXTERN_CLASSES:')
end = source.index('\n];', start) + len('\n];')
text += '\nmod vscode_scanners;\n' + source[start:end] + '''
pub fn parse_with_options(text: &str, options: ParseOptions) -> ParseResult {
    let mut scanner = vscode_scanners::Registry::new(EXTERN_CLASSES)
        .expect("P4 の Extern クラスは全て移植済み");
    parser::parse_with_scanner(text, options, &mut scanner)
}
'''
module.write_text(text)
(out / 'vscode_scanners.rs').write_text(
    (root / 'scanners/rust/scanners.rs').read_text().replace('use ubnfc_generated::', 'use crate::'))
(out / 'scanners_tests.rs').write_text(
    (root / 'scanners/rust/scanners_tests.rs').read_text().replace('ubnfc_generated::', 'crate::'))
