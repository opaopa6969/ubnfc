#!/usr/bin/env python3
"""fixtures/dap/locale.json の要求の並びを作る（#297、文法デバッガの文の言語の共通 fixture）。

期待値はここでは作らない。要求を書き直したら、Java の生成 DAP の応答で期待値を埋める:

    mvn -Plsp -pl ubnfc-java,ubnfc-lsp test -Dtest=RustDapParityTest#locale -Dsurefire.failIfNoSpecifiedTests=false -Dubnfc.golden.update=true

そのあと Rust（crates/ubnfc-rust/tests/dap.rs の generated_dap_locale_matches_java）が同じ応答を返すことを確かめる。
応答の文の言語は、サーバーと別に scripts/test_lsp_messages.py が確かめる。
"""
import json
import pathlib
import sys

# initialize に渡す locale。None は「locale を渡さない」。1 は文字列でない値。
LOCALES = [None, "ja", "ja-JP", "fr", "eng", "", 1, "en", "en-US", "EN_gb"]
GOOD = "let a = 2;\nlet b = 3;\nuse a;\nuse b;\n"
# 構文の誤りと、宣言の無い参照。解析に失敗した文書の診断は LSP と同じ文で出る。
BROKEN = "let a = 2;\nuse zz;\nlet = 3;\n"
SOURCE = {"path": "<program>"}


def session(locale, kind):
    """kind は plain（評価器なしで文をひととおり出す）・syntax（解析の失敗）・conditional（条件と logpoint の評価の失敗）・
    reversible（逆実行の失敗）・short（言語の選び方だけを見る）。"""
    rows = [["initialize", {"adapterID": "ubnfc", "linesStartAt1": True, "columnsStartAt1": True,
                            **({} if locale is None else {"locale": locale})}]]
    bridge = None
    text = GOOD
    if kind == "short":
        rows += [["launch", {"program": ""}], ["setExpression", {"expression": "a", "value": "1"}]]
    if kind == "plain":
        rows += [
            ["launch", {"program": ""}],  # program が無い
            ["launch", {"program": "<program>.missing"}],  # 読めない
            ["launch", {"program": "<program>"}],
            ["setBreakpoints", {"source": {"path": "<program>.other"}, "breakpoints": [{"line": 1}]}],
            ["setBreakpoints", {"source": SOURCE, "breakpoints": [
                {"line": 1, "condition": "true"},  # 評価器が無い
                {"line": 1, "hitCondition": "0"},
                {"line": 9},  # 節点の無い行
                {"line": 1, "column": 9},  # 節点の無い位置
                {"line": 2, "logMessage": "unmatched }"},
                {"line": 2, "logMessage": "{a}"},  # 評価器が無い
            ]}],
            ["evaluate", {"expression": "a", "context": "watch"}],  # 止まっていない
            ["configurationDone", {}],
            ["evaluate", {"expression": "a", "context": "repl"}],
            ["setVariable", {"variablesReference": 1, "name": "a", "value": "1"}],
            ["setExpression", {"expression": "a", "value": "1", "frameId": 1}],
            ["stepBack", {"threadId": 1}],
        ]
    if kind == "syntax":
        text = BROKEN
        rows += [["launch", {"program": "<program>"}]]
    if kind == "conditional":
        bridge = "Stage5Bridge$Conditional"
        rows += [
            ["launch", {"program": "<program>", "stopOnEntry": False}],
            ["setBreakpoints", {"source": SOURCE, "breakpoints": [
                {"line": 2, "condition": "unknown"},
                {"line": 2, "condition": "failure"},
                {"line": 3, "logMessage": "{unknown}"},
                {"line": 3, "logMessage": "{failure}"},
                {"line": 4},
            ]}],
            ["configurationDone", {}],
            ["evaluate", {"expression": "unknown", "context": "watch", "frameId": 1}],  # 評価器が答えない
        ]
    if kind == "reversible":
        bridge = "Stage5Bridge$Reversible"
        rows += [
            ["launch", {"program": "<program>"}],
            ["configurationDone", {}],
            ["stepBack", {"threadId": 1}],  # 以前の停止点が無い
            ["stepIn", {"threadId": 1}],
            ["evaluate", {"expression": "reject-restore", "context": "repl"}],
            ["stepBack", {"threadId": 1}],  # 復元に失敗する
        ]
    rows.append(["disconnect", {}])
    out = {"name": f"{kind} {json.dumps(locale)}", "text": text, "requests": rows, "expected": []}
    if bridge:
        out["bridge"] = bridge
    return out


def main():
    out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "fixtures/dap/locale.json")
    sessions = [session(locale, kind)
                for kind, locales in (("plain", (None, "en")), ("syntax", (None, "en")), ("conditional", (None, "en")),
                                      ("reversible", (None, "en")), ("short", LOCALES))
                for locale in locales]
    fixture = {"ir": "examples/stage5-debug/stage5.ir.json", "provider": "Stage5Bridge", "sessions": sessions}
    out.write_text(json.dumps(fixture, ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
