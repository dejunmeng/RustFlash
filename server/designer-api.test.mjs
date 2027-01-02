// API regression tests for the SQLite-backed FlexUI project server.
// Run: node --test server/designer-api.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createDesignerApp } from './index.mjs';

async function startTempServer() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rf-designer-api-'));
  const app = createDesignerApp({ dbPath: path.join(dir, 'designer.sqlite') });
  await new Promise((resolve) => app.server.listen(0, '127.0.0.1', resolve));
  const port = app.server.address().port;
  const base = `http://127.0.0.1:${port}`;
  async function call(method, url, body) {
    const init = { method };
    if (body !== undefined) {
      init.headers = { 'Content-Type': 'application/json' };
      init.body = JSON.stringify(body);
    }
    const res = await fetch(base + url, init);
    const type = res.headers.get('content-type') || '';
    const payload = type.includes('json') ? await res.json() : Buffer.from(await res.arrayBuffer());
    return { res, payload };
  }
  return {
    call,
    dir,
    async close() {
      await new Promise((resolve) => app.server.close(resolve));
      app.close();
      fs.rmSync(dir, { recursive: true, force: true });
    },
  };
}

test('project lifecycle, subdirectory MXML files and ZIP export', async () => {
  const s = await startTempServer();
  try {
    let r = await s.call('POST', '/api/projects', { name: 'Demo Project', description: 'test' });
    assert.equal(r.res.status, 201);
    const pid = r.payload.project.id;
    assert.equal(r.payload.project.name, 'Demo Project');
    assert.deepEqual(r.payload.files.map((f) => f.path), ['Application.mxml']);

    r = await s.call('GET', `/api/projects/${pid}/file?path=Application.mxml`);
    assert.equal(r.res.status, 200);
    assert.match(r.payload.content, /<mx:Application/);

    const updated = r.payload.content.replace('</mx:Application>', '  <mx:Button id="ok" x="16" y="16" width="100" height="32" label="OK"/>\n</mx:Application>');
    r = await s.call('PUT', `/api/projects/${pid}/file?path=Application.mxml`, { content: updated });
    assert.equal(r.res.status, 200);
    assert.ok(r.payload.file.size > 0);

    r = await s.call('POST', `/api/projects/${pid}/files`, {
      path: 'screens\\Login.mxml',
      content: '<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="800" height="600"><mx:Button id="ok" x="16" y="16" width="100" height="32" label="OK"/></mx:Application>',
    });
    assert.equal(r.res.status, 201);
    assert.equal(r.payload.file.path, 'screens/Login.mxml');
    assert.equal(r.payload.file.folder, 'screens');
    assert.deepEqual(r.payload.files.map((f) => f.path), ['Application.mxml', 'screens/Login.mxml']);

    r = await s.call('POST', `/api/projects/${pid}/files`, { path: 'screens/Login.mxml', content: '' });
    assert.equal(r.res.status, 409);
    assert.match(r.payload.error, /already exists/);

    r = await s.call('POST', `/api/projects/${pid}/files`, { path: '../bad.mxml', content: '' });
    assert.equal(r.res.status, 400);

    r = await s.call('GET', `/api/projects/${pid}/file?path=screens/Login.mxml`);
    assert.equal(r.res.status, 200);
    assert.match(r.payload.content, /mx:Button/);

    r = await s.call('PATCH', `/api/projects/${pid}`, { name: 'Renamed Project' });
    assert.equal(r.res.status, 200);
    assert.equal(r.payload.project.name, 'Renamed Project');

    r = await s.call('GET', `/api/projects/${pid}/export`);
    assert.equal(r.res.status, 200);
    assert.equal(r.res.headers.get('content-type'), 'application/zip');
    assert.match(r.res.headers.get('content-disposition'), /Renamed_Project\.zip/);
    const zip = r.payload;
    assert.equal(zip.subarray(0, 4).toString('hex'), '504b0304');
    const zipText = zip.toString('utf8');
    assert.ok(zipText.includes('project.json'));
    assert.ok(zipText.includes('Application.mxml'));
    assert.ok(zipText.includes('screens/Login.mxml'));
    assert.ok(zipText.includes('<mx:Button'));

    r = await s.call('DELETE', `/api/projects/${pid}/file?path=screens/Login.mxml`);
    assert.equal(r.res.status, 200);
    assert.deepEqual(r.payload.files.map((f) => f.path), ['Application.mxml']);

    r = await s.call('DELETE', `/api/projects/${pid}`);
    assert.equal(r.res.status, 200);
    r = await s.call('GET', '/api/projects');
    assert.equal(r.payload.projects.length, 0);
  } finally {
    await s.close();
  }
});

test('static server exposes designer page and blocks SQLite files', async () => {
  const s = await startTempServer();
  try {
    let r = await s.call('GET', '/web/flex_designer.html');
    assert.equal(r.res.status, 200);
    assert.match(r.res.headers.get('cache-control'), /no-store/);
    r = await s.call('GET', '/server/data/designer.sqlite');
    assert.equal(r.res.status, 404);
  } finally {
    await s.close();
  }
});
