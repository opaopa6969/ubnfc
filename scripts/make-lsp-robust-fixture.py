#!/usr/bin/env python3
"""fixtures/lsp/robust.json（#280）の要求と、位置の正解を作る。

応答の期待値は、Java の生成サーバーの応答で埋める:

    mvn -P lsp -pl ubnfc-java,ubnfc-lsp test -Dtest=RobustDiagnosticsTest -Dubnfc.golden.update=true

位置の正解（"ranges"）は、サーバーを使わずにここで数える（行の区切りは LF・CRLF・CR だけ、桁は UTF-16、BOM は 1 文字）。
scripts/test_lsp_robust_fixture.py が、期待値の中の位置がこの正解と同じことを確かめる。
"""
import json
import pathlib
import re
import sys

URI = "file:///robust.demo"


def position(text, index):
    """文字（code point）の位置 → LSP の位置。改行の途中は指さない。"""
    lines = re.split("\r\n|\n|\r", text[:index])
    return {"line": len(lines) - 1, "character": len(lines[-1].encode("utf-16-le")) // 2}


def span(text, needle, nth, length, offset):
    index = -1
    for _ in range(nth + 1):
        index = text.index(needle, index + 1)
    return {"start": position(text, index + offset), "end": position(text, index + offset + length)}


class Session:
    def __init__(self, name, args=()):
        self.name, self.args, self.rows, self.next_id = name, list(args), [], 1
        self.request("initialize", {"capabilities": {}})

    def request(self, method, params, **extra):
        self.rows.append({"request": {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params},
                          "expected": [{}], **extra})
        self.next_id += 1

    def notify(self, method, params, responses=1, **extra):
        self.rows.append({"request": {"jsonrpc": "2.0", "method": method, "params": params},
                          "expected": [{}] * responses, **extra})

    def open(self, text, **extra):
        self.notify("textDocument/didOpen", {"textDocument": {
            "uri": URI, "languageId": "demo", "version": 1, "text": text}}, **extra)

    def change(self, version, text, **extra):
        self.notify("textDocument/didChange", {"textDocument": {"uri": URI, "version": version},
                                               "contentChanges": [{"text": text}]}, **extra)

    def at(self, method, where, **extra):
        self.request("textDocument/" + method, {"textDocument": {"uri": URI}, "position": where}, **extra)

    def finish(self):
        self.request("shutdown", {})
        self.notify("exit", {}, responses=0)
        return {"name": self.name, "args": self.args, "exchanges": self.rows}


def positions(name, newline, bom):
    text = bom + newline.join(["let 😀 aa;", "", "use 😀 aa; use aa;", "use 😀 zz;", ""])
    declared, used, again = (span(text, "aa", n, 2, 0) for n in range(3))
    missing = span(text, "zz", 0, 2, 0)
    s = Session(name)
    s.open(text, ranges=[missing])
    s.at("definition", used["start"], ranges=[declared])
    s.at("definition", again["end"], ranges=[declared])
    s.at("hover", used["start"], ranges=[used])
    s.at("hover", declared["start"], ranges=[declared])
    s.request("textDocument/references", {"textDocument": {"uri": URI}, "position": declared["start"],
                                          "context": {"includeDeclaration": True}}, ranges=[declared, used, again])
    # 名前の 1 文字目の後: 宣言済みの名前のうち a で始まるものが出る。
    after = {"line": used["start"]["line"], "character": used["start"]["character"] + 1}
    s.at("completion", after, labels=["aa"])
    # 最後の行の書きかけ。誤りは文書の終わり。
    broken = text + "use 😀 aa"
    end = position(broken, len(broken))
    s.change(2, broken, ranges=[{"start": end, "end": end}, missing])
    # 誤りの後ろにも行がある書きかけ（誤りの位置が改行の後ろになる）。
    middle = bom + newline.join(["let 😀 aa", "use 😀 aa;", ""])
    where = position(middle, middle.index("use"))
    s.change(3, middle, starts=[where])
    return s.finish()


def failures():
    s = Session("internal")
    s.open("use zz;")
    s.change(2, "use BOOM;")  # 前の版の診断を残さない。
    s.notify("textDocument/didSave", {"textDocument": {"uri": URI}})
    s.change(3, "let aa; use aa;")
    s.notify("textDocument/didClose", {"textDocument": {"uri": URI}})
    s.open("use BOOM;")  # 初めて開いた文書も「誤り 0 件」にしない。
    return s.finish()


def limit():
    s = Session("limit", ["--max-document-chars", "12"])
    s.open("use 😀 abcd;")  # 11 文字（UTF-16 では 12）
    s.change(2, "use 😀 abcdef;")  # 13 文字
    where = {"line": 0, "character": 8}
    for method in ("hover", "definition", "completion"):
        s.at(method, where)
    for method in ("documentSymbol", "foldingRange", "semanticTokens/full"):
        s.request("textDocument/" + method, {"textDocument": {"uri": URI}})
    s.change(3, "use 😀 abcde;")  # 12 文字ちょうど
    return s.finish()


def main():
    sessions = [positions(name + suffix, newline, bom)
                for suffix, bom in (("", ""), ("-bom", "\ufeff"))
                for name, newline in (("lf", "\n"), ("crlf", "\r\n"), ("cr", "\r"))]
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "fixtures/lsp/robust.json")
    out.write_text(json.dumps({"ir": "fixtures/lsp/robust.ir.json", "sessions": sessions + [failures(), limit()]},
                              ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
