"""生成 LSP と生成 DAP の文の一覧（#272・#297）の書式と使われ方を、サーバーを動かさずに確かめる。

生成物どうしの一致（Java と Rust）は LocaleRustParityTest.sameTableInJavaAndRust、応答は fixtures/lsp/locale.json と
fixtures/dap/locale.json を両方のサーバーへ流す試験が確かめる。
"""
import json
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
TABLE = ROOT / "crates/ubnfc-rust/templates/messages.txt"
JAVA = ROOT / "ubnfc-lsp/src/main/resources/lsp-templates"
JAVA_DAP = ROOT / "ubnfc-lsp/src/main/resources/dap-templates"
RUST = ROOT / "crates/ubnfc-rust/templates"
JAPANESE = re.compile(r"[\u3000-\u30ff\u4e00-\u9fff\uff00-\uffef]")

# 編集者ではなく、サーバーを組む人・起動する人・プロトコルを実装する人に向けた文。言語を選ぶ前にも出るので一覧に入れない。
# 起動の引数と組み立ての誤り（例外・panic）、JSON と通信の形の誤り、標準エラーだけに書く文。
JAVA_WHOLE = {"Json.java", "JsonRpc.java", "StdioFrames.java", "ServerMain.java",
              # 文法デバッガの起動の引数と、差し込む評価器のクラスを読めないとき（#297）。
              "DapMain.java", "EvaluatorBridge.java"}
JAVA_LINE = re.compile(r"throw new \w+Exception\(|System\.err\.println\(")
RUST_ALLOWED = {
    "lsp.rs": {"--validator は UBNF サーバに実行ファイルの絶対パスを指定してください",
               "--diagnostics-delay-ms の値（0 以上の整数）が必要です", "--max-document-chars の値（0 以上の整数）が必要です",
               "--validator の絶対パスが必要です", "不明な LSP オプション"},
    "lsp_regions.rs": {"文法の名前の重複: {name}", "開いた文書"},
    "lsp_validation.rs": {"不正な front 応答または URI"},
    # DAP の frame の形の誤り（#297）。
    "dap.rs": {"DAP request に seq がありません", "DAP request に command がありません"},
    # Editor の JSON 境界の形の誤り。
    "editor.rs": {"JSON が不正です", "method が必要です", "method は文字列です", "text が必要です", "text は文字列です",
                  "cursor は非負整数です", "未知の method です"},
}


def table():
    rows = [line for line in TABLE.read_text().splitlines() if line and not line.startswith("#")]
    assert len(rows) % 3 == 0, "鍵・ja・en の 3 行で 1 組"
    return [(rows[i], rows[i + 1], rows[i + 2]) for i in range(0, len(rows), 3)]


def literals(line):
    return re.findall(r'"((?:[^"\\]|\\.)*)"', line)


def code_lines(path):
    """注釈だけの行を除いた (行番号, 行)。"""
    for number, line in enumerate(path.read_text().splitlines(), 1):
        if not line.strip().startswith(("//", "*", "/*")):
            yield number, line


def texts(value):
    """編集者に見せる文（診断の message、補完の detail、hover の value）。"""
    if isinstance(value, dict):
        for key, item in value.items():
            if key in ("message", "detail", "value") and isinstance(item, str):
                yield item
            else:
                yield from texts(item)
    elif isinstance(value, list):
        for item in value:
            yield from texts(item)


class Messages(unittest.TestCase):
    def test_table(self):
        keys = [key for key, _, _ in table()]
        self.assertEqual(len(keys), len(set(keys)), "鍵の重複")
        for key, ja, en in table():
            with self.subTest(key=key):
                self.assertRegex(key, r"^[A-Z][A-Z_]*$")
                self.assertTrue(ja.startswith("ja: ") and en.startswith("en: "))
                self.assertIsNone(JAPANESE.search(en), "英語の文に日本語が混じる")
                for text in (ja[4:], en[4:]):
                    self.assertEqual(text, text.strip())
                    self.assertTrue(text)
                    # 波括弧は {番号} だけ。番号は 0 から。
                    self.assertNotRegex(re.sub(r"\{\d\}", "", text), r"[{}]")
                holes = [sorted(re.findall(r"\{(\d)\}", text)) for text in (ja, en)]
                self.assertEqual(holes[0], holes[1], "引数の番号が違う")
                self.assertEqual(holes[0], [str(i) for i in range(len(holes[0]))])

    def test_runtime_message_is_recognized(self):
        """LSP が書き直す文は、生成パーサーの実行時が作る文と同じ形。"""
        ja = {key: ja[4:] for key, ja, _ in table()}["UNDEFINED_SYMBOL"]
        head, tail = ja.split("{0}")
        session = (ROOT / "ubnfc-java/src/main/resources/templates/internal/Session.java").read_text()
        self.assertIn(f'addDiagnostic("{head}" + effect.name() + "{tail}"', session)
        self.assertIn(f'"{head}{{name}}{tail}"', (RUST / "runtime.rs").read_text())

    def test_no_literal_messages_in_templates(self):
        """編集者に見せる日本語の文を、一覧を通さずにひな形へ書かない。"""
        found = []
        for path in sorted([*JAVA.glob("*.java"), *JAVA_DAP.glob("*.java")]):
            if path.name in JAVA_WHOLE:
                continue
            for number, line in code_lines(path):
                if any(JAPANESE.search(text) for text in literals(line)) and not JAVA_LINE.search(line):
                    found.append(f"{path.name}:{number}: {line.strip()}")
        for path in sorted([*RUST.glob("lsp*.rs"), *RUST.glob("dap*.rs"), RUST / "editor.rs"]):
            for number, line in code_lines(path):
                for text in literals(line):
                    if JAPANESE.search(text) and text not in RUST_ALLOWED.get(path.name, ()):
                        found.append(f"{path.name}:{number}: {text}")
        self.assertEqual(found, [])

    def test_every_message_is_used(self):
        java = "".join(p.read_text() for p in JAVA.glob("*.java"))
        java_dap = "".join(p.read_text() for p in JAVA_DAP.glob("*.java"))
        rust = "".join(p.read_text() for p in [*RUST.glob("lsp*.rs"), RUST / "editor.rs", RUST / "messages.rs"])
        rust_dap = "".join(p.read_text() for p in RUST.glob("dap*.rs"))
        # Rust の解析器は例外を投げないので、DAP_PARSER_ERROR は Java だけ。
        only = {"SYNTAX": "java", "FRONT_CANCELLED": "java", "EDITOR_RECOVERED": "rust", "DAP_PARSER_ERROR": "java"}
        for key, _, _ in table():
            with self.subTest(key=key):
                # DAP の文は DAP のひな形だけ、それ以外は LSP のひな形だけが使う（Java では別の Messages に入る）。
                sources = (("java", java_dap), ("rust", rust_dap)) if key.startswith("DAP_") else (("java", java), ("rust", rust))
                used = {name for name, code in sources
                        if re.search(rf"(?:Messages\.|messages::|\b){key}\b(?=\.|,|\)|;|\s)", code)}
                self.assertEqual(used, {only[key]} if key in only else {"java", "rust"})

    def test_fixture_languages(self):
        """共通 fixture の応答の文: 英語を選ぶのは en で始まるタグだけで、ほかは locale を渡さないときと同じ。"""
        sessions = {s["name"]: s["exchanges"] for s in json.loads((ROOT / "fixtures/lsp/locale.json").read_text())["sessions"]}
        answers = {name: [row["expected"] for row in rows] for name, rows in sessions.items()}
        for name, rows in answers.items():
            kind, locale = name.split(" ", 1)
            english = locale.lower().startswith(('"en"', '"en-', '"en_'))
            self.assertEqual(rows, answers[f'{kind} "en"' if english else f"{kind} null"], name)
            # 文法の作者が書いた @doc は、どの言語でもそのまま出る。
            shown = [text.replace("名前を付ける文", "") for text in texts(rows)]
            self.assertTrue(shown)
            self.assertEqual([t for t in shown if bool(JAPANESE.search(t)) == english], [], name)

    def test_dap_fixture_languages(self):
        """文法デバッガの共通 fixture（#297）: 英語を選ぶのは en で始まるタグだけで、ほかは locale を渡さないときと同じ。"""
        sessions = {s["name"]: s for s in json.loads((ROOT / "fixtures/dap/locale.json").read_text())["sessions"]}
        for name, session in sessions.items():
            kind, locale = name.split(" ", 1)
            english = locale.lower().startswith(('"en"', '"en-', '"en_'))
            self.assertEqual(session["expected"], sessions[f'{kind} "en"' if english else f"{kind} null"]["expected"], name)
            shown = list(dap_texts(session["expected"]))
            self.assertTrue(shown, name)
            self.assertEqual([t for t in shown if bool(JAPANESE.search(t)) == english], [], name)
        # 一覧の DAP の文は、Rust では作れない DAP_PARSER_ERROR のほかは、どれかの応答に出る。
        shown = {text for session in sessions.values() for text in dap_texts(session["expected"])}
        for key, ja, en in table():
            if key.startswith("DAP_") and key != "DAP_PARSER_ERROR":
                for text in (ja[4:], en[4:]):
                    pattern = re.escape(text).replace(re.escape("{0}"), ".+").replace(re.escape("{1}"), ".+")
                    with self.subTest(key=key, text=text):
                        self.assertTrue(any(re.search(pattern, t) for t in shown))


def dap_texts(messages):
    """DAP の応答で利用者に見せる文（応答の message、output の本文、breakpoint の message）。"""
    for message in messages:
        if message.get("type") == "response" and message.get("message"):
            yield message["message"]
        body = message.get("body") or {}
        if message.get("event") == "output" and not body["output"].startswith(("Parsed ", "Completed: ")):
            yield body["output"]
        for breakpoint in body.get("breakpoints", []) if message.get("command") == "setBreakpoints" else []:
            if "message" in breakpoint:
                yield breakpoint["message"]


if __name__ == "__main__":
    unittest.main()
