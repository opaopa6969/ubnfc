"""scripts/check-differences-ledger.py のテスト（#241）。標準ライブラリのみ・通信しない。

python3 -m unittest discover -s scripts -p 'test_*.py'
"""

import contextlib
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
import urllib.error

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("check_differences_ledger", HERE / "check-differences-ledger.py")
ledger = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ledger)

DESIGN = "| D-011 公開 expected |\n| D-074 数値 |\n本文の D-999 は表の行でない\n"


class FakeResponse(io.BytesIO):
    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False


def opener_for(issues, seen=None):
    """番号 → issue の JSON（None は 404）を返す偽の urlopen。"""
    def opener(request, timeout):
        number = int(request.full_url.rsplit("/", 1)[1])
        if seen is not None:
            seen.append((request.full_url, request.get_header("Authorization")))
        if issues.get(number) is None:
            raise urllib.error.HTTPError(request.full_url, 404, "Not Found", {}, None)
        return FakeResponse(json.dumps(issues[number]).encode("utf-8"))
    return opener


def row(status, reason):
    return {"status": status, "reason": reason, "observed": {"x": 1}}


class Run:
    """一時の root に表と D 表を置いて main を走らせる。"""

    def __init__(self, data, design=DESIGN):
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        (self.root / "fixtures/classic").mkdir(parents=True)
        (self.root / "docs/design").mkdir(parents=True)
        (self.root / ledger.LEDGER).write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
        (self.root / ledger.DESIGN).write_text(design, encoding="utf-8")

    def __call__(self, argv=(), environ=None, opener=None):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err), self.directory:
            code = ledger.main(list(argv), root=self.root, environ=environ or {},
                               opener=opener or opener_for({}))
        return code, out.getvalue() + err.getvalue()


class LedgerTest(unittest.TestCase):
    def test_current_ledger_passes_offline(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(ledger.main([]), 0)
        self.assertIn("項目の根拠を確かめた", out.getvalue())

    def test_current_ledger_open_issue_check_uses_only_referenced_issues(self):
        data = json.loads((ledger.ROOT / ledger.LEDGER).read_text(encoding="utf-8"))
        decisions = ledger.defined_decisions((ledger.ROOT / ledger.DESIGN).read_text(encoding="utf-8"))
        errors, referenced = ledger.check_ledger(data, decisions)
        self.assertEqual(errors, [])
        # 指す issue がすべて open という偽の応答で通る（実際の照合は CI の通信する job）。
        fetched = []
        self.assertEqual(ledger.check_open_issues(
            referenced, lambda n: fetched.append(n) or {"state": "open"}), [])
        self.assertEqual(fetched, sorted(referenced))

    def test_open_statuses_need_issue_number(self):
        for status in ("unresolved", "unsupported"):
            code, output = Run({"rust": {"a/b/0": row(status, "Classic と違う（D-011 参照）")}})()
            self.assertEqual(code, 1, status)
            self.assertIn(f"rust/a/b/0: {status} の reason に issue 番号（#N）がない", output)

    def test_other_repository_reference_is_not_an_issue_number(self):
        code, output = Run({"java": {"c": row("unresolved", "unlaxer-parser の opaopa6969/unlaxer-parser#12")}})()
        self.assertEqual(code, 1)
        self.assertIn("issue 番号（#N）がない", output)

    def test_intentional_needs_defined_decision(self):
        code, output = Run({"common": {
            "no-d": row("intentional", "言語別表示（#158）"),
            "unknown-d": row("intentional", "D-999 は表の行にない"),
            "ok": row("intentional", "D-011 / D-074"),
        }})()
        self.assertEqual(code, 1)
        self.assertIn("common/no-d: intentional の reason に D 番号（D-NNN）がない", output)
        self.assertIn("common/unknown-d: D-999 は docs/design/03-design-v1.md の D 表にない", output)
        self.assertNotIn("common/ok", output)

    def test_status_and_reason_are_required(self):
        code, output = Run({"rust": {
            "bad-status": row("fixed", "#1"),
            "no-reason": {"status": "unresolved", "observed": {}},
            "blank-reason": row("intentional", "  "),
        }})()
        self.assertEqual(code, 1)
        self.assertIn("rust/bad-status: status 'fixed'", output)
        self.assertIn("rust/no-reason: reason がない", output)
        self.assertIn("rust/blank-reason: reason がない", output)

    def test_open_issue_passes(self):
        seen = []
        run = Run({"rust": {"a": row("unresolved", "#241 で直す"), "b": row("unsupported", "#241・#7")}})
        code, output = run(["--check-open-issues"], {"GITHUB_TOKEN": "t", "GITHUB_REPOSITORY": "o/r"},
                           opener_for({7: {"state": "open"}, 241: {"state": "open"}}, seen))
        self.assertEqual(code, 0, output)
        self.assertIn("指す issue 2 件、指す issue はすべて open", output)
        self.assertEqual(seen, [("https://api.github.com/repos/o/r/issues/7", "Bearer t"),
                                ("https://api.github.com/repos/o/r/issues/241", "Bearer t")])

    def test_closed_missing_or_pull_request_fails(self):
        run = Run({"rust": {"a": row("unresolved", "#5"), "b": row("unsupported", "#6"),
                            "c": row("unresolved", "#7"), "d": row("unresolved", "#8")}})
        code, output = run(["--check-open-issues"], {"GITHUB_TOKEN": "t"}, opener_for({
            5: {"state": "closed"}, 6: None, 7: {"state": "open", "pull_request": {"url": "x"}},
            8: {"state": "open"}}))
        self.assertEqual(code, 1)
        self.assertIn("#5 は閉じている（rust/a）", output)
        self.assertIn("#6 が存在しない（rust/b）", output)
        self.assertIn("#7 は issue でなく PR（rust/c）", output)
        self.assertNotIn("#8", output)

    def test_open_issue_check_needs_token(self):
        code, output = Run({"rust": {"a": row("unresolved", "#5")}})(["--check-open-issues"], {})
        self.assertEqual(code, 1)
        self.assertIn("GITHUB_TOKEN が要る", output)

    def test_offline_check_does_not_fetch(self):
        def opener(request, timeout):
            raise AssertionError("既定の検査は通信しない")
        code, output = Run({"rust": {"a": row("unresolved", "#5")}})([], {"GITHUB_TOKEN": "t"}, opener)
        self.assertEqual(code, 0, output)


if __name__ == "__main__":
    unittest.main()
