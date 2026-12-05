// 既存 tsc でコンパイルした本物の activate / DAP factory をヘッドレスで呼ぶ。
// VS Code ホストと LanguageClient の境界だけを置き換え、追加 npm 依存は使わない。
const assert = require('node:assert/strict');
const path = require('node:path');
const Module = require('node:module');
const originalLoad = Module._load;
for (const [example, prefix, language, dapMain] of [
  ['p4-vscode', 'ubnfcP4', 'tinyexpression-p4', 'org.unlaxer.ubnfc.examples.p4.lsp.dap.DapMain'],
  ['ubnf-vscode', 'ubnfcUbnf', 'ubnf', 'org.unlaxer.ubnfc.examples.ubnf.lsp.dap.DapMain'],
  ['stax/vscode', 'ubnfcStax', 'stax', null]
]) {
  const root = path.resolve(__dirname, '../examples', example);
  const manifest = require(path.join(root, 'package.json'));
  const properties = manifest.contributes.configuration.properties;
  assert.equal(properties[`${prefix}.server.backend`].default, 'java');
  assert.deepEqual(properties[`${prefix}.server.backend`].enum, ['java', 'rust']);
  const entry = path.join(root, 'out/extension.js');
  let values, options, factory, started;
  Module._load = function (name, ...args) {
    if (name === 'vscode') return {
      workspace: { getConfiguration(section) {
        assert.equal(section, prefix);
        return { get: key => values[key] };
      } },
      debug: { registerDebugAdapterDescriptorFactory(type, value) {
        assert.equal(type, language); factory = value; return { dispose() {} };
      } },
      DebugAdapterExecutable: class {
        constructor(command, args) { this.command = command; this.args = args; }
      }
    };
    if (name === 'vscode-languageclient/node') return {
      TransportKind: { stdio: 0 },
      LanguageClient: class {
        constructor(id, title, server, client) {
          assert.equal(id, prefix);
          assert.deepEqual(client.documentSelector, [{ scheme: 'file', language }]);
          options = server;
        }
        start() { started = true; return Promise.resolve(); }
        stop() { return Promise.resolve(); }
      }
    };
    return originalLoad.call(this, name, ...args);
  };
  try {
    const extension = require(entry);
    const context = { subscriptions: [], asAbsolutePath: file => path.join(root, file) };
    for (const backend of [undefined, 'java', 'rust']) {
      values = { 'server.backend': backend, 'java.path': 'custom-java', 'server.jvmArgs': ['-Xmx128m'] };
      for (const protocol of ['lsp', 'dap']) {
        values[`rust.${protocol}Path`] = path.resolve('サーバ 空白', protocol + (process.platform === 'win32' ? '.exe' : ''));
        values[`rust.${protocol}Args`] = ['--設定', '値 空白'];
      }
      started = false;
      extension.activate(context);
      assert.equal(started, true);
      assert.deepEqual(options.run, options.debug);
      assert.equal(options.run.transport, 0);
      assert.equal(options.run.command, backend === 'rust' ? values['rust.lspPath'] : 'custom-java');
      assert.deepEqual(options.run.args, backend === 'rust' ? values['rust.lspArgs'] :
        ['-Xmx128m', '-jar', path.join(root, 'server-dist', `ubnfc-${language === 'tinyexpression-p4' ? 'p4' : language}-lsp-server.jar`)]);
      if (dapMain) {
        const dap = factory.createDebugAdapterDescriptor();
        assert.equal(dap.command, backend === 'rust' ? values['rust.dapPath'] : 'custom-java');
        assert.deepEqual(dap.args, backend === 'rust' ? values['rust.dapArgs'] :
          ['-Xmx128m', '-cp', options.run.args[2], dapMain]);
      }
      extension.deactivate();
    }
    values['rust.lspPath'] = '';
    assert.throws(() => extension.activate(context), /rust.lspPath/);
    values['rust.lspPath'] = 'relative/lsp';
    assert.throws(() => extension.activate(context), /rust.lspPath/);
    if (dapMain) {
      values['rust.dapPath'] = '';
      assert.throws(() => factory.createDebugAdapterDescriptor(), /rust.dapPath/);
    }
    values = { 'server.jarPath': path.resolve('custom jar.jar') };
    extension.activate(context);
    assert.equal(options.run.command, 'java');
    assert.deepEqual(options.run.args, ['-jar', values['server.jarPath']]);
    extension.deactivate();
    console.log(`${example}: Java / Rust の LSP${dapMain ? ' / DAP' : ''} 起動設定 smoke 成功`);
  } finally {
    Module._load = originalLoad;
    delete require.cache[entry];
  }
}
