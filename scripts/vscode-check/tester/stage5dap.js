'use strict';
// #27 / #76 / #77 / #78 / #79 / #80: bridge を差した Stage5 の DAP。
module.exports = async lib => {
  const { vscode, addWatch, check, open, run, until, shot, visible, key, type, mouse, box, sleep, settle, top, request, launch, breakpoint } = lib;
  const SUM = 'org.unlaxer.ubnfc.examples.stage5.SumEvaluatorBridge';
  const part = lib.env.UBNFC_CHECK_PART;
  const start = async (uri, evaluator, stopOnEntry = true) => {
    await open(uri);
    return settle(() => launch('stage5', uri, { evaluator, stopOnEntry }));
  };
  const fresh = async () => { await lib.stopDebug(); lib.clearBreakpoints(); await sleep(200); };
  const said = (from = 0) => lib.events('output', from).map(m => `${m.body.category}:${m.body.output.trimEnd()}`).filter(t => !/Parsed|Completed/.test(t));
  const registered = (from = 0) => lib.responses('setBreakpoints', from).flatMap(m => m.body.breakpoints)
    .map(b => ({ line: b.line, column: b.column, verified: b.verified, message: b.message }));
  const watchRows = () => visible('.debug-watch .monaco-list-row');
  const watchValue = async () => ((await watchRows()).find(t => t.includes('total')) || '').replace(/\s+/g, ' ').trim();
  const buttons = () => lib.dom(`[...document.querySelectorAll('.debug-toolbar .action-label')].map(e => ({ name: e.getAttribute('aria-label'), disabled: e.classList.contains('disabled') }))`);
  const press = async word => {
    await until(`有効なボタン: ${word}`, async () => (await buttons()).some(b => (b.name || "").startsWith(word) && !b.disabled));
    const at = await box(`[...document.querySelectorAll('.debug-toolbar .action-label')].find(e => (e.getAttribute('aria-label') || '').startsWith(${JSON.stringify(word)}))`);
    if (!at) throw new Error(`ボタンがない: ${word}`);
    await mouse(at.x, at.y);
  };
  /** breakpoint の印に重ねた説明（未検証の理由）。 */
  async function breakpointHover() {
    const at = await box(`document.querySelector('.glyph-margin-widgets [class*="codicon-debug-breakpoint"], .glyph-margin-widgets .codicon-debug-hint')`);
    if (!at) return [];
    await mouse(at.x, at.y, { move: true });
    await sleep(1300);
    return visible('.monaco-hover-content, .hover-contents');
  }
  /** 右クリックの品書き（shadow DOM の中も読む）。 */
  const menuItems = () => lib.dom(`(() => { const out = []; (function walk(root) { for (const e of root.querySelectorAll('*')) {
    if (e.shadowRoot) walk(e.shadowRoot);
    if (e.matches('.monaco-menu .action-item')) out.push({ text: e.innerText.trim(), disabled: e.classList.contains('disabled') || !!e.querySelector('.disabled') });
  } })(document); return out.filter(i => i.text); })()`);
  await run('workbench.view.debug');

  if (part === 'watch') {
    const two = lib.write('two.demo', 'let a = 2; let b = 3;\n');
    const single = lib.write('single.demo', 'let single = 7;\n');
    await check('#27 Watch の total が 5、別の入力の再 launch で 7', async () => {
      await start(two, SUM);
      await addWatch('total');
      const first = await watchValue();
      await shot('watch-5');
      await lib.stopDebug();
      await start(single, SUM);
      await sleep(600);
      const second = await watchValue();
      await shot('watch-7');
      return { ok: /total\s*[=:]\s*5$/.test(first) && /total\s*[=:]\s*7$/.test(second), observed: { first, second } };
    });
    await check('#79 Watch の「値の設定」が有効にならず、直接の setExpression は理由つきで失敗し、状態が変わらない', async () => {
      const before = [await watchValue(), await top()];
      const at = await box(`document.querySelector('.debug-watch .monaco-list-row')`);
      await mouse(at.x, at.y, { button: 'right' });
      await sleep(500);
      const menu = await menuItems();
      await shot('watch-menu');
      await key('Escape');
      const session = vscode.debug.activeDebugSession;
      const frame = (await lib.stack())[0];
      const answer = await request('setExpression', { expression: 'total', value: '9', frameId: frame.id });
      await sleep(300);
      const after = [await watchValue(), await top()];
      const set = menu.filter(i => /Set Value/.test(i.text));
      return { ok: menu.length > 0 && set.every(i => i.disabled) && !answer.ok && String(before) === String(after) && !!session,
        observed: { menu, answer, before, after, capability: lib.responses('initialize').at(-1).body.supportsSetExpression } };
    });
    await check('NOOP: Watch は未対応、逆実行のボタンなし、setExpression も同じ', async () => {
      await fresh();
      await start(two, undefined);
      await sleep(600);
      const value = await watchValue();
      const names = (await buttons()).map(b => b.name);
      const answer = await request('setExpression', { expression: 'total', value: '9' });
      await shot('noop');
      return { ok: !/\d/.test(value) && names.length > 0 && !names.some(n => /Step Back|Reverse/.test(n)) && !answer.ok,
        observed: { value, names, answer, response: lib.responses('evaluate').at(-1).message } };
    });
    await fresh();
    await check('#27 Stage5 の列 breakpoint: 絵文字のコメントの後ろの候補を選んで止まる', async () => {
      const uri = lib.write('column.demo', '/* 😀 */ let a = 2; let b = 3; let c = 4;\n');
      const e = await open(uri);
      await start(uri, SUM);
      breakpoint(uri, 1);
      await sleep(1200);
      const marks = await lib.dom(`[...document.querySelectorAll('.debug-breakpoint-placeholder')].map(e => {
        const r = e.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; }).filter(m => m.x > 0)`);
      await shot('column-candidates');
      const middle = marks.at(-2);
      await mouse(middle.x, middle.y);
      await sleep(500);
      vscode.debug.removeBreakpoints(vscode.debug.breakpoints.filter(b => b.location.range.start.character === 0));
      await sleep(400);
      const reason = await settle(() => run('workbench.action.debug.continue'));
      await shot('column-stopped');
      const want = e.document.getText().indexOf('let b') + 1;
      return { ok: marks.length >= 3 && reason === 'breakpoint' && (await top()) === `Let 1:${want}`,
        observed: { 候補の数: marks.length, 置いた列: vscode.debug.breakpoints.map(b => b.location.range.start.character + 1), top: await top(), reason } };
    });
  }

  if (part === 'conditions') {
    const zero = 'let n = 0;\nlet broken = 2;\nlet unsure = 3;\n{ let n = 3; }\n';
    await check('#76 n > 0 は n = 0 を通過し、別スコープの n = 3 で止まる。例外と未知の式は通知だけ', async () => {
      const uri = lib.write('conditions.demo', zero);
      breakpoint(uri, 1, 1, { condition: 'n > 0' });
      breakpoint(uri, 2, 1, { condition: 'failed' });
      breakpoint(uri, 3, 1, { condition: 'unknown' });
      breakpoint(uri, 4, 3, { condition: 'n > 0' });
      const from = lib.wire.length;
      const reason = await start(uri, 'CheckBridges$Conditions', false);
      await run('workbench.panel.repl.view.focus');
      await sleep(400);
      const rows = await visible('.repl .monaco-list-row');
      await shot('condition');
      return { ok: reason === 'breakpoint' && (await top()) === 'Let 4:3' && said(from).length === 2 && rows.some(t => t.includes('評価に失敗')) && rows.some(t => t.includes('評価できません')),
        observed: { reason, top: await top(), 通知: said(from), 画面: rows, 登録: registered(from) } };
    });
    await check('#76 NOOP: 保存済みの条件は未検証と理由が表示され、止まらない', async () => {
      await fresh();
      const uri = lib.write('conditions-noop.demo', 'let n = 3;\n');
      breakpoint(uri, 1, 1, { condition: 'n > 0' });
      const from = lib.wire.length;
      await start(uri, undefined);
      await sleep(500);
      const hover = await breakpointHover();
      const icon = await lib.dom(`[...document.querySelectorAll('.glyph-margin-widgets [class*="codicon-debug"]')].map(e => e.className)`);
      await shot('condition-noop');
      // 条件の入力欄を VS Code が出すかどうかも見る。
      lib.clearBreakpoints();
      lib.caret(await open(uri), new vscode.Position(0, 0));
      await run('editor.debug.action.conditionalBreakpoint');
      await sleep(500);
      const widget = await visible('.breakpoint-widget');
      await shot('condition-noop-widget');
      await key('Escape');
      // もう一度登録してから続行し、その位置で止まらず終わることを見る。
      breakpoint(uri, 1, 1, { condition: 'n > 0' });
      await sleep(400);
      const reason = await settle(() => run('workbench.action.debug.continue'));
      return { ok: registered(from).every(b => !b.verified && /EvaluatorBridge/.test(b.message || '')) && hover.length > 0 && reason === 'terminated',
        observed: { 続行の結果: reason,  登録: registered(from), 印の説明: hover, icon, capability: lib.responses('initialize').at(-1).body.supportsConditionalBreakpoints, 条件の入力欄: widget } };
    });
    const hits = lib.write('hits.demo', 'let a = 1; let b = 2; let c = 3;\n');
    await check('#77 ヒット回数 3 は 3 番目の候補 let b で止まり、再 launch で数え直す', async () => {
      await fresh();
      breakpoint(hits, 1, 1, { hit: '3' });
      const first = [await start(hits, undefined, false), await top()];
      await shot('hit');
      await lib.stopDebug();
      const second = [await start(hits, undefined, false), await top()];
      return { ok: first.join() === 'breakpoint,Let 1:12' && second.join() === first.join(), observed: { first, second } };
    });
    await check('#77 >= 3 は未検証と理由が表示される', async () => {
      await fresh();
      breakpoint(hits, 1, 1, { hit: '>= 3' });
      const from = lib.wire.length;
      await start(hits, undefined);
      await sleep(400);
      const hover = await breakpointHover();
      await shot('hit-invalid');
      return { ok: registered(from).some(b => !b.verified && /hit condition/.test(b.message || '')) && hover.some(t => /hit condition/.test(t)), observed: { 登録: registered(from), 印の説明: hover } };
    });
  }

  if (part === 'logpoints') {
    const text = 'let a = 2;\n  let b = 3;\nuse a;\n';
    const uri = lib.write('logpoints.demo', text);
    const template = 'total={total} / {{{total}}}';
    const rows = async () => { await run('workbench.panel.repl.view.focus'); await sleep(400); return visible('.repl .monaco-list-row'); };
    await check('#78 logpoint は total=5 / {5} を表示し、それだけでは止まらない', async () => {
      breakpoint(uri, 2, 1, { log: template });
      const from = lib.wire.length;
      const reason = await start(uri, SUM, false);
      const seen = await rows();
      await shot('logpoint');
      return { ok: reason === 'terminated' && said(from).join() === 'console:total=5 / {5}' && seen.some(t => t.includes('total=5 / {5}')), observed: { reason, 通知: said(from), 画面: seen } };
    });
    await check('#78 同じ候補の通常 breakpoint はログの後に止まる', async () => {
      await fresh();
      breakpoint(uri, 2, 1, { log: template });
      breakpoint(uri, 2, 3);
      const from = lib.wire.length;
      const reason = await start(uri, SUM, false);
      const order = lib.wire.slice(from).filter(m => m.type === 'event' && (m.event === 'stopped' || /total=/.test(m.body && m.body.output || ''))).map(m => m.event);
      await shot('logpoint-stop');
      return { ok: reason === 'breakpoint' && order.join() === 'output,stopped' && (await top()) === 'Let 2:3', observed: { reason, order, top: await top(), 登録: registered(from) } };
    });
    await check('#78 {unknown} はエラー表示の後に通過する', async () => {
      await fresh();
      breakpoint(uri, 2, 1, { log: '値={unknown}' });
      const from = lib.wire.length;
      const reason = await start(uri, SUM, false);
      const seen = await rows();
      return { ok: reason === 'terminated' && said(from).join().startsWith('stderr:') && seen.some(t => t.includes('logpoint の式を評価できません')), observed: { reason, 通知: said(from), 画面: seen } };
    });
    await check('#78 NOOP: 式つきは拒否、文字列だけは出力', async () => {
      await fresh();
      breakpoint(uri, 1, 1, { log: '式={total}' });
      breakpoint(uri, 2, 1, { log: '文字列だけ' });
      const from = lib.wire.length;
      const reason = await start(uri, undefined, false);
      const seen = await rows();
      await shot('logpoint-noop');
      const list = registered(from);
      return { ok: reason === 'terminated' && list.some(b => !b.verified && /EvaluatorBridge/.test(b.message || '')) && said(from).join() === 'console:文字列だけ', observed: { 登録: list, 通知: said(from), 画面: seen } };
    });
  }

  if (part === 'reverse') {
    const uri = lib.write('reverse.demo', 'let a = 2;\nlet b = 3;\nlet c = 4;\n');
    const state = async () => { await sleep(500); return `${await top()} ${await watchValue()}`; };
    const go = () => run('workbench.action.debug.continue');
    await check('#80 ステップバックで B の 5 から A の 2 へ、逆方向の続行で B の 5 へ戻る', async () => {
      await start(uri, 'CheckBridges$HistoricalTotals');
      await addWatch('total');
      const seen = {};
      seen.entry = await state();
      await settle(() => run('workbench.action.debug.stepInto')); seen.A = await state();
      breakpoint(uri, 2); await sleep(400);
      await settle(go); seen.B = await state();
      await shot('reverse-b');
      const names = await buttons();
      await settle(() => press('Step Back')); seen.back = await state();
      await shot('reverse-back');
      await settle(go); seen.B2 = await state();
      await settle(() => run('workbench.action.debug.stepOver')); seen.C = await state();
      await settle(() => press('Reverse')); seen.reverse = await state();
      await shot('reverse-continue');
      return { ok: /^Let 1:1 .*2$/.test(seen.A) && /^Let 2:1 .*5$/.test(seen.B) && seen.back === seen.A && /^Let 3:1 .*9$/.test(seen.C) && seen.reverse === seen.B, observed: { ...seen, ボタン: names } };
    });
    // 失敗は画面の通知で知らされ、停止位置と値が残る。
    const refused = async name => {
      const before = await state();
      const from = lib.wire.length;
      await press('Step Back');
      await until('失敗の応答', () => lib.responses('stepBack', from).length);
      const after = await state();
      const notice = await visible('.notification-toast .notification-list-item-message, .repl .monaco-list-row');
      await shot(name);
      await run('notifications.clearAll');
      const answer = lib.responses('stepBack', from)[0];
      return { ok: answer.success === false && before === after, observed: { before, after, message: answer.message, 画面: notice } };
    };
    await check('#80 再 launch の後は前回の停止点へ戻れず、先頭で失敗しても状態を保つ', async () => {
      await lib.stopDebug();
      await start(uri, 'CheckBridges$HistoricalTotals');
      return refused('reverse-first');
    });
    await check('#80 復元の失敗でも停止位置と値を保つ', async () => {
      await fresh();
      await start(uri, 'CheckBridges$RejectingTotals');
      await settle(() => run('workbench.action.debug.stepInto'));
      return refused('reverse-rejected');
    });
    await check('#80 NOOP では両方の操作が出ない', async () => {
      await fresh();
      await start(uri, undefined);
      await sleep(400);
      const names = (await buttons()).map(b => b.name);
      await shot('reverse-noop');
      return { ok: names.length > 0 && !names.some(n => /Step Back|Reverse/.test(n)), observed: names };
    });
  }
  await lib.stopDebug();
};
