import * as path from 'path';
import * as vscode from 'vscode';
import {
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
  TransportKind
} from 'vscode-languageclient/node';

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


/** 既定は拡張に同梱した fat jar。設定で差し替えられる。 */
function jarPath(context: vscode.ExtensionContext): string {
  const configured = vscode.workspace.getConfiguration('ubnfcP4').get<string>('server.jarPath');
  if (configured && configured.length > 0) {
    return configured;
  }
  return context.asAbsolutePath(path.join('server-dist', 'ubnfc-p4-lsp-server.jar'));
}

/**
 * DAP（文法デバッガ）。LSP と同じ fat jar を使い、こちらは -cp + メインクラス指定で起こす
 * （LSP は -jar）。旧スタックの tinycalc-vscode / tinyexpression-p4-lsp-vscode と同じ形。
 *
 * Java backend のデバッガは `scripts/build-vsix.sh --with-dap` で組んだ VSIX でのみ動く
 * （DAP は opt-in の生成物なので、付けずに組んだ jar には DapMain が入っていない）。
 */
class GrammarDebugAdapterFactory implements vscode.DebugAdapterDescriptorFactory {
  constructor(private readonly context: vscode.ExtensionContext) {}

  createDebugAdapterDescriptor(): vscode.ProviderResult<vscode.DebugAdapterDescriptor> {
    const config = vscode.workspace.getConfiguration('ubnfcP4');
    const rust = rustServer(config, 'dap');
    if (rust) return new vscode.DebugAdapterExecutable(rust.command, rust.args);
    const java = config.get<string>('java.path') ?? 'java';
    const jvmArgs = config.get<string[]>('server.jvmArgs') ?? [];
    return new vscode.DebugAdapterExecutable(java, [
      ...jvmArgs,
      '-cp',
      jarPath(this.context),
      'org.unlaxer.ubnfc.examples.p4.lsp.dap.DapMain'
    ]);
  }
}

export function activate(context: vscode.ExtensionContext): void {
  const config = vscode.workspace.getConfiguration('ubnfcP4');
  const java = config.get<string>('java.path') ?? 'java';
  const jvmArgs = config.get<string[]>('server.jvmArgs') ?? [];
  const args = [...jvmArgs, '-jar', jarPath(context)];

  // 生成サーバは stdio で JSON-RPC を話す（ServerMain）。
  const server = rustServer(config, 'lsp') ?? { command: java, args };
  const serverOptions: ServerOptions = {
    run: { ...server, transport: TransportKind.stdio },
    debug: { ...server, transport: TransportKind.stdio }
  };

  const clientOptions: LanguageClientOptions = {
    documentSelector: [{ scheme: 'file', language: 'tinyexpression-p4' }],
    outputChannelName: 'TinyExpression P4 (ubnfc)'
  };

  context.subscriptions.push(vscode.debug.registerDebugAdapterDescriptorFactory(
    'tinyexpression-p4', new GrammarDebugAdapterFactory(context)));

  client = new LanguageClient('ubnfcP4', 'TinyExpression P4 (ubnfc)', serverOptions, clientOptions);
  context.subscriptions.push({ dispose: () => void client?.stop() });
  void client.start();
}

export function deactivate(): Thenable<void> | undefined {
  return client?.stop();
}
