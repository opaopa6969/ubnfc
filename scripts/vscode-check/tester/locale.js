'use strict';
// #297: 表示言語（run.sh に UBNFC_CHECK_LOCALE=ja|en）で、拡張の題・設定の説明・client の出力・DAP の文が変わる。
// UBNFC_CHECK_TARGET=p4|ubnf、UBNFC_CHECK_BACKEND=java|rust（既定 java）。日本語の表示には日本語の language pack を
// UBNFC_CHECK_EXT に入れ、その一覧（一度起動した user-data の languagepacks.json）を UBNFC_CHECK_LANGUAGE_PACKS に渡す
// （無いと VS Code の表示言語は en のまま）。
module.exports = async lib => {
  const { vscode, check, open, run, until, shot, visible, key, type, sleep, settle, launch, breakpoint } = lib;
  const english = lib.env.UBNFC_CHECK_LOCALE === 'en';
  const p4 = lib.env.UBNFC_CHECK_TARGET === 'p4';
  const target = p4 ? 'p4' : 'ubnf';
  const kind = p4 ? 'tinyexpression-p4' : 'ubnf';
  const name = p4 ? 'TinyExpression P4 (ubnfc)' : 'UBNF (ubnfc)';
  const section = p4 ? 'ubnfcP4' : 'ubnfcUbnf';
  const japanese = /[\u3000-\u30ff\u4e00-\u9fff\uff00-\uffef]/;
  const inLanguage = text => typeof text === 'string' && text.length > 0 && japanese.test(text) !== english;
  const fixtures = lib.path.join(lib.env.UBNFC_CHECK_REPO, `examples/${target}-vscode/server/src/test/resources/fixtures`);
  for (const file of lib.fs.readdirSync(fixtures)) lib.fs.copyFileSync(lib.path.join(fixtures, file), lib.path.join(lib.WORK, file));
  const main = lib.file(p4 ? 'declarations.tiny' : 'refs.ubnf');
  await open(main);

  await check(`VS Code の表示言語が ${english ? 'en' : 'ja'}`, async () => ({
    ok: vscode.env.language === (english ? 'en' : 'ja'), observed: { language: vscode.env.language } }));

  await check('package.json の説明・コマンドの題・設定の説明が表示言語の文（package.nls）', async () => {
    const extension = vscode.extensions.all.find(e => e.packageJSON.contributes?.languages?.some(l => l.id === kind));
    const json = extension.packageJSON;
    // VS Code は訳した題を { value, original } で持つ（original は package.json の既定の言語の文）。
    const command = json.contributes.commands[0].title;
    const title = typeof command === 'string' ? command : command.value;
    const settings = Object.fromEntries(Object.entries(json.contributes.configuration.properties).map(([k, v]) => [k, v.description]));
    const stop = json.contributes.debuggers[0].configurationAttributes.launch.properties.stopOnEntry.description;
    const texts = [json.description, title, stop, ...Object.values(settings)];
    return { ok: texts.every(inLanguage) && !texts.some(t => /^%.*%$/.test(t)),
      observed: { description: json.description, title: command, stopOnEntry: stop, [`${section}.server.backend`]: settings[`${section}.server.backend`] } };
  });

  await check('コマンドパレットに表示言語の題が出る', async () => {
    await run('workbench.action.showCommands');
    await sleep(500);
    await type(name);
    const rows = await until('候補', async () => {
      const found = await visible('.quick-input-list .monaco-list-row');
      return found.some(row => row.includes(name)) && found;
    });
    await shot('palette');
    await key('Escape');
    const row = rows.find(r => r.includes(name));
    return { ok: english ? /Restart the server/.test(row) : /サーバーを再起動/.test(row), observed: rows.slice(0, 5) };
  });

  await check('client の出力チャネルの文が表示言語', async () => {
    const text = await until('起動の行', () => { const t = lib.channel(name); return /(起動|Starting): /.test(t) && t; }, 30000);
    const line = text.split('\n').find(l => /(起動|Starting): /.test(l));
    return { ok: english ? line.includes('Starting: ') : line.includes('起動: '), observed: line.slice(0, 160) };
  });

  await run('workbench.view.debug');
  await check('DAP の initialize に表示言語が渡り、未対応の evaluate の文が表示言語で Debug Console に出る', async () => {
    const reason = await settle(() => launch(kind, main));
    const initialize = lib.wire.find(m => m.to === 'server' && m.command === 'initialize');
    await run('workbench.panel.repl.view.focus');
    await sleep(300);
    await type('1 + 1');
    await key('Enter');
    await sleep(800);
    const console_ = await visible('.repl .monaco-list-row');
    await shot('evaluate');
    const answer = lib.responses('evaluate').at(-1);
    return { ok: reason === 'entry' && initialize.arguments.locale === vscode.env.language && answer.success === false
      && inLanguage(answer.message) && console_.some(t => t.includes(answer.message.slice(0, 20))),
      observed: { reason, locale: initialize.arguments.locale, message: answer.message, console: console_.slice(-2) } };
  });

  await check('止まらない breakpoint の理由が表示言語（画面の breakpoint の一覧）', async () => {
    // 最後の行は空（節点が始まらない）。
    breakpoint(main, (await open(main)).document.lineCount);
    await sleep(1500);
    const answer = lib.responses('setBreakpoints').at(-1).body.breakpoints.find(b => !b.verified);
    await run('workbench.debug.action.focusBreakpointsView');
    await sleep(700);
    const rows = await lib.dom(`[...document.querySelectorAll('.debug-breakpoints .monaco-list-row')].map(e => e.getAttribute('aria-label') || e.title || e.innerText)`);
    await shot('breakpoint');
    lib.clearBreakpoints();
    return { ok: !!answer && inLanguage(answer.message), observed: { message: answer && answer.message, rows } };
  });

  await check('client の通知（設定の誤り）が表示言語', async () => {
    await lib.stopDebug();
    await vscode.workspace.getConfiguration(section).update('server.classpath', ['lib/a.jar'], vscode.ConfigurationTarget.Global);
    const toast = await until('通知', async () => (await visible('.notifications-toasts .notification-list-item'))
      .find(t => t.includes('server.classpath')), 15000);
    await shot('notification');
    await vscode.workspace.getConfiguration(section).update('server.classpath', undefined, vscode.ConfigurationTarget.Global);
    return { ok: english ? toast.includes('Make ') && toast.includes('an absolute path') : toast.includes('絶対パスにしてください'),
      observed: toast.slice(0, 200) };
  });
};
