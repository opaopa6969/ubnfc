#!/usr/bin/env python3
"""固定 Classic の loader から正常 program の差分テスト用期待値を採取する。"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import sys

root = Path(__file__).resolve().parent.parent
classic = Path(sys.argv[1]).resolve()
revision = subprocess.check_output(['git', '-C', str(classic), 'rev-parse', 'HEAD'], text=True).strip()
assert revision == 'd3ea73e8cfa440df8bdbb70abb29e06259435ba2', revision
assert not subprocess.check_output(['git', '-C', str(classic), 'status', '--porcelain', '--untracked-files=no'], text=True)
work = Path(os.environ['BANTO_WORK'])
target = os.environ['CARGO_TARGET_DIR']
with tempfile.TemporaryDirectory(prefix='semantic-oracle-', dir=work) as temp:
    folder = Path(temp)
    (folder/'src').mkdir()
    deps = '\n'.join(name+'={path='+json.dumps(str(classic/'rust'/name))+'}' for name in ['unlaxer-ubnf','unlaxer-runtime'])
    (folder/'Cargo.toml').write_text('[package]\nname="semantic-inventory-oracle"\nversion="0.0.0"\nedition="2021"\n[workspace]\n[dependencies]\n'+deps+'\nserde="1"\nserde_json="1"\n')
    loader = classic/'rust/unlaxer-generator/src/semantic_rules.rs'
    (folder/'src/main.rs').write_text('#[path='+json.dumps(str(loader))+'] mod loader;\n'+(root/'fixtures/classic/semantic-rules/oracle.rs').read_text())
    subprocess.run(['cargo','run','--quiet','--manifest-path',str(folder/'Cargo.toml'),'--target-dir',target,'--',str(root/'fixtures/classic/semantic-rules'),*sys.argv[2:]],check=True,env={**os.environ,'RUSTUP_TOOLCHAIN':'stable'})
