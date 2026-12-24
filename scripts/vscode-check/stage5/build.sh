#!/usr/bin/env bash
# Stage5 の生成サーバーと差し込み部品を <出力先> にコンパイルし、起動用の classpath を表示する。
# 先に scripts/build-vsix.sh --with-dap p4 を実行しておく（生成器と lsp4j 入りの jar を使う）。
set -euo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd)
out=${1:?出力先を指定してください}
mkdir -p "$out/classes"
sources=$(mktemp -d "$out/sources.XXXX")
generator="$repo/ubnfc-lsp/target/ubnfc-lsp-0.1.0.jar:$repo/ubnfc-java/target/ubnfc-java-0.1.0.jar"
ir="$repo/examples/stage5-debug/stage5.ir.json"
package=org.unlaxer.ubnfc.examples.stage5
java -cp "$generator" org.unlaxer.ubnfc.java.Main --ir "$ir" --out "$sources" --package $package.generated --no-emit-driver >&2
java -cp "$generator" org.unlaxer.ubnfc.lsp.Main --emit-lsp --emit-dap --ir "$ir" --out "$sources" \
  --package $package.lsp --parser-package $package.generated --language-id stage5 --server-name 'Stage5 (ubnfc)' >&2
demo="$repo/ubnfc-lsp/src/test/resources/stage5"
cp "$repo/examples/stage5-debug/src/SumEvaluatorBridge.java" "$demo"/Demo{SignatureHelp,DocumentFormatter,SyntaxQuickFix}.java \
  "$repo/scripts/vscode-check/stage5/java/CheckBridges.java" "$sources/"
lsp4j="$repo/examples/p4-vscode/server-dist/ubnfc-p4-lsp-server.jar"
find "$sources" -name '*.java' > "$out/files.txt"
javac --release 21 -encoding UTF-8 -nowarn -cp "$lsp4j" -d "$out/classes" @"$out/files.txt" >&2
echo "$out/classes:$lsp4j"
