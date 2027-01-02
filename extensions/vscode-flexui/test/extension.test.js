'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const Module = require('node:module');

const extRoot = path.resolve(__dirname, '..');

function createMockVscode() {
  const state = {
    posted: [],
    commands: new Map(),
    executed: [],
    warnings: [],
    providers: [],
    changeListeners: [],
    saveListeners: [],
    activeEditorListeners: [],
    docsByUri: new Map(),
  };

  class Uri {
    constructor(fsPath, scheme = 'file') {
      this.fsPath = String(fsPath).replace(/\\/g, '/');
      this.scheme = scheme;
      this.path = this.fsPath;
    }
    toString() {
      return this.scheme === 'file' ? 'file:///' + this.fsPath.replace(/^\//, '') : this.fsPath;
    }
    static file(p) { return new Uri(p); }
    static joinPath(base, ...parts) {
      return new Uri(path.posix.join(base.fsPath, ...parts.map(String)), base.scheme);
    }
  }

  class Position {
    constructor(offset) { this.offset = offset; }
  }
  class Range {
    constructor(start, end) { this.start = start; this.end = end; }
  }
  class WorkspaceEdit {
    constructor() { this.replacements = []; }
    replace(uri, range, newText) { this.replacements.push({ uri, range, newText }); }
  }
  const EndOfLine = { LF: 1, CRLF: 2 };

  class MockDocument {
    constructor(text, eol = EndOfLine.LF, uri = new Uri('C:/proj/Test.mxml')) {
      this._text = text;
      this.eol = eol;
      this.uri = uri;
      this.isDirty = false;
      this.saveCount = 0;
      state.docsByUri.set(uri.toString(), this);
    }
    getText() { return this._text; }
    positionAt(offset) { return new Position(offset); }
    async save() {
      this.saveCount++;
      this.isDirty = false;
      state.saveListeners.forEach((fn) => fn(this));
      return true;
    }
  }

  const workspace = {
    async applyEdit(edit) {
      for (const rep of edit.replacements) {
        const doc = state.docsByUri.get(rep.uri.toString());
        if (!doc) return false;
        doc._text = rep.newText;
        doc.isDirty = true;
        const ev = { document: doc, contentChanges: [{ text: rep.newText }] };
        state.changeListeners.forEach((fn) => fn(ev));
      }
      return true;
    },
    onDidChangeTextDocument(fn) {
      state.changeListeners.push(fn);
      return { dispose() { const i = state.changeListeners.indexOf(fn); if (i >= 0) state.changeListeners.splice(i, 1); } };
    },
    onDidSaveTextDocument(fn) {
      state.saveListeners.push(fn);
      return { dispose() { const i = state.saveListeners.indexOf(fn); if (i >= 0) state.saveListeners.splice(i, 1); } };
    },
  };

  const vscode = {
    Uri,
    Position,
    Range,
    WorkspaceEdit,
    EndOfLine,
    workspace,
    window: {
      activeTextEditor: null,
      registerCustomEditorProvider(viewType, provider, options) {
        state.providers.push({ viewType, provider, options });
        return { dispose() {} };
      },
      showWarningMessage(msg) { state.warnings.push(msg); return Promise.resolve(undefined); },
      onDidChangeActiveTextEditor(fn) {
        state.activeEditorListeners.push(fn);
        return { dispose() { const i = state.activeEditorListeners.indexOf(fn); if (i >= 0) state.activeEditorListeners.splice(i, 1); } };
      },
    },
    commands: {
      registerCommand(name, fn) {
        state.commands.set(name, fn);
        return { dispose() {} };
      },
      async executeCommand(name, ...args) {
        state.executed.push({ name, args });
        return undefined;
      },
    },
  };

  return { vscode, state, MockDocument, Uri };
}

function loadExtensionWithMock() {
  const mock = createMockVscode();
  const originalLoad = Module._load;
  Module._load = function (request, parent, isMain) {
    if (request === 'vscode') return mock.vscode;
    return originalLoad.apply(this, arguments);
  };
  const extPath = path.join(extRoot, 'src', 'extension.js');
  delete require.cache[require.resolve(extPath)];
  let ext;
  try {
    ext = require(extPath);
  } finally {
    Module._load = originalLoad;
  }
  const context = { extensionUri: mock.vscode.Uri.file(extRoot), subscriptions: [] };
  ext.activate(context);
  return { ext, context, ...mock };
}

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

test('custom editor provider wires webview messages to the TextDocument', async () => {
  const { state, MockDocument, Uri } = loadExtensionWithMock();
  assert.equal(state.providers.length, 1);
  assert.equal(state.providers[0].viewType, 'rustflash.flexui.designer');
  const provider = state.providers[0].provider;

  const initial = '<?xml version="1.0"?>\n<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="800" height="600">\n  <mx:Canvas id="designSurface" width="100%" height="100%"/>\n</mx:Application>\n';
  const doc = new MockDocument(initial, 2 /* CRLF in real VS Code */, new Uri('C:/proj/screens/Login.mxml'));

  let messageHandler = null;
  const panel = {
    title: '',
    webview: {
      cspSource: 'vscode-webview://test',
      options: null,
      html: '',
      asWebviewUri(uri) {
        return { toString: () => 'vscode-webview://test/' + path.posix.basename(uri.fsPath) };
      },
      onDidReceiveMessage(fn) {
        messageHandler = fn;
        return { dispose() { messageHandler = null; } };
      },
      postMessage(msg) {
        state.posted.push(msg);
        return Promise.resolve(true);
      },
    },
    onDidDispose(fn) { this.disposeFn = fn; },
  };

  provider.resolveCustomTextEditor(doc, panel);
  assert.equal(panel.title, 'Login.mxml');
  assert.equal(panel.webview.options.enableScripts, true);
  assert.ok(panel.webview.html.includes('vscode-webview://test/flex_designer.wasm'));
  assert.match(panel.webview.html, /Content-Security-Policy/);
  assert.match(panel.webview.html, /'wasm-unsafe-eval'/);
  assert.ok(!panel.webview.html.includes('{{'));

  // Webview ready -> host sends initial document.
  messageHandler({ type: 'ready' });
  assert.equal(state.posted.length, 1);
  assert.equal(state.posted[0].type, 'init');
  assert.equal(state.posted[0].text, initial);
  assert.equal(state.posted[0].fileName, 'Login.mxml');
  assert.equal(state.posted[0].dirty, false);

  // Webview visual change -> WorkspaceEdit with CRLF-preserving text; no echo documentChanged.
  const changedLf = '<?xml version="1.0"?>\n<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="800" height="600">\n  <mx:Canvas id="designSurface" width="100%" height="100%">\n    <mx:Button id="ok" x="16" y="16" width="100" height="32" label="OK" fontSize="12"/>\n  </mx:Canvas>\n</mx:Application>\n';
  messageHandler({ type: 'change', text: changedLf });
  await tick();
  await tick();
  assert.ok(doc.getText().includes('<mx:Button id="ok"'));
  assert.ok(doc.getText().includes('\r\n'), 'document EOL should be preserved');
  assert.equal(doc.isDirty, true);
  assert.ok(!state.posted.some((m) => m.type === 'documentChanged'));

  // External text edit -> webview receives documentChanged.
  const external = initial.replace('<mx:Canvas id="designSurface" width="100%" height="100%"/>', '<mx:Canvas id="designSurface" width="100%" height="100%"><mx:Label id="lbl" text="Hi"/></mx:Canvas>');
  doc._text = external;
  doc.isDirty = true;
  state.changeListeners.forEach((fn) => fn({ document: doc, contentChanges: [{ text: external }] }));
  const changedMsg = state.posted.find((m) => m.type === 'documentChanged');
  assert.ok(changedMsg);
  assert.equal(changedMsg.text, external);
  assert.equal(changedMsg.dirty, true);
  assert.equal(changedMsg.fileName, 'Login.mxml');

  // Save message -> applies latest text then saves document and notifies webview.
  const saveText = external.replace('Hi', 'Saved');
  const beforeSavePosts = state.posted.length;
  messageHandler({ type: 'save', text: saveText });
  await tick();
  await tick();
  await tick();
  assert.ok(doc.getText().includes('Saved'));
  assert.ok(doc.saveCount >= 1);
  assert.ok(state.posted.slice(beforeSavePosts).some((m) => m.type === 'saved'));

  // Dispose cleans listeners.
  panel.disposeFn();
  assert.equal(messageHandler, null);
  assert.equal(state.changeListeners.length, 0);
  assert.equal(state.saveListeners.length, 0);
});

test('SyncCode writes the same-named Rust file beside the MXML', async () => {
  const { state, MockDocument, Uri } = loadExtensionWithMock();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'flexui-sync-code-'));
  let panel;
  try {
    const source = path.join(dir, 'Login.mxml');
    const doc = new MockDocument('<mx:Application/>', 2, new Uri(source));
    let messageHandler = null;
    panel = {
      title: '',
      webview: {
        cspSource: 'vscode-webview://test',
        options: null,
        html: '',
        asWebviewUri(uri) { return { toString: () => 'vscode-webview://test/' + path.posix.basename(uri.fsPath) }; },
        onDidReceiveMessage(fn) { messageHandler = fn; return { dispose() { messageHandler = null; } }; },
        postMessage(msg) { state.posted.push(msg); return Promise.resolve(true); },
      },
      onDidDispose(fn) { this.disposeFn = fn; },
    };
    state.providers[0].provider.resolveCustomTextEditor(doc, panel);
    messageHandler({ type: 'syncCode', fileName: 'Login.rs', text: 'pub fn view() {}\n' });
    await new Promise((resolve) => setTimeout(resolve, 30));
    const target = path.join(dir, 'Login.rs');
    assert.equal(fs.existsSync(target), true);
    const text = fs.readFileSync(target, 'utf8');
    assert.equal(text, 'pub fn view() {}\r\n');
    assert.equal(fs.existsSync(path.join(dir, 'Login_gen.rs')), false);
    assert.ok(state.posted.some((msg) => msg.type === 'codeSynced' && msg.fileName === 'Login.rs'));
  } finally {
    if (panel?.disposeFn) panel.disposeFn();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('commands open MXML files with the visual editor or as text', async () => {
  const { state, Uri } = loadExtensionWithMock();
  assert.ok(state.commands.has('rustflash.openVisualDesigner'));
  assert.ok(state.commands.has('rustflash.openMxmlAsText'));

  const uri = new Uri('C:/proj/Application.mxml');
  await state.commands.get('rustflash.openVisualDesigner')(uri);
  assert.deepEqual(state.executed[0].name, 'vscode.openWith');
  assert.equal(state.executed[0].args[0], uri);
  assert.equal(state.executed[0].args[1], 'rustflash.flexui.designer');

  await state.commands.get('rustflash.openMxmlAsText')({ resourceUri: uri });
  assert.equal(state.executed[1].args[1], 'default');

  await state.commands.get('rustflash.openVisualDesigner')(new Uri('C:/proj/readme.md'));
  assert.equal(state.warnings.length, 1);
  assert.match(state.warnings[0], /\.mxml/);
});

test('cold-start text editor for an MXML file is switched into the designer once', async () => {
  const { state, MockDocument, Uri } = loadExtensionWithMock();
  assert.equal(state.activeEditorListeners.length, 1);

  const uri = new Uri('C:/proj/Demo.mxml');
  const doc = new MockDocument('<?xml version="1.0"?>\n<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="800" height="600"/>\n', 1, uri);
  const fakeEditor = { document: doc };

  state.activeEditorListeners.forEach((fn) => fn(fakeEditor));
  await tick();
  await tick();
  const first = state.executed.filter((e) => e.name === 'vscode.openWith');
  assert.ok(first.length >= 1);
  assert.ok(first.every((e) => e.args[1] === 'rustflash.flexui.designer'));

  // Subsequent user preference for text must not be overridden again.
  await state.commands.get('rustflash.openMxmlAsText')(uri);
  assert.equal(state.executed[state.executed.length - 1].args[1], 'default');
  const before = state.executed.length;
  state.activeEditorListeners.forEach((fn) => fn(fakeEditor));
  assert.equal(state.executed.length, before);

  // Explicitly opening as text via command prevents auto-switch entirely.
  const { state: state2, MockDocument: Doc2, Uri: Uri2 } = loadExtensionWithMock();
  const uri2 = new Uri2('C:/proj/Explicit.mxml');
  const doc2 = new Doc2('<mx:Application/>', 1, uri2);
  await state2.commands.get('rustflash.openMxmlAsText')(uri2);
  const executedBefore = state2.executed.length;
  state2.activeEditorListeners.forEach((fn) => fn({ document: doc2 }));
  assert.equal(state2.executed.length, executedBefore);

  // Non-MXML text editors are left alone.
  const { state: state3, MockDocument: Doc3, Uri: Uri3 } = loadExtensionWithMock();
  const doc3 = new Doc3('x', 1, new Uri3('C:/proj/readme.md'));
  state3.activeEditorListeners.forEach((fn) => fn({ document: doc3 }));
  assert.equal(state3.executed.length, 0);
});
