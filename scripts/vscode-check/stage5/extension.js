'use strict';
// P4 の VSIX と同じ、ubnfc が VSIX に同梱する client（npm を使わない、#271）で Stage5 の生成サーバーを起動する。
const path = require('path');
const vscode = require('vscode');
const client = require(path.join(process.env.UBNFC_CHECK_REPO, 'ubnfc-lsp/src/main/resources/vscode-client/extension.js'));

const classpath = process.env.UBNFC_CHECK_STAGE5;

exports.activate = context => {
  const server = { command: 'java', args: ['-cp', classpath, 'org.unlaxer.ubnfc.examples.stage5.lsp.ServerMain',
    '--signature-help', 'DemoSignatureHelp', '--formatter', 'DemoDocumentFormatter', '--syntax-quick-fix', 'DemoSyntaxQuickFix'] };
  client.start(context, {
    vscode, // client は拡張のフォルダーの外にあるので、この拡張の API を渡す
    languageId: 'stage5',
    name: 'Stage5 (ubnfc)',
    server: async () => server,
    debugAdapter: async session => new vscode.DebugAdapterExecutable('java',
      ['-cp', classpath, 'org.unlaxer.ubnfc.examples.stage5.lsp.dap.DapMain',
        ...(session.configuration.evaluator ? ['--evaluator', session.configuration.evaluator] : [])])
  });
};
exports.deactivate = () => client.deactivate();
