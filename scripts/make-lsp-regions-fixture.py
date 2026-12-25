#!/usr/bin/env python3
"""fixtures/lsp/regions.json の要求の並びを作る（#275、1 つの文書を範囲ごとに別の文法で読む）。

期待値はここでは作らない。要求を書き直したら、Java の生成サーバーの応答で期待値を埋める:

    mvn -Plsp -pl ubnfc-lsp -am test -Dtest=RegionServerTest -Dsurefire.failIfNoSpecifiedTests=false -Dubnfc.golden.update=true

そのあと Rust（crates/ubnfc-rust/tests/lsp.rs の regions_match_shared_java_fixture）が同じ応答を返すことを確かめる。
文法と provider は examples/multi-grammar にある。

- regions: 外枠 Sheet と子 Items・Calc。区画の文法は外の表（SheetRegions）で選ぶ。
- sections: 1 つの文法 Items を、item で始まる行ごとの区画に切って読む（ItemSections）。
- plain: 同じ文書を区画に切らずに読む（比べるため）。

もう 1 つの fixtures/lsp/regions-scripted.json は、決まった応答を返す子（"children" の表。Java は
ubnfc-lsp/src/test/resources/regions/ScriptedRegions.java、Rust は crates/ubnfc-rust/tests/support/lsp_regions_scripted.rs）で、
生成した文法では出しにくい経路を確かめる: 入れ子の記号の刈り込み、整形・inlay hint の位置、文法を切り替えた後の古い診断を
code action に送らないこと、子が途中で失敗しても開閉を続けること、CRLF の間の境界、行末を越えた桁。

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
    # 区画の前半が書きかけの行で止まる位置。手前の位置の終端を出さない（#284）。
    s.at("textDocument/completion", CHANGED, at(CHANGED, "x;", 2))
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
    # plain は前半が書きかけの行で止まるので候補が無く、sections は次の区画なので出る（#284）。
    s.at("textDocument/completion", AFTER, at(AFTER, "item kiwi"))
    s.at("textDocument/hover", AFTER, at(AFTER, "kiwi", 1))
    # 行末を越えた桁は行末に丸める（区画に切ると、次の行は別の区画）。
    s.request("textDocument/hover", {"textDocument": {"uri": s.uri}, "position": {"line": 0, "character": 99}})
    return s.finish()


def rng(sl, sc, el, ec):
    return {"start": {"line": sl, "character": sc}, "end": {"line": el, "character": ec}}


def diagnostic(source, code, message, severity, r):
    return {"range": r, "severity": severity, "code": code, "source": source, "message": message}


T1 = "abcdef\r\nghij\n"
T2 = T1 + " "
T3 = T1 + "  "
T4 = "xyz"


def scripted():
    """決まった応答を返す子で、生成した文法では出しにくい経路を流す。"""
    a_diag = diagnostic("a", "x", "a の誤り", 1, rng(0, 0, 0, 1))
    c_diag = diagnostic("a", "x", "c の誤り", 1, rng(0, 0, 0, 1))
    children = {
        "outer": {
            "capabilities": {"hoverProvider": True, "documentSymbolProvider": True, "documentFormattingProvider": True,
                             "inlayHintProvider": True, "codeActionProvider": {"codeActionKinds": ["quickfix"]}},
            "textDocument/hover": {"contents": "outer"},
            "textDocument/documentSymbol": [{
                "name": "outer", "kind": 3, "range": rng(0, 0, 1, 4), "selectionRange": rng(0, 0, 0, 1),
                "children": [{"name": "inner", "kind": 13, "range": rng(0, 3, 0, 4), "selectionRange": rng(0, 3, 0, 4)},
                             {"name": "kept", "kind": 13, "range": rng(1, 3, 1, 4), "selectionRange": rng(1, 3, 1, 4)}]}],
            "textDocument/formatting": [{"range": rng(0, 0, 1, 4), "newText": "X"}],
        },
        "a": {
            "capabilities": {"hoverProvider": True},
            "diagnostics": [a_diag],
            "textDocument/hover": {"contents": "a", "range": rng(0, 0, 0, 2)},
            "textDocument/formatting": [{"range": rng(0, 0, 0, 1), "newText": "Z"}],
            "textDocument/inlayHint": [{"position": {"line": 0, "character": 1},
                                        "label": [{"value": "ラベル", "location": {"uri": "$uri", "range": rng(0, 0, 0, 1)}}],
                                        "textEdits": [{"range": rng(0, 0, 0, 1), "newText": "Y"}]}],
        },
        "b": {"diagnostics": [diagnostic("b", "y", "b の誤り", 2, rng(0, 0, 0, 1))], "textDocument/hover": {"contents": "b"}},
        "c": {"diagnostics": [c_diag]},
        "d": {"diagnostics": [diagnostic("d", "z", "d の誤り", 3, rng(0, 1, 0, 2))]},
        "broken": {"failOn": "textDocument/didClose"},
        "crash": {"failOn": "textDocument/didChange"},
        "crash-open": {"failOn": "textDocument/didOpen"},
    }
    # b の範囲の始まり 7 は CRLF の間。サーバーは改行の後ろ（8）へ寄せる。
    regions = {
        T1: [[0, len(T1), "outer"], [3, 5, "a"], [7, 10, "b"]],
        T2: [[0, len(T2), "outer"], [3, 5, "c"], [7, 10, "broken"]],
        T3: [[0, len(T3), "outer"], [3, 5, "c"], [7, 10, "d"]],
        T4: [[0, len(T4), "outer"], [1, 1, "a"]],
        # #280: 子の失敗（開いたとき・変えたとき）と、口の失敗（一覧でない値を引くと例外になる）。
        "crash 1": [[0, 7, "crash-open"], [0, 3, "a"]],
        "crash 2": [[0, 7, "crash"], [0, 3, "a"]],
        "crash 3": [[0, 7, "crash"], [0, 3, "a"]],
        "provider": "throw",
    }
    s = Session("scripted", "file:///t1")
    s.initialize(["hoverProvider", "documentSymbolProvider", "documentFormattingProvider", "inlayHintProvider",
                  "codeActionProvider"])
    s.open(T1)
    s.request("textDocument/hover", {"textDocument": {"uri": s.uri}, "position": {"line": 0, "character": 99}})
    s.request("textDocument/hover", {"textDocument": {"uri": s.uri}, "position": {"line": 0, "character": 4}})
    s.whole("textDocument/documentSymbol")
    s.whole("textDocument/formatting", options={"tabSize": 2, "insertSpaces": True})
    s.whole("textDocument/inlayHint", range=rng(0, 0, 2, 0))
    s.change(2, T2)
    stale = json.loads(json.dumps(a_diag))
    stale["range"] = rng(0, 3, 0, 4)
    current = json.loads(json.dumps(c_diag))
    current["range"] = rng(0, 3, 0, 4)
    s.request("textDocument/codeAction", {"textDocument": {"uri": s.uri}, "range": rng(0, 3, 0, 4),
                                          "context": {"diagnostics": [stale, current]}})
    s.change(3, T3)
    s.uri = "file:///t2"
    s.open(T4)
    s.whole("textDocument/formatting", options={"tabSize": 2, "insertSpaces": True})
    # 子や口が失敗した版は「確かめられませんでした」になり、前の版の診断は残らない（#280）。
    s.uri = "file:///t3"
    s.open("crash 1")
    s.change(2, "crash 2")
    s.change(3, "crash 3")
    s.change(4, "provider")
    s.request("textDocument/hover", {"textDocument": {"uri": s.uri}, "position": {"line": 0, "character": 1}})
    s.change(5, T4)
    fixture = s.finish()
    return {"languages": list(children), "children": children, "regions": regions, "exchanges": fixture["exchanges"]}


def main():
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "fixtures/lsp/regions.json")
    fixture = {"isolatedLine": ISOLATED_LINE, "sessions": [regions(), sections("sections"), sections("plain")]}
    out.write_text(json.dumps(fixture, ensure_ascii=False, indent=2) + "\n")
    out.with_name("regions-scripted.json").write_text(json.dumps(scripted(), ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
