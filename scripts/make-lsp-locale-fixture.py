#!/usr/bin/env python3
"""fixtures/lsp/locale.json の要求の並びを作る（#272、文の言語の共通 fixture）。

期待値はここでは作らない。要求を書き直したら、Java の生成サーバーの応答で期待値を埋める:

    mvn -Plsp -pl ubnfc-lsp -am test -Dtest=LocaleRustParityTest -Dsurefire.failIfNoSpecifiedTests=false -Dubnfc.golden.update=true

そのあと Rust（crates/ubnfc-rust/tests/lsp.rs の locale_matches_shared_java_fixture）が同じ応答を返すことを確かめる。
応答の文の言語は、サーバーと別に scripts/test_lsp_messages.py が確かめる。
"""
import json
import pathlib
import sys

URI = "file:///locale.demo"
# initialize に渡す locale。None は「locale を渡さない」。1 は文字列でない値。
LOCALES = [None, "ja", "ja-JP", "fr", "eng", "", 1, "en", "en-US", "EN_gb"]
GOOD = "let aa = 1;\nuse aa;\nuse zz;\ncolor red;\n"
PREFIX = "let aa = 1;\nuse zz;\nlet = 2;\n"


def session(locale, kind="full"):
    """kind は full（文をひととおり出す）・short（言語の選び方だけを見る）・limit（長さの上限を超える文書）。"""
    rows = []

    def add(method, params, responses=1, request=False):
        body = {"jsonrpc": "2.0", "method": method, "params": params}
        if request:
            body["id"] = len(rows) + 1
        rows.append({"request": body, "expected": [{}] * responses})

    def at(method, line, character):
        add("textDocument/" + method, {"textDocument": {"uri": URI}, "position": {"line": line, "character": character}},
            request=True)

    def change(text):
        add("textDocument/didChange", {"textDocument": {"uri": URI, "version": len(rows)}, "contentChanges": [{"text": text}]})

    add("initialize", {"capabilities": {}, **({} if locale is None else {"locale": locale})}, request=True)
    add("textDocument/didOpen", {"textDocument": {"uri": URI, "languageId": "demo", "version": 1, "text": GOOD}})
    if kind == "short":
        at("hover", 0, 4)
        at("completion", 1, 4)
    if kind == "full":
        at("hover", 0, 4)  # 宣言
        at("hover", 1, 4)  # 参照
        at("hover", 2, 4)  # 宣言のない参照
        at("hover", 3, 0)  # 終端
        at("completion", 1, 4)  # 宣言済みの記号
        at("completion", 4, 0)  # ここに書ける終端
        change(PREFIX)  # 構文の誤りと、その前だけを見た scope の診断
        at("completion", 1, 4)  # 正常な前半の記号
        change("color ;")  # 期待値が 8 個を超える
        change("{ bad }")  # 回復
        change("use {0}{1};")  # 引数の印に見える本文
        change("use BOOM;")  # 解析器の内部エラー（試験用の仕掛け）
        change(GOOD)
        for catalogs in ({"colors": "relative.tecatalog"}, {"colors": "/ubnfc-missing/colors.tecatalog"}):
            add("workspace/didChangeConfiguration", {"settings": {"catalogs": catalogs}})  # カタログの誤り
    add("shutdown", {}, request=True)
    add("exit", {}, responses=0)
    return {"name": f"{kind} {json.dumps(locale)}", "args": ["--max-document-chars", "12"] if kind == "limit" else [],
            "exchanges": rows}


def main():
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "fixtures/lsp/locale.json")
    sessions = [session(locale, kind) for kind, locales in (("full", (None, "en")), ("short", LOCALES), ("limit", (None, "en")))
                for locale in locales]
    out.write_text(json.dumps({"ir": "fixtures/lsp/locale.ir.json", "sessions": sessions}, ensure_ascii=False, indent=1) + "\n")


if __name__ == "__main__":
    main()
