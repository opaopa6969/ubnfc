#!/usr/bin/env python3
"""fixtures/lsp/regions.json の要求の並びを作る（#275、1 つの文書を範囲ごとに別の文法で読む）。

期待値はここでは作らない。要求を書き直したら、Java の生成サーバーの応答で期待値を埋める:

    mvn -Plsp -pl ubnfc-lsp -am test -Dtest=RegionServerTest -Dsurefire.failIfNoSpecifiedTests=false -Dubnfc.golden.update=true

そのあと Rust（crates/ubnfc-rust/tests/lsp.rs の regions_match_shared_java_fixture）が同じ応答を返すことを確かめる。
文法と provider は examples/multi-grammar にある。

- regions: 外枠 Sheet と子 Items・Calc。区画の文法は外の表（SheetRegions）で選ぶ。
- sections: 1 つの文法 Items を、item で始まる行ごとの区画に切って読む（ItemSections）。
- plain: 同じ文書を区画に切らずに読む（比べるため）。

sections と plain の didOpen・didChange の行には "note"（before / after）を付ける。試験は、sections の
after の診断のうち書きかけの行（"isolatedLine"）の外のものが、before の診断を 1 行ずらしたものと同じことを確かめる。
"""
import json
import pathlib
import sys

SHEET = "file:///demo.sheet"
ITEMS = "file:///demo.items"

OPENED = """// 表で文法を選ぶ例
section fruits { // 🍎
  item apple = 120;
  item pear = x;
}
section sum {
  /* 合計を
     出す */
  let a = 1;
  print a;
  print b;
}
section notes {
  なんでも書ける
}
"""
# fruits の区画に書きかけの 1 行を足す。
CHANGED = OPENED.replace("  item apple = 120;\n", "  item apple = 120;\n  item pe\n")

BEFORE = "item apple = 120;\nitem pear = x;\nitem kiwi = 5;\n"
AFTER = "item apple = 120;\nitem pe\nitem pear = x;\nitem kiwi = 5;\n"
ISOLATED_LINE = 1


def position(text, cp):
    """code point の位置を LSP の位置（行と UTF-16 の桁）にする。"""
    line, column = 0, 0
    for c in text[:cp]:
        if c == "\n":
            line, column = line + 1, 0
        else:
            column += 2 if ord(c) > 0xFFFF else 1
    return {"line": line, "character": column}


def at(text, needle, offset=0, nth=0):
    index = -1
    for _ in range(nth + 1):
        index = text.index(needle, index + 1)
    return index + offset


class Session:
    def __init__(self, provider, uri):
        self.provider = provider
        self.uri = uri
        self.rows = []
        self.next_id = 1

    def request(self, method, params):
        self.rows.append({"request": {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params},
                          "expected": [{}]})
        self.next_id += 1

    def notify(self, method, params, responses=1, note=None):
        row = {"request": {"jsonrpc": "2.0", "method": method, "params": params},
               "expected": [{} for _ in range(responses)]}
        if note:
            row["note"] = note
        self.rows.append(row)

    def initialize(self, keys):
        self.rows.append({"request": {"jsonrpc": "2.0", "id": self.next_id, "method": "initialize",
                                      "params": {"capabilities": {}}},
                          "expected": [{"id": self.next_id, "jsonrpc": "2.0",
                                        "result": {"capabilities": {key: True for key in keys}}}]})
        self.next_id += 1
        self.notify("initialized", {}, responses=0)

    def open(self, text, note=None):
        self.notify("textDocument/didOpen", {"textDocument": {
            "uri": self.uri, "languageId": "demo", "version": 1, "text": text}}, note=note)

    def change(self, version, text, note=None):
        self.notify("textDocument/didChange", {"textDocument": {"uri": self.uri, "version": version},
                                               "contentChanges": [{"text": text}]}, note=note)

    def at(self, method, text, cp, **extra):
        self.request(method, {"textDocument": {"uri": self.uri}, "position": position(text, cp), **extra})

    def whole(self, method, **extra):
        self.request(method, {"textDocument": {"uri": self.uri}, **extra})

    def finish(self):
        self.request("shutdown", {})
        self.notify("exit", {}, responses=0)
        return {"provider": self.provider, "exchanges": self.rows}


KEYS = ["hoverProvider", "completionProvider", "definitionProvider", "referencesProvider", "documentSymbolProvider",
        "renameProvider", "foldingRangeProvider", "semanticTokensProvider"]


def regions():
    s = Session("regions", SHEET)
    s.initialize(KEYS)
    s.open(OPENED)
    # 子の区画（Items・Calc）と外枠（Sheet）、どの範囲にも子の無い位置。
    for needle, offset, nth in [("apple", 2, 0), ("let", 1, 0), ("section", 2, 1), ("なんでも", 1, 0), ("🍎", 0, 0)]:
        s.at("textDocument/hover", OPENED, at(OPENED, needle, offset, nth))
    for needle, offset, nth in [("item apple", 0, 0), ("print a", 0, 0), ("section sum", 0, 0), ("x;", 0, 0),
                                ("// 🍎", 0, 0), ("}\nsection sum", 0, 0)]:
        s.at("textDocument/completion", OPENED, at(OPENED, needle, offset, nth))
    use = at(OPENED, "print a", 6)
    s.at("textDocument/definition", OPENED, use)
    s.at("textDocument/references", OPENED, use, context={"includeDeclaration": True})
    s.at("textDocument/rename", OPENED, use, newName="total")
    s.whole("textDocument/documentSymbol")
    s.whole("textDocument/foldingRange")
    s.whole("textDocument/semanticTokens/full")
    s.change(2, CHANGED)
    s.at("textDocument/completion", CHANGED, at(CHANGED, "item pe"))
    s.whole("textDocument/documentSymbol")
    s.notify("textDocument/didClose", {"textDocument": {"uri": SHEET}})
    s.whole("textDocument/documentSymbol")
    return s.finish()


def sections(provider):
    s = Session(provider, ITEMS)
    s.initialize(KEYS)
    s.open(BEFORE, note="before")
    s.whole("textDocument/documentSymbol")
    s.change(2, AFTER, note="after")
    s.whole("textDocument/documentSymbol")
    s.at("textDocument/completion", AFTER, at(AFTER, "item pe"))
    s.at("textDocument/hover", AFTER, at(AFTER, "kiwi", 1))
    return s.finish()


def main():
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "fixtures/lsp/regions.json")
    fixture = {"isolatedLine": ISOLATED_LINE, "sessions": [regions(), sections("sections"), sections("plain")]}
    out.write_text(json.dumps(fixture, ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
