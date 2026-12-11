#!/usr/bin/env python3
"""固定 Classic の生成 parser と意味規則 engine を実行し、model-cases.json の expected を採り直す。

使い方: semantic-model-oracle.py <固定 pin の unlaxer-parser の checkout>
BANTO_WORK（一時ファイルの置き場）と CARGO_TARGET_DIR を指定して実行する。
"""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parent.parent
corpus = root / 'fixtures/classic/semantic-rules'
classic = Path(sys.argv[1]).resolve()
revision = subprocess.check_output(['git', '-C', str(classic), 'rev-parse', 'HEAD'], text=True).strip()
assert revision == 'd3ea73e8cfa440df8bdbb70abb29e06259435ba2', revision
assert not subprocess.check_output(['git', '-C', str(classic), 'status', '--porcelain', '--untracked-files=no'], text=True)
target = Path(os.environ['CARGO_TARGET_DIR'])
env = {**os.environ, 'RUSTUP_TOOLCHAIN': 'stable'}
subprocess.run(['cargo', 'build', '--quiet', '--locked', '--manifest-path', str(classic / 'rust/Cargo.toml'),
                '-p', 'unlaxer-generator', '--target-dir', str(target)], check=True, env=env)
groups = json.loads((corpus / 'model-cases.json').read_text())
with tempfile.TemporaryDirectory(prefix='semantic-model-oracle-', dir=os.environ['BANTO_WORK']) as temp:
    folder = Path(temp)
    (folder / 'src').mkdir()
    modules, arms = [], []
    for index, group in enumerate(groups):
        grammar = folder / f'grammar{index}.ubnf'
        grammar.write_text(group.get('grammar') or (corpus / group['grammarFile']).read_text())
        subprocess.run([str(target / 'debug/unlaxer'), 'generate', '--grammar', str(grammar),
                        '--output', str(folder / f'src/g{index}')], check=True, stdout=subprocess.DEVNULL)
        modules.append(f'mod g{index};')
        arms.append(f'{json.dumps(group["name"])} => g{index}::parser::parse_editor_cst(source, fragments, options),')
    loader = classic / 'rust/unlaxer-generator/src/semantic_rules.rs'
    (folder / 'src/main.rs').write_text(
        '#![allow(dead_code)]\n#[path=' + json.dumps(str(loader)) + '] mod loader;\n' + '\n'.join(modules) + '\n'
        + (corpus / 'model-oracle.rs').read_text()
        + 'fn parse(name: &str, source: &str, fragments: &[&str], options: editor_cst::Options)'
        + ' -> Result<editor_cst::EditorCst, &\'static str> {\n match name {\n' + '\n'.join(arms)
        + '\n _ => panic!("{name}"),\n }\n}\n')
    deps = '\n'.join(name + '={path=' + json.dumps(str(classic / 'rust' / name)) + '}' for name in ['unlaxer-ubnf', 'unlaxer-runtime'])
    (folder / 'Cargo.toml').write_text(
        '[package]\nname="semantic-model-oracle"\nversion="0.0.0"\nedition="2021"\n[workspace]\n[dependencies]\n'
        + deps + '\nserde="1"\nserde_json={version="1",features=["preserve_order"]}\n')
    output = subprocess.run(['cargo', 'run', '--quiet', '--offline', '--manifest-path', str(folder / 'Cargo.toml'),
                             '--target-dir', str(target), '--', str(corpus)], check=True, env=env, stdout=subprocess.PIPE, text=True).stdout


def compact(groups):
    """1 行 1 case で書く（差分を読みやすくするため）。"""
    lines = ['[']
    for i, group in enumerate(groups):
        cases = group.pop('cases')
        head = json.dumps(group, ensure_ascii=False)
        lines.append(head[:-1] + ', "cases": [')
        lines.append(',\n'.join(json.dumps(case, ensure_ascii=False) for case in cases))
        lines.append(']}' + (',' if i + 1 < len(groups) else ''))
    return '\n'.join(lines + [']']) + '\n'


(corpus / 'model-cases.json').write_text(compact(json.loads(output)))
