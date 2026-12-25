'use strict';
// ubnfc が VSIX に同梱する、言語によらない VS Code の client（#271）。
// VS Code の API と Node.js の標準の機能だけで書く。vscode-languageclient などの npm の package は使わない。
// 生成サーバーを stdio で起動し、LSP の Content-Length の frame を読み書きして、VS Code の provider へつなぐ。
//
// 言語ごとの値は、同じフォルダーの ubnfc-client.json（`ubnfc-lsp --emit-vsix` が書く）から読む:
//   languageId    文書の languageId
//   section       設定の接頭辞（<section>.java.path など）
//   name          出力チャネルと通知に出す名前
//   serverJar     拡張のフォルダーからの相対パス（server.jarPath が空のとき使う）
//   dapMainClass  文法デバッガの main class（無ければ DAP を登録しない）
//   lspMainClass  LSP の main class（jar の Main-Class。server.classpath があるときは -jar の代わりに使う）
//   javaVersion   サーバーに要る Java の版（既定 21）
//
// 手で直さない。生成器の resource（ubnfc-lsp/src/main/resources/vscode-client/extension.js）が正本。
const childProcess = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

let vscode; // 試験では require しない部品だけを使えるよう、使うときに読む。
function api() { return vscode || (vscode = require('vscode')); }

// ---- 利用者に見せる文（#297） ----------------------------------------------------------

/**
 * 出力チャネル・通知・設定の誤りに出す文。鍵 → [日本語, 英語]。{0} {1} … は引数で、両方の言語で同じ番号を使う。
 * 言語は VS Code の表示言語（vscode.env.language）で選ぶ。en で始まれば英語、それ以外（無い・知らない言語）は日本語。
 * package.json の説明とコマンドの題は、VS Code が package.nls.json（日本語）と package.nls.en.json（英語）から選ぶ。
 */
const MESSAGES = {
  frameWithoutLength: ['Content-Length のない frame: {0}', 'Frame without Content-Length: {0}'],
  unreadableFrame: ['受け取れない frame: {0}', 'Cannot read a frame: {0}'],
  javaInstead: ['PATH の java は {0} なので、{1}（{2}）を使う', 'The java on PATH is version {0}, so {1} ({2}) is used'],
  javaMissingInstead: ['PATH に java が見つからないので、{0}（{1}）を使う', 'No java is on PATH, so {0} ({1}) is used'],
  javaNotFound: ['Java {0} 以上が見つからない（PATH の java: {1}）。{0} 以上の java を java.path に設定してください',
    'Java {0} or later was not found (java on PATH: {1}). Set a java of version {0} or later in java.path'],
  none: ['なし', 'none'],
  processFailed: ['サーバー（pid {0}）の操作に失敗: {1}', 'An operation on the server (pid {0}) failed: {1}'],
  serverEnded: ['サーバーが終わった', 'The server has ended'],
  serverNotRunning: ['サーバーが動いていない', 'The server is not running'],
  superseded: ['次の起動・停止を頼まれた', 'The next start or stop was requested'],
  scheduleFailed: ['起動・停止の失敗: {0}', 'Failed to start or stop: {0}'],
  starting: ['起動: {0}', 'Starting: {0}'],
  stoppedServer: ['止めたサーバー', 'The server was stopped'],
  initializeTimeout: ['{0} 秒たっても応えない', 'No answer after {0} seconds'],
  initializeFailed: ['initialize に失敗: {0}', 'initialize failed: {0}'],
  cannotStop: ['サーバー（pid {0}）を止められない', 'Cannot stop the server (pid {0})'],
  forceStop: ['サーバー（pid {0}）が終わらないので止める', 'The server (pid {0}) does not exit, so it is stopped'],
  cannotStart: ['サーバーを起動できない: {0}', 'Cannot start the server: {0}'],
  exited: ['サーバーが終わった（code {0}）', 'The server has exited (code {0})'],
  exitedWith: ['サーバーが終わった（code {0}、{1}）', 'The server has exited (code {0}, {1})'],
  gaveUp: ['{0}: サーバーが 3 分で 5 回終わったので、再起動をやめました。出力チャネルを見てください',
    '{0}: The server exited 5 times in 3 minutes, so it is no longer restarted. See the output channel'],
  staleVersion: ['{0} の版が変わっている', 'The version of {0} has changed'],
  unsupportedRequest: ['未対応の要求: {0}', 'Unsupported request: {0}'],
  cannotRename: ['ここは名前を変えられません', 'This cannot be renamed'],
  stringArray: ['{0} は文字列の配列にしてください', 'Make {0} an array of strings'],
  absoluteClasspath: ['{0}.server.classpath は絶対パスにしてください: {1}', 'Make {0}.server.classpath an absolute path: {1}'],
  classpathDelimiter: ['{0}.server.classpath の 1 つの要素に区切りの「{1}」を含められません（jar ごとに要素を分けてください）: {2}',
    'An element of {0}.server.classpath cannot contain the delimiter "{1}" (use one element per jar): {2}'],
  lspMainClass: ['{0}.server.classpath を使うには LSP の main class が要ります（ubnfc-client.json の lspMainClass。--emit-vsix で組み直してください）',
    '{0}.server.classpath needs the main class of the LSP server (lspMainClass in ubnfc-client.json; rebuild with --emit-vsix)'],
  dapMainClass: ['DAP の main class がありません（ubnfc-client.json の dapMainClass）', 'There is no main class for DAP (dapMainClass in ubnfc-client.json)'],
  rustPath: ['Rust の {0} の実行ファイルを {1}.rust.{2}Path に絶対パスで設定してください',
    'Set the absolute path of the Rust {0} executable in {1}.rust.{2}Path'],
  debuggerNotRegistered: ['文法デバッガを登録できない（package.json の contributes.debuggers に {0} があるか確かめてください）: {1}',
    'Cannot register the grammar debugger (check that contributes.debuggers in package.json has {0}): {1}']
};

/** VS Code の表示言語。VS Code の外（試験で部品だけを使うとき）では無い。 */
function displayLanguage() {
  try { return api().env.language; } catch { return undefined; }
}

/** 言語タグから文の言語を選ぶ。en・en-US などは 1（英語）、それ以外は 0（日本語）。 */
function languageIndex(tag) {
  return typeof tag === 'string' && tag.split(/[-_]/)[0].toLowerCase() === 'en' ? 1 : 0;
}

/** 選んだ言語の文。{0} {1} … に引数を入れる。引数の中の {0} は置き換えない。 */
function message(key, ...args) {
  return MESSAGES[key][languageIndex(displayLanguage())].replace(/\{(\d)\}/g, (_, i) => String(args[Number(i)]));
}

// ---- 言語によらない小さな部品（試験から直接呼ぶ） -------------------------------------

/**
 * `java -version` の出力から版の数を取る。先頭の行とは決めつけない（`Picked up JAVA_TOOL_OPTIONS…` が先に出ることがある）。
 * 1.8.0_392 は 8、21.0.9 は 21、17-ea は 17。読めなければ null。
 */
function parseJavaVersion(output) {
  const lines = String(output || '').split(/\r?\n/).filter(line => !/^\s*(Picked up|NOTE:)/.test(line));
  for (const pattern of [/^\s*\S+\s+version\s+"([^"]+)"/, /\bversion\s+"([^"]+)"/]) {
    for (const line of lines) {
      const found = pattern.exec(line);
      if (!found) continue;
      const parts = found[1].split(/[.\-+_]/);
      const major = Number(parts[0] === '1' && parts.length > 1 ? parts[1] : parts[0]);
      if (Number.isInteger(major) && major > 0) return major;
    }
  }
  return null;
}

/**
 * URI を比べるための鍵。Windows の VS Code は `file:///c%3A/…`（小文字のドライブと %3A）を使い、
 * サーバーが `file:///C:/…` で返すことがあるので、ドライブの文字と %3A の違いをならす。
 */
function uriKey(uri) {
  let text = String(uri);
  const drive = /^file:\/\/\/([A-Za-z])(?::|%3A)/i.exec(text);
  if (drive) text = `file:///${drive[1].toLowerCase()}%3A${text.slice(drive[0].length)}`;
  return text;
}

/** LSP の frame を 1 つ作る。長さは UTF-8 の byte 数。 */
function encodeFrame(message) {
  const body = Buffer.from(JSON.stringify(message), 'utf8');
  return Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, 'ascii'), body]);
}

/** 届いた byte 列から frame を切り出す。途中で切れた frame は次の push まで持つ。 */
class FrameReader {
  constructor(onMessage, onError) { this.buffer = Buffer.alloc(0); this.onMessage = onMessage; this.onError = onError; }
  push(chunk) {
    this.buffer = this.buffer.length ? Buffer.concat([this.buffer, chunk]) : chunk;
    for (;;) {
      const end = this.buffer.indexOf('\r\n\r\n');
      if (end < 0) return;
      const header = this.buffer.subarray(0, end).toString('ascii');
      const length = /(?:^|\r\n)Content-Length:\s*(\d+)/i.exec(header);
      if (!length) { this.buffer = Buffer.alloc(0); this.onError(new Error(message('frameWithoutLength', header))); return; }
      const total = end + 4 + Number(length[1]);
      if (this.buffer.length < total) return;
      const body = this.buffer.subarray(end + 4, total).toString('utf8');
      this.buffer = this.buffer.subarray(total);
      let message;
      try { message = JSON.parse(body); } catch (error) { this.onError(error); continue; }
      this.onMessage(message);
    }
  }
}

// ---- Java を探す ---------------------------------------------------------------------

function javaVersionOf(command) {
  return new Promise(resolve => {
    try {
      childProcess.execFile(command, ['-version'], { timeout: 15000, windowsHide: true },
        (error, stdout, stderr) => resolve(error && !stderr && !stdout ? null : parseJavaVersion(`${stderr}\n${stdout}`)));
    } catch { resolve(null); }
  });
}

/** よくある置き場所の java。存在するものだけを返す。 */
function javaCandidates() {
  const exe = process.platform === 'win32' ? 'java.exe' : 'java';
  const found = [];
  const add = file => { try { if (fs.statSync(file).isFile() && !found.includes(file)) found.push(file); } catch { /* 無い */ } };
  const each = (dir, suffix) => { try { for (const name of fs.readdirSync(dir)) add(path.join(dir, name, ...suffix, exe)); } catch { /* 無い */ } };
  for (const variable of ['JAVA_HOME', 'JDK_HOME']) if (process.env[variable]) add(path.join(process.env[variable], 'bin', exe));
  const home = os.homedir();
  if (process.platform === 'win32') {
    for (const root of [process.env.ProgramFiles, process.env['ProgramFiles(x86)'], process.env.LOCALAPPDATA && path.join(process.env.LOCALAPPDATA, 'Programs')]) {
      if (!root) continue;
      for (const vendor of ['Java', 'Eclipse Adoptium', 'Zulu', 'Microsoft', 'Amazon Corretto', 'BellSoft', 'Semeru', 'OpenJDK']) each(path.join(root, vendor), ['bin']);
    }
  } else if (process.platform === 'darwin') {
    for (const root of ['/Library/Java/JavaVirtualMachines', path.join(home, 'Library/Java/JavaVirtualMachines')]) each(root, ['Contents', 'Home', 'bin']);
    for (const root of ['/opt/homebrew/opt', '/usr/local/opt']) each(root, ['bin']);
  } else {
    for (const root of ['/usr/lib/jvm', '/usr/java', '/opt/java', '/opt/jdk']) each(root, ['bin']);
  }
  each(path.join(home, '.sdkman', 'candidates', 'java'), ['bin']);
  each(path.join(home, '.jdks'), ['bin']);
  return found;
}

/**
 * 使う java を決める。設定で明示されたものはそのまま使う。既定の `java` が古いか無いときは、
 * よくある置き場所から要る版以上で一番新しいものを探す。見つからなければ `java` のまま（起動の誤りで知らせる）。
 */
async function resolveJava(configured, minimum, log) {
  if (configured && configured !== 'java') return configured;
  const onPath = await javaVersionOf('java');
  if (onPath !== null && onPath >= minimum) return 'java';
  let best = null;
  for (const candidate of javaCandidates()) {
    const version = await javaVersionOf(candidate);
    if (version !== null && version >= minimum && (!best || version > best.version)) best = { candidate, version };
  }
  if (best) {
    log(onPath === null ? message('javaMissingInstead', best.candidate, best.version) : message('javaInstead', onPath, best.candidate, best.version));
    return best.candidate;
  }
  log(message('javaNotFound', minimum, onPath === null ? message('none') : onPath));
  return 'java';
}

/** JVM の標準出力・標準エラーを UTF-8 にする（日本語の Windows の既定は MS932）。 */
const UTF8_JVM = ['-Dfile.encoding=UTF-8', '-Dstdout.encoding=UTF-8', '-Dstderr.encoding=UTF-8'];

// ---- サーバーとの接続 ----------------------------------------------------------------

/** 1 回の起動。止めた後に届いたものは、持ち主（LanguageClient）が捨てる。 */
class Connection {
  constructor(command, args, handlers) {
    this.handlers = handlers;
    this.pending = new Map();
    this.nextId = 1;
    this.exited = false;
    this.exitWaiters = [];
    this.process = childProcess.spawn(command, args, { stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true });
    const reader = new FrameReader(message => this.receive(message), error => handlers.log(message('unreadableFrame', error.message)));
    this.process.stdout.on('data', chunk => reader.push(chunk));
    this.process.stderr.on('data', chunk => handlers.log(chunk.toString('utf8').replace(/\s+$/, '')));
    this.process.stdin.on('error', () => { /* 終わったサーバーへの書き込み。exit で扱う */ });
    // 起動に失敗すると pid がなく、exit は来ない。そのときだけ error を終わりとして扱う
    // （pid があるときの error は kill などの失敗で、プロセスはまだ動いている）。
    this.process.on('error', error => {
      if (this.process.pid === undefined) this.finish(null, error);
      else handlers.log(message('processFailed', this.process.pid, error.message));
    });
    this.process.on('exit', (code, signal) => this.finish(code, signal));
  }

  get pid() { return this.process.pid; }

  finish(code, reason) {
    if (this.exited) return;
    this.exited = true;
    for (const { reject } of this.pending.values()) reject(new Error(message('serverEnded')));
    this.pending.clear();
    for (const waiter of this.exitWaiters) waiter();
    this.handlers.exit(code, reason);
  }

  waitExit(milliseconds) {
    if (this.exited) return Promise.resolve(true);
    return new Promise(resolve => {
      const timer = setTimeout(() => resolve(false), milliseconds);
      this.exitWaiters.push(() => { clearTimeout(timer); resolve(true); });
    });
  }

  send(message) {
    if (this.exited || !this.process.stdin.writable) return false;
    this.process.stdin.write(encodeFrame({ jsonrpc: '2.0', ...message }));
    return true;
  }

  notify(method, params) { this.send({ method, params }); }

  request(method, params, token) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      if (!this.send({ id, method, params })) { reject(new Error(message('serverNotRunning'))); return; }
      this.pending.set(id, { resolve, reject });
      if (token) token.onCancellationRequested(() => {
        if (!this.pending.delete(id)) return;
        this.notify('$/cancelRequest', { id });
        resolve(null);
      });
    });
  }

  receive(message) {
    if (message.id !== undefined && message.method === undefined) {
      const waiter = this.pending.get(message.id);
      if (!waiter) return;
      this.pending.delete(message.id);
      if (message.error) waiter.reject(Object.assign(new Error(message.error.message), { code: message.error.code }));
      else waiter.resolve(message.result === undefined ? null : message.result);
    } else if (message.id !== undefined) {
      Promise.resolve().then(() => this.handlers.request(message.method, message.params))
        .then(result => this.send({ id: message.id, result: result === undefined ? null : result }),
          error => this.send({ id: message.id, error: { code: error.code || -32603, message: String(error.message || error) } }));
    } else {
      this.handlers.notify(message.method, message.params);
    }
  }

  /** 待っている要求をすべて失敗にする（初期化に応えないサーバーで、起動の列が詰まらないように）。 */
  abandon(reason) {
    for (const { reject } of this.pending.values()) reject(Object.assign(new Error(reason), { code: -32800 }));
    this.pending.clear();
  }

  kill(signal) { try { this.process.kill(signal); } catch { /* 終わっている */ } }

  /** 止める。SIGTERM で 3 秒待っても終わらなければ SIGKILL で止め、終わるのを待つ。終わったら true。 */
  async terminate() {
    if (this.exited || this.process.pid === undefined) return true;
    this.kill();
    if (await this.waitExit(3000)) return true;
    this.kill('SIGKILL');
    return this.waitExit(5000);
  }
}

// ---- LSP と VS Code の型の変換 ---------------------------------------------------------

const DOCUMENT_SCHEMES = ['file', 'untitled'];
const INITIALIZE_TIMEOUT = 60000;

function position(p) { return new (api().Position)(p.line, p.character); }
function range(r) { return new (api().Range)(position(r.start), position(r.end)); }
function lspPosition(p) { return { line: p.line, character: p.character }; }
function lspRange(r) { return { start: lspPosition(r.start), end: lspPosition(r.end) }; }
function uri(text) { return api().Uri.parse(text); }
function kind(value, offset = 1) { return typeof value === 'number' ? value - offset : undefined; }

function markdown(content) {
  const { MarkdownString } = api();
  if (content === undefined || content === null) return undefined;
  if (typeof content === 'string') return new MarkdownString(content);
  if (Array.isArray(content)) {
    const parts = content.map(markdown).filter(Boolean);
    return parts.length ? parts.reduce((all, part) => all.appendMarkdown(`\n\n${part.value}`)) : undefined;
  }
  if (content.kind === 'plaintext') return new MarkdownString().appendText(content.value);
  if (content.kind === 'markdown') return new MarkdownString(content.value);
  if (content.language !== undefined) return new MarkdownString().appendCodeblock(content.value, content.language);
  return undefined;
}

function documentation(value) { return typeof value === 'string' ? value : markdown(value); }

const original = new WeakMap(); // vscode.Diagnostic → サーバーが送った LSP の Diagnostic

function diagnostic(d) {
  const v = api();
  const severity = [undefined, v.DiagnosticSeverity.Error, v.DiagnosticSeverity.Warning, v.DiagnosticSeverity.Information, v.DiagnosticSeverity.Hint][d.severity || 1];
  const out = new v.Diagnostic(range(d.range), d.message, severity === undefined ? v.DiagnosticSeverity.Error : severity);
  if (d.source) out.source = d.source;
  if (d.code !== undefined && d.code !== null)
    out.code = d.codeDescription && d.codeDescription.href ? { value: d.code, target: uri(d.codeDescription.href) } : d.code;
  if (Array.isArray(d.tags)) out.tags = d.tags.map(t => t === 1 ? v.DiagnosticTag.Unnecessary : t === 2 ? v.DiagnosticTag.Deprecated : undefined).filter(t => t !== undefined);
  if (Array.isArray(d.relatedInformation))
    out.relatedInformation = d.relatedInformation.map(r => new v.DiagnosticRelatedInformation(new v.Location(uri(r.location.uri), range(r.location.range)), r.message));
  original.set(out, d);
  return out;
}

function lspDiagnostic(d) {
  if (original.has(d)) return original.get(d);
  const v = api();
  const severity = { [v.DiagnosticSeverity.Error]: 1, [v.DiagnosticSeverity.Warning]: 2, [v.DiagnosticSeverity.Information]: 3, [v.DiagnosticSeverity.Hint]: 4 }[d.severity];
  return { range: lspRange(d.range), message: d.message, severity, source: d.source,
    code: d.code && typeof d.code === 'object' ? d.code.value : d.code };
}

function textEdit(e) { return api().TextEdit.replace(range(e.range), e.newText); }

function workspaceEdit(edit) {
  const v = api();
  const out = new v.WorkspaceEdit();
  if (!edit) return out;
  if (Array.isArray(edit.documentChanges)) {
    for (const change of edit.documentChanges) {
      if (change.kind === 'create') out.createFile(uri(change.uri), change.options);
      else if (change.kind === 'rename') out.renameFile(uri(change.oldUri), uri(change.newUri), change.options);
      else if (change.kind === 'delete') out.deleteFile(uri(change.uri), change.options);
      else for (const e of change.edits || []) out.replace(uri(change.textDocument.uri), range(e.range), e.newText);
    }
  } else if (edit.changes) {
    for (const [target, edits] of Object.entries(edit.changes)) for (const e of edits) out.replace(uri(target), range(e.range), e.newText);
  }
  return out;
}

/** documentChanges の版が、開いている文書の今の版と違えば、その URI を返す（古い位置を書き換えないため）。 */
function staleVersion(edit) {
  if (!edit || !Array.isArray(edit.documentChanges)) return null;
  for (const change of edit.documentChanges) {
    const version = change.textDocument && change.textDocument.version;
    if (version === undefined || version === null) continue;
    const key = uriKey(change.textDocument.uri);
    const open = api().workspace.textDocuments.find(d => uriKey(d.uri.toString()) === key);
    if (open && open.version !== version) return change.textDocument.uri;
  }
  return null;
}

/**
 * サーバーの command を、VS Code の command にする。サーバーの command の名前は拡張どうしで重なりうるので、
 * client ごとの 1 つの VS Code の command（workspace/executeCommand を送る）に通す。
 */
function command(c, id) {
  return { title: c.title, command: id, arguments: [c.command, ...(c.arguments || [])] };
}

function location(l) {
  const v = api();
  if (l.targetUri !== undefined) return { targetUri: uri(l.targetUri), targetRange: range(l.targetRange),
    targetSelectionRange: range(l.targetSelectionRange || l.targetRange), originSelectionRange: l.originSelectionRange && range(l.originSelectionRange) };
  return new v.Location(uri(l.uri), range(l.range));
}

function locations(result) {
  if (!result) return [];
  return (Array.isArray(result) ? result : [result]).map(location);
}

function completionItem(item) {
  const v = api();
  const out = new v.CompletionItem(item.labelDetails ? { label: item.label, ...item.labelDetails } : item.label, kind(item.kind));
  if (item.detail) out.detail = item.detail;
  if (item.documentation) out.documentation = documentation(item.documentation);
  if (item.sortText) out.sortText = item.sortText;
  if (item.filterText) out.filterText = item.filterText;
  if (item.preselect) out.preselect = true;
  if (item.deprecated || (Array.isArray(item.tags) && item.tags.includes(1))) out.tags = [v.CompletionItemTag.Deprecated];
  if (Array.isArray(item.commitCharacters)) out.commitCharacters = item.commitCharacters;
  const snippet = text => item.insertTextFormat === 2 ? new v.SnippetString(text) : text;
  if (item.textEdit) {
    out.insertText = snippet(item.textEdit.newText);
    out.range = item.textEdit.range ? range(item.textEdit.range)
      : { inserting: range(item.textEdit.insert), replacing: range(item.textEdit.replace) };
  } else if (item.insertText !== undefined) {
    out.insertText = snippet(item.insertText);
  }
  if (Array.isArray(item.additionalTextEdits)) out.additionalTextEdits = item.additionalTextEdits.map(textEdit);
  return out;
}

function documentSymbol(s) {
  const v = api();
  if (s.location) return new v.SymbolInformation(s.name || ' ', kind(s.kind) || 0, s.containerName || '', location(s.location));
  const whole = range(s.range);
  let selection = range(s.selectionRange || s.range);
  if (!whole.contains(selection)) selection = whole; // VS Code は外れた selectionRange を例外にする。
  const out = new v.DocumentSymbol(s.name || ' ', s.detail || '', kind(s.kind) || 0, whole, selection);
  out.children = (s.children || []).map(documentSymbol);
  return out;
}

function inlayHint(h) {
  const v = api();
  const label = typeof h.label === 'string' ? h.label : h.label.map(part => {
    const out = new v.InlayHintLabelPart(part.value);
    if (part.tooltip) out.tooltip = documentation(part.tooltip);
    if (part.location) out.location = location(part.location);
    return out;
  });
  const out = new v.InlayHint(position(h.position), label, h.kind === 1 ? v.InlayHintKind.Type : h.kind === 2 ? v.InlayHintKind.Parameter : undefined);
  if (h.tooltip) out.tooltip = documentation(h.tooltip);
  if (h.paddingLeft) out.paddingLeft = true;
  if (h.paddingRight) out.paddingRight = true;
  if (Array.isArray(h.textEdits)) out.textEdits = h.textEdits.map(textEdit);
  return out;
}

function signatureHelp(help) {
  const v = api();
  if (!help) return undefined;
  const out = new v.SignatureHelp();
  out.signatures = (help.signatures || []).map(s => {
    const sig = new v.SignatureInformation(s.label, documentation(s.documentation));
    sig.parameters = (s.parameters || []).map(p => new v.ParameterInformation(p.label, documentation(p.documentation)));
    if (s.activeParameter !== undefined) sig.activeParameter = s.activeParameter;
    return sig;
  });
  out.activeSignature = help.activeSignature || 0;
  out.activeParameter = help.activeParameter || 0;
  return out;
}

const CLIENT_CAPABILITIES = {
  general: { positionEncodings: ['utf-16'] },
  workspace: {
    applyEdit: true,
    workspaceEdit: { documentChanges: true, resourceOperations: ['create', 'rename', 'delete'] },
    semanticTokens: { refreshSupport: true },
    inlayHint: { refreshSupport: true },
    configuration: false,
    workspaceFolders: false,
    executeCommand: {}
  },
  textDocument: {
    synchronization: { dynamicRegistration: false, didSave: true, willSave: false, willSaveWaitUntil: false },
    publishDiagnostics: { relatedInformation: true, tagSupport: { valueSet: [1, 2] }, codeDescriptionSupport: true },
    completion: {
      completionItem: { snippetSupport: true, documentationFormat: ['markdown', 'plaintext'], insertReplaceSupport: true,
        labelDetailsSupport: true, deprecatedSupport: true, preselectSupport: true, tagSupport: { valueSet: [1] } },
      contextSupport: true
    },
    hover: { contentFormat: ['markdown', 'plaintext'] },
    signatureHelp: { signatureInformation: { documentationFormat: ['markdown', 'plaintext'],
      parameterInformation: { labelOffsetSupport: true }, activeParameterSupport: true }, contextSupport: true },
    definition: { linkSupport: true },
    references: {},
    documentSymbol: { hierarchicalDocumentSymbolSupport: true },
    codeAction: { codeActionLiteralSupport: { codeActionKind: { valueSet: ['', 'quickfix', 'refactor', 'refactor.extract',
      'refactor.inline', 'refactor.rewrite', 'source', 'source.organizeImports'] } }, isPreferredSupport: true },
    formatting: {},
    rename: { prepareSupport: true },
    foldingRange: { lineFoldingOnly: true },
    semanticTokens: { requests: { full: true, range: false }, formats: ['relative'], tokenTypes: [], tokenModifiers: [],
      multilineTokenSupport: false, overlappingTokenSupport: false },
    inlayHint: {}
  },
  window: { workDoneProgress: false, showMessage: {} }
};

// ---- client 本体 ---------------------------------------------------------------------

/**
 * options:
 *   languageId, name, section
 *   server(): Promise<{command, args}>   起動するたびに呼ぶ（設定の変更を拾う）
 *   initializationOptions                 initialize に添える値（任意）
 */
class LanguageClient {
  constructor(options) {
    const v = api();
    this.options = options;
    this.selector = DOCUMENT_SCHEMES.map(scheme => ({ scheme, language: options.languageId }));
    this.output = v.window.createOutputChannel(options.name);
    this.diagnostics = v.languages.createDiagnosticCollection(options.languageId);
    this.semanticTokensChanged = new v.EventEmitter();
    this.inlayHintsChanged = new v.EventEmitter();
    this.active = null;      // { connection, capabilities, opened: Set<uriKey> }。初期化が済んだものだけ
    this.starting = null;    // 起動中の connection
    this.chain = Promise.resolve();
    this.ticket = 0;         // 最後に頼まれた起動・停止の番号
    this.stopped = false;
    this.crashes = [];
    this.providers = [];
    this.commandId = `ubnfc.${options.languageId}.executeServerCommand`;
    this.disposables = [this.output, this.diagnostics, this.semanticTokensChanged, this.inlayHintsChanged,
      v.commands.registerCommand(this.commandId, (name, ...args) =>
        this.send('workspace/executeCommand', { command: name, arguments: args })),
      v.workspace.onDidOpenTextDocument(d => this.didOpen(d)),
      v.workspace.onDidChangeTextDocument(e => this.didChange(e)),
      v.workspace.onDidCloseTextDocument(d => this.didClose(d)),
      v.workspace.onDidSaveTextDocument(d => this.didSave(d))];
  }

  log(text) { if (text) this.output.appendLine(text); }

  /** 起動を頼む。続けて頼まれても、前のサーバーが止まり終わってから、最後に頼まれた 1 つだけを起動する。 */
  start() { return this.schedule(true); }

  /** 再起動。start と同じ。 */
  restart() { this.crashes = []; return this.schedule(true); }

  /** 停止。以後は start を呼ぶまで起動しない。 */
  stop() { return this.schedule(false); }

  schedule(run) {
    if (this.disposed) return this.chain; // dispose の後に届いた頼み（設定の変更の timer など）は無視する
    const ticket = ++this.ticket;
    this.stopped = !run;
    // 初期化の途中のサーバーは待たずに止める（initialize に応えないサーバーで、次の起動が詰まらないように）。
    const starting = this.starting;
    if (starting) { this.starting = null; starting.abandon(message('superseded')); }
    this.chain = this.chain.then(async () => {
      if (ticket !== this.ticket) return; // 後から別の頼みが来た。そちらに任せる
      await this.shutdown();
      if (ticket !== this.ticket || !run) return;
      await this.launch(ticket);
    }).catch(error => this.log(message('scheduleFailed', error && error.stack || error)));
    return this.chain;
  }

  async launch(ticket) {
    let server;
    try {
      server = await this.options.server();
    } catch (error) {
      this.log(String(error.message || error));
      api().window.showErrorMessage(`${this.options.name}: ${error.message || error}`);
      return;
    }
    if (ticket !== this.ticket) return;
    this.log(message('starting', `${server.command} ${server.args.join(' ')}`));
    let connection;
    const own = handler => (...args) => connection && (this.active?.connection === connection || this.starting === connection) ? handler(...args) : undefined;
    connection = new Connection(server.command, server.args, {
      log: text => this.log(text),
      // 止めたサーバーから遅れて届いた通知と要求は捨てる。
      notify: own((method, params) => this.onNotification(method, params)),
      request: (method, params) => this.active?.connection === connection || this.starting === connection
        ? this.onRequest(method, params) : Promise.reject(Object.assign(new Error(message('stoppedServer')), { code: -32800 })),
      exit: (code, reason) => this.onExit(connection, code, reason)
    });
    this.starting = connection;
    let result;
    let timer;
    try {
      result = await Promise.race([connection.request('initialize', this.initializeParams()), new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error(message('initializeTimeout', INITIALIZE_TIMEOUT / 1000))), INITIALIZE_TIMEOUT);
      })]);
    } catch (error) {
      if (this.starting === connection) this.starting = null;
      this.log(message('initializeFailed', error.message || error));
      if (!(await connection.terminate())) this.log(message('cannotStop', connection.pid));
      return;
    } finally {
      clearTimeout(timer);
    }
    if (this.starting !== connection || ticket !== this.ticket) { // 初期化の間に次の頼みが来た
      await this.close(connection);
      return;
    }
    this.starting = null;
    connection.notify('initialized', {});
    this.active = { connection, capabilities: (result && result.capabilities) || {}, opened: new Set() };
    this.registerProviders(this.active.capabilities);
    for (const document of api().workspace.textDocuments) this.didOpen(document);
  }

  initializeParams() {
    const v = api();
    const folders = v.workspace.workspaceFolders || [];
    return {
      processId: process.pid,
      clientInfo: { name: 'ubnfc-vscode-client', version: v.version },
      locale: v.env && v.env.language,
      rootPath: folders.length ? folders[0].uri.fsPath : null,
      rootUri: folders.length ? folders[0].uri.toString() : null,
      workspaceFolders: folders.map(f => ({ uri: f.uri.toString(), name: f.name })),
      capabilities: CLIENT_CAPABILITIES,
      initializationOptions: this.options.initializationOptions,
      trace: 'off'
    };
  }

  /** 動いているサーバーを止め、終わるのを待つ。 */
  async shutdown() {
    const starting = this.starting;
    this.starting = null;
    if (starting) await this.close(starting);
    const active = this.active;
    if (!active) return;
    this.active = null;
    this.disposeProviders();
    this.diagnostics.clear();
    await this.close(active.connection);
  }

  async close(connection) {
    if (connection.exited) return;
    try {
      await Promise.race([connection.request('shutdown', null), new Promise(resolve => setTimeout(resolve, 3000))]);
    } catch { /* 応えないサーバーは下で止める */ }
    connection.notify('exit', null);
    if (!(await connection.waitExit(3000))) {
      this.log(message('forceStop', connection.pid));
      // SIGTERM でも終わらなければ SIGKILL。それでも残るなら、次を起動する前に知らせる。
      if (!(await connection.terminate())) this.log(message('cannotStop', connection.pid));
    }
  }

  onExit(connection, code, reason) {
    if (reason instanceof Error) this.log(message('cannotStart', reason.message));
    if (this.active?.connection !== connection) return; // 止めたもの・初期化の前に終わったものは launch が扱う
    this.log(reason ? message('exitedWith', code, reason) : message('exited', code));
    this.active = null;
    this.disposeProviders();
    this.diagnostics.clear();
    if (this.stopped) return;
    const now = Date.now();
    this.crashes = this.crashes.filter(t => now - t < 180000).concat(now);
    if (this.crashes.length <= 4) { this.start(); return; }
    api().window.showErrorMessage(message('gaveUp', this.options.name));
  }

  onNotification(method, params) {
    const v = api();
    switch (method) {
      case 'textDocument/publishDiagnostics':
        this.diagnostics.set(uri(params.uri), (params.diagnostics || []).map(diagnostic));
        break;
      case 'window/logMessage': this.log(params.message); break;
      case 'window/showMessage': {
        const show = params.type === 1 ? v.window.showErrorMessage : params.type === 2 ? v.window.showWarningMessage : v.window.showInformationMessage;
        show(params.message);
        break;
      }
      default: break; // $/progress・telemetry/event などは使わない
    }
  }

  async onRequest(method, params) {
    const v = api();
    switch (method) {
      case 'workspace/applyEdit': {
        const stale = staleVersion(params.edit);
        if (stale) return { applied: false, failureReason: message('staleVersion', stale) };
        return { applied: await v.workspace.applyEdit(workspaceEdit(params.edit)) };
      }
      case 'workspace/semanticTokens/refresh': this.semanticTokensChanged.fire(); return null;
      case 'workspace/inlayHint/refresh': this.inlayHintsChanged.fire(); return null;
      case 'workspace/configuration': return (params.items || []).map(() => null);
      case 'client/registerCapability': case 'client/unregisterCapability': case 'window/workDoneProgress/create': return null;
      case 'window/showMessageRequest': {
        const titles = (params.actions || []).map(a => a.title);
        const picked = await v.window.showInformationMessage(params.message, ...titles);
        return picked === undefined ? null : { title: picked };
      }
      default: throw Object.assign(new Error(message('unsupportedRequest', method)), { code: -32601 });
    }
  }

  // ---- 文書の同期（file と untitled の scheme だけ） ---------------------------------

  wants(document) {
    return document.languageId === this.options.languageId && DOCUMENT_SCHEMES.includes(document.uri.scheme);
  }

  didOpen(document) {
    const active = this.active;
    if (!active || !this.wants(document)) return;
    const key = uriKey(document.uri.toString());
    if (active.opened.has(key)) return;
    active.opened.add(key);
    active.connection.notify('textDocument/didOpen', { textDocument: {
      uri: document.uri.toString(), languageId: document.languageId, version: document.version, text: document.getText() } });
  }

  didChange(event) {
    const active = this.active;
    if (!active || !active.opened.has(uriKey(event.document.uri.toString())) || event.contentChanges.length === 0) return;
    active.connection.notify('textDocument/didChange', {
      textDocument: { uri: event.document.uri.toString(), version: event.document.version },
      contentChanges: [{ text: event.document.getText() }] });
  }

  didClose(document) {
    const active = this.active;
    const key = uriKey(document.uri.toString());
    if (!active || !active.opened.delete(key)) return;
    active.connection.notify('textDocument/didClose', { textDocument: { uri: document.uri.toString() } });
    this.diagnostics.delete(document.uri);
  }

  didSave(document) {
    const active = this.active;
    if (!active || !active.opened.has(uriKey(document.uri.toString()))) return;
    active.connection.notify('textDocument/didSave', { textDocument: { uri: document.uri.toString() } });
  }

  // ---- provider -----------------------------------------------------------------------

  /** 要求を送る。サーバーが無い・止まった・誤りを返したときは null（VS Code には「結果なし」）。 */
  async send(method, params, token) {
    const active = this.active;
    if (!active) return null;
    try {
      return await active.connection.request(method, params, token);
    } catch (error) {
      if (error.code !== -32800) this.log(`${method}: ${error.message || error}`);
      return null;
    }
  }

  registerProviders(capabilities) {
    const v = api();
    const languages = v.languages;
    const selector = this.selector;
    const doc = document => ({ uri: document.uri.toString() });
    const at = (document, p) => ({ textDocument: doc(document), position: lspPosition(p) });
    const add = disposable => this.providers.push(disposable);
    const triggers = value => (value && value.triggerCharacters) || [];

    if (capabilities.completionProvider) add(languages.registerCompletionItemProvider(selector, {
      provideCompletionItems: async (document, p, token, context) => {
        const result = await this.send('textDocument/completion', { ...at(document, p),
          context: { triggerKind: context.triggerKind + 1, triggerCharacter: context.triggerCharacter } }, token);
        if (!result) return undefined;
        const items = (Array.isArray(result) ? result : result.items || []).map(completionItem);
        return new v.CompletionList(items, !Array.isArray(result) && !!result.isIncomplete);
      }
    }, ...triggers(capabilities.completionProvider)));

    if (capabilities.hoverProvider) add(languages.registerHoverProvider(selector, {
      provideHover: async (document, p, token) => {
        const result = await this.send('textDocument/hover', at(document, p), token);
        const contents = result && markdown(result.contents);
        return contents ? new v.Hover(contents, result.range ? range(result.range) : undefined) : undefined;
      }
    }));

    if (capabilities.signatureHelpProvider) add(languages.registerSignatureHelpProvider(selector, {
      provideSignatureHelp: async (document, p, token, context) => signatureHelp(await this.send('textDocument/signatureHelp', {
        ...at(document, p), context: { triggerKind: context.triggerKind, triggerCharacter: context.triggerCharacter,
          isRetrigger: context.isRetrigger } }, token))
    }, { triggerCharacters: triggers(capabilities.signatureHelpProvider),
      retriggerCharacters: capabilities.signatureHelpProvider.retriggerCharacters || [] }));

    if (capabilities.definitionProvider) add(languages.registerDefinitionProvider(selector, {
      provideDefinition: async (document, p, token) => locations(await this.send('textDocument/definition', at(document, p), token))
    }));

    if (capabilities.referencesProvider) add(languages.registerReferenceProvider(selector, {
      provideReferences: async (document, p, context, token) => locations(await this.send('textDocument/references',
        { ...at(document, p), context: { includeDeclaration: context.includeDeclaration } }, token))
    }));

    if (capabilities.documentSymbolProvider) add(languages.registerDocumentSymbolProvider(selector, {
      provideDocumentSymbols: async (document, token) =>
        ((await this.send('textDocument/documentSymbol', { textDocument: doc(document) }, token)) || []).map(documentSymbol)
    }));

    if (capabilities.codeActionProvider) add(languages.registerCodeActionsProvider(selector, {
      provideCodeActions: async (document, r, context, token) => {
        const result = await this.send('textDocument/codeAction', { textDocument: doc(document), range: lspRange(r),
          context: { diagnostics: context.diagnostics.map(lspDiagnostic), only: context.only ? [context.only.value] : undefined,
            triggerKind: context.triggerKind } }, token);
        return (result || []).filter(a => !a.edit || !staleVersion(a.edit)).map(a => {
          if (typeof a.command === 'string') { // CodeAction でなく Command だけが返ったもの
            const only = new v.CodeAction(a.title);
            only.command = command(a, this.commandId);
            return only;
          }
          const action = new v.CodeAction(a.title, a.kind !== undefined ? v.CodeActionKind.Empty.append(a.kind) : undefined);
          if (a.edit) action.edit = workspaceEdit(a.edit);
          if (a.command) action.command = command(a.command, this.commandId);
          if (a.isPreferred) action.isPreferred = true;
          if (Array.isArray(a.diagnostics)) action.diagnostics = a.diagnostics.map(diagnostic);
          return action;
        });
      }
    }));

    if (capabilities.documentFormattingProvider) add(languages.registerDocumentFormattingEditProvider(selector, {
      provideDocumentFormattingEdits: async (document, formatting, token) =>
        ((await this.send('textDocument/formatting', { textDocument: doc(document),
          options: { tabSize: formatting.tabSize, insertSpaces: formatting.insertSpaces } }, token)) || []).map(textEdit)
    }));

    if (capabilities.renameProvider) {
      const prepare = typeof capabilities.renameProvider === 'object' && capabilities.renameProvider.prepareProvider;
      add(languages.registerRenameProvider(selector, {
        provideRenameEdits: async (document, p, newName, token) => {
          const result = await this.send('textDocument/rename', { ...at(document, p), newName }, token);
          return result ? workspaceEdit(result) : undefined;
        },
        prepareRename: prepare ? async (document, p, token) => {
          const result = await this.send('textDocument/prepareRename', at(document, p), token);
          if (!result) throw new Error(message('cannotRename'));
          if (result.defaultBehavior) return undefined;
          return result.start ? range(result) : { range: range(result.range), placeholder: result.placeholder };
        } : undefined
      }));
    }

    if (capabilities.foldingRangeProvider) add(languages.registerFoldingRangeProvider(selector, {
      provideFoldingRanges: async (document, context, token) =>
        ((await this.send('textDocument/foldingRange', { textDocument: doc(document) }, token)) || []).map(f =>
          new v.FoldingRange(f.startLine, f.endLine, { comment: v.FoldingRangeKind.Comment, imports: v.FoldingRangeKind.Imports,
            region: v.FoldingRangeKind.Region }[f.kind]))
    }));

    const semantic = capabilities.semanticTokensProvider;
    if (semantic && semantic.legend && semantic.full) add(languages.registerDocumentSemanticTokensProvider(selector, {
      onDidChangeSemanticTokens: this.semanticTokensChanged.event,
      provideDocumentSemanticTokens: async (document, token) => {
        const result = await this.send('textDocument/semanticTokens/full', { textDocument: doc(document) }, token);
        return result ? new v.SemanticTokens(new Uint32Array(result.data || []), result.resultId) : undefined;
      }
    }, new v.SemanticTokensLegend(semantic.legend.tokenTypes || [], semantic.legend.tokenModifiers || [])));

    if (capabilities.inlayHintProvider) add(languages.registerInlayHintsProvider(selector, {
      onDidChangeInlayHints: this.inlayHintsChanged.event,
      provideInlayHints: async (document, r, token) =>
        ((await this.send('textDocument/inlayHint', { textDocument: doc(document), range: lspRange(r) }, token)) || []).map(inlayHint)
    }));
  }

  disposeProviders() {
    for (const provider of this.providers.splice(0)) provider.dispose();
  }

  /** 止めて片付ける。何度呼んでも 1 回だけ（deactivate と context.subscriptions の両方から呼ばれる）。 */
  dispose() {
    if (this.disposing) return this.disposing;
    const done = this.stop();
    this.disposed = true;
    this.disposing = done.then(() => { this.disposeProviders(); for (const d of this.disposables) d.dispose(); });
    return this.disposing;
  }
}

// ---- 拡張の入口 ----------------------------------------------------------------------

/**
 * Java のサーバーの引数を組む（#277）。protocol は 'lsp' か 'dap'。
 *   jvm        JVM への引数（server.jvmArgs。-jar / -cp より前）
 *   jar        サーバーの jar
 *   classpath  差し込み部品の jar など、jar の後ろに足す classpath（server.classpath）。絶対パスの配列
 *   mainClass  -cp で起動するときの main class（DAP は dapMainClass、LSP は lspMainClass）
 *   serverArgs main class へ渡す引数（server.lspArgs / server.dapArgs）。起動行の末尾にそのまま足す
 * LSP は classpath が空なら今までどおり `-jar <jar>`。classpath があると -jar は -cp を無視するので、
 * `-cp <jar><区切り><classpath…> <lspMainClass>` にする（差し込み部品は Class.forName で読むため、同じ class loader に要る）。
 * 引数は 1 要素ずつ spawn に渡す（shell を通さない）ので、空白や日本語を含んでも分かれない。
 * delimiter と pathApi は試験で Windows の形（';' と path.win32）を確かめるためのもの。
 */
function javaServerArgs(protocol, options, delimiter = path.delimiter, pathApi = path) {
  const { jvm = [], jar, classpath = [], mainClass, serverArgs = [], section = '<section>' } = options;
  for (const [key, value] of [['server.classpath', classpath], [`server.${protocol}Args`, serverArgs], ['server.jvmArgs', jvm]])
    if (!Array.isArray(value) || value.some(item => typeof item !== 'string'))
      throw new Error(message('stringArray', `${section}.${key}`));
  const extra = classpath.filter(entry => entry !== '');
  for (const entry of extra) {
    if (!pathApi.isAbsolute(entry))
      throw new Error(message('absoluteClasspath', section, entry));
    if (entry.includes(delimiter))
      throw new Error(message('classpathDelimiter', section, delimiter, entry));
  }
  if (protocol === 'lsp' && !extra.length) return [...jvm, '-jar', jar, ...serverArgs];
  if (!mainClass)
    throw new Error(protocol === 'lsp' ? message('lspMainClass', section) : message('dapMainClass'));
  return [...jvm, '-cp', [jar, ...extra].join(delimiter), mainClass, ...serverArgs];
}

/** 設定から、Java か Rust のサーバーの起動の仕方を決める。protocol は 'lsp' か 'dap'。 */
async function serverCommand(settings, protocol, extensionPath, log) {
  const config = api().workspace.getConfiguration(settings.section);
  if ((config.get('server.backend') || 'java') === 'rust') {
    const command = config.get(`rust.${protocol}Path`) || '';
    if (!path.isAbsolute(command))
      throw new Error(message('rustPath', protocol.toUpperCase(), settings.section, protocol));
    return { command, args: config.get(`rust.${protocol}Args`) || [] };
  }
  const java = await resolveJava(config.get('java.path') || 'java', settings.javaVersion || 21, log);
  return {
    command: java,
    args: javaServerArgs(protocol, {
      section: settings.section,
      jvm: [...UTF8_JVM, ...(config.get('server.jvmArgs') || [])],
      jar: config.get('server.jarPath') || path.join(extensionPath, settings.serverJar),
      classpath: config.get('server.classpath') || [],
      mainClass: protocol === 'lsp' ? settings.lspMainClass : settings.dapMainClass,
      serverArgs: config.get(`server.${protocol}Args`) || []
    })
  };
}

let client;

function activate(context) {
  const v = api();
  const settings = JSON.parse(fs.readFileSync(path.join(__dirname, 'ubnfc-client.json'), 'utf8'));
  return start(context, {
    languageId: settings.languageId,
    name: settings.name,
    section: settings.section,
    server: () => serverCommand(settings, 'lsp', context.extensionPath, text => client && client.log(text)),
    debugAdapter: settings.dapMainClass
      ? async () => { const s = await serverCommand(settings, 'dap', context.extensionPath, text => client && client.log(text));
        return new v.DebugAdapterExecutable(s.command, s.args); }
      : undefined,
    watch: ['java.path', 'server', 'rust']
  });
}

/**
 * client を作って起動する。activate のほか、設定ファイルを使わずに組みたいとき（試験用の拡張など）に呼ぶ。
 * options は LanguageClient の値に加えて、debugAdapter（DAP の DebugAdapterDescriptor を返す関数）、
 * watch（変わったら再起動する設定の鍵。section からの相対）と vscode（呼ぶ側の API）を受ける。
 */
function start(context, options) {
  // VS Code は require('vscode') を、読んだファイルのある拡張に結び付ける。拡張のフォルダーの外にあるこの
  // ファイルを読んで使うとき（試験用の拡張など）は、呼ぶ側の vscode を options.vscode で渡す。
  if (options.vscode) vscode = options.vscode;
  const v = api();
  client = new LanguageClient(options);
  context.subscriptions.push({ dispose: () => { void client.dispose(); } });
  if (options.debugAdapter) {
    // package.json に debuggers が無いと VS Code は登録を拒む。LSP は動かしたいので、activate は落とさずに知らせる。
    try {
      context.subscriptions.push(v.debug.registerDebugAdapterDescriptorFactory(options.languageId,
        { createDebugAdapterDescriptor: session => options.debugAdapter(session) }));
    } catch (error) {
      client.log(message('debuggerNotRegistered', options.languageId, error.message || error));
    }
  }
  if (options.section) {
    context.subscriptions.push(v.commands.registerCommand(`${options.section}.restartServer`, () => client.restart()));
    let timer;
    context.subscriptions.push({ dispose: () => clearTimeout(timer) });
    if (options.watch) context.subscriptions.push(v.workspace.onDidChangeConfiguration(event => {
      if (!options.watch.some(key => event.affectsConfiguration(`${options.section}.${key}`))) return;
      // 続けて変わることが多いので、少し待ってから 1 回だけ再起動する。
      clearTimeout(timer);
      timer = setTimeout(() => client.restart(), 500);
    }));
  }
  void client.start();
  return { client };
}

function deactivate() {
  return client ? client.dispose() : undefined;
}

module.exports = { activate, deactivate, start, LanguageClient, parseJavaVersion, uriKey, encodeFrame, FrameReader,
  resolveJava, javaCandidates, serverCommand, javaServerArgs, staleVersion, MESSAGES, message, languageIndex };
