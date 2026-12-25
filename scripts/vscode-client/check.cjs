'use strict';
// ubnfc が VSIX に同梱する client（ubnfc-lsp/src/main/resources/vscode-client/extension.js）の試験（#271）。
// Node.js の標準の機能だけで動かす（npm の package は使わない）。VS Code の API は fake-vscode.cjs で真似る。
//
//   node scripts/vscode-client/check.cjs                 部品と、試験用サーバーとの往復
//   node scripts/vscode-client/check.cjs --vsix <VSIX>   加えて、VSIX の client と生成サーバー（stax）との往復
//
// VSIX は JDK の jar で展開する。実際の VS Code での確認は scripts/vscode-check/ の台本で行う。
const assert = require('node:assert/strict');
const childProcess = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const Module = require('node:module');
const fake = require('./fake-vscode.cjs');

const repo = path.resolve(__dirname, '../..');
const argv = process.argv.slice(2);
const vsix = argv[0] === '--vsix' ? path.resolve(argv[1]) : null;
if (argv.length && !vsix) { console.error('使い方: check.cjs [--vsix <stax の VSIX>]'); process.exit(2); }
const work = fs.mkdtempSync(path.join(os.tmpdir(), 'ubnfc-client-'));
let clientPath = path.join(repo, 'ubnfc-lsp/src/main/resources/vscode-client/extension.js');
if (vsix) {
  childProcess.execFileSync('jar', ['xf', vsix], { cwd: work });
  clientPath = path.join(work, 'extension/client/extension.js');
}

// client が起動したプロセスを記録する（client は child_process.spawn を呼ぶときに読む）。
const spawned = [];
const originalSpawn = childProcess.spawn;
childProcess.spawn = (...args) => {
  const child = originalSpawn(...args);
  const record = { child, command: args[0], args: args[1], at: Date.now(), exitedAt: null };
  child.on('exit', () => { record.exitedAt = Date.now(); });
  // pid があるときの error は kill などの失敗で、プロセスはまだ動いている。
  child.on('error', () => { if (child.pid === undefined) record.exitedAt = record.exitedAt || Date.now(); });
  spawned.push(record);
  return child;
};
const alive = () => spawned.filter(s => s.child.pid && s.exitedAt === null);

let host;
const originalLoad = Module._load;
Module._load = function (name, ...rest) { return name === 'vscode' ? host.vscode : originalLoad.call(this, name, ...rest); };
/** VS Code を真似たものを新しくし、client を読み直す（client は vscode の module を覚える）。 */
function fresh() {
  host = fake.create();
  delete require.cache[require.resolve(clientPath)];
  return require(clientPath);
}

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
async function until(what, test, ms = 20000) {
  const end = Date.now() + ms;
  for (;;) {
    const value = await test();
    if (value) return value;
    if (Date.now() > end) throw new Error(`待ちきれない: ${what}`);
    await sleep(50);
  }
}

const results = [];
async function check(name, body) {
  try { await body(); results.push([true, name]); console.log(`成功: ${name}`); } catch (error) {
    results.push([false, name]); console.log(`失敗: ${name}\n  ${String(error && error.stack || error).replace(/\n/g, '\n  ')}`);
  }
}

async function parts() {
  const client = fresh();
  await check('java -version の版を、先頭の行と決めつけずに読む', () => {
    const { parseJavaVersion: v } = client;
    assert.equal(v('openjdk version "21.0.9" 2025-10-21 LTS\nOpenJDK Runtime Environment'), 21);
    assert.equal(v('Picked up JAVA_TOOL_OPTIONS: -Dfile.encoding="UTF-8" -Dx="version \\"9\\""\njava version "1.8.0_392"\n'), 8);
    assert.equal(v('Picked up _JAVA_OPTIONS: -Xmx1g\r\nopenjdk version "17-ea" 2021-03-16\r\n'), 17);
    assert.equal(v('NOTE: Picked up JDK_JAVA_OPTIONS: -Xss4m\nopenjdk version "25" 2025-09-16\n'), 25);
    assert.equal(v('Error: could not find java.dll'), null);
  });
  await check('Windows の URI（file:///c%3A/… と file:///C:/…）を同じ文書として扱う', () => {
    const { uriKey } = client;
    assert.equal(uriKey('file:///C:/work/a.stax'), uriKey('file:///c%3A/work/a.stax'));
    assert.equal(uriKey('file:///c:/work/a.stax'), 'file:///c%3A/work/a.stax');
    assert.notEqual(uriKey('file:///c%3A/work/a.stax'), uriKey('file:///d%3A/work/a.stax'));
    assert.equal(uriKey('untitled:Untitled-1'), 'untitled:Untitled-1');
  });
  await check('frame を UTF-8 の byte 数で切り、途中で切れた frame を待つ', () => {
    const { encodeFrame, FrameReader } = client;
    const got = [];
    const reader = new FrameReader(message => got.push(message), error => { throw error; });
    const bytes = Buffer.concat([encodeFrame({ id: 1, result: '😀日本語' }), encodeFrame({ method: 'x' })]);
    for (let i = 0; i < bytes.length; i += 7) reader.push(bytes.subarray(i, i + 7));
    assert.deepEqual(got, [{ id: 1, result: '😀日本語' }, { method: 'x' }]);
  });
}

async function fakeServer() {
  const client = fresh();
  process.env.FAKE_CLIENT = clientPath;
  process.env.FAKE_LATE = '1';
  process.env.FAKE_EXIT_DELAY = '300';
  process.env.FAKE_UPPER = '1';
  const good = { command: process.execPath, args: [path.join(__dirname, 'fake-server.cjs')] };
  let server = { command: path.join(work, 'no-such-java'), args: [] };
  const a = host.open('file:///w/a.fake', 'fake', 'one');
  host.open('git:/w/a.fake?ref=HEAD', 'fake', 'old');
  host.open('file:///w/b.other', 'other', 'other');
  const context = { subscriptions: [], extensionPath: work };
  const { client: c } = client.start(context, { languageId: 'fake', name: 'Fake', section: 'fake', server: async () => server, watch: ['server'] });
  const collection = host.collections[0];
  const diagnostics = document => (collection.get(document.uri) || []).map(d => d.message);

  await check('起動に失敗して pid がなくても、次の再起動で 1 つだけ起動する', async () => {
    await until('起動の失敗', () => host.output.some(line => line.includes('サーバーを起動できない')));
    assert.equal(spawned.length, 1);
    assert.equal(spawned[0].child.pid, undefined);
    server = good;
    c.restart();
    await c.restart();
    await until('起動', () => alive().length === 1 && c.active);
    assert.equal(spawned.length, 2, '頼みを 2 回続けても、起動は最後の 1 回だけ');
  });
  await check('file と untitled の scheme だけをサーバーへ送る（git: は送らない）', async () => {
    const u = host.open('untitled:Untitled-1', 'fake', 'draft');
    await until('untitled', () => host.output.includes('opened untitled:Untitled-1'));
    assert.ok(host.output.includes('opened file:///w/a.fake'));
    assert.ok(!host.output.some(line => /opened git:|b\.other/.test(line)), host.output.join('\n'));
    assert.deepEqual(diagnostics(u), [`from ${alive()[0].child.pid}`]);
  });
  await check('サーバーが file:///C:/… で返した診断が、file:///c%3A/… の文書に付く', async () => {
    const w = host.open('file:///c%3A/w/win.fake', 'fake', 'win');
    await until('診断', () => diagnostics(w).length);
    assert.deepEqual(diagnostics(w), [`from ${alive()[0].child.pid}`]);
  });
  await check('変更を全文で送り、補完と hover の結果を VS Code の型にする', async () => {
    host.edit(a, 'two');
    await until('変更', () => host.output.some(line => line.startsWith('changed file:///w/a.fake') && line.endsWith(' two')));
    const list = await host.call('completion', 'provideCompletionItems', a, new fake.Position(0, 1), host.token, { triggerKind: 0 });
    assert.deepEqual(list.items.map(i => [i.label, i.kind]), [['alpha', 13], ['beta', 5]]);
    assert.equal(list.items[1].insertText.value, 'beta($1)');
    const hover = await host.call('hover', 'provideHover', a, new fake.Position(0, 0), host.token);
    assert.equal(hover.contents[0].value, `hover ${alive()[0].child.pid}`);
  });
  await check('再起動を続けて頼まれても、前のサーバーが終わってから 1 つだけ起動し、遅れた通知を捨てる', async () => {
    const before = spawned.length;
    const old = alive()[0];
    for (let i = 0; i < 4; i++) c.restart();
    await c.restart();
    assert.equal(spawned.length, before + 1, '起動は 1 回');
    const now = alive();
    assert.equal(now.length, 1);
    assert.ok(old.exitedAt !== null && old.exitedAt <= now[0].at, '前のサーバーが終わってから起動した');
    await sleep(400);
    assert.deepEqual(diagnostics(a), [`from ${now[0].child.pid}`]);
    assert.ok(!collection.history.includes('stale'), '止めたサーバーから遅れて届いた診断を出さない');
  });
  await check('設定が続けて変わっても、再起動は 1 回', async () => {
    const before = spawned.length;
    host.configure({ 'fake.server.jvmArgs': ['-Xmx1g'] });
    host.configure({ 'fake.server.jarPath': '' });
    await until('再起動', () => spawned.length === before + 1 && alive().length === 1 && c.active, 5000);
    await sleep(800);
    assert.equal(spawned.length, before + 1);
    assert.equal(alive().length, 1);
  });
  await check('CodeAction の command を VS Code の command にし、古い版の編集は出さない', async () => {
    const actions = await host.call('codeAction', 'provideCodeActions', a, new fake.Range(new fake.Position(0, 0), new fake.Position(0, 0)),
      { diagnostics: [], triggerKind: 1 }, host.token);
    assert.deepEqual(actions.map(x => x.title), ['Fix', 'Bare', 'Current'], '版 0 を指す Stale は出さない');
    for (const action of actions.slice(0, 2)) {
      assert.ok(host.commands[action.command.command], action.command.command);
      await host.commands[action.command.command](...action.command.arguments);
    }
    await until('executeCommand', () => host.output.includes('executed fake.fix [1]') && host.output.includes('executed fake.fix [2]'));
    assert.equal(client.staleVersion({ documentChanges: [{ textDocument: { uri: 'file:///w/a.fake', version: a.version }, edits: [] }] }), null);
    assert.equal(client.staleVersion({ documentChanges: [{ textDocument: { uri: 'file:///w/a.fake', version: a.version - 1 }, edits: [] }] }), 'file:///w/a.fake');
  });
  await check('initialize に応えず SIGTERM も無視するサーバーでも、次の起動が詰まらず、前のものを残さない', async () => {
    server = { command: process.execPath, args: [path.join(__dirname, 'fake-server.cjs'), '--stubborn'] };
    const before = spawned.length;
    c.restart();
    await until('頑固なサーバーの起動', () => spawned.length === before + 1 && c.starting);
    const stubborn = spawned[before];
    server = good;
    const begun = Date.now();
    await c.restart();
    assert.ok(Date.now() - begun < 20000, `初期化の途中のサーバーを待たずに次へ進む（${Date.now() - begun} ms）`);
    assert.ok(stubborn.exitedAt !== null, 'SIGKILL で止めた');
    assert.equal(alive().length, 1);
    assert.ok(c.active && alive()[0] === spawned[spawned.length - 1]);
  });
  await check('サーバーが落ちたら起動し直す', async () => {
    const before = spawned.length;
    alive()[0].child.kill('SIGKILL');
    await until('再起動', () => spawned.length === before + 1 && alive().length === 1 && c.active);
    await until('診断', () => diagnostics(a)[0] === `from ${alive()[0].child.pid}`);
  });
  await check('止めるとサーバーが残らず、provider も外れる', async () => {
    await c.stop();
    assert.equal(alive().length, 0);
    assert.equal((host.providers.completion || []).length, 0);
  });
  await check('設定の変更の直後に dispose しても、後で起動し直さない', async () => {
    c.start();
    await until('起動', () => alive().length === 1 && c.active);
    const before = spawned.length;
    host.configure({ 'fake.server.jvmArgs': ['-Xmx2g'] });
    await c.dispose(); // context.subscriptions は片付けない（timer が残っても、dispose の後は起動しない）
    await sleep(900);
    assert.equal(spawned.length, before);
    assert.equal(alive().length, 0);
  });
  for (const key of ['FAKE_LATE', 'FAKE_EXIT_DELAY', 'FAKE_UPPER']) delete process.env[key];
}

async function generatedServer() {
  const client = fresh();
  const extension = path.join(work, 'extension');
  const settings = JSON.parse(fs.readFileSync(path.join(extension, 'client/ubnfc-client.json'), 'utf8'));
  const text = fs.readFileSync(path.join(repo, 'examples/stax/lsp/fixtures/navigation.stax'), 'utf8');
  const document = host.open('file:///w/navigation.stax', 'stax', text);
  const at = (needle, n = 0, delta = 0) => {
    let index = -1;
    for (let i = 0; i <= n; i++) index = text.indexOf(needle, index + 1);
    const before = text.slice(0, index + delta).split('\n');
    return new fake.Position(before.length - 1, before[before.length - 1].length);
  };
  const before = spawned.length;
  const context = { subscriptions: [], extensionPath: extension };
  client.activate(context);
  const collection = host.collections[0];
  await check('VSIX の client が生成サーバーを java -jar で起動する（標準出力は UTF-8）', async () => {
    await until('起動', () => alive().length === 1);
    const started = spawned[before];
    // PATH の java が古ければ、client は JAVA_HOME などの新しい java の絶対パスを選ぶ。
    assert.ok(started.command === 'java' || /[\\/]bin[\\/]java(\.exe)?$/.test(started.command), started.command);
    assert.deepEqual(started.args.slice(-2), ['-jar', path.join(extension, settings.serverJar)]);
    assert.ok(started.args.includes('-Dstdout.encoding=UTF-8'));
  });
  await check('診断: 未定義語 missing に警告', async () => {
    const found = await until('診断', () => (collection.get(document.uri) || []).length && collection.get(document.uri));
    assert.equal(found.length, 1);
    assert.equal(found[0].severity, host.vscode.DiagnosticSeverity.Warning);
    assert.deepEqual([found[0].range.start.line, found[0].range.start.character], [at('missing').line, at('missing').character]);
  });
  await check('補完: 本体の位置で語 dup を出す', async () => {
    const list = await host.call('completion', 'provideCompletionItems', document, at('dup *'), host.token, { triggerKind: 0 });
    assert.ok(list.items.some(i => i.label === 'dup'), list.items.map(i => i.label).join(','));
  });
  await check('hover・definition・references・symbol・folding・semantic tokens・rename が往復する', async () => {
    const hover = await host.call('hover', 'provideHover', document, at('square', 0, 1), host.token);
    assert.ok(hover && hover.contents[0].value.length > 0);
    const definition = await host.call('definition', 'provideDefinition', document, at('square', 1, 1), host.token);
    assert.deepEqual(definition.map(l => [l.uri.toString(), l.range.start.line, l.range.start.character]),
      [['file:///w/navigation.stax', at('square').line, at('square').character]]);
    const references = await host.call('references', 'provideReferences', document, at('square', 1, 1), { includeDeclaration: true }, host.token);
    assert.equal(references.length, 2);
    const symbols = await host.call('documentSymbol', 'provideDocumentSymbols', document, host.token);
    assert.ok(symbols.length > 0);
    const folding = await host.call('foldingRange', 'provideFoldingRanges', document, {}, host.token);
    assert.ok(Array.isArray(folding));
    const tokens = await host.call('semanticTokens', 'provideDocumentSemanticTokens', document, host.token);
    assert.ok(tokens.data.length > 0 && tokens.data.length % 5 === 0);
    const edit = await host.call('rename', 'provideRenameEdits', document, at('square', 1, 1), 'sq', host.token);
    assert.equal(edit.entries.length, 2);
  });
  await check('起動の設定: Rust の backend と DAP', async () => {
    host.settings['ubnfcStax.server.backend'] = 'rust';
    await assert.rejects(client.serverCommand(settings, 'lsp', extension, () => {}), /rust\.lspPath/);
    host.settings['ubnfcStax.rust.lspPath'] = path.join(work, 'stax-lsp');
    host.settings['ubnfcStax.rust.lspArgs'] = ['--x'];
    assert.deepEqual(await client.serverCommand(settings, 'lsp', extension, () => {}), { command: path.join(work, 'stax-lsp'), args: ['--x'] });
    host.settings['ubnfcStax.server.backend'] = 'java';
    host.settings['ubnfcStax.java.path'] = path.join(work, 'jdk/bin/java');
    host.settings['ubnfcStax.server.jvmArgs'] = ['-Xmx256m'];
    const dap = await client.serverCommand({ ...settings, dapMainClass: 'org.example.stax.lsp.dap.DapMain' }, 'dap', extension, () => {});
    assert.equal(dap.command, path.join(work, 'jdk/bin/java'), '明示した java.path はそのまま使う');
    assert.deepEqual(dap.args.slice(-4), ['-Xmx256m', '-cp', path.join(extension, settings.serverJar), 'org.example.stax.lsp.dap.DapMain']);
    assert.equal(host.factories.stax, undefined, 'dapMainClass が無ければ DAP を登録しない');
  });
  await check('deactivate でサーバーが残らない', async () => {
    await client.deactivate();
    assert.equal(alive().length, 0);
  });
}

(async () => {
  try {
    await parts();
    await fakeServer();
    if (vsix) await generatedServer();
  } finally {
    for (const s of alive()) s.child.kill('SIGKILL');
    fs.rmSync(work, { recursive: true, force: true });
  }
  const failed = results.filter(([ok]) => !ok);
  console.log(`${results.length - failed.length} / ${results.length} 成功`);
  process.exit(failed.length ? 1 : 0);
})().catch(error => { console.error(error); process.exit(1); });
