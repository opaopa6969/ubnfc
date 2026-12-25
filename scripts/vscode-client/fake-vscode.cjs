'use strict';
// 同梱 client の試験用に、VS Code の API のうち client が使う部分だけを真似る（#271）。npm の package は使わない。
// Uri の文字列は VS Code と同じく、Windows のドライブを小文字と %3A にそろえる。

class Uri {
  constructor(scheme, authority, path, query = '', fragment = '') {
    Object.assign(this, { scheme, authority, path, query, fragment });
  }
  static parse(text) {
    const found = /^([a-zA-Z][\w+.-]*):(?:\/\/([^/?#]*))?([^?#]*)(?:\?([^#]*))?(?:#(.*))?$/.exec(text);
    if (!found) throw new Error(`URI でない: ${text}`);
    return new Uri(found[1].toLowerCase(), found[2] || '', decodeURIComponent(found[3] || ''), found[4] || '', found[5] || '');
  }
  static file(path) { return new Uri('file', '', path.startsWith('/') ? path : `/${path.replace(/\\/g, '/')}`); }
  get fsPath() { return this.path; }
  toString() {
    let path = this.path;
    const drive = /^\/([A-Za-z]):/.exec(path);
    if (this.scheme === 'file' && drive) path = `/${drive[1].toLowerCase()}%3A${path.slice(3)}`;
    path = path.split('/').map(p => p.includes('%3A') ? p : encodeURIComponent(p)).join('/');
    return `${this.scheme}:${this.scheme === 'file' || this.authority ? `//${this.authority}` : ''}${path}`;
  }
}

class Position {
  constructor(line, character) { this.line = line; this.character = character; }
  isBefore(other) { return this.line < other.line || (this.line === other.line && this.character < other.character); }
  isAfter(other) { return other.isBefore(this); }
}
class Range {
  constructor(start, end) { this.start = start; this.end = end; }
  contains(other) {
    const r = other instanceof Range ? other : new Range(other, other);
    return !r.start.isBefore(this.start) && !r.end.isAfter(this.end);
  }
}
class Location { constructor(uri, range) { this.uri = uri; this.range = range; } }
class Diagnostic { constructor(range, message, severity) { Object.assign(this, { range, message, severity }); } }
class DiagnosticRelatedInformation { constructor(location, message) { Object.assign(this, { location, message }); } }
class MarkdownString {
  constructor(value = '') { this.value = value; }
  appendText(text) { this.value += text; return this; }
  appendMarkdown(text) { this.value += text; return this; }
  appendCodeblock(code, language) { this.value += `\n\`\`\`${language}\n${code}\n\`\`\`\n`; return this; }
}
class SnippetString { constructor(value) { this.value = value; } }
class CompletionItem { constructor(label, kind) { this.label = label; this.kind = kind; } }
class CompletionList { constructor(items, isIncomplete) { this.items = items; this.isIncomplete = isIncomplete; } }
class Hover { constructor(contents, range) { this.contents = [contents]; this.range = range; } }
class SignatureHelp { constructor() { this.signatures = []; } }
class SignatureInformation { constructor(label, documentation) { Object.assign(this, { label, documentation, parameters: [] }); } }
class ParameterInformation { constructor(label, documentation) { Object.assign(this, { label, documentation }); } }
class DocumentSymbol {
  constructor(name, detail, kind, range, selectionRange) {
    if (!name) throw new Error('name must not be falsy');
    if (!range.contains(selectionRange)) throw new Error('selectionRange must be contained in fullRange');
    Object.assign(this, { name, detail, kind, range, selectionRange, children: [] });
  }
}
class SymbolInformation { constructor(name, kind, containerName, location) { Object.assign(this, { name, kind, containerName, location }); } }
class FoldingRange { constructor(start, end, kind) { Object.assign(this, { start, end, kind }); } }
class SemanticTokens { constructor(data, resultId) { this.data = data; this.resultId = resultId; } }
class SemanticTokensLegend { constructor(tokenTypes, tokenModifiers) { this.tokenTypes = tokenTypes; this.tokenModifiers = tokenModifiers; } }
class InlayHint { constructor(position, label, kind) { Object.assign(this, { position, label, kind }); } }
class InlayHintLabelPart { constructor(value) { this.value = value; } }
class CodeAction { constructor(title, kind) { this.title = title; this.kind = kind; } }
class TextEdit { static replace(range, newText) { return Object.assign(new TextEdit(), { range, newText }); } }
class WorkspaceEdit {
  constructor() { this.entries = []; }
  replace(uri, range, newText) { this.entries.push({ uri, range, newText }); }
  createFile(uri) { this.entries.push({ create: uri }); }
  renameFile(from, to) { this.entries.push({ rename: [from, to] }); }
  deleteFile(uri) { this.entries.push({ delete: uri }); }
}
class DebugAdapterExecutable { constructor(command, args) { this.command = command; this.args = args; } }

class EventEmitter {
  constructor() { this.listeners = new Set(); this.event = listener => { this.listeners.add(listener); return { dispose: () => this.listeners.delete(listener) }; }; }
  fire(value) { for (const listener of [...this.listeners]) listener(value); }
  dispose() { this.listeners.clear(); }
}

/** 試験から操作する VS Code の状態。 */
function create() {
  const settings = {};
  const events = { open: new EventEmitter(), change: new EventEmitter(), close: new EventEmitter(), save: new EventEmitter(), configuration: new EventEmitter() };
  const providers = {};
  const collections = [];
  const output = [];
  const messages = [];
  const commands = {};
  const factories = {};
  const textDocuments = [];
  const register = type => (selector, provider, ...rest) => {
    const entry = { selector, provider, rest };
    (providers[type] = providers[type] || []).push(entry);
    return { dispose: () => { providers[type] = providers[type].filter(e => e !== entry); } };
  };
  const vscode = {
    version: '1.99.0-fake',
    env: { language: 'ja' },
    Uri, Position, Range, Location, Diagnostic, DiagnosticRelatedInformation, MarkdownString, SnippetString,
    CompletionItem, CompletionList, Hover, SignatureHelp, SignatureInformation, ParameterInformation, DocumentSymbol,
    SymbolInformation, FoldingRange, SemanticTokens, SemanticTokensLegend, InlayHint, InlayHintLabelPart, CodeAction,
    TextEdit, WorkspaceEdit, DebugAdapterExecutable, EventEmitter,
    DiagnosticSeverity: { Error: 0, Warning: 1, Information: 2, Hint: 3 },
    DiagnosticTag: { Unnecessary: 1, Deprecated: 2 },
    CompletionItemTag: { Deprecated: 1 },
    InlayHintKind: { Type: 1, Parameter: 2 },
    FoldingRangeKind: { Comment: 1, Imports: 2, Region: 3 },
    CodeActionKind: { Empty: { append: value => ({ value }) } },
    workspace: {
      textDocuments,
      workspaceFolders: undefined,
      onDidOpenTextDocument: events.open.event,
      onDidChangeTextDocument: events.change.event,
      onDidCloseTextDocument: events.close.event,
      onDidSaveTextDocument: events.save.event,
      onDidChangeConfiguration: events.configuration.event,
      getConfiguration: section => ({ get: key => settings[`${section}.${key}`] }),
      applyEdit: async () => true
    },
    languages: {
      createDiagnosticCollection: name => {
        const map = new Map();
        const history = []; // set された診断の全部（後で上書きされたものも見るため）
        const collection = { name, map, history, set: (uri, list) => { history.push(...list.map(d => d.message)); map.set(uri.toString(), list); }, delete: uri => map.delete(uri.toString()),
          clear: () => map.clear(), get: uri => map.get(uri.toString()), dispose: () => map.clear() };
        collections.push(collection);
        return collection;
      },
      registerCompletionItemProvider: register('completion'),
      registerHoverProvider: register('hover'),
      registerSignatureHelpProvider: register('signatureHelp'),
      registerDefinitionProvider: register('definition'),
      registerReferenceProvider: register('references'),
      registerDocumentSymbolProvider: register('documentSymbol'),
      registerCodeActionsProvider: register('codeAction'),
      registerDocumentFormattingEditProvider: register('formatting'),
      registerRenameProvider: register('rename'),
      registerFoldingRangeProvider: register('foldingRange'),
      registerDocumentSemanticTokensProvider: register('semanticTokens'),
      registerInlayHintsProvider: register('inlayHint')
    },
    window: {
      createOutputChannel: name => ({ name, appendLine: line => output.push(line), dispose() {} }),
      showErrorMessage: async message => { messages.push(['error', message]); },
      showWarningMessage: async message => { messages.push(['warning', message]); },
      showInformationMessage: async message => { messages.push(['information', message]); }
    },
    commands: { registerCommand: (id, run) => { commands[id] = run; return { dispose: () => delete commands[id] }; } },
    debug: { registerDebugAdapterDescriptorFactory: (type, factory) => { factories[type] = factory; return { dispose() {} }; } }
  };

  let version = 0;
  const host = {
    vscode, settings, providers, collections, output, messages, commands, factories,
    /** 文書を開く。scheme が file / untitled 以外のもの（git: など）も開ける。 */
    open(uriText, languageId, text) {
      const document = { uri: Uri.parse(uriText), languageId, version: ++version, text, getText() { return this.text; } };
      textDocuments.push(document);
      events.open.fire(document);
      return document;
    },
    edit(document, text) {
      document.text = text;
      document.version++;
      events.change.fire({ document, contentChanges: [{ text }] });
    },
    close(document) {
      textDocuments.splice(textDocuments.indexOf(document), 1);
      events.close.fire(document);
    },
    configure(values) {
      Object.assign(settings, values);
      events.configuration.fire({ affectsConfiguration: key => Object.keys(values).some(k => k === key || k.startsWith(`${key}.`)) });
    },
    /** 登録された provider を 1 つ呼ぶ（VS Code が呼ぶのと同じ引数）。 */
    async call(type, method, ...args) {
      const list = providers[type] || [];
      if (list.length !== 1) throw new Error(`${type} の provider が ${list.length} 個`);
      return list[0].provider[method](...args);
    },
    token: { isCancellationRequested: false, onCancellationRequested: () => ({ dispose() {} }) }
  };
  return host;
}

module.exports = { create, Uri, Position, Range };
