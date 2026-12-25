#!/usr/bin/env python3
"""fixtures/lsp/semantic.json の要求の並びを作る（#268、意味の口の共通 fixture）。

期待値はここでは作らない。要求を書き直したら、Java の生成サーバーの応答で期待値を埋める:

    mvn -pl ubnfc-lsp test -Dtest=RustParityTest#semantic -Dubnfc.golden.update=true

そのあと Rust（crates/ubnfc-rust/tests/lsp.rs の semantic_hooks_match_shared_java_fixture）が
同じ応答を返すことを確かめる。補完の要求は、開いた文書の全位置に出す（候補をその場に書いても
構文の誤りにならないかを、生成 crate の試験が全位置で確かめるため）。
"""
import json
import pathlib
import sys

URI = "file:///semantic.demo"
OPENED = "// 😀 果物の値段\nprice apple = 120;\nprice pearr = 0;\nprice kiwi = 5;\n"
# 名前の直後（区切りなし）、名前を書く位置、数を書く位置。
CHANGES = [
    "price apple = 1;\nprice",
    "price apple = 1;\nprice ",
    "price apple = 1;\nprice apple = ",
]


def position(text, cp):
    """code point の位置を LSP の位置（行と UTF-16 の桁）にする。"""
    line, column = 0, 0
    chars = list(text)
    i = 0
    while i < cp:
        c = chars[i]
        i += 1
        if c == "\r" and i < len(chars) and chars[i] == "\n" and i < cp:
            i += 1
            line, column = line + 1, 0
        elif c in "\r\n":
            line, column = line + 1, 0
        else:
            column += 2 if ord(c) > 0xFFFF else 1
    return {"line": line, "character": column}


def at(text, needle, offset=0):
    return text.index(needle) + offset


def span(text, needle, offset=0, length=None):
    """needle の最初の出現から offset 字目を始まりとし、length 字（既定は needle の残り）の範囲。"""
    start = text.index(needle) + offset
    end = start + (len(needle) - offset if length is None else length)
    return {"start": position(text, start), "end": position(text, end)}


class Session:
    def __init__(self, provider):
        self.provider = provider
        self.rows = []
        self.next_id = 1

    def request(self, method, params, expected=None):
        row = {"request": {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params},
               "expected": [expected or {}]}
        self.next_id += 1
        self.rows.append(row)

    def notify(self, method, params, responses=1):
        self.rows.append({"request": {"jsonrpc": "2.0", "method": method, "params": params},
                          "expected": [{} for _ in range(responses)]})

    def initialize(self, keys):
        self.request("initialize", {"capabilities": {"workspace": {"workspaceEdit": {"documentChanges": True}}}},
                     {"id": self.next_id, "jsonrpc": "2.0",
                      "result": {"capabilities": {key: True for key in keys}}})
        self.notify("initialized", {}, responses=0)

    def open(self, text):
        self.notify("textDocument/didOpen", {"textDocument": {
            "uri": URI, "languageId": "semantic", "version": 1, "text": text}})

    def change(self, version, text):
        self.notify("textDocument/didChange", {"textDocument": {"uri": URI, "version": version},
                                               "contentChanges": [{"text": text}]})

    def at(self, method, text, cp, **extra):
        self.request(method, {"textDocument": {"uri": URI}, "position": position(text, cp), **extra})

    def action(self, requested, diagnostics, only=None):
        context = {"diagnostics": diagnostics}
        if only is not None:
            context["only"] = only
        self.request("textDocument/codeAction", {"textDocument": {"uri": URI}, "range": requested,
                                                 "context": context})

    def finish(self):
        self.request("shutdown", {})
        self.notify("exit", {}, responses=0)
        return {"provider": self.provider, "exchanges": self.rows}


def semantic(requested, message, severity, index, revision="1"):
    """開いた文書（版 1）に出る意味の診断。code action の要求にそのまま送り返す。"""
    return {"range": requested, "severity": severity, "code": "semantic", "source": "ubnfc",
            "message": message, "data": {"quickFixDiagnosticId": revision, "semanticIndex": index}}


def main():
    pearr = semantic(span(OPENED, "pearr"), "`pearr` は品目の一覧にありません", 2, 0)
    zero = semantic(span(OPENED, "= 0;", 2, 1), "値段が 0 です", 3, 1)
    kiwi = semantic(span(OPENED, "kiwi"), "`kiwi` は品目の一覧にありません", 2, 2)

    full = Session("semantic")
    full.initialize(["hoverProvider", "completionProvider", "codeActionProvider"])
    full.open(OPENED)
    # 生成した説明に足す・言語側だけ・どちらも無い。
    for needle, offset in [("apple", 2), ("pearr", 0), ("😀", 0), ("120", 1)]:
        full.at("textDocument/hover", OPENED, at(OPENED, needle, offset))
    for cp in range(len(OPENED) + 1):
        full.at("textDocument/completion", OPENED, cp)
    full.action(pearr["range"], [pearr])  # 直せる。
    full.action(kiwi["range"], [kiwi])  # 直すと構文が壊れるので出さない。
    full.action(zero["range"], [zero])  # 直し方が無い。
    full.action(pearr["range"], [pearr], only=["refactor"])
    full.action(kiwi["range"], [pearr])  # 要求の範囲が診断に重ならない。
    stale = json.loads(json.dumps(pearr))
    stale["data"]["quickFixDiagnosticId"] = "0"
    full.action(pearr["range"], [stale])  # 古い版の診断。
    whole = {"start": {"line": 0, "character": 0}, "end": position(OPENED, len(OPENED))}
    full.request("textDocument/codeAction", {"textDocument": {"uri": URI}, "range": whole,
                                             "context": {"diagnostics": [kiwi, zero, pearr]}})
    for version, text in enumerate(CHANGES, start=2):
        full.change(version, text)
        full.at("textDocument/completion", text, len(text))
    fixture_full = full.finish()

    plain = Session("none")
    plain.initialize(["hoverProvider", "completionProvider"])
    plain.open(OPENED)
    plain.at("textDocument/hover", OPENED, at(OPENED, "apple", 2))
    plain.at("textDocument/completion", OPENED, at(OPENED, "apple"))
    plain.action(pearr["range"], [pearr])
    fixture_plain = plain.finish()

    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "fixtures/lsp/semantic.json")
    out.write_text(json.dumps({"ir": "fixtures/lsp/semantic.ir.json", "sessions": [fixture_full, fixture_plain]},
                              ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
