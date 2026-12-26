#!/usr/bin/env python3
"""生成 LSP の診断の堅さ（#280）を、Java / Rust 共通の台本で確かめる。標準ライブラリのみ。

    check-lsp-robust.py fixture  <fixture.json> [--record] -- <server…>   共通 fixture（位置・確かめられない文書）
    check-lsp-robust.py typing   -- <server…>                             変更が続くあいだ待つ・古い診断を送らない
    check-lsp-robust.py regions  <regions-scripted.json> -- <server…>     範囲ごとの解析（RegionServer）の待ち
    check-lsp-robust.py many     <1 件の誤り> -- <server…>                誤り 2 万件が線形に近い時間で終わる
    check-lsp-robust.py unclosed <頭> <くり返し> <前半|none> -- <server…>  前半探しの解析の量が文書の長さに比例する（#294）

fixture と typing のサーバーは fixtures/lsp/robust.ubnf から作り、解析の入口に試験用の仕掛けを足したもの:
本文に BOOM があれば例外（Rust は panic）、SLOW があれば 1.5 秒眠る。
unclosed のサーバーにも、環境変数 UBNFC_PARSE_LOG のファイルへ、解析した文書の code point の数を
1 行ずつ足す仕掛けを入れる（Java は Analysis の解析の入口、Rust は生成 crate の parse_with_options）。
"""
import json
import os
import pathlib
import queue
import subprocess
import sys
import tempfile
import threading
import time

URI = "file:///robust.demo"
DELAY = 0.6  # 秒。typing で使う待ち時間


class Server:
    def __init__(self, command):
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.messages = queue.Queue()
        threading.Thread(target=self._read, daemon=True).start()
        self.next_id = 1

    def _read(self):
        stream = self.process.stdout
        while True:
            header = stream.readline()
            if not header:
                self.messages.put(None)
                return
            length = int(header.split(b":", 1)[1])
            while stream.readline() not in (b"\r\n", b"\n"):
                pass
            self.messages.put(json.loads(stream.read(length)))

    def send(self, *messages):
        """まとめて 1 回で書く（あいだに時間を空けない）。"""
        out = b""
        for message in messages:
            body = json.dumps({"jsonrpc": "2.0", **message}, ensure_ascii=False).encode()
            out += b"Content-Length: %d\r\n\r\n" % len(body) + body
        self.process.stdin.write(out)
        self.process.stdin.flush()

    def receive(self, timeout=60):
        message = self.messages.get(timeout=timeout)
        assert message is not None, "サーバーが終わった"
        return message

    def request(self, method, params):
        self.next_id += 1
        return {"id": self.next_id, "method": method, "params": params}

    def initialize(self):
        self.send(self.request("initialize", {"capabilities": {}}))
        assert "result" in self.receive()

    def finish(self):
        """終わらせて、残りの通知を返す。"""
        self.send(self.request("shutdown", {}), {"method": "exit"})
        rest = []
        while (message := self.messages.get(timeout=60)) is not None:
            rest.append(message)
        assert self.process.wait(timeout=20) == 0
        assert rest and rest[-1].get("result", 0) is None, rest
        return rest[:-1]

    def cpu(self):
        fields = pathlib.Path(f"/proc/{self.process.pid}/stat").read_text().rsplit(")", 1)[1].split()
        return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

    def __enter__(self):
        return self

    def __exit__(self, *_):
        if self.process.poll() is None:
            self.process.kill()
        self.process.wait(timeout=20)


def opened(text, uri=URI):
    return {"method": "textDocument/didOpen", "params": {"textDocument": {
        "uri": uri, "languageId": "demo", "version": 1, "text": text}}}


def changed(version, text, uri=URI):
    return {"method": "textDocument/didChange", "params": {
        "textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]}}


def notice(name, uri=URI):
    return {"method": "textDocument/" + name, "params": {"textDocument": {"uri": uri}}}


def published(message):
    assert message.get("method") == "textDocument/publishDiagnostics", message
    return message["params"]["diagnostics"]


def fixture(path, command, record):
    data = json.loads(path.read_text())
    for session in data["sessions"]:
        with Server(command + session.get("args", [])) as server:
            for row in session["exchanges"]:
                request = {k: v for k, v in row["request"].items() if k != "jsonrpc"}
                server.send(request)
                actual = [server.receive() for _ in row["expected"]]
                if request["method"] == "initialize":
                    for message in actual:
                        message["result"] = {}
                if record:
                    row["expected"] = actual
                else:
                    assert actual == row["expected"], (session["name"], request, actual, row["expected"])
            server.process.stdin.close()
            assert server.process.wait(timeout=20) == 0
            assert server.messages.get(timeout=20) is None, "余分な応答"
    if record:
        path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")


def typing(command):
    with Server(command + ["--diagnostics-delay-ms", str(int(DELAY * 1000))]) as server:
        server.initialize()
        server.send(opened("use a1;"))
        assert "a1" in json.dumps(published(server.receive()))
        # 続けて届いた変更は、最後の版だけを解析して 1 回送る。変更が止まってから待ち時間が過ぎるまでは送らない。
        start = time.monotonic()
        server.send(*(changed(n, f"use a{n};") for n in range(2, 8)))
        rows = json.dumps(published(server.receive()))
        assert time.monotonic() - start >= DELAY, "待たずに送った"
        assert "a7" in rows, rows
        # 要求は待たせず、最新の版で答える。診断はその後に、最後の版だけを送る。
        hover = server.request("textDocument/hover", {"textDocument": {"uri": URI}, "position": {"line": 0, "character": 5}})
        server.send(changed(8, "use b8;"), hover, changed(9, "use b9;"))
        answer = server.receive()
        assert answer.get("id") == hover["id"] and "b8" in json.dumps(answer), answer
        assert "b9" in json.dumps(published(server.receive()))
        # 保存したら待たずに今の版を送り、待っていた分は送り直さない。
        server.send(changed(10, "use c10;"), notice("didSave"))
        assert "c10" in json.dumps(published(server.receive()))
        # 解析しているあいだに次の版が届いたら、解析し終えた古い版の診断は送らない（開いたときも、変更でも）。
        for first in (opened("use SLOW;"), changed(12, "use SLOW;")):
            server.send(first)
            time.sleep(DELAY + 0.4)
            server.send(changed(13, "use d13;"))
            rows = json.dumps(published(server.receive()))
            assert "d13" in rows and "SLOW" not in rows, rows
        # 確かめられなかった後に直せば、診断は戻る。
        server.send(changed(14, "use BOOM;"))
        assert [d["code"] for d in published(server.receive())] == ["unchecked"]
        server.send(changed(15, "let e; use e;"))
        assert published(server.receive()) == []
        # 閉じたら、待っていた分は送らない。
        server.send(changed(16, "use f16;"), notice("didClose"))
        assert published(server.receive()) == []
        time.sleep(DELAY + 0.4)
        assert server.finish() == [], "余分な通知"
    # 0 なら、変更ごとにすぐ送る。
    with Server(command + ["--diagnostics-delay-ms", "0"]) as server:
        server.initialize()
        server.send(opened("use a1;"), *(changed(n, f"use a{n};") for n in range(2, 5)))
        for n in range(1, 5):
            assert f"a{n}" in json.dumps(published(server.receive()))
        assert server.finish() == []


def regions(path, command):
    data = json.loads(path.read_text())
    rows = [r for r in data["exchanges"] if r["request"].get("method") in ("textDocument/didOpen", "textDocument/didChange")]
    first, second, third = rows[:3]
    uri = first["request"]["params"]["textDocument"]["uri"]
    with Server(command) as server:
        server.initialize()
        server.send(first["request"])
        assert server.receive() == first["expected"][0]
        # 変更 2 つと要求をまとめて送る。要求には最後の版で答え、診断は最後の版の 1 回だけ。
        hover = server.request("textDocument/hover", {"textDocument": {"uri": uri}, "position": {"line": 0, "character": 0}})
        server.send(second["request"], third["request"], hover)
        assert server.receive().get("id") == hover["id"]
        assert server.receive() == third["expected"][0]
        server.send(second["request"], notice("didClose", uri))
        assert published(server.receive()) == []
        time.sleep(0.6)
        assert server.finish() == []


def many(error, command):
    """誤り 5 千件と 2 万件の CPU 時間を比べる。線形なら 4 倍、2 乗なら 16 倍。"""
    for separator, name in (("\n", "1 行に 1 件"), (" ", "全部が 1 行")):
        spent = []
        for count in (5000, 20000):
            with Server(command) as server:
                server.initialize()
                before = server.cpu()
                server.send(opened(separator.join(error.replace("#", str(i)) for i in range(count))))
                assert len(published(server.receive(timeout=120))) == count
                spent.append(server.cpu() - before)
        print(f"誤り 5 千件・2 万件（{name}）: CPU {spent[0]:.2f} 秒・{spent[1]:.2f} 秒")
        assert spent[1] < 9 * max(spent[0], 0.3), f"誤りの数に対して線形でない: {spent}"


def unclosed(head, unit, prefix, command):
    """成功する前半が無いか遠い文書（閉じていない括弧など）で、前半探しの解析の量を数える（#294）。

    文書は「頭 + くり返し…」を 1 千・1 万・10 万字にしたもの。開いて診断を受け取り、続けて
    documentSymbol と semanticTokens を頼む（Rust はそれぞれで前半を探す）。見つかる前半の長さ
    （構文の診断の data.indexedThroughCp）が prefix（none なら前半なし）と同じことも確かめる。解析した文書の code point の
    合計が文書の長さに比例すれば線形で、前半を 1 字ずつ全部試すと 2 乗（10 万字で 50 億字）になる。
    時間は共有マシンで揺れるので、量で確かめ、CPU 時間は表示だけにする。
    """
    for length in (1000, 10000, 100000):
        text = (head + unit * (length // max(1, len(unit)) + 1))[:length]
        with tempfile.TemporaryDirectory() as work:
            log = pathlib.Path(work, "parses.log")
            log.touch()
            os.environ["UBNFC_PARSE_LOG"] = str(log)
            try:
                with Server(command) as server:
                    server.initialize()
                    before = server.cpu()
                    server.send(opened(text))
                    diagnostics = published(server.receive(timeout=300))
                    spent = server.cpu() - before
                    indexed = [d["data"]["indexedThroughCp"] for d in diagnostics
                               if "indexedThroughCp" in (d.get("data") or {})]
                    assert diagnostics and indexed == ([] if prefix == "none" else [int(prefix)]), diagnostics[:3]
                    for method in ("textDocument/documentSymbol", "textDocument/semanticTokens/full"):
                        request = server.request(method, {"textDocument": {"uri": URI}})
                        server.send(request)
                        while (answer := server.receive(timeout=300)).get("id") != request["id"]:
                            pass
                        assert "error" not in answer and answer.get("result") is not None, answer
                    server.finish()
            finally:
                del os.environ["UBNFC_PARSE_LOG"]
            sizes = [int(line) for line in log.read_text().split()]
        total = sum(sizes)
        print(f"{length} 字: 解析 {len(sizes)} 回・合計 {total} 字、開いてから診断まで CPU {spent:.2f} 秒")
        assert sizes, "解析の記録が無い（仕掛けが入っていない）"
        # 前半探し 1 回の量は max(2^16, 8 × 長さ)。全文の解析と、探す箇所（診断・索引・字句）の数に余裕を見る。
        assert total <= 64 * length + 2 ** 20, f"解析の量が文書の長さに比例しない: {total} 字"


def main():
    split = sys.argv.index("--")
    args, command = sys.argv[1:split], sys.argv[split + 1:]
    mode = args.pop(0)
    if mode == "fixture":
        fixture(pathlib.Path(args[0]), command, "--record" in args)
    elif mode == "typing":
        typing(command)
    elif mode == "regions":
        regions(pathlib.Path(args[0]), command)
    elif mode == "many":
        many(args[0], command)
    elif mode == "unclosed":
        unclosed(args[0], args[1], args[2], command)
    else:
        raise SystemExit(f"不明な台本: {mode}")


if __name__ == "__main__":
    main()
