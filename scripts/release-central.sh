#!/usr/bin/env bash
# ubnfc-java と ubnfc-lsp を Maven Central に公開する。
#
# 使い方:
#   scripts/release-central.sh                                  確認だけ（何も送らない）
#   scripts/release-central.sh --execute --confirm ubnfc/<版>    公開する（取り消せない）
#
# 認証情報と署名の設定は ~/.m2/settings-central.xml から読む（MAVEN_SETTINGS で変えられる）。
# ~/.m2/settings.xml は self-hosted runner の setup-java が書き換えるので使わない。
set -euo pipefail

execute=false
confirmation=
while (($# > 0)); do
  case "$1" in
    --execute) execute=true ;;
    --confirm) shift; confirmation=${1:-} ;;
    -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "不明な引数: $1" >&2; exit 2 ;;
  esac
  shift
done
cd "$(git rev-parse --show-toplevel)"

refuse() { echo "公開しません: $1" >&2; exit 2; }

mapfile -t versions < <(python3 - <<'PY'
import xml.etree.ElementTree as ET
ns = {'m': 'http://maven.apache.org/POM/4.0.0'}
for module in ('ubnfc-java', 'ubnfc-lsp'):
    root = ET.parse(f'{module}/pom.xml').getroot()
    print(root.findtext('m:version', namespaces=ns))
    for dependency in root.findall('m:dependencies/m:dependency', ns):
        if dependency.findtext('m:groupId', namespaces=ns) == 'org.unlaxer':
            print(dependency.findtext('m:version', namespaces=ns))
PY
)
version=${versions[0]}
for other in "${versions[@]}"; do
  [[ "$other" == "$version" ]] || refuse "pom の版が揃っていません: ${versions[*]}"
done
[[ "$version" != *SNAPSHOT* ]] || refuse "SNAPSHOT は公開できません: $version"

published=false
for module in ubnfc-java ubnfc-lsp; do
  url="https://repo1.maven.org/maven2/org/unlaxer/$module/$version/$module-$version.pom"
  status=$(curl -sS -o /dev/null -w '%{http_code}' "$url")
  case "$status" in
    404) echo "$module $version: 未公開" ;;
    200) echo "$module $version: 公開済み"; published=true ;;
    *) refuse "Central の状態を確かめられません（HTTP $status）: $url" ;;
  esac
done

if ! $execute; then
  echo "確認だけ行いました。何も送っていません。公開するときの確認の文字列: ubnfc/$version"
  exit 0
fi

$published && refuse "$version は公開済みです"
[[ "$confirmation" == "ubnfc/$version" ]] || refuse "--confirm ubnfc/$version を付けてください"
[[ -z $(git status --porcelain) ]] || refuse "作業ツリーに変更があります"
[[ $(git symbolic-ref --quiet --short HEAD || true) == master ]] || refuse "master で実行してください"
git fetch --quiet origin master
[[ $(git rev-parse HEAD) == $(git rev-parse origin/master) ]] || refuse "origin/master と違います"
settings=${MAVEN_SETTINGS:-$HOME/.m2/settings-central.xml}
[[ -f "$settings" ]] || refuse "設定ファイルがありません: $settings"

# 公開の前に流す試験は、scripts/external-pins.env に固定した fixture を読む（docs/ci-external-fixtures.md）。
fixtures=$(mktemp -d)
trap 'rm -rf -- "$fixtures"' EXIT
pinned=$(scripts/fetch-external-fixtures.sh "$fixtures")
while IFS='=' read -r key value; do
  export "$key=$value"
done <<<"$pinned"

echo "org.unlaxer:ubnfc-java と org.unlaxer:ubnfc-lsp の $version を公開します"
mvn -s "$settings" -B -Plsp,release -pl ubnfc-java,ubnfc-lsp clean deploy -DskipPublishing=false
