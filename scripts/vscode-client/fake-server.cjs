'use strict';
// 同梱 client の試験用の小さな LSP サーバー（#271）。Node.js の標準の機能だけを使う。
// 環境変数:
//   FAKE_LATE=1        shutdown に応えた後、止めたサーバーから遅れて診断（stale）を送る
//   FAKE_EXIT_DELAY=n  exit を受けてから n ms 後に終わる（止め終わるのを待つかの試験）
//   FAKE_UPPER=1       診断の URI を file:///C:/… の形で返す（Windows の URI の試験）
// 引数:
//   --stubborn         initialize に応えず、SIGTERM と exit を無視する（SIGKILL でしか止まらない）
const { encodeFrame, FrameReader } = require(process.env.FAKE_CLIENT);
const opened = new Set();
const send = message => process.stdout.write(encodeFrame({ jsonrpc: '2.0', ...message }));
const log = message => send({ method: 'window/logMessage', params: { type: 3, message } });
const upper = text => process.env.FAKE_UPPER ? text.replace(/^file:\/\/\/([a-z])%3A/i, (_, d) => `file:///${d.toUpperCase()}:`) : text;
const publish = (uri, message) => send({ method: 'textDocument/publishDiagnostics', params: { uri: upper(uri), diagnostics: [
  { range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } }, severity: 2, message, source: 'fake' }] } });

const stubborn = process.argv.includes('--stubborn');
if (stubborn) process.on('SIGTERM', () => log('SIGTERM を無視'));
const reader = new FrameReader(message => {
  const { id, method, params } = message;
  if (stubborn && method !== 'textDocument/didOpen') return;
  switch (method) {
    case 'initialize':
      log(`start ${process.pid}`);
      send({ id, result: { capabilities: { textDocumentSync: 1, hoverProvider: true, codeActionProvider: true,
        executeCommandProvider: { commands: ['fake.fix'] }, completionProvider: { triggerCharacters: ['.'] } },
        serverInfo: { name: 'fake' } } });
      break;
    case 'textDocument/didOpen':
      opened.add(params.textDocument.uri);
      log(`opened ${params.textDocument.uri}`);
      publish(params.textDocument.uri, `from ${process.pid}`);
      break;
    case 'textDocument/didChange':
      log(`changed ${params.textDocument.uri} ${params.textDocument.version} ${params.contentChanges[0].text}`);
      break;
    case 'textDocument/didClose':
      opened.delete(params.textDocument.uri);
      break;
    case 'textDocument/hover':
      send({ id, result: { contents: { kind: 'markdown', value: `hover ${process.pid}` } } });
      break;
    case 'textDocument/completion':
      send({ id, result: { isIncomplete: false, items: [{ label: 'alpha', kind: 14 }, { label: 'beta', kind: 6, insertText: 'beta($1)', insertTextFormat: 2 }] } });
      break;
    case 'textDocument/codeAction': {
      const uri = params.textDocument.uri;
      const edit = version => ({ documentChanges: [{ textDocument: { uri, version },
        edits: [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }, newText: 'x' }] }] });
      send({ id, result: [
        { title: 'Fix', kind: 'quickfix', command: { title: 'Fix', command: 'fake.fix', arguments: [1] } },
        { title: 'Bare', command: 'fake.fix', arguments: [2] },
        { title: 'Stale', kind: 'quickfix', edit: edit(params.context.only ? 1 : 0) },
        { title: 'Current', kind: 'quickfix', edit: edit(null) }] });
      break;
    }
    case 'workspace/executeCommand':
      log(`executed ${params.command} ${JSON.stringify(params.arguments)}`);
      send({ id, result: null });
      break;
    case 'shutdown':
      send({ id, result: null });
      if (process.env.FAKE_LATE) setTimeout(() => { for (const uri of opened) publish(uri, 'stale'); }, 50);
      break;
    case 'exit':
      setTimeout(() => process.exit(0), Number(process.env.FAKE_EXIT_DELAY || 0));
      break;
    default:
      if (id !== undefined && method !== undefined) send({ id, error: { code: -32601, message: method } });
  }
}, error => { process.stderr.write(String(error)); });
process.stdin.on('data', chunk => reader.push(chunk));
process.stdin.on('end', () => process.exit(1));
