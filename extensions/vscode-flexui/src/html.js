'use strict';

/**
 * Render the VS Code webview HTML from the designer template.
 * Keeps the CSP/nonce/asset URI handling testable without the `vscode` module.
 */
function renderDesignerHtml({ template, cspSource, nonce, wasmUri }) {
  const csp = [
    "default-src 'none'",
    `img-src ${cspSource} data:`,
    `style-src ${cspSource} 'unsafe-inline'`,
    `font-src ${cspSource}`,
    `script-src 'nonce-${nonce}' 'wasm-unsafe-eval' 'unsafe-eval'`,
    `connect-src ${cspSource}`,
  ].join('; ');
  const safeWasmUri = JSON.stringify(String(wasmUri)).replace(/</g, '\\u003c');
  return String(template)
    .replace(/\{\{CSP\}\}/g, csp)
    .replace(/\{\{NONCE\}\}/g, nonce)
    .replace(/\{\{WASM_URI\}\}/g, safeWasmUri);
}

/** Convert LF/CRLF text to the target VS Code document EOL. */
function toDocumentEol(text, eol) {
  const lf = String(text).replace(/\r\n/g, '\n').replace(/\r/g, '\n');
  return eol === '\r\n' ? lf.replace(/\n/g, '\r\n') : lf;
}

module.exports = { renderDesignerHtml, toDocumentEol };
