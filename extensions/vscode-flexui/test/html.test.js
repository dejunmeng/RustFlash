'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { renderDesignerHtml, toDocumentEol } = require('../src/html');

const extRoot = path.resolve(__dirname, '..');

test('renderDesignerHtml injects CSP, nonce and wasm URI', () => {
  const template = '<meta http-equiv="Content-Security-Policy" content="{{CSP}}"><script nonce="{{NONCE}}">window.__RF_WASM_URI__ = {{WASM_URI}};</script>';
  const html = renderDesignerHtml({
    template,
    cspSource: 'vscode-webview://abc',
    nonce: 'nonce123',
    wasmUri: 'vscode-webview://abc/media/flex_designer.wasm?a=1&b=<x>',
  });
  assert.match(html, /script-src 'nonce-nonce123' 'wasm-unsafe-eval' 'unsafe-eval'/);
  assert.match(html, /connect-src vscode-webview:\/\/abc/);
  assert.ok(html.includes('<script nonce="nonce123">'));
  assert.ok(html.includes('"vscode-webview://abc/media/flex_designer.wasm?a=1&b=\\u003cx>"'));
  assert.ok(!html.includes('{{'));
});

test('toDocumentEol preserves the target document line endings', () => {
  assert.equal(toDocumentEol('a\r\nb\rc\n', '\n'), 'a\nb\nc\n');
  assert.equal(toDocumentEol('a\r\nb\rc\n', '\r\n'), 'a\r\nb\r\nc\r\n');
  assert.equal(toDocumentEol('', '\r\n'), '');
});

test('generated media assets and extension entry points exist', () => {
  const pkg = JSON.parse(fs.readFileSync(path.join(extRoot, 'package.json'), 'utf8'));
  assert.equal(pkg.main, './src/extension.js');
  assert.equal(pkg.contributes.customEditors[0].viewType, 'rustflash.flexui.designer');
  assert.ok(fs.existsSync(path.join(extRoot, 'src', 'extension.js')));
  assert.ok(fs.existsSync(path.join(extRoot, 'media', 'designer.html')));
  assert.ok(fs.existsSync(path.join(extRoot, 'media', 'flex_designer.wasm')));
  const media = fs.readFileSync(path.join(extRoot, 'media', 'designer.html'), 'utf8');
  assert.ok(media.includes('{{CSP}}'));
  assert.ok(media.includes('{{NONCE}}'));
  assert.ok(media.includes('{{WASM_URI}}'));
  assert.ok(media.includes('acquireVsCodeApi'));
});
