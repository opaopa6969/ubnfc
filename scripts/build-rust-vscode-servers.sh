#!/usr/bin/env bash
# 既存 VSIX と別配布する、ホスト OS 向け生成サーバ。Node/npm は使わない。
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
target=${1:?"使い方: build-rust-vscode-servers.sh p4|ubnf|stax 出力先"}
out=${2:?"出力先を指定してください"}
case "$target" in
  p4) ir=ir/frozen/tinyexpression-p4-f86ce8a5.ir.json ;;
  ubnf) ir=ir/fixtures/unlaxer-dsl__grammar__ubnf.ubnf.ir.json ;;
  stax) ir=ir/examples/stax.ir.json ;;
  *) echo "不明な対象: $target" >&2; exit 2 ;;
esac
mkdir -p "$out"
out=$(cd "$out" && pwd)
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-stable}
emit=(--emit-lsp)
bins=(--bin lsp)
if [[ "$target" != stax ]]; then emit+=(--emit-dap); bins+=(--bin dap); fi
if [[ "$target" == stax ]]; then
  # 宣言の補完種別は Java の VSIX（examples/stax/scripts/build-lsp.sh）と同じ一覧を使う（#276）。
  while read -r context; do
    [[ -z "$context" || "$context" == \#* ]] || emit+=(--declaration-context "$context")
  done < "$repo/examples/stax/lsp/declaration-contexts.txt"
fi
cargo run --manifest-path "$repo/Cargo.toml" --bin ubnfc-rust -- \
  --ir "$repo/$ir" --out "$out" "${emit[@]}"
if [[ "$target" == p4 ]]; then python3 "$repo/scripts/prepare-p4-rust-server.py" "$out"; fi
cargo build --manifest-path "$out/Cargo.toml" --target-dir "$out/target" --release "${bins[@]}"
printf '生成実行物: %s/target/release/（Windows は .exe）\n' "$out"
