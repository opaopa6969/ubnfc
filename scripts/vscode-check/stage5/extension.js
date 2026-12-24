'use strict';
// P4 の VSIX と同じ vscode-languageclient で Stage5 の生成サーバーを起動する。
const path = require('path');
const vscode = require('vscode');
const { LanguageClient, TransportKind } = require(path.join(process.env.UBNFC_CHECK_REPO,
  'examples/p4-vscode/node_modules/vscode-languageclient/node'));

const classpath = process.env.UBNFC_CHECK_STAGE5;
let client;

exports.activate = context => {
  const server = { command: 'java', transport: TransportKind.stdio, args: ['-cp', classpath, 'org.unlaxer.ubnfc.examples.stage5.lsp.ServerMain',
    '--signature-help', 'DemoSignatureHelp', '--formatter', 'DemoDocumentFormatter', '--syntax-quick-fix', 'DemoSyntaxQuickFix'] };
  context.subscriptions.push(vscode.debug.registerDebugAdapterDescriptorFactory('stage5', {
    createDebugAdapterDescriptor: session => new vscode.DebugAdapterExecutable('java',
      ['-cp', classpath, 'org.unlaxer.ubnfc.examples.stage5.lsp.dap.DapMain',
        ...(session.configuration.evaluator ? ['--evaluator', session.configuration.evaluator] : [])])
  }));
  client = new LanguageClient('stage5', 'Stage5 (ubnfc)', { run: server, debug: server },
    { documentSelector: [{ scheme: 'file', language: 'stage5' }], outputChannelName: 'Stage5 (ubnfc)' });
  return client.start();
};
exports.deactivate = () => client && client.stop();
