'use strict';

const vscode = require('vscode');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { renderDesignerHtml, toDocumentEol } = require('./html');

const VIEW_TYPE = 'rustflash.flexui.designer';
const COMMAND_OPEN_VISUAL = 'rustflash.openVisualDesigner';
const COMMAND_OPEN_TEXT = 'rustflash.openMxmlAsText';

function makeNonce() {
  return crypto.randomBytes(16).toString('hex');
}

function resolveMxmlUri(arg) {
  if (arg instanceof vscode.Uri) return arg;
  if (arg && arg.resourceUri instanceof vscode.Uri) return arg.resourceUri;
  if (vscode.window.activeTextEditor) return vscode.window.activeTextEditor.document.uri;
  return null;
}

function isMxmlUri(uri) {
  return !!uri && uri.scheme === 'file' && uri.fsPath.toLowerCase().endsWith('.mxml');
}

class FlexDesignerEditorProvider {
  constructor(context) {
    this.context = context;
    this.mediaRoot = vscode.Uri.joinPath(context.extensionUri, 'media');
    this.templatePath = path.join(context.extensionUri.fsPath, 'media', 'designer.html');
  }

  resolveCustomTextEditor(document, webviewPanel) {
    const webview = webviewPanel.webview;
    const nonce = makeNonce();
    const template = fs.readFileSync(this.templatePath, 'utf8');
    const wasmUri = webview.asWebviewUri(vscode.Uri.joinPath(this.mediaRoot, 'flex_designer.wasm')).toString();
    const html = renderDesignerHtml({
      template,
      cspSource: webview.cspSource,
      nonce,
      wasmUri,
    });

    webview.options = {
      enableScripts: true,
      localResourceRoots: [this.mediaRoot],
    };
    webviewPanel.title = path.basename(document.uri.fsPath);

    let disposed = false;
    let webviewReady = false;
    let lastKnownText = document.getText();
    let queue = Promise.resolve();

    const post = (message) => {
      if (disposed) return;
      webview.postMessage(message).then(undefined, () => {});
    };

    const sendInit = () => {
      lastKnownText = document.getText();
      post({
        type: 'init',
        text: lastKnownText,
        fileName: path.basename(document.uri.fsPath),
        uri: document.uri.toString(),
        dirty: document.isDirty,
      });
    };

    const applyFromWebview = async (text, saveAfter) => {
      if (typeof text !== 'string' || disposed) return;
      const current = document.getText();
      const eol = document.eol === vscode.EndOfLine.CRLF ? '\r\n' : '\n';
      const next = toDocumentEol(text, eol);
      if (next !== current) {
        lastKnownText = next;
        const edit = new vscode.WorkspaceEdit();
        const range = new vscode.Range(document.positionAt(0), document.positionAt(current.length));
        edit.replace(document.uri, range, next);
        const applied = await vscode.workspace.applyEdit(edit);
        if (!applied) {
          post({ type: 'error', message: 'Could not update the MXML document' });
          return;
        }
      } else {
        lastKnownText = next;
      }
      if (saveAfter) {
        let saved = false;
        try {
          saved = await document.save();
        } catch (err) {
          post({ type: 'error', message: 'Save failed: ' + (err && err.message ? err.message : String(err)) });
          return;
        }
        if (saved) {
          lastKnownText = document.getText();
          webviewPanel.title = path.basename(document.uri.fsPath);
          post({
            type: 'saved',
            fileName: path.basename(document.uri.fsPath),
            dirty: document.isDirty,
            text: lastKnownText,
          });
        } else {
          post({ type: 'error', message: 'Document could not be saved' });
        }
      }
    };

    const syncCodeFromWebview = async (msg) => {
      if (typeof msg.text !== 'string') throw new Error('SyncCode requires Rust text');
      if (document.uri.scheme !== 'file') throw new Error('SyncCode requires a file-backed MXML document');
      const parsed = path.parse(document.uri.fsPath);
      const targetPath = path.join(parsed.dir, parsed.name + '.rs');
      const eol = document.eol === vscode.EndOfLine.CRLF ? '\r\n' : '\n';
      const text = toDocumentEol(msg.text, eol);
      await fs.promises.writeFile(targetPath, text, 'utf8');
      post({ type: 'codeSynced', fileName: path.basename(targetPath), path: targetPath });
    };

    const enqueue = (task) => {
      queue = queue.then(task, task).catch((err) => {
        post({ type: 'error', message: err && err.message ? err.message : String(err) });
      });
      return queue;
    };

    const messageDisposable = webview.onDidReceiveMessage((msg) => {
      if (!msg || typeof msg !== 'object' || disposed) return;
      if (msg.type === 'ready') {
        webviewReady = true;
        sendInit();
        return;
      }
      if (msg.type === 'change') {
        enqueue(() => applyFromWebview(msg.text, false));
        return;
      }
      if (msg.type === 'syncCode') {
        enqueue(() => syncCodeFromWebview(msg));
        return;
      }
      if (msg.type === 'save') {
        enqueue(() => applyFromWebview(msg.text, true));
      }
    });

    const changeDisposable = vscode.workspace.onDidChangeTextDocument((ev) => {
      if (disposed || ev.document.uri.toString() !== document.uri.toString()) return;
      if (!ev.contentChanges || ev.contentChanges.length === 0) return;
      const text = document.getText();
      if (text === lastKnownText) return;
      lastKnownText = text;
      if (!webviewReady) return;
      post({
        type: 'documentChanged',
        text,
        fileName: path.basename(document.uri.fsPath),
        dirty: document.isDirty,
      });
    });

    const saveDisposable = vscode.workspace.onDidSaveTextDocument((doc) => {
      if (disposed || doc.uri.toString() !== document.uri.toString()) return;
      lastKnownText = doc.getText();
      webviewPanel.title = path.basename(doc.uri.fsPath);
      if (!webviewReady) return;
      post({
        type: 'saved',
        fileName: path.basename(doc.uri.fsPath),
        dirty: doc.isDirty,
        text: lastKnownText,
      });
    });

    webviewPanel.onDidDispose(() => {
      disposed = true;
      messageDisposable.dispose();
      changeDisposable.dispose();
      saveDisposable.dispose();
    });

    webview.html = html;
  }
}

function activate(context) {
  const provider = new FlexDesignerEditorProvider(context);
  /* URIs the user explicitly opened as text via our command. */
  const forcedTextUris = new Set();
  /* URIs already auto-switched once this session, so we never fight the user. */
  const autoSwitchedUris = new Set();

  const findTextTabs = (uri) => {
    const groups = vscode.window.tabGroups;
    if (!groups || !groups.all || typeof vscode.TabInputText !== 'function') return [];
    const key = uri.toString();
    const found = [];
    for (const group of groups.all) {
      for (const tab of group.tabs) {
        if (tab.input instanceof vscode.TabInputText && tab.input.uri.toString() === key) {
          found.push(tab);
        }
      }
    }
    return found;
  };

  const switchTextEditorToDesigner = (editor) => {
    if (!editor || !editor.document || !isMxmlUri(editor.document.uri)) return;
    const uri = editor.document.uri;
    const key = uri.toString();
    if (forcedTextUris.has(key) || autoSwitchedUris.has(key)) return;
    autoSwitchedUris.add(key);
    const textTabs = findTextTabs(uri);
    Promise.resolve(
      vscode.commands.executeCommand('vscode.openWith', uri, VIEW_TYPE)
    )
      .then(async () => {
        if (textTabs.length) {
          try {
            await vscode.window.tabGroups.close(textTabs);
          } catch (err) {
            /* ignore: the tab may already be gone */
          }
        }
        /* Reveal/focus the designer editor if VS Code opened it in the background. */
        await vscode.commands.executeCommand('vscode.openWith', uri, VIEW_TYPE);
      })
      .then(undefined, () => {});
  };

  context.subscriptions.push(
    vscode.window.registerCustomEditorProvider(VIEW_TYPE, provider, {
      webviewOptions: { retainContextWhenHidden: true },
      supportsMultipleEditorsPerDocument: true,
    }),
    vscode.commands.registerCommand(COMMAND_OPEN_VISUAL, async (arg) => {
      const uri = resolveMxmlUri(arg);
      if (!isMxmlUri(uri)) {
        vscode.window.showWarningMessage('Select an .mxml file to open in the FlexUI Visual Designer.');
        return;
      }
      forcedTextUris.delete(uri.toString());
      await vscode.commands.executeCommand('vscode.openWith', uri, VIEW_TYPE);
    }),
    vscode.commands.registerCommand(COMMAND_OPEN_TEXT, async (arg) => {
      const uri = resolveMxmlUri(arg);
      if (!isMxmlUri(uri)) {
        vscode.window.showWarningMessage('Select an .mxml file to open as text.');
        return;
      }
      forcedTextUris.add(uri.toString());
      autoSwitchedUris.add(uri.toString());
      await vscode.commands.executeCommand('vscode.openWith', uri, 'default');
    }),
    vscode.window.onDidChangeActiveTextEditor((editor) => {
      switchTextEditorToDesigner(editor);
    })
  );

  /* Cold starts can resolve the startup file as a text editor before the
     custom editor contribution is registered; move it into the designer once. */
  const timer = setTimeout(() => {
    switchTextEditorToDesigner(vscode.window.activeTextEditor);
  }, 1200);
  context.subscriptions.push({ dispose: () => clearTimeout(timer) });
}

function deactivate() {}

module.exports = { activate, deactivate, FlexDesignerEditorProvider };
