import * as path from 'path';
import * as vscode from 'vscode';
import { LanguageClient, ServerOptions, TransportKind } from 'vscode-languageclient/node';

let client: LanguageClient | undefined;

/** OS ごとの生成実行物を明示する。shell を介さず引数を渡す。 */
function rustServer(config: vscode.WorkspaceConfiguration, protocol: 'lsp' | 'dap'):
    { command: string; args: string[] } | undefined {
  if ((config.get<string>('server.backend') ?? 'java') !== 'rust') return undefined;
  const command = config.get<string>(`rust.${protocol}Path`) ?? '';
  if (!path.isAbsolute(command)) {
    throw new Error(`Rust ${protocol.toUpperCase()} の実行ファイルを rust.${protocol}Path に絶対パスで設定してください`);
  }
  return { command, args: config.get<string[]>(`rust.${protocol}Args`) ?? [] };
}


export function activate(context: vscode.ExtensionContext): void {
  const config = vscode.workspace.getConfiguration('ubnfcStax');
  const java = config.get<string>('java.path') ?? 'java';
  const configured = config.get<string>('server.jarPath');
  const jar = configured || context.asAbsolutePath(path.join('server-dist', 'ubnfc-stax-lsp-server.jar'));
  const args = [...(config.get<string[]>('server.jvmArgs') ?? []), '-jar', jar];
  const server = rustServer(config, 'lsp') ?? { command: java, args };
  const serverOptions: ServerOptions = {
    run: { ...server, transport: TransportKind.stdio },
    debug: { ...server, transport: TransportKind.stdio }
  };
  client = new LanguageClient('ubnfcStax', 'stax (ubnfc)', serverOptions, {
    documentSelector: [{ scheme: 'file', language: 'stax' }],
    outputChannelName: 'stax (ubnfc)'
  });
  context.subscriptions.push({ dispose: () => void client?.stop() });
  void client.start();
}

export function deactivate(): Thenable<void> | undefined {
  return client?.stop();
}
