#!/usr/bin/env bash
# stax の既存注釈からパーサ・LSP・TextMate 文法を生成する。
# --vsix のときだけローカルの VSIX まで組む（publish はしない）。VSIX は JDK だけで組み、Node.js・npm を使わない（#271）。
set -euo pipefail
export RUSTUP_TOOLCHAIN=stable
export PYTHONDONTWRITEBYTECODE=1
module=$(cd "$(dirname "$0")/.." && pwd)
root=$(cd "$module/../.." && pwd)
cd "$root"
example="$module/vscode"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mode=${1:-}
[[ -z "$mode" || "$mode" == --vsix ]] || { echo '使い方: build-lsp.sh [--vsix]' >&2; exit 2; }

(cd "$root" && cargo build -q --offline --target-dir "$root/target" --bin ubnfc)
mvn ${MAVEN_FLAGS--o} -q -f "$root/pom.xml" -Plsp -DskipTests package
ubnfc="$root/target/debug/ubnfc"
"$ubnfc" validate --grammar "$module/stax.ubnf" --strict
generated="$example/server/target/generated-sources/ubnfc"
# 自分の生成ディレクトリだけを置換する。
rm -rf "$generated"
mkdir -p "$generated" "$example/syntaxes" "$example/server-dist"
"$ubnfc" ir --grammar "$module/stax.ubnf" --out "$work/stax.ir.json"
# 宣言の補完種別は Rust のサーバー（scripts/build-rust-vscode-servers.sh stax）と同じ一覧を使う（#276）。
declaration_contexts=()
while read -r context; do
  [[ -z "$context" || "$context" == \#* ]] || declaration_contexts+=(--declaration-context "$context")
done < "$module/lsp/declaration-contexts.txt"
java -cp "$root/ubnfc-java/target/ubnfc-java-0.1.0.jar" org.unlaxer.ubnfc.java.Main \
  --ir "$work/stax.ir.json" --out "$generated" --package org.example.stax --no-emit-driver
python3 - "$generated" "$work/parser.json" <<'PY'
import hashlib, json, pathlib, sys
directory = pathlib.Path(sys.argv[1])
pathlib.Path(sys.argv[2]).write_text(json.dumps({str(p.relative_to(directory)):
    hashlib.sha256(p.read_bytes()).hexdigest() for p in directory.rglob('*.java')}))
PY
java -cp "$root/ubnfc-lsp/target/ubnfc-lsp-0.1.0.jar:$root/ubnfc-java/target/ubnfc-java-0.1.0.jar" \
  org.unlaxer.ubnfc.lsp.Main --emit-lsp --ir "$work/stax.ir.json" --out "$generated" \
  --package org.example.stax.lsp --parser-package org.example.stax --language-id stax \
  --server-name 'stax (ubnfc)' --server-version 0.1.0 \
  "${declaration_contexts[@]}" \
  --emit-tmlanguage "$example/syntaxes/stax.tmLanguage.json"
python3 - "$generated" "$work/parser.json" <<'PY'
import hashlib, json, pathlib, sys
directory = pathlib.Path(sys.argv[1])
for name, digest in json.loads(pathlib.Path(sys.argv[2]).read_text()).items():
    assert hashlib.sha256((directory / name).read_bytes()).hexdigest() == digest, name
PY
python3 "$module/scripts/lsp-manifest.py" "$root" "$work/stax.ir.json" "$generated" \
  > "$example/server-dist/generation.json"
mvn ${MAVEN_FLAGS--o} -q -f "$example/server/pom.xml" package
cp "$example/server/target/ubnfc-stax-lsp-server.jar" "$example/server-dist/"
if [[ "$mode" == --vsix ]]; then
  # package.json も言語の値から生成する（手書きの package.json は持たない）。
  java -cp "$root/ubnfc-lsp/target/ubnfc-lsp-0.1.0.jar:$root/ubnfc-java/target/ubnfc-java-0.1.0.jar" \
    org.unlaxer.ubnfc.lsp.Main --emit-vsix "$example/target/ubnfc-stax-0.1.0.vsix" \
    --server-jar "$example/server-dist/ubnfc-stax-lsp-server.jar" --language-id stax --file-extension .stax \
    --display-name 'stax (ubnfc)' --description 'stax の文法注釈から生成した LSP による診断・定義・補完・hover' \
    --tmlanguage "$example/syntaxes/stax.tmLanguage.json" \
    --language-configuration "$example/language-configuration.json" \
    --add "$example/README.md" --add "$example/LICENSE" --add "$example/NOTICE" \
    --add "$example/server-dist/generation.json=server/generation.json"
  python3 "$module/scripts/check-vsix.py" "$example/target/ubnfc-stax-0.1.0.vsix"
fi
echo "生成完了: $example/server-dist/ubnfc-stax-lsp-server.jar"
