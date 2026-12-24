'use strict';
// #28: P4 / UBNF の VSIX の編集機能。UBNFC_CHECK_TARGET=p4|ubnf、UBNFC_CHECK_BACKEND=java|rust。
module.exports = async lib => {
  const { vscode, check, open, at, caret, run, diagnostics, definitions, until, shot, visible, key, type, sleep, p, r } = lib;
  const p4 = lib.env.UBNFC_CHECK_TARGET === 'p4';
  const rust = lib.env.UBNFC_CHECK_BACKEND === 'rust';
  const target = p4 ? 'p4' : 'ubnf';
  const ext = p4 ? '.tiny' : '.ubnf';
  const fixtures = lib.path.join(lib.env.UBNFC_CHECK_REPO, `examples/${target}-vscode/server/src/test/resources/fixtures`);
  for (const name of lib.fs.readdirSync(fixtures)) lib.fs.copyFileSync(lib.path.join(fixtures, name), lib.path.join(lib.WORK, name));
  const input = p4
    ? { main: 'declarations', symbol: 'price', uses: 3, renamed: 'cost',
        scope: 'undefined-ref', bmp: 'non-bmp-nav', bmpUse: ['$b', 1], bmpDecl: ['b as', 0], partial: ['partial', '$pri', 4, 1] }
    : { main: 'refs', symbol: 'Item', uses: 3, renamed: 'Label',
        scope: null, bmp: 'non-bmp', bmpUse: ['Word', 0], bmpDecl: ['Word ::=', 0], partial: ['refs', 'Name | Number', 0, 0] };
  const pattern = rust ? new RegExp(`rust servers/${target}/.*/lsp`) : new RegExp(`ubnfc-${target}-lsp-server\\.jar`);
  const id = p4 ? 'ubnfc.ubnfc-tinyexpression-p4' : 'ubnfc.ubnfc-ubnf';
  const channelName = p4 ? 'TinyExpression P4 (ubnfc)' : 'UBNF (ubnfc)';

  const editor = await open(lib.file(input.main + ext));
  const doc = editor.document;
  await check('拡張が有効になりサーバーが起動する', async () => {
    const found = await until('サーバー', () => { const s = lib.servers(pattern); return s.length && s; });
    await until('応答', async () => (await run('vscode.executeDocumentSymbolProvider', doc.uri) || []).length);
    const extension = vscode.extensions.getExtension(id);
    return { ok: extension.isActive && found.length === 1, observed: { languageId: doc.languageId, servers: found, 診断: diagnostics(doc.uri) } };
  });
  await check('構文エラーの診断と波線', async () => {
    const e = await open(lib.file('invalid-syntax' + ext));
    const found = await until('診断', () => { const d = diagnostics(e.document.uri); return d.length && d; });
    await until('波線', () => lib.dom(`document.querySelectorAll('.squiggly-error').length`));
    caret(e, e.document.lineAt(e.document.lineCount - 1).range.end);
    await run('workbench.actions.view.problems');
    await sleep(400);
    await shot('syntax-error');
    await run('workbench.action.closePanel');
    return { ok: found.some(d => d.severity === 'Error'), observed: found };
  });
  await check('scope の診断（未定義参照）と波線', async () => {
    const e = await open(input.scope ? lib.file(input.scope + ext)
      : lib.write('undefined.ubnf', 'grammar Undefined {\n  @root Expr ::= Missing ;\n}\n'));
    // UBNF の未定義規則は front の検査（--validator）が出す。既定の構成では出ない。
    if (!p4 && !lib.env.UBNFC_CHECK_VALIDATOR) {
      await sleep(2000);
      return { ok: diagnostics(e.document.uri).length === 0, observed: { 既定の構成では診断なし: diagnostics(e.document.uri) } };
    }
    const found = await until('診断', () => { const d = diagnostics(e.document.uri); return d.length && d; });
    await until('波線', () => lib.dom(`document.querySelectorAll('.squiggly-warning,.squiggly-error').length`));
    await shot('scope');
    return { ok: found.length >= 1, observed: found };
  });
  await check('F12 の definition', async () => {
    const jump = async (position, want) => {
      const now = await lib.pressAt(doc.uri, position, 'F12');
      return { from: p(position), to: p(now.selection.active), 期待: p(want) };
    };
    const seen = p4
      ? [await jump(at(doc, 'price', 1, 1), at(doc, 'price')), await jump(at(doc, 'count', 1, 1), at(doc, 'count'))]
      : [await jump(at(doc, 'Name', 0, 1), at(doc, 'Name ::=')), await jump(at(doc, 'Item', 0, 1), at(doc, 'Item ::='))];
    return { ok: seen.every(s => s.to === s.期待), observed: seen };
  });
  await check('references（Shift+F12 の一覧）', async () => {
    const position = at(doc, input.symbol, 0, 1);
    const found = await run('vscode.executeReferenceProvider', doc.uri, position);
    await lib.pressAt(doc.uri, position, 'F12', 8);
    await until('一覧', async () => (await visible('.peekview-widget')).length);
    await sleep(400);
    const title = await visible('.peekview-title');
    await shot('references');
    await key('Escape');
    return { ok: found.length === input.uses, observed: { ranges: found.map(i => r(i.range)), 画面の見出し: title } };
  });
  await check('F2 の rename が全参照へ反映され、診断が増えない', async () => {
    const e = await open(doc.uri);
    const before = doc.getText();
    const problems = diagnostics(doc.uri).length;
    caret(e, at(doc, input.symbol, 0, 1));
    await sleep(300);
    await key('F2');
    await until('入力欄', async () => (await visible('.rename-box')).length);
    await key('a', 2);
    await type(input.renamed);
    await shot('rename');
    await key('Enter');
    await until('変更', () => doc.getText() !== before);
    await sleep(700);
    const after = doc.getText();
    const count = after.split(input.renamed).length - 1;
    const same = diagnostics(doc.uri).length === problems;
    await run('undo');
    await until('取り消し', () => doc.getText() === before);
    return { ok: count === input.uses && same, observed: { after, 件数: count } };
  });
  await check('folding の範囲と画面での折りたたみ', async () => {
    // UBNF 自身は @scopeTree を持たないので、折りたためるのは複数行のブロックコメント。
    const uri = p4 ? doc.uri : lib.write('folding.ubnf', '/*\n 😀 説明\n 続き\n*/\n' + doc.getText());
    await open(uri);
    await until('索引', async () => (await run('vscode.executeDocumentSymbolProvider', uri) || []).length);
    const folding = (await run('vscode.executeFoldingRangeProvider', uri)).map(f => `${f.start + 1}-${f.end + 1}`);
    const lines = () => lib.dom(`document.querySelectorAll('.editor-instance .view-line').length`);
    const before = await lines();
    await run('editor.foldAll');
    await sleep(400);
    const after = await lines();
    await shot('folded');
    await run('editor.unfoldAll');
    return { ok: folding.length >= 1 && after < before, observed: { folding, 表示行数: [before, after] } };
  });
  await check('semantic tokens と TextMate の色分け', async () => {
    await open(doc.uri);
    const legend = await run('vscode.provideDocumentSemanticTokensLegend', doc.uri);
    const tokens = await run('vscode.provideDocumentSemanticTokens', doc.uri);
    const kinds = {};
    for (let i = 3; i < tokens.data.length; i += 5) { const k = legend.tokenTypes[tokens.data[i]]; kinds[k] = (kinds[k] || 0) + 1; }
    const colors = await lib.dom(`[...new Set([...document.querySelectorAll('.view-line span[class^=mtk]')].map(e => getComputedStyle(e).color))]`);
    await shot('colors');
    return { ok: tokens.data.length > 0 && colors.length > 1, observed: { トークン数: tokens.data.length / 5, kinds, 文字色: colors } };
  });
  await check('completion の候補一覧', async () => {
    const e = await open(lib.file(input.partial[0] + ext));
    await sleep(500);
    const position = at(e.document, input.partial[1], input.partial[3], input.partial[2]);
    caret(e, position);
    await sleep(300);
    await run('editor.action.triggerSuggest');
    await until('一覧', async () => (await visible('.suggest-widget .monaco-list-row')).length);
    await sleep(500);
    const rows = await visible('.suggest-widget .monaco-list-row .label-name');
    await shot('completion');
    await key('Escape');
    const server = (await run('vscode.executeCompletionItemProvider', e.document.uri, position)).items
      .filter(i => i.kind !== vscode.CompletionItemKind.Text).map(lib.label);
    const want = p4 ? 'price' : 'Item';
    return { ok: server.includes(want) && rows.length > 0 && rows.every(row => server.includes(row)), observed: { rows, server: server.slice(0, 40), 件数: server.length } };
  });
  await check('hover の表示', async () => {
    const e = await open(doc.uri);
    const seen = {};
    for (const [name, needle, n, d] of [['宣言', input.symbol, 0, 1], ['参照', input.symbol, 1, 1]]) {
      caret(e, at(doc, needle, n, d));
      await sleep(300);
      await run('editor.action.showHover');
      await until('hover', async () => (await visible('.monaco-hover-content')).some(t => t.trim()));
      seen[name] = (await visible('.monaco-hover-content')).join('|').trim();
      await shot('hover');
      await key('Escape');
      await sleep(200);
    }
    return { ok: Object.values(seen).every(Boolean), observed: seen };
  });
  await check('絵文字の後ろの definition', async () => {
    const e = await open(lib.file(input.bmp + ext));
    await until('索引', async () => (await run('vscode.executeDocumentSymbolProvider', e.document.uri) || []).length);
    const want = at(e.document, ...input.bmpDecl);
    const to = (await lib.pressAt(e.document.uri, at(e.document, input.bmpUse[0], input.bmpUse[1], 1), 'F12')).selection.active;
    return { ok: to.isEqual(want), observed: { to: p(to), 期待: p(want), 行: e.document.lineAt(want).text } };
  });

  // #25: 終端 token に直接付いた capture 名が、その token の直前に表示される。
  const line = number => lib.dom(`(() => { const top = l => parseFloat(l.style.top);
    return [...document.querySelectorAll('.editor-instance .view-line')].sort((a, b) => top(a) - top(b))
      .map(l => l.textContent.replace(/\\u00a0/g, ' '))[${number}]; })()`);
  await check('inlay hint が token の直前に出て、絵文字の後ろでもずれず、無効にすると消える', async () => {
    const e = await open(lib.file(input.bmp + ext));
    await sleep(900);
    const all = new vscode.Range(0, 0, e.document.lineCount, 0);
    const hints = (await run('vscode.executeInlayHintProvider', e.document.uri, all)).map(h => {
      const name = typeof h.label === 'string' ? h.label : h.label.map(x => x.value).join('');
      return { 位置: p(h.position), label: name, 直後: e.document.lineAt(h.position).text.slice(h.position.character, h.position.character + 12), line: h.position.line };
    });
    const count = lib.fs.readFileSync(e.document.uri.fsPath, 'utf8').split('\n').length;
    const shown = [];
    for (let i = 0; i < count; i++) shown.push(await line(i));
    await shot('inlay-on');
    const settings = vscode.workspace.getConfiguration('editor');
    await settings.update('inlayHints.enabled', 'off', vscode.ConfigurationTarget.Global);
    await sleep(700);
    const hidden = [];
    for (let i = 0; i < count; i++) hidden.push(await line(i));
    await shot('inlay-off');
    await settings.update('inlayHints.enabled', undefined, vscode.ConfigurationTarget.Global);
    const squeeze = text => (text || '').replace(/\s/g, '');
    // 応答の位置へ label を差し込んだ行と、画面に描かれた行を比べる。
    const expected = shown.map((_, i) => {
      let text = i < e.document.lineCount ? e.document.lineAt(i).text : '';
      for (const h of hints.filter(x => x.line === i).reverse()) {
        const c = Number(h.位置.split(':')[1]) - 1;
        text = text.slice(0, c) + h.label + text.slice(c);
      }
      return text;
    });
    const placed = shown.map((text, i) => squeeze(text) === squeeze(expected[i]));
    return { ok: hints.length > 0 && placed.every(Boolean) && hidden.every((t, i) => squeeze(t) === squeeze(e.document.lineAt(Math.min(i, e.document.lineCount - 1)).text)),
      observed: { hints, 有効時の画面: shown, 無効時の画面: hidden, placed } };
  });
  await check('出力チャネルに例外がない', async () => {
    const text = lib.channel(channelName);
    return { ok: !/(Exception|crash|Error[: ])/.test(text), observed: text.slice(-800) };
  });
};
