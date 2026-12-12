#!/usr/bin/env python3
"""Classic との差の表（fixtures/classic/differences.json）の項目が根拠を指すことを確かめる（#241）。

標準ライブラリだけを使う。既定の検査は通信しない。

- `status` は `intentional`・`unresolved`・`unsupported` のどれか。`reason` は空でない。
- `unresolved` / `unsupported` の `reason` は、この repository の issue 番号（`#N`）を 1 つ以上持つ。
- `intentional` の `reason` は D 番号（`D-NNN`）を 1 つ以上持ち、その番号は
  docs/design/03-design-v1.md の D 表の行にある。

`--check-open-issues` を付けると、`unresolved` / `unsupported` の `reason` が指す issue が
すべて open の issue（PR でない）であることを GitHub の REST API で確かめる。token は環境変数
`GITHUB_TOKEN`（issues:read だけで足りる）、repository は `GITHUB_REPOSITORY`（既定は
opaopa6969/ubnfc）。`owner/repo#N` の形は別の repository の issue なので、照合の対象にしない。
"""

import argparse
import json
import os
from pathlib import Path
import re
import sys
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
LEDGER = "fixtures/classic/differences.json"
DESIGN = "docs/design/03-design-v1.md"
DEFAULT_REPOSITORY = "opaopa6969/ubnfc"
API_URL = "https://api.github.com"
STATUSES = ("intentional", "unresolved", "unsupported")
OPEN_STATUSES = ("unresolved", "unsupported")
# `owner/repo#N` や `abc#N` は別の repository・別の記法なので、この repository の issue とみなさない。
ISSUE = re.compile(r"(?<![\w/])#(\d+)\b")
DECISION = re.compile(r"\bD-(\d{3,})\b")
DECISION_ROW = re.compile(r"^\| D-(\d{3,})\b", re.M)


def defined_decisions(text):
    """D 表の行（`| D-NNN …`）が定める D 番号の集合。"""
    return {int(number) for number in DECISION_ROW.findall(text)}


def check_ledger(data, decisions):
    """表の誤りの一覧と、open であるべき issue 番号 → 項目 ID の対応を返す。通信しない。"""
    errors, referenced = [], {}
    if not isinstance(data, dict):
        return [f"{LEDGER} の最上位がオブジェクトでない"], referenced
    for group in sorted(data):
        rows = data[group]
        if not isinstance(rows, dict):
            errors.append(f"{group}: 項目の表がオブジェクトでない")
            continue
        for case in sorted(rows):
            row, where = rows[case], f"{group}/{case}"
            if not isinstance(row, dict):
                errors.append(f"{where}: 項目がオブジェクトでない")
                continue
            status, reason = row.get("status"), row.get("reason")
            if status not in STATUSES:
                errors.append(f"{where}: status {status!r} は {'・'.join(STATUSES)} のどれでもない")
                continue
            if not isinstance(reason, str) or not reason.strip():
                errors.append(f"{where}: reason がない")
                continue
            if status in OPEN_STATUSES:
                numbers = sorted({int(number) for number in ISSUE.findall(reason)})
                if not numbers:
                    errors.append(f"{where}: {status} の reason に issue 番号（#N）がない: {reason}")
                for number in numbers:
                    referenced.setdefault(number, []).append(where)
            else:
                numbers = sorted({int(number) for number in DECISION.findall(reason)})
                if not numbers:
                    errors.append(f"{where}: intentional の reason に D 番号（D-NNN）がない: {reason}")
                for number in numbers:
                    if number not in decisions:
                        errors.append(f"{where}: D-{number:03d} は {DESIGN} の D 表にない")
    return errors, referenced


def fetch_issue(repository, number, token, opener=urllib.request.urlopen):
    """issue 1 件を読む。無ければ None。PR も issues API で読めるので、呼び出し側で除く。"""
    request = urllib.request.Request(f"{API_URL}/repos/{repository}/issues/{number}", headers={
        "Accept": "application/vnd.github+json",
        "Authorization": f"Bearer {token}",
        "X-GitHub-Api-Version": "2022-11-28",
        "User-Agent": "ubnfc-differences-ledger-check",
    })
    try:
        with opener(request, timeout=30) as response:
            issue = json.loads(response.read().decode("utf-8"))
    except urllib.error.HTTPError as error:
        if error.code in (404, 410):
            return None
        raise
    if not isinstance(issue, dict) or "state" not in issue:
        raise ValueError(f"issues API の応答に state がない: #{number}")
    return issue


def check_open_issues(referenced, fetch):
    """`fetch(number)` で読んだ issue が open でない・PR・存在しないなら誤りとして返す。"""
    errors = []
    for number in sorted(referenced):
        cases = "、".join(referenced[number])
        issue = fetch(number)
        if issue is None:
            errors.append(f"#{number} が存在しない（{cases}）")
        elif issue.get("pull_request"):
            errors.append(f"#{number} は issue でなく PR（{cases}）")
        elif issue["state"] != "open":
            errors.append(f"#{number} は閉じている（{cases}）。差を解消したなら項目を消し、"
                          "残すなら open の issue を指す")
    return errors


def main(argv=None, root=ROOT, environ=os.environ, opener=urllib.request.urlopen):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check-open-issues", action="store_true",
                        help="未解決・未対応の項目が指す issue が open であることを GitHub で確かめる")
    args = parser.parse_args(argv)
    data = json.loads((root / LEDGER).read_text(encoding="utf-8"))
    decisions = defined_decisions((root / DESIGN).read_text(encoding="utf-8"))
    errors, referenced = check_ledger(data, decisions)
    if not errors and args.check_open_issues:
        token = environ.get("GITHUB_TOKEN")
        if not token:
            errors.append("--check-open-issues には環境変数 GITHUB_TOKEN が要る")
        else:
            repository = environ.get("GITHUB_REPOSITORY") or DEFAULT_REPOSITORY
            errors = check_open_issues(
                referenced, lambda number: fetch_issue(repository, number, token, opener))
    if errors:
        print(f"{LEDGER} の検査に失敗した（{len(errors)} 件）:", file=sys.stderr)
        for error in errors:
            print(f"  {error}", file=sys.stderr)
        return 1
    rows = sum(len(rows) for rows in data.values())
    checked = "、指す issue はすべて open" if args.check_open_issues else ""
    print(f"{LEDGER}: {rows} 項目の根拠を確かめた（未解決・未対応が指す issue {len(referenced)} 件{checked}）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
