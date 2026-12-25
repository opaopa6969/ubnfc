#!/usr/bin/env bash
# 実機の VS Code を専用のディレクトリで起動し、台本を 1 本動かす（#48 / #28）。
#
# 使い方: run.sh <VS Code の展開先> <作業ディレクトリ> <出力先> <台本> <tag> [settings.json へ足す JSON] [reload]
#   作業ディレクトリの下に user.XXXX / ext / home / work.XXXX を作る。VSIX は先に ext へ入れておく。
#   reload を付けると extensionTestsPath を使わず、起動時に reload.js の台本を動かす
#   （テスト用の拡張ホストは Reload Window で終わってしまうため）。
# HOME も差し替えるので、普段の ~/.vscode と設定には触らない。
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
code=${1:?} base=${2:?} out=${3:?} scenario=${4:?} tag=${5:?} settings=${6:-"{}"} mode=${7:-test}
mkdir -p "$base"/{ext,home,run} "$out"
user=$(mktemp -d "$base/user.XXXX"); mkdir "$user/User"
chmod 700 "$base/run"
work=$(mktemp -d "$base/work.XXXX")
python3 -I - "$user/User/settings.json" "$settings" <<'PY'
import json, sys
base = {
    "telemetry.telemetryLevel": "off", "update.mode": "none", "extensions.autoUpdate": False,
    "extensions.autoCheckUpdates": False, "workbench.startupEditor": "none", "chat.disableAIFeatures": True,
    "workbench.enableExperiments": False, "security.workspace.trust.enabled": False, "window.restoreWindows": "none",
    "workbench.secondarySideBar.defaultVisibility": "hidden", "editor.minimap.enabled": False,
    "editor.fontSize": 15, "workbench.colorTheme": "Default Light Modern", "files.autoSave": "off", "window.dialogStyle": "custom",
    "debug.internalConsoleOptions": "openOnSessionStart", "git.enabled": False,
}
base.update(json.loads(sys.argv[2]))
json.dump(base, open(sys.argv[1], "w"), ensure_ascii=False, indent=1)
PY
port=$(python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
export HOME="$base/home" XDG_RUNTIME_DIR="$base/run" DISPLAY=${DISPLAY:-:0} DONT_PROMPT_WSL_INSTALL=1
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS ELECTRON_RUN_AS_NODE XDG_CONFIG_HOME
export UBNFC_CHECK_OUT="$out" UBNFC_CHECK_WORK="$work" UBNFC_CHECK_USER="$user" UBNFC_CHECK_PORT=$port
export UBNFC_CHECK_RUST=${UBNFC_CHECK_RUST:-}
export UBNFC_CHECK_SCENARIO=$scenario UBNFC_CHECK_TAG=$tag UBNFC_CHECK_MODE=$mode
export UBNFC_CHECK_REPO=${UBNFC_CHECK_REPO:-$(cd "$here/../.." && pwd)}
: > "$out/$tag.log"
tests=()
[[ $mode == test ]] && tests=(--extensionTestsPath="$here/tester/index.js")
development=(--extensionDevelopmentPath="$here/tester")
# 表示言語（#297）。ja には日本語の language pack が拡張の置き場に要る。VS Code は language pack の一覧
# （user-data の languagepacks.json）を起動の後に書くので、毎回新しい user-data では 1 回目の起動に間に合わない。
# 一度起動して書かれた languagepacks.json を UBNFC_CHECK_LANGUAGE_PACKS に渡すと、起動の前に写す。
[[ -n ${UBNFC_CHECK_LOCALE:-} ]] && development+=(--locale "$UBNFC_CHECK_LOCALE")
[[ -n ${UBNFC_CHECK_LANGUAGE_PACKS:-} ]] && cp "$UBNFC_CHECK_LANGUAGE_PACKS" "$user/languagepacks.json"
[[ -n ${UBNFC_CHECK_STAGE5:-} ]] && development+=(--extensionDevelopmentPath="$here/stage5")
timeout "${UBNFC_CHECK_TIMEOUT:-600}" "$code/code" --user-data-dir "$user" --extensions-dir "${UBNFC_CHECK_EXT:-$base/ext}" \
  --password-store=basic --remote-debugging-port="$port" --disable-gpu --disable-updates --skip-welcome \
  --skip-release-notes --disable-workspace-trust --no-cached-data --window-size=1280,860 \
  "${development[@]}" "${tests[@]}" "$work" < /dev/null > "$out/$tag.stdout" 2>&1 || echo "VS Code の終了コード: $?"
cat "$out/$tag.log"
