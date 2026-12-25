'use strict';
// #124: 同じウィンドウで設定を変え、Developer: Reload Window のたびに続きから確かめる。
// 進み具合は拡張ホストをまたいで残るよう、ファイルに書く。
exports.activate = () => {
  if (process.env.UBNFC_CHECK_MODE !== 'reload') return;
  // Reload Window で拡張ホストが止まると、待っていた呼び出しが Canceled になる。
  main().catch(error => String(error).includes('Canceled') || require('./lib').record('台本の実行', false, String(error && error.stack || error)));
};

async function main() {
  const lib = require('./lib');
  const { vscode, fs, path, env, check, open, run, until, shot, visible, sleep, settle, launch, top } = lib;
  const memo = path.join(env.UBNFC_CHECK_USER, 'reload-state.json');
  const state = fs.existsSync(memo) ? JSON.parse(fs.readFileSync(memo, 'utf8')) : { step: 0, results: [] };
  lib.results.push(...state.results);
  await lib.connect();
  const tracker = lib.watchDebug();
  const servers = env.UBNFC_CHECK_RUST;
  const targets = [
    { name: 'p4', prefix: 'ubnfcP4', id: 'ubnfc.ubnfc-tinyexpression-p4', channel: 'TinyExpression P4 (ubnfc)', type: 'tinyexpression-p4', dap: true, file: 'a.tiny', text: 'var $price as number set 10;\n$price + 1\n' },
    { name: 'ubnf', prefix: 'ubnfcUbnf', id: 'ubnfc.ubnfc-ubnf', channel: 'UBNF (ubnfc)', type: 'ubnf', dap: true, file: 'b.ubnf', text: 'grammar G {\n  Expr ::= Term ;\n  Term ::= Expr ;\n}\n' },
    { name: 'stax', prefix: 'ubnfcStax', id: 'ubnfc.ubnfc-stax', channel: 'stax (ubnfc)', file: 'c.stax', text: ': square ( Int -- Int ) dup * ;\n' }
  ];
  const configure = async values => {
    for (const t of targets) for (const [key, value] of Object.entries(values(t)))
      await vscode.workspace.getConfiguration(t.prefix).update(key, value, vscode.ConfigurationTarget.Global);
  };
  const next = async step => {
    await lib.stopDebug();
    fs.writeFileSync(memo, JSON.stringify({ step, results: lib.results }));
    await sleep(500);
    await run('workbench.action.reloadWindow');
  };
  const uris = targets.map(t => lib.write(t.file, t.text));

  /** 3 つの拡張が backend のプロセスで動き、LSP と DAP が応答する。 */
  const alive = backend => async () => {
    const seen = {};
    for (const [i, t] of targets.entries()) {
      await open(uris[i]);
      // 前のウィンドウのサーバーが終わるのを待つ。残り続けるなら下の検査で落ちる。
      await until(`${t.name} の前のプロセスの終了`, () => lib.servers(new RegExp(`rust servers/${t.name}/|ubnfc-${t.name}-lsp-server\\.jar`)).length <= 1, 5000).catch(() => {});
      await until(`${t.name} の応答`, async () => (await run('vscode.executeDocumentSymbolProvider', uris[i]) || []).length);
      const all = lib.servers(new RegExp(`rust servers/${t.name}/|ubnfc-${t.name}-lsp-server\\.jar`));
      seen[t.name] = { lsp: all.map(s => s.command) };
      if (t.dap) {
        const reason = await settle(() => launch(t.type, uris[i]));
        seen[t.name].dap = [reason, await top(), ...lib.servers(new RegExp(`rust servers/${t.name}/.*/dap|${t.name}\\.lsp\\.dap\\.DapMain`)).map(s => s.command)];
        if (i === 0) await shot(`${backend}-dap`);
        await lib.stopDebug();
      }
    }
    const right = command => backend === 'rust' ? command.startsWith(`${servers}/`) : /^java .*\.jar/.test(command);
    const ok = targets.every(t => seen[t.name].lsp.length === 1 && right(seen[t.name].lsp[0])
      && (!t.dap || (seen[t.name].dap.length === 3 && seen[t.name].dap[0] === 'entry' && right(seen[t.name].dap[2]))));
    return { ok, observed: seen };
  };

  if (state.step === 0) {
    await check('既定は Java の LSP / DAP', alive('java'));
    await configure(t => ({ 'server.backend': 'rust', 'rust.lspPath': `${servers}/${t.name}/target/release/lsp`,
      ...(t.dap ? { 'rust.dapPath': `${servers}/${t.name}/target/release/dap` } : {}) }));
    return next(1);
  }
  if (state.step === 1) {
    await check('rust に切り替えて Reload Window: 空白入りの絶対パスから Rust の LSP / DAP が起動し、Java は残らない', alive('rust'));
    await configure(t => ({ 'rust.lspPath': '', ...(t.dap ? { 'rust.dapPath': '' } : {}) }));
    return next(2);
  }
  if (state.step === 2) {
    await check('Rust のパスが未設定なら、起動せずにエラーを出す', async () => {
      const seen = {};
      for (const [i, t] of targets.entries()) {
        await open(uris[i]);
        await sleep(1200);
        const extension = vscode.extensions.getExtension(t.id);
        let error = '';
        try { await extension.activate(); } catch (e) { error = e.message; }
        // 同梱の client（#271）は activate を失敗させず、通知と出力チャネルで知らせる（設定を直せば再読み込みなしで起動し直す）。
        const log = lib.channel(t.channel).split('\n').filter(line => /絶対パス/.test(line)).slice(-1)[0] || '';
        seen[t.name] = { active: extension.isActive, error: error || log, servers: lib.servers(new RegExp(`rust servers/${t.name}/|ubnfc-${t.name}-lsp-server`)).length };
      }
      const notice = await visible('.notification-toast .notification-list-item-message');
      await run('workbench.action.closePanel');
      await shot('no-path');
      return { ok: targets.every(t => /絶対パス/.test(seen[t.name].error) && seen[t.name].servers === 0), observed: { ...seen, 画面の通知: notice } };
    });
    await configure(() => ({ 'server.backend': 'java' }));
    return next(3);
  }
  await check('java に戻して Reload Window: Java の LSP / DAP に戻る', alive('java'));
  tracker.dispose();
  await sleep(300);
  await run('workbench.action.quit');
}
