#!/usr/bin/env python3
"""fixtures/lsp/completion-{sync,auto,commit}.json の要求の並びを作る（#284、補完の候補はその場に書けるものだけ）。

期待値はここでは作らない。要求を書き直したら、Java の生成サーバーの応答で期待値を埋める:

    mvn -Plsp -pl ubnfc-lsp -am test -Dtest=RustParityTest#completion -Dsurefire.failIfNoSpecifiedTests=false -Dubnfc.golden.update=true

そのあと Rust（crates/ubnfc-rust/tests/lsp.rs の completion_matches_java）が同じ応答を返すことを確かめる。

文法は同じ文を 3 とおりに読む。sync は `;` まで読み飛ばす回復、auto は次の文の始まりまで読み飛ばす回復、
commit は `=` から先を COMMIT で切る（失敗の診断が `=` の位置に付くので、最遠位置を見ないと届いた所が分からない）。
"""
import json
import pathlib

# 書きかけ・手前の誤り（回復できるものとできないもの）・語の途中。すべての位置で補完する。
TEXTS = ["let a = new b; le", "let a = ; let b = ne", "/ let a = 1;", "let a = 1; ? print b;"]


def fixture(name):
    uri = f"file:///{name}.demo"
    rows = [{"request": {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}},
             "expected": [{"id": 1, "jsonrpc": "2.0", "result": {"capabilities": {"completionProvider": True}}}]},
            {"request": {"jsonrpc": "2.0", "method": "initialized", "params": {}}, "expected": []}]
    for version, text in enumerate(TEXTS, start=1):
        document = {"uri": uri, "version": version}
        if version == 1:
            method, params = "textDocument/didOpen", {"textDocument": {**document, "languageId": name, "text": text}}
        else:
            method, params = "textDocument/didChange", {"textDocument": document, "contentChanges": [{"text": text}]}
        rows.append({"request": {"jsonrpc": "2.0", "method": method, "params": params}, "expected": [{}],
                     "projection": "uri"})
        for character in range(len(text) + 1):
            rows.append({"request": {"jsonrpc": "2.0", "id": len(rows), "method": "textDocument/completion", "params": {
                "textDocument": {"uri": uri}, "position": {"line": 0, "character": character}}}, "expected": [{}]})
    rows.append({"request": {"jsonrpc": "2.0", "id": len(rows), "method": "shutdown", "params": {}}, "expected": [{}]})
    rows.append({"request": {"jsonrpc": "2.0", "method": "exit", "params": {}}, "expected": []})
    return {"ir": f"fixtures/lsp/{name}.ir.json", "exchanges": rows}


def main():
    root = pathlib.Path(__file__).resolve().parent.parent / "fixtures/lsp"
    for name in ("completion-sync", "completion-auto", "completion-commit"):
        (root / f"{name}.json").write_text(json.dumps(fixture(name), ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
