'use strict';
// #28: P4 / UBNF の DAP（文法デバッガ、既定の NOOP）。
module.exports = async lib => {
  const { vscode, check, open, run, until, shot, visible, key, type, mouse, box, sleep, settle, stack, top, scopes, request, launch, breakpoint } = lib;
  const p4 = lib.env.UBNFC_CHECK_TARGET === 'p4';
  const rust = lib.env.UBNFC_CHECK_BACKEND === 'rust';
  const target = p4 ? 'p4' : 'ubnf';
  const kind = p4 ? 'tinyexpression-p4' : 'ubnf';
  const ext = p4 ? '.tiny' : '.ubnf';
  const fixtures = lib.path.join(lib.env.UBNFC_CHECK_REPO, `examples/${target}-vscode/server/src/test/resources/fixtures`);
  for (const name of lib.fs.readdirSync(fixtures)) lib.fs.copyFileSync(lib.path.join(fixtures, name), lib.path.join(lib.WORK, name));
  const pattern = rust ? new RegExp(`rust servers/${target}/.*/dap$`) : new RegExp(`examples\\.${target}\\.lsp\\.dap\\.DapMain`);
  const main = lib.file((p4 ? 'declarations' : 'refs') + ext);
  await open(main);
  await run('workbench.view.debug');

  await check('launch で根の節点に止まる（stopOnEntry）', async () => {
    const reason = await settle(() => launch(kind, main));
    const found = lib.servers(pattern);
    await until('停止位置の表示', () => lib.dom(`document.querySelectorAll('.debug-top-stack-frame-line').length`));
    await shot('entry');
    return { ok: reason === 'entry' && found.length === 1 && (await top()).endsWith(' 1:1'), observed: { reason, top: await top(), dap: found } };
  });
  await check('F11 / F10 / Shift+F11 の移動', async () => {
    const seen = [['entry', await top(), (await stack()).length]];
    for (const [name, k, m] of p4 ? [['stepIn', 'F11', 0], ['stepIn', 'F11', 0], ['stepOut', 'F11', 8], ['next', 'F10', 0], ['next', 'F10', 0]]
      : [['stepIn', 'F11', 0], ['stepIn', 'F11', 0], ['next', 'F10', 0], ['next', 'F10', 0], ['stepIn', 'F11', 0], ['stepOut', 'F11', 8]]) {
      const reason = await settle(() => key(k, m));
      seen.push([`${name}:${reason}`, await top(), (await stack()).length]);
      if (reason === 'terminated') break;
    }
    const depth = seen.map(s => s[2]);
    // stepIn は深く、next は同じか浅く、stepOut は必ず浅くなる。
    const right = seen.slice(1).every(([name], i) => name.startsWith('stepIn') ? depth[i + 1] > depth[i]
      : name.startsWith('stepOut') ? depth[i + 1] < depth[i] : depth[i + 1] <= depth[i]);
    return { ok: right && seen.every(s => !s[0].endsWith('terminated')), observed: seen };
  });
  await check('stack / scopes / variables と画面の表示', async () => {
    await settle(() => key('F11'));
    const frames = await stack();
    const seen = await scopes(frames[0].id);
    await run('workbench.debug.action.focusVariablesView');
    await sleep(600);
    const variables = await visible('.debug-variables .monaco-list-row');
    const calls = await visible('.debug-call-stack .monaco-list-row');
    await shot('variables');
    return { ok: frames.length > 1 && !!seen['AST node'] && variables.some(v => v.includes('#type')) && calls.length > 0,
      observed: { frames: frames.map(f => `${f.name} ${f.line}:${f.column}-${f.endLine}:${f.endColumn}`), scopes: seen, 画面の変数: variables.slice(0, 12), 画面のスタック: calls } };
  });
  await check('NOOP の evaluate は Debug Console に明示エラーを出す', async () => {
    await run('workbench.panel.repl.view.focus');
    await sleep(300);
    await type('1 + 1');
    await key('Enter');
    await sleep(700);
    const console_ = await visible('.repl .monaco-list-row');
    await shot('evaluate');
    const answer = lib.responses('evaluate').at(-1);
    return { ok: answer.success === false && console_.some(t => t.includes('EvaluatorBridge')), observed: { console: console_.slice(-3), response: answer.message || answer.body } };
  });
  await check('NOOP の Watch は未対応を表示し、逆実行のボタンは出ない', async () => {
    await run('workbench.view.debug');
    await run('workbench.debug.viewlet.action.addWatchExpression');
    await until('入力欄', () => lib.dom(`!!document.querySelector('.debug-watch input')`));
    await type('total');
    await key('Enter');
    await sleep(900);
    const watch = await visible('.debug-watch .monaco-list-row');
    const buttons = await lib.dom(`[...document.querySelectorAll('.debug-toolbar .action-label')].map(e => e.getAttribute('aria-label'))`);
    const answer = lib.responses('evaluate').filter(m => m.success === false).at(-1);
    await shot('watch-noop');
    await run('workbench.debug.viewlet.action.removeAllWatchExpressions');
    const reverse = buttons.filter(b => /Step Back|Reverse/.test(b));
    return { ok: buttons.length > 0 && reverse.length === 0 && watch.some(w => /total/.test(w) && !/\d/.test(w)), observed: { watch, buttons, response: answer && (answer.message || answer.body) } };
  });
  await check('disconnect（Shift+F5）でセッションとプロセスが終わる', async () => {
    const from = lib.wire.length;
    const [server] = lib.servers(pattern);
    await run('workbench.action.focusActiveEditorGroup');
    await key('F5', 8);
    await until('終了', () => !vscode.debug.activeDebugSession);
    await until('プロセスの終了', () => lib.servers(pattern).length === 0);
    const sent = lib.wire.slice(from).filter(m => m.to === 'server' && m.type === 'request').map(m => m.command);
    return { ok: sent.includes('disconnect'), observed: { sent, 終了した: server } };
  });
  const [breakLine, wantTop] = p4 ? [3, 3] : [4, 4];
  await check('行 breakpoint に continue で止まる', async () => {
    breakpoint(main, breakLine);
    const entry = await settle(() => launch(kind, main));
    const reason = await settle(() => key('F5'));
    const frame = (await stack())[0];
    await shot('breakpoint');
    const verified = lib.responses('setBreakpoints').at(-1).body.breakpoints;
    return { ok: entry === 'entry' && reason === 'breakpoint' && frame.line === wantTop, observed: { reason, top: await top(), verified } };
  });

  // #27: 候補の印を画面で押して列 breakpoint を置く。
  async function columns(uri, line, name) {
    lib.clearBreakpoints();
    await lib.stopDebug();
    const e = await open(uri);
    await settle(() => launch(kind, uri));
    await open(uri);
    lib.caret(e, new vscode.Position(line - 1, 0));
    breakpoint(uri, line);
    await sleep(1200);
    const locations = lib.responses('breakpointLocations').flatMap(m => m.body.breakpoints).filter(b => b.line === line).map(b => b.column);
    const marks = await lib.dom(`[...document.querySelectorAll('.debug-breakpoint-placeholder')].map(e => {
      const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2, c: e.className }; }).filter(m => m.x > 0)`);
    await shot(`${name}-candidates`);
    const last = marks.at(-1);
    await mouse(last.x, last.y);
    await sleep(700);
    const placed = vscode.debug.breakpoints.map(b => `${b.location.range.start.line + 1}:${b.location.range.start.character + 1}`);
    // 行 breakpoint を外し、選んだ列だけにする。
    vscode.debug.removeBreakpoints(vscode.debug.breakpoints.filter(b => b.location.range.start.character === 0));
    await sleep(400);
    const reason = await settle(() => key('F5'));
    const frame = (await stack())[0];
    await shot(`${name}-stopped`);
    const chosen = vscode.debug.breakpoints[0].location.range.start;
    return { ok: marks.length > 1 && reason === 'breakpoint' && frame.line === line && frame.column === chosen.character + 1,
      observed: { 候補の列: [...new Set(locations)], 画面の候補の数: marks.length, 置いた後: placed, 停止: await top(), 行: e.document.lineAt(line - 1).text } };
  }
  await check('列 breakpoint: 候補を画面で選び、その列で止まる', () => columns(main, p4 ? 3 : 4, 'column'));
  await check('列 breakpoint: 絵文字のあるコメントの後ろ', () => {
    const uri = p4 ? lib.write('bmp-column.tiny', '/* 😀😀 */ 1 + 2 * 3\n') : lib.file('non-bmp.ubnf');
    return columns(uri, p4 ? 1 : 3, 'column-bmp');
  });
  if (p4) await check('non-bmp-nav.tiny の文字列と絵文字の後ろの位置', async () => {
    lib.clearBreakpoints();
    await lib.stopDebug();
    const uri = lib.file('non-bmp-nav.tiny');
    const e = await open(uri);
    await settle(() => launch(kind, uri));
    const seen = [];
    for (let i = 0; i < 40; i++) {
      const [f] = await stack();
      if (!f) break;
      const text = e.document.getText(new vscode.Range(f.line - 1, f.column - 1, f.endLine - 1, f.endColumn - 1));
      seen.push(`${f.name} ${f.line}:${f.column}-${f.endLine}:${f.endColumn} ${JSON.stringify(text)}`);
      if (/^var \$b/.test(text)) await shot('non-bmp');
      if (await settle(() => key('F11')) === 'terminated') break;
    }
    return { ok: seen.some(s => /^StringConcatExpr 1:22-1:28 "'😀😀'"$/.test(s)) && seen.some(s => /^NumberVariableDeclarationExpr 1:30-.*"var \$b as/.test(s)), observed: seen };
  });
  await lib.stopDebug();
};
