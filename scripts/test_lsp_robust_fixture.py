"""fixtures/lsp/robust.json の期待値の位置が、サーバーと別に数えた正解と同じことを確かめる（#280）。"""
import json
import pathlib
import unittest

FIXTURE = pathlib.Path(__file__).resolve().parents[1] / "fixtures/lsp/robust.json"


def found(message):
    """応答の中の主な範囲（診断・hover・定義・参照）。"""
    if "params" in message:
        return [d["range"] for d in message["params"]["diagnostics"]]
    result = message["result"]
    return [row["range"] for row in (result if isinstance(result, list) else [result])]


class RobustFixture(unittest.TestCase):
    def test_positions(self):
        checked = {"ranges": 0, "starts": 0, "labels": 0}
        for session in json.loads(FIXTURE.read_text())["sessions"]:
            for row in session["exchanges"]:
                with self.subTest(session=session["name"], request=row["request"]):
                    if "ranges" in row:
                        self.assertEqual(row["ranges"], found(row["expected"][0]))
                    if "starts" in row:
                        self.assertEqual(row["starts"], [r["start"] for r in found(row["expected"][0])][:len(row["starts"])])
                    if "labels" in row:
                        self.assertEqual(row["labels"], [item["label"] for item in row["expected"][0]["result"]])
                    for key in checked:
                        checked[key] += key in row
        self.assertEqual(checked, {"ranges": 42, "starts": 6, "labels": 6})


if __name__ == "__main__":
    unittest.main()
