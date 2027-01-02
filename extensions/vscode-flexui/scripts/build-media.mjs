// Sync the visual designer web app into the VS Code extension's media folder.
// Usage: node extensions/vscode-flexui/scripts/build-media.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const extDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const repoRoot = path.resolve(extDir, '..', '..');
const sourceHtml = path.join(repoRoot, 'web', 'flex_designer.html');
const sourceWasm = path.join(repoRoot, 'web', 'flex_designer.wasm');
const mediaDir = path.join(extDir, 'media');

fs.mkdirSync(mediaDir, { recursive: true });
const source = fs.readFileSync(sourceHtml, 'utf8');
const eol = source.includes('\r\n') ? '\r\n' : '\n';
let html = source.replace(/\r\n/g, '\n').replace(/\r/g, '\n');

// Inject CSP meta placeholder into head.
const viewport = '<meta name="viewport" content="width=device-width, initial-scale=1">';
if (!html.includes(viewport)) throw new Error('viewport meta not found in flex_designer.html');
html = html.replace(
  viewport,
  viewport + '\n<meta http-equiv="Content-Security-Policy" content="{{CSP}}">'
);

// Inject webview asset URI config and add nonce to the inline designer script.
const scriptOpen = '<script>\n(function () {';
if (!html.includes(scriptOpen)) throw new Error('main inline script not found in flex_designer.html');
html = html.replace(
  scriptOpen,
  '<script nonce="{{NONCE}}">window.__RF_WASM_URI__ = {{WASM_URI}};</script>\n<script nonce="{{NONCE}}">\n(function () {'
);

const outputHtml = eol === '\r\n' ? html.replace(/\n/g, '\r\n') : html;
fs.writeFileSync(path.join(mediaDir, 'designer.html'), outputHtml, 'utf8');
fs.copyFileSync(sourceWasm, path.join(mediaDir, 'flex_designer.wasm'));
console.log('Updated extension media: designer.html, flex_designer.wasm (' + fs.statSync(path.join(mediaDir, 'flex_designer.wasm')).size + ' bytes)');
