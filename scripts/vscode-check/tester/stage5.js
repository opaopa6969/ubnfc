'use strict';
// #60 / #61 / #62 / #25: Stage5 の差し込み部品（署名・整形・quick fix）と inlay hint。
module.exports = async lib => {
  const { vscode, check, open, at, caret, replaceAll, run, diagnostics, until, shot, visible, key, type, sleep, p, r } = lib;
  const texts = async (editor, text) => { await replaceAll(editor, text); await sleep(700); };

  let editor = await open(lib.write('signature.demo', ''));
  await check('Stage5 のサーバーが差し込み部品つきで起動する', async () => {
    const found = await until('サーバー', () => { const s = lib.servers(/stage5\.lsp\.ServerMain/); return s.length && s; });
    await sleep(1500);
    return { ok: found.length === 1, observed: found };
  });

  // #60。文字を打ってトリガーから出し、画面の太字（強調された引数）を読む。
  const shown = async () => ({ 署名: (await visible('.parameter-hints-widget .signature')).join('|'),
    強調: (await visible('.parameter-hints-widget .signature .parameter.active')).join('|') });
  for (const [title, before, typed, after, signature, active, name] of [
    ['sum(1, | は第 2 引数', '', 'sum(1, ', '', 'sum(left, right)', 'right', 'signature-second'],
    ['sum(1, inc(|2)) は内側の inc', 'sum(1, inc', '(', '2))', 'inc(value)', 'value', 'signature-inner'],
    ['/* 😀 */ sum(1,|2) は外側の第 2 引数', '/* 😀 */ sum(1', ',', '2)', 'sum(left, right)', 'right', 'signature-bmp']
  ]) await check(`signature help: ${title}`, async () => {
    await key('Escape');
    await texts(editor, before + after);
    caret(editor, editor.document.positionAt(before.length));
    await sleep(300);
    await run('workbench.action.focusActiveEditorGroup');
    await type(typed);
    await until('署名の表示', async () => (await shown()).署名);
    await sleep(400);
    const seen = await shown();
    await shot(name);
    return { ok: seen.署名.includes(signature) && seen.強調 === active, observed: { ...seen, 本文: editor.document.getText(), カーソル: p(editor.selection.active) } };
  });
  await key('Escape');

  // #61
  const format = async (name, text) => {
    const e = await open(lib.write(name, text));
    await sleep(800);
    const version = e.document.version;
    await run('editor.action.formatDocument');
    await sleep(700);
    return { e, changed: e.document.version !== version, text: e.document.getText() };
  };
  await check('整形: let  total=5; が let total = 5; になり、再実行で編集がない', async () => {
    const first = await format('format.demo', 'let  total=5;');
    await shot('format');
    const version = first.e.document.version;
    await run('editor.action.formatDocument');
    await sleep(600);
    return { ok: first.text === 'let total = 5;\n' && first.e.document.version === version,
      observed: { 整形後: first.text, 再実行で変わった: first.e.document.version !== version } };
  });
  await check('整形: ブロック・絵文字のコメント・文字列を保つ', async () => {
    const seen = await format('format-block.demo', '{\n/* 😀 keep */ let  total=5;\nnote  "😀 // keep";}\n');
    await shot('format-block');
    return { ok: seen.text === '{\n  /* 😀 keep */\n  let total = 5;\n  note "😀 // keep";\n}\n', observed: seen.text };
  });
  await check('整形: 未完の let total = には編集がない', async () => {
    const seen = await format('format-incomplete.demo', 'let total =');
    return { ok: !seen.changed && seen.text === 'let total =', observed: { 変わった: seen.changed, text: seen.text } };
  });

  // #62。電球のメニューを画面で開いて選ぶ。
  async function fix(name, text, line) {
    const e = await open(lib.write(name, text));
    const before = await until('診断', () => { const d = diagnostics(e.document.uri); return d.length && d; });
    caret(e, e.document.lineAt(line).range.end);
    await sleep(500);
    await run('editor.action.quickFix');
    await until('メニュー', async () => (await visible('.action-widget .monaco-list-row')).some(t => t.includes('末尾に ;')));
    const menu = await visible('.action-widget .monaco-list-row');
    await shot(name.replace('.demo', ''));
    await key('Enter');
    let cleared = true;
    try { await until('診断の消失', () => diagnostics(e.document.uri).length === 0); } catch { cleared = false; }
    await shot(name.replace('.demo', '-after'));
    return { before, menu, text: e.document.getText(), cleared };
  }
  await check('Quick Fix: 末尾に ; を挿入して診断が消える', async () => {
    const seen = await fix('quickfix.demo', 'let n = 1', 0);
    return { ok: seen.text === 'let n = 1;' && seen.cleared, observed: seen };
  });
  await check('Quick Fix: 同じ行の前に絵文字があっても挿入位置がずれない', async () => {
    const seen = await fix('quickfix-bmp.demo', 'note "😀"; let n = 1', 0);
    return { ok: seen.text === 'note "😀"; let n = 1;' && seen.cleared, observed: seen };
  });
  await check('Quick Fix: let n = では候補が出ない', async () => {
    const e = await open(lib.write('quickfix-none.demo', 'let n ='));
    const found = await until('診断', () => { const d = diagnostics(e.document.uri); return d.length && d; });
    const end = e.document.lineAt(0).range.end;
    const actions = await run('vscode.executeCodeActionProvider', e.document.uri, new vscode.Range(end, end));
    caret(e, end);
    await sleep(300);
    await run('editor.action.quickFix');
    await sleep(700);
    const message = await visible('.monaco-editor-overlaymessage');
    await shot('quickfix-none');
    await key('Escape');
    return { ok: found.length > 0 && actions.length === 0, observed: { found, actions: actions.map(a => a.title), 画面: message } };
  });

  await check('inlay hint: name: / value: が終端の直前に出て、絵文字の後ろでもずれない', async () => {
    const e = await open(lib.write('inlay.demo', '/* 😀😀 */ let alpha = 2;\nuse alpha;\n'));
    await sleep(1200);
    const hints = await run('vscode.executeInlayHintProvider', e.document.uri, new vscode.Range(0, 0, 2, 0));
    const lines = await visible('.editor-instance .view-line');
    await shot('inlay');
    const first = lines[0].replace(/\u00a0/g, ' ');
    return { ok: /let name:\s*alpha = value:\s*2;/.test(first), observed: { hints: hints.map(h => `${p(h.position)} ${lib.label(h)}`), lines } };
  });
  await check('出力チャネルに例外がない', async () => {
    const text = lib.channel('Stage5 (ubnfc)');
    return { ok: !/(Exception|crash|Error[: ])/.test(text), observed: text.slice(-600) };
  });
};
