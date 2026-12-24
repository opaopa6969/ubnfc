'use strict';
// VS Code の API と Chrome DevTools Protocol（CDP）で実機を操作する部品。npm の依存は使わない。
const fs = require('fs');
const path = require('path');
const vscode = require('vscode');

const env = process.env;
const OUT = env.UBNFC_CHECK_OUT;
const WORK = env.UBNFC_CHECK_WORK;
const TAG = env.UBNFC_CHECK_TAG;
const results = [];
const sleep = ms => new Promise(done => setTimeout(done, ms));

function say(line) { fs.appendFileSync(path.join(OUT, `${TAG}.log`), line + '\n'); }

function record(item, ok, observed) {
  results.push({ item, ok, observed });
  say(`${ok === true ? 'OK  ' : ok === null ? 'INFO' : 'NG  '} ${item}\n     ${JSON.stringify(observed)}`);
  fs.writeFileSync(path.join(OUT, `${TAG}.json`), JSON.stringify(results, null, 1) + '\n');
}

/** 1 項目を確かめる。例外も NG として残し、次の項目へ進む。 */
async function check(item, body) {
  try {
    const { ok, observed } = await body();
    record(item, ok, observed);
  } catch (error) {
    record(item, false, `例外: ${error && error.stack || error}`);
  }
}

async function until(what, probe, ms = 8000) {
  const end = Date.now() + ms;
  for (;;) {
    const value = await probe();
    if (value) return value;
    if (Date.now() > end) throw new Error(`時間切れ: ${what}`);
    await sleep(100);
  }
}

// ---- CDP ----------------------------------------------------------------

let socket;
let serial = 0;
const pending = new Map();

async function connect() {
  const target = await until('CDP の画面', async () => {
    const list = await (await fetch(`http://127.0.0.1:${env.UBNFC_CHECK_PORT}/json`)).json();
    return list.find(item => item.type === 'page' && /workbench/.test(item.url));
  });
  socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => { socket.onopen = done; socket.onerror = () => fail(new Error('CDP に接続できない')); });
  socket.onmessage = event => {
    const message = JSON.parse(event.data);
    const waiter = pending.get(message.id);
    if (!waiter) return;
    pending.delete(message.id);
    if (message.error) waiter.fail(new Error(JSON.stringify(message.error))); else waiter.done(message.result);
  };
  // 窓を並べて動かしても、hover や候補が焦点の移動で閉じないようにする。
  await cdp('Emulation.setFocusEmulationEnabled', { enabled: true });
}

function cdp(method, params = {}) {
  return new Promise((done, fail) => {
    const id = ++serial;
    pending.set(id, { done, fail });
    socket.send(JSON.stringify({ id, method, params }));
  });
}

async function shot(name) {
  await sleep(350);
  const { data } = await cdp('Page.captureScreenshot', { format: 'png' });
  fs.writeFileSync(path.join(OUT, `${TAG}-${name}.png`), Buffer.from(data, 'base64'));
}

/** 画面（renderer）の DOM を読む。 */
async function dom(expression) {
  const answer = await cdp('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (answer.exceptionDetails) throw new Error(JSON.stringify(answer.exceptionDetails));
  return answer.result.value;
}

/** 見えている要素の文字列。 */
const visible = selector => dom(`[...document.querySelectorAll(${JSON.stringify(selector)})]
  .filter(e => e.getClientRects().length && getComputedStyle(e).visibility !== 'hidden')
  .map(e => e.innerText || e.textContent)`);

const KEYS = {
  Enter: [13, '\r'], Escape: [27], F9: [120], F10: [121], F11: [122], F12: [123], F2: [113], F5: [116],
  ArrowDown: [40], ArrowUp: [38], ArrowLeft: [37], ArrowRight: [39], Backspace: [8], Space: [32, ' ']
};
/** 実際のキー入力。modifiers は Alt=1, Ctrl=2, Shift=8 の和。 */
async function key(name, modifiers = 0) {
  const [code, text] = KEYS[name] || [name.toUpperCase().charCodeAt(0)];
  const base = { key: name === 'Space' ? ' ' : name, code: KEYS[name] ? name : `Key${name.toUpperCase()}`,
    windowsVirtualKeyCode: code, nativeVirtualKeyCode: code, modifiers };
  await cdp('Input.dispatchKeyEvent', { type: text && !modifiers ? 'keyDown' : 'rawKeyDown', ...(text && !modifiers ? { text } : {}), ...base });
  await cdp('Input.dispatchKeyEvent', { type: 'keyUp', ...base });
  await sleep(150);
}

/** 1 文字ずつ打つ（トリガー文字の動作を通す）。 */
async function type(text) {
  for (const character of text) {
    if (character === '\n') await key('Enter');
    else await cdp('Input.dispatchKeyEvent', { type: 'char', text: character });
    await sleep(40);
  }
}

async function mouse(x, y, { button = 'left', move = false } = {}) {
  await cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
  if (move) return;
  await cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button, clickCount: 1 });
  await cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button, clickCount: 1 });
  await sleep(250);
}

const box = expression => dom(`(() => { const e = ${expression}; if (!e) return null;
  const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);

// ---- 編集画面 --------------------------------------------------------------

const file = name => vscode.Uri.file(path.join(WORK, name));
function write(name, text) { fs.writeFileSync(path.join(WORK, name), text); return file(name); }

async function open(uri) {
  const document = await vscode.workspace.openTextDocument(uri);
  const editor = await vscode.window.showTextDocument(document, { preview: false });
  await vscode.commands.executeCommand('workbench.action.focusActiveEditorGroup');
  return editor;
}

/** n 番目（0 始まり）の needle の、delta 文字先の位置。 */
function at(document, needle, n = 0, delta = 0) {
  let index = -1;
  for (let i = 0; i <= n; i++) index = document.getText().indexOf(needle, index + 1);
  if (index < 0) throw new Error(`入力に ${needle} がない`);
  return document.positionAt(index + delta);
}

function caret(editor, position) {
  editor.selection = new vscode.Selection(position, position);
  editor.revealRange(new vscode.Range(position, position), vscode.TextEditorRevealType.InCenterIfOutsideViewport);
}

async function replaceAll(editor, text) {
  const all = new vscode.Range(new vscode.Position(0, 0), editor.document.lineAt(editor.document.lineCount - 1).range.end);
  if (!await editor.edit(edit => edit.replace(all, text))) throw new Error('編集できない');
}

const p = position => `${position.line + 1}:${position.character + 1}`;
const r = range => `${p(range.start)}-${p(range.end)}`;
const run = (command, ...args) => vscode.commands.executeCommand(command, ...args);
const diagnostics = uri => vscode.languages.getDiagnostics(uri).map(d => ({
  severity: vscode.DiagnosticSeverity[d.severity], range: r(d.range), message: d.message, code: d.code
}));
const hoverText = hovers => hovers.flatMap(h => h.contents.map(c => typeof c === 'string' ? c : c.value)).join('\n');
const label = item => typeof item.label === 'string' ? item.label : item.label.label;

async function definitions(uri, position) {
  const found = await run('vscode.executeDefinitionProvider', uri, position);
  return found.map(item => ({ file: path.basename((item.targetUri || item.uri).path), range: r(item.targetSelectionRange || item.targetRange || item.range) }));
}

// ---- プロセスと出力チャネル ---------------------------------------------------

/** この VS Code の子孫のうち、生成サーバーの起動行。 */
function servers(pattern) {
  const marker = `UBNFC_CHECK_TAG=${TAG}\0`;
  const found = [];
  for (const pid of fs.readdirSync('/proc').filter(name => /^\d+$/.test(name))) {
    try {
      const command = fs.readFileSync(`/proc/${pid}/cmdline`, 'utf8').split('\0').filter(Boolean);
      if (!pattern.test(command.join(' ')) || /\/code$/.test(command[0])) continue;
      if (!(fs.readFileSync(`/proc/${pid}/environ`, 'utf8') + '\0').includes(marker)) continue;
      found.push({ pid: Number(pid), command: command.join(' ') });
    } catch { /* 終了した・読めないプロセスは対象でない */ }
  }
  return found;
}

/** 出力チャネルの内容（VS Code が user-data/logs に写すファイル）。 */
function channel(name) {
  const texts = [];
  (function walk(directory) {
    for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
      const full = path.join(directory, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (entry.name.endsWith('.log') && entry.name.includes(name)) texts.push([fs.statSync(full).mtimeMs, fs.readFileSync(full, 'utf8')]);
    }
  })(path.join(env.UBNFC_CHECK_USER, 'logs'));
  return texts.sort((a, b) => a[0] - b[0]).map(item => item[1]).join('\n');
}

// ---- デバッグ ---------------------------------------------------------------

/** VS Code と DAP サーバーの間の実際のメッセージ。 */
const wire = [];
function watchDebug() {
  return vscode.debug.registerDebugAdapterTrackerFactory('*', {
    createDebugAdapterTracker: () => ({
      onWillReceiveMessage: message => wire.push({ to: 'server', ...message }),
      onDidSendMessage: message => wire.push({ to: 'client', ...message }),
      onError: error => wire.push({ to: 'client', type: 'error', message: String(error) }),
      onExit: code => wire.push({ to: 'client', type: 'exit', code })
    })
  });
}
const events = (name, from = 0) => wire.slice(from).filter(m => m.type === 'event' && m.event === name);
const responses = (name, from = 0) => wire.slice(from).filter(m => m.type === 'response' && m.command === name);

/** action の後に来る stopped または terminated を待つ。 */
async function settle(action, ms = 8000) {
  const from = wire.length;
  await action();
  const event = await until('停止または終了', () => wire.slice(from).find(m => m.type === 'event' && /^(stopped|terminated)$/.test(m.event)), ms);
  await sleep(500);
  return event.event === 'stopped' ? event.body.reason : 'terminated';
}

async function stack() {
  const session = vscode.debug.activeDebugSession;
  if (!session) return [];
  const answer = await session.customRequest('stackTrace', { threadId: 1 });
  return answer.stackFrames.map(f => ({ id: f.id, name: f.name, line: f.line, column: f.column, endLine: f.endLine, endColumn: f.endColumn }));
}
const top = async () => { const [f] = await stack(); return f ? `${f.name} ${f.line}:${f.column}` : 'なし'; };

async function scopes(frameId) {
  const session = vscode.debug.activeDebugSession;
  const out = {};
  for (const scope of (await session.customRequest('scopes', { frameId })).scopes)
    out[scope.name] = (await session.customRequest('variables', { variablesReference: scope.variablesReference }))
      .variables.map(v => `${v.name}=${v.value}`);
  return out;
}

async function request(name, args) {
  try { return { ok: true, body: await vscode.debug.activeDebugSession.customRequest(name, args) }; }
  catch (error) { return { ok: false, message: error.message }; }
}

const launch = (type, uri, extra = {}) => vscode.debug.startDebugging(undefined,
  { type, request: 'launch', name: '実機確認', program: uri.fsPath, stopOnEntry: true, ...extra });

async function stopDebug() {
  if (vscode.debug.activeDebugSession) {
    await vscode.debug.stopDebugging();
    await until('デバッグの終了', () => !vscode.debug.activeDebugSession);
  }
  await sleep(300);
}
function clearBreakpoints() { vscode.debug.removeBreakpoints(vscode.debug.breakpoints); }
function breakpoint(uri, line, column, { condition, hit, log } = {}) {
  const item = new vscode.SourceBreakpoint(new vscode.Location(uri, new vscode.Position(line - 1, (column || 1) - 1)), true, condition, hit, log);
  vscode.debug.addBreakpoints([item]);
  return item;
}

/** Watch に式を足す。焦点が他へ移ることがあるので、入力欄を押してから打ち、入った文字を照合する。 */
async function addWatch(text) {
  await run('workbench.view.debug');
  await sleep(500);
  await run('workbench.debug.viewlet.action.addWatchExpression');
  const at = await until('入力欄', () => box(`document.querySelector('.debug-watch input')`));
  await mouse(at.x, at.y);
  await type(text);
  await until('式の入力', () => dom(`document.querySelector('.debug-watch input')?.value === ${JSON.stringify(text)}`));
  await key('Enter');
  await until('Watch の行', async () => (await visible('.debug-watch .monaco-list-row')).some(row => row.includes(text)));
  await sleep(700);
}

/** カーソルを置き、画面（ステータスバー）に反映されるまで待つ。 */
async function place(editor, position) {
  caret(editor, position);
  // 桁の表示は VS Code が全角や tab を数えるので、行だけを必ず照合し、桁は同じ選択を待つ。
  await until(`カーソル ${p(position)}`, async () => editor.selection.active.isEqual(position)
    && (await visible('#status\\.editor\\.selection')).some(s => s.includes(`Ln ${position.line + 1},`)));
  await sleep(300);
}

/** 位置を選んでから F12 などを押す。 */
async function pressAt(uri, position, name, modifiers = 0) {
  await place(await open(uri), position);
  await key(name, modifiers);
  await sleep(500);
  return vscode.window.activeTextEditor;
}

module.exports = { addWatch, place, pressAt, vscode, fs, path, env, OUT, WORK, TAG, results, sleep, say, record, check, until, connect, cdp, shot, dom,
  visible, key, type, mouse, box, file, write, open, at, caret, replaceAll, p, r, run, diagnostics, hoverText, label,
  definitions, servers, channel, wire, watchDebug, events, responses, settle, stack, top, scopes, request, launch,
  stopDebug, clearBreakpoints, breakpoint };
