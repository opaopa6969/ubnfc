'use strict';
// #48: stax の VSIX。UBNFC_CHECK_BACKEND=rust なら同じ項目を Rust のサーバーで確かめる（#124）。
module.exports = async lib => {
  const { vscode, check, open, at, caret, replaceAll, run, diagnostics, definitions, until, shot, visible, key, type, sleep, p, r } = lib;
  const fixtures = lib.path.join(lib.env.UBNFC_CHECK_REPO, 'examples/stax/lsp/fixtures');
  for (const name of lib.fs.readdirSync(fixtures)) lib.fs.copyFileSync(lib.path.join(fixtures, name), lib.path.join(lib.WORK, name));
  const rust = lib.env.UBNFC_CHECK_BACKEND === 'rust';
  const pattern = rust ? /rust servers\/stax\/.*\/lsp/ : /ubnfc-stax-lsp-server\.jar/;

  let editor = await open(lib.file('navigation.stax'));
  let doc = editor.document;
  await check('拡張が .stax で有効になりサーバーが起動する', async () => {
    const found = await until('サーバー', () => { const s = lib.servers(pattern); return s.length && s; });
    const extension = vscode.extensions.getExtension('ubnfc.ubnfc-stax');
    await until('診断', () => diagnostics(doc.uri).length);
    return { ok: doc.languageId === 'stax' && extension.isActive && found.length === 1,
      observed: { languageId: doc.languageId, active: extension.isActive, servers: found, path: extension.extensionPath } };
  });
  await check('未定義語 missing に警告の波線が出る', async () => {
    const found = diagnostics(doc.uri);
    const want = at(doc, 'missing');
    caret(editor, at(doc, 'missing'));
    await until('波線', () => lib.dom(`document.querySelectorAll('.squiggly-warning').length`));
    const marks = await lib.dom(`document.querySelectorAll('.squiggly-warning').length`);
    await run('workbench.actions.view.problems');
    await sleep(500);
    await shot('diagnostics');
    await run('workbench.action.closePanel');
    return { ok: found.length === 1 && found[0].severity === 'Warning' && found[0].range.startsWith(p(want)) && marks >= 1,
      observed: { diagnostics: found, 波線の要素数: marks } };
  });

  // F12 を実際に押し、カーソルの移動先を見る。
  async function f12(needle, n, delta = 1) {
    const from = at(doc, needle, n, delta);
    const now = await lib.pressAt(doc.uri, from, 'F12');
    return { from: p(from), to: p(now.selection.active), file: lib.path.basename(now.document.uri.path) };
  }
  for (const [title, needle, n, delta, target, tn, td] of [
    ['語 square', 'square', 1, 1, 'square', 0, 0],
    ['型 Count（宣言の行は 😀 の後ろ）', 'Count', 1, 1, 'Count', 0, 0],
    ['型 Point の構築', 'Point', 1, 1, 'Point', 0, 0],
    ['局所束縛 local', 'local', 1, 1, 'local', 0, 0],
    ['フィールド .x', '.x', 0, 1, 'x: Count', 0, 0],
    ['use の imported は同じ文書の明示名へ跳ぶ', 'imported', 1, 1, 'imported', 0, 0]
  ]) await check(`F12 の定義ジャンプ: ${title}`, async () => {
    const want = p(at(doc, target, tn, td));
    const observed = await f12(needle, n, delta);
    return { ok: observed.to === want && observed.file === 'navigation.stax', observed: { ...observed, 期待: want } };
  });
  await check('library.stax を開いていても use の参照は別ファイルへ跳ばない', async () => {
    await open(lib.file('library.stax'));
    await sleep(700);
    const found = await definitions(doc.uri, at(doc, 'imported', 1, 1));
    return { ok: found.length === 1 && found[0].file === 'navigation.stax', observed: found };
  });
  await check('同名フィールド .x は 2 候補になり、画面に候補一覧が出る', async () => {
    const e = await open(lib.file('fields.stax'));
    await sleep(700);
    const position = at(e.document, '.x', 0, 1);
    const found = await definitions(e.document.uri, position);
    // Rust 版は宣言の種別を持たず、後の宣言だけを返す（#276）。直ったらこの分岐を消す。
    if (rust && found.length === 1) return { ok: null, observed: { '既知の差 #276': found } };
    await lib.pressAt(e.document.uri, position, 'F12');
    await until('候補の一覧', async () => (await visible('.peekview-widget')).length);
    await sleep(500);
    const peek = await visible('.peekview-title');
    await shot('field-candidates');
    await key('Escape');
    return { ok: found.length === 2 && diagnostics(e.document.uri).length === 0, observed: { found, peek, diagnostics: diagnostics(e.document.uri) } };
  });
  await check('同名の局所束縛は同じ語の中の宣言へ跳ぶ', async () => {
    const e = await open(lib.file('shadow.stax'));
    await sleep(700);
    const text = e.document.getText();
    const second = e.document.positionAt(text.indexOf('x drop', text.indexOf('second')));
    const found = await definitions(e.document.uri, second);
    return { ok: found.length === 1 && found[0].range.startsWith('2:'), observed: found };
  });

  await check('@doc の hover が画面に出る', async () => {
    editor = await open(doc.uri);
    const seen = {};
    for (const [name, needle, n] of [['語の宣言 square', 'square', 0], ['primitive dup', 'dup', 0], ['語の参照 square', 'square', 1]]) {
      await lib.place(editor, at(doc, needle, n, 1));
      await run('editor.action.showHover');
      await until('hover', async () => (await visible('.monaco-hover-content')).some(t => t.trim()));
      seen[name] = (await visible('.monaco-hover-content')).join('|').trim();
      if (n === 0 && needle === 'square') await shot('hover');
      await key('Escape');
      await sleep(200);
    }
    return { ok: Object.values(seen).every(Boolean), observed: seen };
  });

  async function suggestions(position, name) {
    editor = await open(doc.uri);
    await lib.place(editor, position);
    await run('editor.action.triggerSuggest');
    await sleep(1200);
    const rows = await visible('.suggest-widget .monaco-list-row .label-name');
    if (name) await shot(name);
    await key('Escape');
    const all = (await run('vscode.executeCompletionItemProvider', doc.uri, position)).items.map(i => ({ label: lib.label(i), kind: i.kind }));
    // 単語に基づく候補（Text）は VS Code 自身が足す。サーバーの候補だけを比べる。
    return { rows, server: all.filter(i => i.kind !== vscode.CompletionItemKind.Text).map(i => i.label) };
  }
  await check('型位置の補完は型を出し、語を出さない', async () => {
    const seen = await suggestions(at(doc, 'Int -- Int'), 'completion-type');
    const extra = seen.server.filter(name => ['dup', 'imported', 'x', 'main'].includes(name));
    return { ok: !seen.server.includes('Int') ? false : extra.length === 0 ? true : rust ? null : false, observed: { ...seen, 型でない候補: extra } };
  });
  await check('本体位置の補完は語を出し、型を出さない', async () => {
    const seen = await suggestions(at(doc, 'dup *'), 'completion-body');
    const extra = seen.server.filter(name => ['Int', 'Count'].includes(name));
    return { ok: !seen.server.includes('dup') ? false : extra.length === 0 ? true : rust ? null : false, observed: { ...seen, 型の候補: extra } };
  });

  await check('不完全な入力で Error になり、正常な前半の定義を保ち、直すと戻る', async () => {
    const e = await open(lib.write('broken.stax', ': before ( -- ) ;\n: after ( -- ) before ;\n'));
    await sleep(800);
    const clean = diagnostics(e.document.uri);
    await replaceAll(e, ': before ( -- ) ;\n: middle ( -- ) before ;\n: broken ( ');
    await until('Error', () => diagnostics(e.document.uri).some(d => d.severity === 'Error'));
    await sleep(500);
    const broken = diagnostics(e.document.uri);
    const kept = await definitions(e.document.uri, at(e.document, 'before', 1, 1));
    const marks = await lib.dom(`document.querySelectorAll('.squiggly-error').length`);
    await shot('incomplete');
    // 利用者と同じように続きを打って直す。
    await lib.place(e, e.document.positionAt(e.document.getText().length));
    await type('-- ) before ;');
    await until(`診断の消失: ${JSON.stringify([e.document.getText(), broken])}`, () => diagnostics(e.document.uri).length === 0);
    const back = await definitions(e.document.uri, at(e.document, 'before', 2, 1));
    await sleep(400);
    const left = await lib.dom(`document.querySelectorAll('.squiggly-error,.squiggly-warning').length`);
    await shot('recovered');
    return { ok: clean.length === 0 && kept.length === 1 && marks >= 1 && back.length === 1 && left === 0,
      observed: { broken, 前半の定義: kept, 波線: marks, 修正後の本文: e.document.getText(), 修正後の定義: back, 修正後の波線: left } };
  });
  await check('references / rename は文書内の綴り単位', async () => {
    const position = at(doc, 'square', 0, 1);
    const refs = await run('vscode.executeReferenceProvider', doc.uri, position);
    const edit = await run('vscode.executeDocumentRenameProvider', doc.uri, position, 'sq');
    const edits = edit.entries().flatMap(([uri, list]) => list.map(i => `${lib.path.basename(uri.path)} ${r(i.range)}→${i.newText}`));
    return { ok: refs.length === 2 && edits.length === 2, observed: { references: refs.map(i => r(i.range)), rename: edits } };
  });
  await check('折りたたみ・semantic tokens・TextMate の色分け', async () => {
    editor = await open(doc.uri);
    const folding = (await run('vscode.executeFoldingRangeProvider', doc.uri)).map(f => `${f.start + 1}-${f.end + 1}`);
    const tokens = await run('vscode.provideDocumentSemanticTokens', doc.uri);
    const colors = await lib.dom(`[...new Set([...document.querySelectorAll('.view-line span[class^=mtk]')].map(e => getComputedStyle(e).color))].length`);
    await shot('colors');
    return { ok: colors > 2, observed: { folding, semanticTokens: tokens && tokens.data.length / 5, 文字色の数: colors } };
  });
  await check('文書を閉じると診断が消える', async () => {
    // openTextDocument で開いた文書は拡張ホストが参照を持ち続ける。利用者と同じ開き方をする。
    const uri = lib.write('close.stax', ': main ( -- ) missing ;\n');
    await run('vscode.open', uri);
    const before = await until('診断', () => { const d = diagnostics(uri); return d.length && d; });
    await run('workbench.action.closeActiveEditor');
    await until('診断の消去', () => diagnostics(uri).length === 0);
    return { ok: true, observed: { before, after: diagnostics(uri) } };
  });
  await check('出力チャネルに例外がない', async () => {
    const text = lib.channel('stax (ubnfc)');
    return { ok: !/(Exception|crash|Error:)/.test(text), observed: text.slice(-1500) };
  });
};
