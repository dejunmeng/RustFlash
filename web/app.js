/* RustFlash web front-end: loads rustflash.wasm and drives the raw C-ABI exports. */
(() => {
  'use strict';

  const SAMPLES = [
    ['c_speedy.swf', 'c_speedy — fast animation 30fps'],
  ];
  const $ = (id) => document.getElementById(id);
  // Visible build marker so a stale cached app.js is immediately obvious.
  (function showBuild() {
    const raw = String(window.RUSTFLASH_BUILD || '');
    const el = $('buildTag');
    if (el) {
      const num = Number(raw);
      el.textContent = raw ? '· build ' + (raw.length >= 12 && isFinite(num) ? new Date(num).toLocaleTimeString() : raw) : '· build (unlabeled)';
      el.title = 'RustFlash asset build: ' + (raw || 'unknown');
    }
    console.log('[RustFlash] build', raw || '(none)');
  })();
  let canvas = $('canvas');
  const stageWrap = $('stageWrap');
  const stage = $('stage');
  const emptyHint = $('emptyHint');

  // ---------- Renderer context selection ----------
  // Prefer WebGL2 (GPU tessellation path like Ruffle). If WebGL2 is
  // unavailable (or only a software rasterizer such as SwiftShader is exposed)
  // fall back to the Canvas2D + CPU scanline renderer. `?gpu=0` forces the CPU
  // path and `?gpu=1` forces WebGL2 even on a software rasterizer.
  const urlParams = new URLSearchParams(location.search);
  const gpuParam = urlParams.get('gpu');
  let gl = null;
  let ctx2d = null;
  let gpuEnabled = false;
  (function pickContext() {
    if (gpuParam !== '0') {
      try {
        const opts = {
          alpha: false, antialias: true, depth: false, stencil: true,
          premultipliedAlpha: false, preserveDrawingBuffer: false,
          powerPreference: 'high-performance',
        };
        const probe = document.createElement('canvas');
        const pg = probe.getContext('webgl2', opts);
        let ok = !!pg;
        if (pg) {
          try {
            const dbg = pg.getExtension('WEBGL_debug_renderer_info');
            const r = dbg ? String(pg.getParameter(dbg.UNMASKED_RENDERER_WEBGL)) : '';
            if (/swiftshader|llvmpipe|software|basic render/i.test(r) && gpuParam !== '1') ok = false;
          } catch (e) { /* ignore renderer probing errors */ }
          try {
            const lose = pg.getExtension('WEBGL_lose_context');
            if (lose) lose.loseContext();
          } catch (e) { /* ignore */ }
        }
        if (ok) {
          gl = canvas.getContext('webgl2', opts);
          if (!gl) ok = false;
        }
        gpuEnabled = ok;
      } catch (e) {
        gpuEnabled = false;
      }
    }
    if (!gpuEnabled) {
      gl = null;
      ctx2d = canvas.getContext('2d', { alpha: false });
    }
  })();

  let ex = null;          // wasm exports
  let loaded = false;
  let avm2Loaded = false;
  let loadedName = '';
  let playing = false;
  let lastRenderMs = 0;
  let emaRenderMs = 0;
  let frameCount = 1;
  let movieW = 0, movieH = 0;
  let logOpen = false, logTotal = 0;

  // ---------- WASM loading ----------
  function b64ToBytes(b64) {
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }

  const wasmLoader = $('wasmLoader');
  const wasmProgress = $('wasmProgress');
  const wasmProgressFill = $('wasmProgressFill');
  const wasmLoaderLabel = $('wasmLoaderLabel');
  const wasmLoaderPct = $('wasmLoaderPct');
  const wasmLoaderSub = $('wasmLoaderSub');

  function formatBytes(n) {
    if (!isFinite(n) || n < 0) return '0 B';
    if (n >= 1048576) return (n / 1048576).toFixed(1) + ' MB';
    if (n >= 1024) return (n / 1024).toFixed(0) + ' KB';
    return Math.round(n) + ' B';
  }

  function setWasmProgress(opts) {
    if (!wasmLoader || !wasmProgress || !wasmProgressFill) return;
    wasmLoader.hidden = false;
    wasmLoader.classList.remove('indeterminate', 'done', 'error');
    if (opts.state) wasmLoader.classList.add(opts.state);
    wasmLoaderLabel.textContent = opts.label || 'Loading engine…';
    wasmLoaderSub.textContent = opts.sub || '';
    const hasPct = typeof opts.pct === 'number' && isFinite(opts.pct);
    let pct = 0;
    if (hasPct) {
      pct = Math.max(0, Math.min(100, opts.pct));
      wasmProgressFill.style.width = pct.toFixed(1) + '%';
      wasmProgress.setAttribute('aria-valuenow', String(Math.round(pct)));
      wasmLoaderPct.textContent = Math.round(pct) + '%';
    } else {
      wasmProgressFill.style.width = '';
      wasmProgress.removeAttribute('aria-valuenow');
      wasmLoaderPct.textContent = '…';
    }
    const info = $('stateInfo');
    if (info && !info.classList.contains('err')) {
      info.textContent = (opts.label || 'Loading engine') + (hasPct ? ' ' + Math.round(pct) + '%' : '…');
    }
  }

  function updateDownloadProgress(received, total) {
    if (total > 0) {
      if (received > total + 65536) {
        setWasmProgress({
          label: 'Downloading engine…',
          pct: null,
          sub: 'rustflash.wasm · ' + formatBytes(received) + ' downloaded',
          state: 'indeterminate'
        });
      } else {
        const pct = Math.min(100, received / total * 100);
        setWasmProgress({
          label: 'Downloading engine',
          pct: pct,
          sub: 'rustflash.wasm · ' + formatBytes(received) + ' / ' + formatBytes(total)
        });
      }
    } else {
      setWasmProgress({
        label: 'Downloading engine…',
        pct: null,
        sub: 'rustflash.wasm · ' + formatBytes(received) + ' downloaded',
        state: 'indeterminate'
      });
    }
  }

  async function fetchWasmBytes(url) {
    const res = await fetch(url, { cache: 'no-cache' });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const lenHeader = Number(res.headers.get('content-length') || 0);
    const encoding = (res.headers.get('content-encoding') || '').toLowerCase();
    // Browser fetch decodes compressed streams; Content-Length may then be the
    // compressed size, so only use it as an exact total for identity responses.
    const total = encoding && encoding !== 'identity'
      ? 0
      : (isFinite(lenHeader) && lenHeader > 0 ? lenHeader : 0);
    setWasmProgress({
      label: total ? 'Downloading engine' : 'Downloading engine…',
      pct: total ? 0 : null,
      sub: 'rustflash.wasm' + (total ? ' · 0 B / ' + formatBytes(total) : ' · connecting…'),
      state: total ? '' : 'indeterminate'
    });
    if (!res.body || typeof res.body.getReader !== 'function') {
      const buf = await res.arrayBuffer();
      updateDownloadProgress(buf.byteLength, total || buf.byteLength);
      return buf;
    }
    const reader = res.body.getReader();
    const chunks = [];
    let received = 0;
    let lastPaint = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      if (value && value.byteLength) {
        chunks.push(value);
        received += value.byteLength;
        const now = performance.now();
        if (now - lastPaint >= 50) {
          lastPaint = now;
          updateDownloadProgress(received, total);
        }
      }
    }
    if (total > 0) {
      updateDownloadProgress(received, total);
    } else {
      setWasmProgress({
        label: 'Downloading engine',
        pct: null,
        sub: 'rustflash.wasm · ' + formatBytes(received) + ' downloaded',
        state: 'indeterminate'
      });
    }
    const out = new Uint8Array(received);
    let offset = 0;
    for (const c of chunks) {
      out.set(c, offset);
      offset += c.byteLength;
    }
    return out.buffer;
  }

  async function initWasm() {
    let buf = null;
    try {
      const wv = encodeURIComponent(window.RUSTFLASH_BUILD || String(Date.now()));
      setWasmProgress({
        label: 'Loading engine…',
        pct: null,
        sub: 'Preparing rustflash.wasm…',
        state: 'indeterminate'
      });
      buf = await fetchWasmBytes('rustflash.wasm?v=' + wv);
    } catch (e) { /* file:// or missing server: fall back to embedded copy */ }
    try {
      if (!buf) {
        setWasmProgress({
          label: 'Loading embedded engine…',
          pct: null,
          sub: 'RustFlash engine is embedded in this page',
          state: 'indeterminate'
        });
        const emb = window.RUSTFLASH_EMBED && window.RUSTFLASH_EMBED.wasm;
        if (!emb) throw new Error('No embed.js or rustflash.wasm found');
        buf = b64ToBytes(emb).buffer;
      }
      setWasmProgress({
        label: 'Compiling WebAssembly…',
        pct: null,
        sub: 'Engine downloaded · ' + formatBytes(buf.byteLength) + ' · compiling…',
        state: 'indeterminate'
      });
      await new Promise((resolve) => requestAnimationFrame(() => resolve()));
      const { instance } = await WebAssembly.instantiate(buf, {});
      ex = instance.exports;
      if (ex.rf_set_gpu_mode) ex.rf_set_gpu_mode(gpuEnabled ? 1 : 0);
      setWasmProgress({
        label: 'Engine ready',
        pct: 100,
        sub: 'rustflash.wasm ready · ' + formatBytes(buf.byteLength),
        state: 'done'
      });
      $('stateInfo').textContent = 'WASM ready';
      setTimeout(() => { if (wasmLoader) wasmLoader.hidden = true; }, 300);
    } catch (e) {
      const msg = e && e.message ? e.message : String(e);
      setWasmProgress({
        label: 'Failed to load engine',
        pct: 100,
        sub: msg,
        state: 'error'
      });
      showToast('Failed to load WASM module: ' + msg, true);
      $('stateInfo').textContent = 'WASM load failed';
      $('stateInfo').classList.add('err');
      return;
    }
  }

  const mem = () => new Uint8Array(ex.memory.buffer);

  function wasmError() {
    const p = ex.rf_last_error_ptr(), n = ex.rf_last_error_len();
    return new TextDecoder().decode(mem().slice(p, p + n));
  }

  // ---------- External font resources (SWF DefineFont2/3) ----------
  // Device fonts requested by EditText are resolved by name. A registered
  // external font resource whose file stem (e.g. STFangsong) or internal font
  // name matches the requested font takes precedence over the built-in Latin
  // outline fonts. Fonts can be added with the Font Resource button,
  // `window.RustFlash.registerFont/loadFontUrl`, or automatically by looking
  // for same-named `<name>.swf` resources under fonts/, samples/ or next to
  // index.html (or via window.RUSTFLASH_FONT_URLS / embedded fonts).
  // Default CJK font resource: loaded once at startup when available. Its
  // glyphs act as fallback for device fonts that only provide Latin outlines,
  // so c_Text/c_Text2 EditText fields can display CJK input without the
  // removed bitmap font.
  const DEFAULT_CJK_FONT = '\u534e\u6587\u4eff\u5b8b';
  const triedFontSources = new Set();
  const loadedFontKeys = new Set();
  let autoFontBusy = false, autoFontAgain = false;

  function fontKey(name) {
    return String(name || '').replace(/\.swf$/i, '').trim().toLowerCase();
  }

  function bytesFromAny(data) {
    if (data instanceof Uint8Array) return data;
    if (data instanceof ArrayBuffer) return new Uint8Array(data);
    if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    if (typeof data === 'string') return b64ToBytes(data);
    throw new Error('Unsupported font data type');
  }

  function refreshAfterFontChange() {
    if (!ex || !loaded) return;
    blitDirty();
    updateInfo();
  }

  function registerFontData(name, bytes) {
    if (!ex) return { ok: false, error: 'WASM not loaded' };
    if (!bytes || !bytes.length) return { ok: false, error: 'Font data is empty' };
    const nameBytes = new TextEncoder().encode(String(name || ''));
    const nalloc = Math.max(1, nameBytes.length);
    const nptr = ex.rf_alloc(nalloc);
    const dptr = ex.rf_alloc(bytes.length);
    if (!nptr || !dptr) {
      if (nptr) ex.rf_free(nptr, nalloc);
      if (dptr) ex.rf_free(dptr, bytes.length);
      return { ok: false, error: 'Memory allocation failed' };
    }
    try {
      const m = mem();
      if (nameBytes.length) m.set(nameBytes, nptr);
      m.set(bytes, dptr);
      const count = ex.rf_register_font(nptr, nameBytes.length, dptr, bytes.length);
      if (count <= 0) return { ok: false, error: wasmError() || 'No usable font outlines in SWF' };
      loadedFontKeys.add(fontKey(name));
      refreshAfterFontChange();
      return { ok: true, count };
    } finally {
      ex.rf_free(nptr, nalloc);
      ex.rf_free(dptr, bytes.length);
    }
  }

  async function registerFontFile(file) {
    if (!file) return false;
    if (!/\.swf$/i.test(file.name)) { showToast('Font resource must be a .swf file', true); return false; }
    try {
      const buf = await file.arrayBuffer();
      const stem = file.name.replace(/\.swf$/i, '');
      const res = registerFontData(stem, new Uint8Array(buf));
      if (!res.ok) { showToast('Failed to load font ' + file.name + ': ' + res.error, true); return false; }
      showToast('Registered font resource: ' + file.name + ' (' + res.count + ' vector fonts)');
      return true;
    } catch (e) {
      showToast('Failed to read font ' + file.name + ': ' + (e && e.message ? e.message : e), true);
      return false;
    }
  }

  function readFontRequests() {
    if (!ex || !ex.rf_font_requests_ptr) return [];
    const p = ex.rf_font_requests_ptr(), n = ex.rf_font_requests_len();
    if (!p || !n) return [];
    const s = new TextDecoder().decode(mem().slice(p, p + n));
    return s.split('\n').map(x => x.trim()).filter(Boolean);
  }

  function isBuiltinDeviceName(name) {
    const n = String(name || '').trim().toLowerCase();
    return ['times new roman', 'arial', 'helvetica', 'courier', 'courier new', 'consolas',
      'nsimsun', '_sans', '_serif', '_typewriter', '\u30b4\u30b7\u30c3\u30af', '_\u7b49\u5e45', '_\u660e\u671d'].includes(n);
  }

  function configuredFontUrl(name) {
    const map = window.RUSTFLASH_FONT_URLS;
    if (!map || typeof map !== 'object') return null;
    const key = String(name || '').trim().toLowerCase();
    for (const k of Object.keys(map)) {
      if (k.replace(/\.swf$/i, '').trim().toLowerCase() === key) return map[k];
    }
    return null;
  }

  function embeddedFontBytes(name) {
    const fonts = window.RUSTFLASH_EMBED && window.RUSTFLASH_EMBED.fonts;
    if (!fonts) return null;
    const key = String(name || '').trim().toLowerCase();
    for (const k of Object.keys(fonts)) {
      if (k.replace(/\.swf$/i, '').trim().toLowerCase() === key) return b64ToBytes(fonts[k]);
    }
    return null;
  }

  async function tryAutoLoadFont(name, opts = {}) {
    const key = fontKey(name);
    if (!key || triedFontSources.has(key) || loadedFontKeys.has(key)) return false;
    const configured = configuredFontUrl(name);
    const embedded = embeddedFontBytes(name);
    if (!configured && !embedded && isBuiltinDeviceName(name)) return false;
    triedFontSources.add(key);

    if (embedded) {
      const r = registerFontData(name, embedded);
      if (r.ok) {
        if (!opts.quiet) showToast('Auto-loaded embedded font resource: ' + name);
        return true;
      }
    }
    const enc = encodeURIComponent(name) + '.swf';
    const urls = configured ? [configured] : ['fonts/' + enc, 'samples/' + enc, enc];
    for (const url of urls) {
      if (!ex) return false;
      try {
        const res = await fetch(url, { cache: 'no-store' });
        if (!res.ok) continue;
        const bytes = new Uint8Array(await res.arrayBuffer());
        const r = registerFontData(name, bytes);
        if (r.ok) {
          if (!opts.quiet) showToast('Auto-loaded font resource: ' + name + '.swf');
          return true;
        }
      } catch (e) { /* missing resource or file:// fetch blocked */ }
    }
    return false;
  }

  async function ensureDefaultChineseFont() {
    if (!ex) return false;
    const key = fontKey(DEFAULT_CJK_FONT);
    if (loadedFontKeys.has(key)) return true;
    const ok = await tryAutoLoadFont(DEFAULT_CJK_FONT, { quiet: true });
    if (ok) {
      const n = ex.rf_font_count ? ex.rf_font_count() : 0;
      console.log('[RustFlash] registered default CJK font (' + n + ' vector fonts)');
      showToast('Registered default CJK font');
    }
    return ok;
  }

  // Defer the 7MB default CJK font registration until after a movie has
  // started playing. Registering it synchronously during boot blocked the
  // first frames of simple SWFs for hundreds of milliseconds (or seconds on
  // slower disks), making startup look frozen.
  let defaultFontTimer = 0;
  let defaultFontLoading = false;
  let defaultFontDone = false;
  function scheduleDefaultChineseFont(delay = 150) {
    if (defaultFontTimer || defaultFontLoading || defaultFontDone) return;
    defaultFontTimer = setTimeout(() => {
      defaultFontTimer = 0;
      defaultFontLoading = true;
      const run = () => {
        ensureDefaultChineseFont().then((ok) => {
          defaultFontLoading = false;
          if (ok) defaultFontDone = true;
        }, () => { defaultFontLoading = false; });
      };
      if (window.requestIdleCallback) requestIdleCallback(run, { timeout: 1200 });
      else run();
    }, delay);
  }
  function swfTagStart(u8, base) {
    if (base + 1 >= u8.length) return -1;
    const nbits = u8[base] >> 3;
    return base + Math.ceil((5 + 4 * nbits) / 8) + 4;
  }
  function swfTagsHaveEditText(u8, start) {
    if (start < 0) return false;
    let p = start, end = u8.length;
    while (p + 2 <= end) {
      const hdr = u8[p] | (u8[p + 1] << 8);
      p += 2;
      const code = hdr >> 6;
      let len = hdr & 63;
      if (len === 63) {
        if (p + 4 > end) break;
        len = (u8[p] | (u8[p + 1] << 8) | (u8[p + 2] << 16) | (u8[p + 3] << 24)) >>> 0;
        p += 4;
      }
      if (code === 0) break;
      if (code === 37) return true;
      p += len;
    }
    return false;
  }
  async function swfNeedsDefaultFont(bytes) {
    try {
      if (!bytes || bytes.length < 8) return false;
      const sig = String.fromCharCode(bytes[0], bytes[1], bytes[2]);
      if (sig === 'FWS') return swfTagsHaveEditText(bytes, swfTagStart(bytes, 8));
      if (sig === 'CWS' && typeof DecompressionStream === 'function') {
        const ds = new DecompressionStream('deflate');
        const stream = new Blob([bytes.subarray(8)]).stream().pipeThrough(ds);
        const out = new Uint8Array(await new Response(stream).arrayBuffer());
        return swfTagsHaveEditText(out, swfTagStart(out, 0));
      }
    } catch (e) { /* ignore malformed or unsupported compressed SWF */ }
    return false;
  }
  function maybeScheduleDefaultFont(bytes) {
    swfNeedsDefaultFont(bytes).then((needs) => { if (needs) scheduleDefaultChineseFont(); });
  }

  async function autoLoadRequestedFonts() {
    if (!ex) return;
    if (autoFontBusy) { autoFontAgain = true; return; }
    autoFontBusy = true;
    try {
      do {
        autoFontAgain = false;
        const names = readFontRequests();
        for (const name of names) {
          if (!ex) break;
          await tryAutoLoadFont(name);
        }
      } while (autoFontAgain && ex);
    } finally {
      autoFontBusy = false;
    }
  }

  window.RustFlash = {
    registerFont(name, data) {
      try { return registerFontData(name, bytesFromAny(data)); }
      catch (e) { return { ok: false, error: String(e && e.message ? e.message : e) }; }
    },
    async loadFontUrl(url, name) {
      try {
        const res = await fetch(url, { cache: 'no-store' });
        if (!res.ok) throw new Error('HTTP ' + res.status);
        const bytes = new Uint8Array(await res.arrayBuffer());
        const stem = name || (String(url).split('/').pop() || '').replace(/\.swf$/i, '');
        return registerFontData(stem, bytes);
      } catch (e) { return { ok: false, error: String(e && e.message ? e.message : e) }; }
    },
    loadFontFile: registerFontFile,
    fontRequests() { return readFontRequests(); },
    fontCount() { return ex && ex.rf_font_count ? ex.rf_font_count() : 0; },
    clearFonts() {
      if (!ex) return;
      ex.rf_clear_fonts();
      loadedFontKeys.clear();
      refreshAfterFontChange();
    },
    defaultFontName() { return DEFAULT_CJK_FONT; },
  };

  // ---------- Canvas sizing ----------
  function fitCanvas() {
    const availW = Math.max(160, stageWrap.clientWidth - 36);
    const availH = Math.max(160, stageWrap.clientHeight - 36);
    // Keep the movie's aspect ratio when known, otherwise 1:1.
    let aspect = 1;
    if (loaded && movieW > 0 && movieH > 0) aspect = movieW / movieH;
    const capW = Math.min(availW, 960), capH = Math.min(availH, 960);
    let w = capW, h = w / aspect;
    if (h > capH) { h = capH; w = h * aspect; }
    w = Math.max(64, Math.round(w));
    h = Math.max(64, Math.round(h));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      if (ex && loaded) {
        ex.rf_resize(w, h);
        // rf_resize repaints the dirty frame; push it to the canvas now so a
        // later rf_render() with no further changes cannot leave it blank.
        blitDirty();
      }
    }
  }

  // ---------- GPU renderer (WebGL2 + lyon-tessellated scene from WASM) ----------
  const GPU = {
    ready: false,
    prog: null,
    clearProg: null,
    uni: {},
    vao: null,
    vbo: null,
    ibo: null,
    clearVao: null,
    clearVbo: null,
    rampTex: null,
    bmpTextures: new Map(),
    sceneId: -1,
    sceneCmds: new Int32Array(0),
    sceneGrads: new Int32Array(0),
    sceneBitmaps: [],
    gradCount: 0,
    backdropTex: null,
    backdropW: 0,
    backdropH: 0,
    layerTextures: [],
    sceneLayers: [],
  };

  function glCompile(type, src) {
    const sh = gl.createShader(type);
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      throw new Error('shader: ' + gl.getShaderInfoLog(sh));
    }
    return sh;
  }

  function glLink(vsSrc, fsSrc) {
    const p = gl.createProgram();
    gl.attachShader(p, glCompile(gl.VERTEX_SHADER, vsSrc));
    gl.attachShader(p, glCompile(gl.FRAGMENT_SHADER, fsSrc));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
      throw new Error('link: ' + gl.getProgramInfoLog(p));
    }
    return p;
  }

  function gpuInit() {
    if (GPU.ready) return true;
    if (!gl) return false;
    try {
      const vs = `#version 300 es
layout(location=0) in vec2 aPos;
layout(location=1) in vec4 aColor;
uniform vec2 uRes;
out vec4 vColor;
void main() {
  vec2 p = vec2(aPos.x / uRes.x * 2.0 - 1.0, 1.0 - aPos.y / uRes.y * 2.0);
  gl_Position = vec4(p, 0.0, 1.0);
  vColor = aColor;
}`;
      const fs = `#version 300 es
precision highp float;
in vec4 vColor;
out vec4 outColor;
uniform int uMode;
uniform vec2 uRes;
uniform vec4 uM;
uniform vec2 uT;
uniform int uLinear;
uniform float uRampV;
uniform sampler2D uRamp;
uniform sampler2D uBmp;
uniform vec2 uBmpSize;
uniform int uClamp;
uniform int uBmpPremult;
uniform int uUseBackdrop;
uniform int uBlendMode;
uniform sampler2D uBackdrop;
uniform sampler2D uLayer;
float blend_ch(int mode, float s, float d) {
  if (mode == 3) return s * d;
  if (mode == 4) return s + d - s * d;
  if (mode == 5) return max(s, d);
  if (mode == 6) return min(s, d);
  if (mode == 7) return abs(d - s);
  if (mode == 10) return 1.0 - d;
  if (mode == 13) return d <= 0.5 ? 2.0 * s * d : 1.0 - 2.0 * (1.0 - d) * (1.0 - s);
  if (mode == 14) return s <= 0.5 ? 2.0 * s * d : 1.0 - 2.0 * (1.0 - d) * (1.0 - s);
  return s * d;
}
void main() {
  vec4 src;
  if (uMode == 0) {
    src = vColor;
  } else if (uMode == 3) {
    src = texture(uLayer, vec2(gl_FragCoord.x / uRes.x, 1.0 - gl_FragCoord.y / uRes.y));
  } else {
    float px = floor(gl_FragCoord.x);
    float py = floor(uRes.y) - 1.0 - floor(gl_FragCoord.y);
    if (uMode == 1) {
      float gx = (uM.x * px + uM.z * py) / 256.0 + uT.x;
      float gy = (uM.y * px + uM.w * py) / 256.0 + uT.y;
      int idx;
      if (uLinear == 1) {
        idx = int(floor(gx / 32768.0)) + 128;
      } else {
        idx = int(floor(sqrt(gx * gx + gy * gy) / 16384.0));
      }
      idx = clamp(idx, 0, 256);
      vec4 c = texture(uRamp, vec2((float(idx) + 0.5) / 257.0, uRampV));
      src = vec4(c.rgb, c.a);
    } else {
      float bx = uM.x * px + uM.z * py + uT.x;
      float by = uM.y * px + uM.w * py + uT.y;
      int tx = int(floor(bx / 65536.0));
      int ty = int(floor(by / 65536.0));
      int w = int(uBmpSize.x);
      int h = int(uBmpSize.y);
      if (uClamp == 1) {
        tx = clamp(tx, 0, w - 1);
        ty = clamp(ty, 0, h - 1);
      } else {
        tx = tx % w; if (tx < 0) tx += w;
        ty = ty % h; if (ty < 0) ty += h;
      }
      vec4 c = texture(uBmp, vec2((float(tx) + 0.5) / uBmpSize.x, (float(ty) + 0.5) / uBmpSize.y));
      if (uBmpPremult == 1) {
        src = c * vColor.a;
      } else {
        src = vec4(c.rgb, 1.0) * vec4(vColor.rgb, vColor.a);
      }
    }
  }
  if (uUseBackdrop == 1) {
    vec4 dst = texture(uBackdrop, gl_FragCoord.xy / uRes);
    float a = src.a;
    vec3 s = src.rgb / max(a, 1.0e-5);
    vec3 d = dst.rgb;
    vec3 b = vec3(blend_ch(uBlendMode, s.r, d.r), blend_ch(uBlendMode, s.g, d.g), blend_ch(uBlendMode, s.b, d.b));
    outColor = vec4(d * (1.0 - a) + a * b, 1.0);
    return;
  }
  outColor = src;
}`;
      GPU.prog = glLink(vs, fs);
      const clearVs = `#version 300 es
layout(location=0) in vec2 aPos;
void main() { gl_Position = vec4(aPos, 0.0, 1.0); }`;
      const clearFs = `#version 300 es
precision mediump float;
out vec4 outColor;
void main() { outColor = vec4(0.0); }`;
      GPU.clearProg = glLink(clearVs, clearFs);
      const u = GPU.uni;
      for (const name of ['uRes', 'uMode', 'uM', 'uT', 'uLinear', 'uRampV', 'uRamp', 'uBmp', 'uBmpSize', 'uClamp', 'uBmpPremult', 'uUseBackdrop', 'uBlendMode', 'uBackdrop', 'uLayer']) {
        u[name] = gl.getUniformLocation(GPU.prog, name);
      }
      GPU.vao = gl.createVertexArray();
      GPU.vbo = gl.createBuffer();
      GPU.ibo = gl.createBuffer();
      gl.bindVertexArray(GPU.vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, GPU.vbo);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 12, 0);
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 4, gl.UNSIGNED_BYTE, true, 12, 8);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, GPU.ibo);
      gl.bindVertexArray(null);
      // Fullscreen triangle used to clear one stencil bit on clip pop.
      GPU.clearVao = gl.createVertexArray();
      GPU.clearVbo = gl.createBuffer();
      gl.bindVertexArray(GPU.clearVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, GPU.clearVbo);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
      gl.bindVertexArray(null);
      GPU.rampTex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, GPU.rampTex);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 0]));
      GPU.ready = true;
      return true;
    } catch (e) {
      console.error('GPU renderer init failed:', e);
      GPU.ready = false;
      return false;
    }
  }

  function gpuResetTextures() {
    for (const entry of GPU.bmpTextures.values()) {
      try { gl.deleteTexture(entry.tex); } catch (e) { /* ignore */ }
    }
    GPU.bmpTextures.clear();
    for (const tex of GPU.layerTextures) {
      try { gl.deleteTexture(tex); } catch (e) { /* ignore */ }
    }
    GPU.layerTextures = [];
    GPU.sceneLayers = [];
    GPU.sceneId = -1;
    GPU.sceneCmds = new Int32Array(0);
    GPU.sceneGrads = new Int32Array(0);
    GPU.sceneBitmaps = [];
    GPU.gradCount = 0;
  }

  function gpuUploadScene() {
    const sid = ex.rf_gpu_scene_id() >>> 0;
    if (sid === GPU.sceneId) return;
    const buf = ex.memory.buffer;
    const vp = ex.rf_gpu_vertices_ptr(), vc = ex.rf_gpu_vertex_count() | 0;
    const ip = ex.rf_gpu_indices_ptr(), ic = ex.rf_gpu_index_count() | 0;
    const cp = ex.rf_gpu_commands_ptr(), cc = ex.rf_gpu_command_count() | 0;
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, GPU.vbo);
    if (vc > 0 && vp) gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(buf, vp, vc * 12), gl.DYNAMIC_DRAW);
    else gl.bufferData(gl.ARRAY_BUFFER, 0, gl.DYNAMIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, GPU.ibo);
    if (ic > 0 && ip) gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(buf, ip, ic * 4), gl.DYNAMIC_DRAW);
    else gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, 0, gl.DYNAMIC_DRAW);
    if (cc > 0 && cp) GPU.sceneCmds = new Int32Array(buf.slice(cp, cp + cc * 4));
    else GPU.sceneCmds = new Int32Array(0);
    // Gradient ramps as a 257 x N RGBA8 texture; matrices copied per scene.
    const gc = ex.rf_gpu_grad_count() | 0;
    GPU.gradCount = gc;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, GPU.rampTex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    if (gc > 0) {
      const rp = ex.rf_gpu_ramps_ptr();
      const gp = ex.rf_gpu_grad_params_ptr();
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 257, gc, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(buf, rp, gc * 257 * 4));
      GPU.sceneGrads = new Int32Array(buf.slice(gp, gp + gc * 32));
    } else {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([0, 0, 0, 0]));
      GPU.sceneGrads = new Int32Array(0);
    }
    // Bitmap materials (textures cached by BitmapData address).
    const bc = ex.rf_gpu_bitmap_count() | 0;
    const bp = ex.rf_gpu_bitmaps_ptr();
    const list = [];
    if (bc > 0 && bp) {
      const info = new Int32Array(buf, bp, bc * 12);
      for (let i = 0; i < bc; i++) {
        const o = i * 12;
        const id = info[o] >>> 0, w = info[o + 1] >>> 0, h = info[o + 2] >>> 0;
        const clamp = info[o + 3], pix = info[o + 4] >>> 0;
        const flags = info[o + 11] >>> 0;
        const premult = (flags & 1) === 1;
        const version = (flags >>> 1) >>> 0;
        let entry = GPU.bmpTextures.get(id);
        if (!entry) {
          const tex = gl.createTexture();
          gl.bindTexture(gl.TEXTURE_2D, tex);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
          entry = { tex, version: 0xFFFFFFFF, premult: false, w: 0, h: 0 };
          GPU.bmpTextures.set(id, entry);
        }
        if (entry.version !== version || entry.premult !== premult || entry.w !== w || entry.h !== h) {
          gl.bindTexture(gl.TEXTURE_2D, entry.tex);
          const rgba = new Uint8Array(w * h * 4);
          const src = new Uint32Array(buf, pix, w * h);
          const count = Math.min(w * h, src.length);
          for (let k = 0; k < count; k++) {
            const v = src[k];
            rgba[k * 4] = (v >>> 16) & 255;
            rgba[k * 4 + 1] = (v >>> 8) & 255;
            rgba[k * 4 + 2] = v & 255;
            rgba[k * 4 + 3] = premult ? ((v >>> 24) & 255) : 255;
          }
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
          entry.version = version;
          entry.premult = premult;
          entry.w = w;
          entry.h = h;
        }
        list.push({
          tex: entry.tex, w, h, clamp, premult,
          mat: [info[o + 5], info[o + 6], info[o + 7], info[o + 8], info[o + 9], info[o + 10]],
        });
      }
    }
    GPU.sceneBitmaps = list;
    // CPU-filtered display-object layers (full-view premultiplied RGBA8).
    const lc = ex.rf_gpu_layer_count ? (ex.rf_gpu_layer_count() | 0) : 0;
    const lp = ex.rf_gpu_layers_ptr ? ex.rf_gpu_layers_ptr() : 0;
    const layerList = [];
    if (lc > 0 && lp) {
      const info = new Int32Array(buf, lp, lc * 4);
      for (let i = 0; i < lc; i++) {
        const o = i * 4;
        const w = info[o] >>> 0, h = info[o + 1] >>> 0;
        const ptr = info[o + 2] >>> 0, len = info[o + 3] >>> 0;
        let tex = GPU.layerTextures[i];
        if (!tex) {
          tex = gl.createTexture();
          gl.bindTexture(gl.TEXTURE_2D, tex);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
          GPU.layerTextures[i] = tex;
        }
        gl.bindTexture(gl.TEXTURE_2D, tex);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(buf, ptr, len));
        layerList.push({ tex, w, h });
      }
    }
    for (let k = lc; k < GPU.layerTextures.length; k++) {
      try { gl.deleteTexture(GPU.layerTextures[k]); } catch (e) { /* ignore */ }
    }
    GPU.layerTextures.length = lc;
    GPU.sceneLayers = layerList;
    GPU.sceneId = sid;
  }

  function gpuDraw(w, h) {
    if (!gl || !gpuInit()) return;
    gpuUploadScene();
    gl.viewport(0, 0, w, h);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.blendEquation(gl.FUNC_ADD);
    gl.enable(gl.STENCIL_TEST);
    gl.stencilMask(0xFF);
    gl.clearStencil(0);
    gl.colorMask(true, true, true, true);
    gl.stencilFunc(gl.ALWAYS, 0, 0xFF);
    gl.stencilOp(gl.KEEP, gl.KEEP, gl.KEEP);
    const bg = ex.rf_gpu_bg() >>> 0;
    gl.clearColor(((bg >>> 16) & 255) / 255, ((bg >>> 8) & 255) / 255, (bg & 255) / 255, 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.STENCIL_BUFFER_BIT);

    const cmds = GPU.sceneCmds;
    const n = (cmds.length / 8) | 0;
    if (!n) return;
    const prog = GPU.prog, u = GPU.uni;
    gl.useProgram(prog);
    gl.bindVertexArray(GPU.vao);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, GPU.rampTex);
    gl.uniform1i(u.uRamp, 0);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, GPU.rampTex);
    gl.uniform1i(u.uBmp, 1);
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D, GPU.rampTex);
    gl.uniform1i(u.uLayer, 3);
    gl.activeTexture(gl.TEXTURE0);

    let activeMask = 0;
    const drawStencil = () => {
      gl.bindVertexArray(GPU.vao);
      if (activeMask) {
        gl.enable(gl.STENCIL_TEST);
        gl.stencilMask(0);
        gl.stencilFunc(gl.EQUAL, activeMask, activeMask);
        gl.stencilOp(gl.KEEP, gl.KEEP, gl.KEEP);
      } else {
        gl.disable(gl.STENCIL_TEST);
      }
    };
    const setBlendState = (mode) => {
      let eq = gl.FUNC_ADD, sf = gl.ONE, df = gl.ONE_MINUS_SRC_ALPHA;
      if (mode === 3) { sf = gl.DST_COLOR; df = gl.ONE_MINUS_SRC_ALPHA; }
      else if (mode === 4) { sf = gl.ONE; df = gl.ONE_MINUS_SRC_COLOR; }
      else if (mode === 8) { sf = gl.ONE; df = gl.ONE; }
      else if (mode === 9) { eq = gl.FUNC_REVERSE_SUBTRACT; sf = gl.ONE; df = gl.ONE; }
      else if (mode === 11) { sf = gl.ZERO; df = gl.SRC_ALPHA; }
      else if (mode === 12) { sf = gl.ZERO; df = gl.ONE_MINUS_SRC_ALPHA; }
      gl.blendEquationSeparate(eq, gl.FUNC_ADD);
      gl.blendFuncSeparate(sf, df, gl.ZERO, gl.ONE);
    };
    const isComplexBlend = (m) => m === 5 || m === 6 || m === 7 || m === 10 || m === 13 || m === 14;
    const beginDraw = (rawMode) => {
      const mode = rawMode >= 3 && rawMode <= 14 ? rawMode : 0;
      if (isComplexBlend(mode)) {
        if (!GPU.backdropTex || GPU.backdropW !== w || GPU.backdropH !== h) {
          if (!GPU.backdropTex) GPU.backdropTex = gl.createTexture();
          gl.activeTexture(gl.TEXTURE2);
          gl.bindTexture(gl.TEXTURE_2D, GPU.backdropTex);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB8, w, h, 0, gl.RGB, gl.UNSIGNED_BYTE, null);
          GPU.backdropW = w;
          GPU.backdropH = h;
        }
        gl.activeTexture(gl.TEXTURE2);
        gl.bindTexture(gl.TEXTURE_2D, GPU.backdropTex);
        gl.copyTexSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 0, 0, w, h);
        gl.activeTexture(gl.TEXTURE1);
        gl.uniform1i(u.uBackdrop, 2);
        gl.uniform1i(u.uUseBackdrop, 1);
        gl.uniform1i(u.uBlendMode, mode);
        gl.disable(gl.BLEND);
      } else {
        gl.enable(gl.BLEND);
        setBlendState(mode);
        gl.uniform1i(u.uUseBackdrop, 0);
        gl.uniform1i(u.uBlendMode, 0);
      }
    };
    for (let i = 0; i < n; i++) {
      const o = i * 8;
      const kind = cmds[o];
      if (kind === 0) { // solid fill (per-vertex premultiplied color)
        drawStencil();
        gl.useProgram(prog);
        gl.uniform1i(u.uMode, 0);
        gl.uniform2f(u.uRes, w, h);
        beginDraw(cmds[o + 4]);
        gl.drawElements(gl.TRIANGLES, cmds[o + 2], gl.UNSIGNED_INT, cmds[o + 1] * 4);
      } else if (kind === 1) { // gradient fill
        const mat = cmds[o + 3];
        const gp = mat * 8;
        const g = GPU.sceneGrads;
        if (gp + 7 >= g.length || GPU.gradCount <= 0) continue;
        drawStencil();
        gl.useProgram(prog);
        gl.uniform1i(u.uMode, 1);
        gl.uniform2f(u.uRes, w, h);
        gl.uniform4f(u.uM, g[gp], g[gp + 1], g[gp + 2], g[gp + 3]);
        gl.uniform2f(u.uT, g[gp + 4], g[gp + 5]);
        gl.uniform1i(u.uLinear, g[gp + 6]);
        gl.uniform1f(u.uRampV, (mat + 0.5) / GPU.gradCount);
        beginDraw(cmds[o + 4]);
        gl.drawElements(gl.TRIANGLES, cmds[o + 2], gl.UNSIGNED_INT, cmds[o + 1] * 4);
      } else if (kind === 2) { // bitmap fill
        const mat = cmds[o + 3];
        const b = GPU.sceneBitmaps[mat];
        if (!b) continue;
        drawStencil();
        gl.useProgram(prog);
        gl.uniform1i(u.uMode, 2);
        gl.uniform2f(u.uRes, w, h);
        gl.uniform4f(u.uM, b.mat[0], b.mat[1], b.mat[2], b.mat[3]);
        gl.uniform2f(u.uT, b.mat[4], b.mat[5]);
        gl.uniform2f(u.uBmpSize, b.w, b.h);
        gl.uniform1i(u.uClamp, b.clamp);
        gl.uniform1i(u.uBmpPremult, b.premult ? 1 : 0);
        gl.activeTexture(gl.TEXTURE1);
        gl.bindTexture(gl.TEXTURE_2D, b.tex);
        beginDraw(cmds[o + 4]);
        gl.drawElements(gl.TRIANGLES, cmds[o + 2], gl.UNSIGNED_INT, cmds[o + 1] * 4);
      } else if (kind === 5) { // CPU-filtered layer quad
        const mat = cmds[o + 3];
        const l = GPU.sceneLayers[mat];
        if (!l) continue;
        drawStencil();
        gl.useProgram(prog);
        gl.uniform1i(u.uMode, 3);
        gl.uniform2f(u.uRes, w, h);
        gl.activeTexture(gl.TEXTURE3);
        gl.bindTexture(gl.TEXTURE_2D, l.tex);
        beginDraw(cmds[o + 4]);
        gl.drawArrays(gl.TRIANGLES, cmds[o + 1], cmds[o + 2]);
      } else if (kind === 3) { // clip push: write this depth's stencil bit inside parent mask
        const bit = cmds[o + 3] >>> 0;
        if (!bit) continue;
        gl.useProgram(prog);
        gl.bindVertexArray(GPU.vao);
        gl.uniform1i(u.uMode, 0);
        gl.uniform2f(u.uRes, w, h);
        gl.enable(gl.STENCIL_TEST);
        gl.colorMask(false, false, false, false);
        gl.stencilMask(bit);
        gl.stencilFunc(gl.EQUAL, (activeMask | bit) >>> 0, activeMask >>> 0);
        gl.stencilOp(gl.KEEP, gl.KEEP, gl.REPLACE);
        gl.drawElements(gl.TRIANGLES, cmds[o + 2], gl.UNSIGNED_INT, cmds[o + 1] * 4);
        activeMask = (activeMask | bit) >>> 0;
        gl.colorMask(true, true, true, true);
      } else if (kind === 4) { // clip pop: clear this depth's stencil bit
        const bit = cmds[o + 3] >>> 0;
        if (!bit) continue;
        gl.useProgram(GPU.clearProg);
        gl.bindVertexArray(GPU.clearVao);
        gl.enable(gl.STENCIL_TEST);
        gl.colorMask(false, false, false, false);
        gl.stencilMask(bit);
        gl.stencilFunc(gl.ALWAYS, 0, 0xFF);
        gl.stencilOp(gl.KEEP, gl.KEEP, gl.REPLACE);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        gl.colorMask(true, true, true, true);
        activeMask = (activeMask & ~bit) >>> 0;
        gl.stencilMask(0);
        gl.bindVertexArray(GPU.vao);
        gl.useProgram(prog);
      }
    }
    gl.bindVertexArray(null);
  }

  // ---------- Blit (dirty rectangles only) ----------
  function blitDirtyGpu(w, h) {
    gpuDraw(w, h);
  }

  function blitFull(w, h) {
    const p = ex.rf_fb_ptr(), len = ex.rf_fb_len();
    if (!p || len < w * h * 4) return;
    const fb = new Uint8ClampedArray(ex.memory.buffer, p, w * h * 4);
    ctx2d.putImageData(new ImageData(fb, w, h), 0, 0);
  }

  function blitDirty() {
    if (!ex || !loaded) return;
    const w = ex.rf_width(), h = ex.rf_height();
    if (w <= 0 || h <= 0) return;
    if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
    if (gpuEnabled && gl) { blitDirtyGpu(w, h); return; }
    const n = ex.rf_dirty_count() | 0;
    if (n <= 0) return;
    const p = ex.rf_fb_ptr();
    if (!p) return;
    const rp = ex.rf_dirty_rects_ptr();
    if (!rp) { blitFull(w, h); return; }
    const memBuf = ex.memory.buffer;
    const raw = new Int32Array(memBuf, rp, n * 4);
    // Gather clipped rectangles and compute coverage.
    const rects = [];
    let cover = 0;
    for (let i = 0; i < n; i++) {
      let x0 = raw[i * 4], y0 = raw[i * 4 + 1], x1 = raw[i * 4 + 2], y1 = raw[i * 4 + 3];
      if (x0 < 0) x0 = 0; if (y0 < 0) y0 = 0;
      if (x1 > w) x1 = w; if (y1 > h) y1 = h;
      if (x1 <= x0 || y1 <= y0) continue;
      rects.push([x0, y0, x1, y1]);
      cover += (x1 - x0) * (y1 - y0);
    }
    if (!rects.length) return;
    // Many / large rectangles: a single full copy is cheaper.
    if (cover >= (w * h * 0.55) || rects.length > 12) { blitFull(w, h); return; }
    const fb = new Uint8ClampedArray(memBuf, p, w * h * 4);
    const img = new ImageData(fb, w, h);
    for (let k = 0; k < rects.length; k++) {
      const [x0, y0, x1, y1] = rects[k];
      ctx2d.putImageData(img, 0, 0, x0, y0, x1 - x0, y1 - y0);
    }
  }

  // Repaint dirty rectangles (if any) and push them to the canvas.
  function present() {
    if (!ex || !loaded) return;
    ex.rf_render();
    blitDirty();
    drainSounds();
    pollLogs();
  }

  // ---------- UI helpers ----------
  let toastTimer = 0;
  function showToast(msg, isErr = false) {
    const t = $('toast');
    t.textContent = msg;
    t.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { t.hidden = true; }, isErr ? 6000 : 2600);
  }

  function setControlsEnabled(on) {
    for (const id of ['playBtn', 'stepBtn', 'restartBtn', 'seekBack', 'seekFwd']) $(id).disabled = !on;
  }

  function updateInfo() {
    if (!ex) return;
    if (!loaded) return;
    const cur = ex.rf_current_frame();
    $('frameInfo').textContent = `Frame ${cur + 1}/${frameCount}`;
    $('movieInfo').textContent = `Stage ${movieW}×${movieH} twips · Canvas ${canvas.width}×${canvas.height}`;
    const timeline = ex.rf_timeline_playing();
    $('stateInfo').textContent = playing ? (timeline ? 'Playing' : 'Timeline stopped') : 'Paused';
    $('stateInfo').classList.toggle('err', false);
    $('playBtn').textContent = playing ? '⏸ Pause' : '▶ Play';
  }

  function updatePerf(ms) {
    lastRenderMs = ms;
    emaRenderMs = emaRenderMs ? emaRenderMs * 0.8 + ms * 0.2 : ms;
    const mode = (gpuEnabled && gl) ? 'GPU WebGL2' : 'CPU Canvas2D';
    $('perfInfo').textContent = `Render ${ms.toFixed(1)} ms (avg ${emaRenderMs.toFixed(1)} ms) · ${mode}`;
  }

  function pollLogs() {
    if (!ex) return;
    const p = ex.rf_drain_logs(), n = ex.rf_log_len();
    if (n > 0) {
      const text = new TextDecoder().decode(mem().slice(p, p + n));
      logTotal += text.split('\n').length - (text.endsWith('\n') ? 1 : 0);
      $('logCount').textContent = logTotal;
      if (logOpen) {
        const out = $('logOutput');
        out.textContent += text;
        out.scrollTop = out.scrollHeight;
      }
    }
  }

  // ---------- Audio (Web Audio API) ----------
  let audioCtx = null;
  let audioHintShown = false;
  let soundEpoch = 0;
  const soundCache = new Map();   // id -> { status, buffer, pending: [] }
  const soundGroups = new Map();  // id -> Set<entry>
  const activeSounds = new Set(); // entry = { src, gain, id, group }

  function unlockAudio() {
    if (!audioCtx) {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return null;
      try { audioCtx = new AC(); } catch (e) { return null; }
    }
    if (audioCtx.state === 'suspended') audioCtx.resume().catch(() => {});
    return audioCtx;
  }

  function hintAudioBlocked() {
    if (audioHintShown) return;
    audioHintShown = true;
    showToast('Browser blocked autoplay audio: click anywhere on the stage to enable sound');
  }

  function disconnectEntry(e) {
    for (const n of e.extra || []) { try { n.disconnect(); } catch (err) { /* ignore */ } }
  }

  function stopAllSounds() {
    soundEpoch++;
    for (const e of [...activeSounds]) {
      try { e.src.onended = null; e.src.stop(0); } catch (err) { /* already stopped */ }
      disconnectEntry(e);
      if (e.group) e.group.delete(e);
    }
    activeSounds.clear();
    soundGroups.clear();
    for (const ent of soundCache.values()) ent.pending.length = 0;
  }

  function stopSoundId(id) {
    const grp = soundGroups.get(id);
    if (!grp) return;
    for (const e of [...grp]) {
      try { e.src.onended = null; e.src.stop(0); } catch (err) { /* ignore */ }
      disconnectEntry(e);
      activeSounds.delete(e);
    }
    grp.clear();
  }

  function clearSoundCache() {
    stopAllSounds();
    soundCache.clear();
  }

  function buildPcmBuffer(id) {
    const ctx = audioCtx;
    const rate = ex.rf_sound_rate(id) | 0;
    const ch = ex.rf_sound_channels(id) | 0;
    const delay = Math.max(0, ex.rf_sound_delay(id) | 0);
    const ptr = ex.rf_sound_ptr(id) | 0;
    const len = ex.rf_sound_len(id) | 0;
    if (!ctx || !ptr || len < 2 || rate <= 0 || ch < 1 || ch > 8) return null;
    const dv = new DataView(ex.memory.buffer);
    const totalFrames = Math.floor(len / (2 * ch));
    const skip = Math.min(delay, Math.max(0, totalFrames - 1));
    const frames = totalFrames - skip;
    if (frames <= 0) return null;
    const buf = ctx.createBuffer(ch, frames, rate);
    for (let c = 0; c < ch; c++) {
      const out = buf.getChannelData(c);
      for (let f = 0; f < frames; f++) {
        const idx = (f + skip) * ch + c;
        out[f] = dv.getInt16(ptr + idx * 2, true) / 32768;
      }
    }
    return buf;
  }

  function trimDecodedDelay(decoded, delay, soundRate) {
    if (!decoded || delay <= 0 || soundRate <= 0) return decoded;
    const skip = Math.round(delay * decoded.sampleRate / soundRate);
    if (skip <= 0) return decoded;
    const frames = decoded.length - skip;
    if (frames <= 0) return decoded;
    const ctx = audioCtx;
    const buf = ctx.createBuffer(decoded.numberOfChannels, frames, decoded.sampleRate);
    for (let c = 0; c < decoded.numberOfChannels; c++) {
      buf.getChannelData(c).set(decoded.getChannelData(c).subarray(skip));
    }
    return buf;
  }

  function decodeMp3(id, ent, epoch) {
    const ptr = ex.rf_sound_ptr(id) | 0;
    const len = ex.rf_sound_len(id) | 0;
    const delay = ex.rf_sound_delay(id) | 0;
    const soundRate = ex.rf_sound_rate(id) | 0;
    if (!ptr || len <= 0) { finishSound(id, ent, epoch, null); return; }
    const bytes = new Uint8Array(ex.memory.buffer, ptr, len).slice();
    const ctx = audioCtx;
    const fail = () => finishSound(id, ent, epoch, null);
    try {
      const p = ctx.decodeAudioData(bytes.buffer, (decoded) => {
        if (soundCache.get(id) !== ent) return;
        finishSound(id, ent, soundEpoch, trimDecodedDelay(decoded, delay, soundRate));
      }, fail);
      if (p && p.catch) p.catch(fail);
    } catch (err) { fail(); }
  }

  function finishSound(id, ent, epoch, buffer) {
    if (soundCache.get(id) !== ent || ent.status !== 'loading') return;
    if (!buffer) { ent.status = 'bad'; ent.buffer = null; ent.pending.length = 0; return; }
    ent.status = 'ready';
    ent.buffer = buffer;
    const evs = ent.pending.splice(0);
    if (epoch !== soundEpoch) return;
    for (const ev of evs) startSound(ev, id, buffer, epoch);
  }

  function obtainSound(id, ev, epoch) {
    let ent = soundCache.get(id);
    if (ent) {
      if (ent.status === 'ready') startSound(ev, id, ent.buffer, epoch);
      else if (ent.status === 'loading') ent.pending.push(ev);
      return;
    }
    const ctx = unlockAudio();
    if (!ctx) return;
    if (ctx.state === 'suspended') hintAudioBlocked();
    ent = { status: 'loading', buffer: null, pending: [ev] };
    soundCache.set(id, ent);
    if (!ex.rf_sound_prepare(id)) { finishSound(id, ent, epoch, null); return; }
    const kind = ex.rf_sound_kind(id) | 0;
    if (kind === 0) {
      finishSound(id, ent, epoch, buildPcmBuffer(id));
    } else if (kind === 1) {
      decodeMp3(id, ent, epoch);
    } else {
      finishSound(id, ent, epoch, null);
    }
  }

  function envVol(v) {
    return Math.max(0, Math.min(32768, v | 0)) / 32768;
  }

  function startSound(ev, id, buffer, epoch) {
    if (epoch !== soundEpoch) return;
    const ctx = audioCtx;
    if (!ctx || !buffer || buffer.length <= 0) return;
    let grp = soundGroups.get(id);
    if (!grp) { grp = new Set(); soundGroups.set(id, grp); }
    const sync = ev.sync | 0;
    if (sync & 2) stopSoundId(id);
    if (sync & 1) {
      for (const e of [...grp]) if (e.ended) grp.delete(e);
      if (grp.size > 0) return;
    }
    const loops = Math.max(1, ev.loops | 0);
    const dur = buffer.duration;
    // in/out points are expressed in 44.1kHz samples (Flash SoundInfo).
    let startSec = 0;
    let endSec = dur;
    if (ev.in && ev.in > 0) startSec = Math.min(dur, (ev.in | 0) / 44100);
    if (ev.out !== undefined && ev.out < 0x7fffffff && ev.out > 0) {
      endSec = Math.min(dur, (ev.out | 0) / 44100);
    }
    if (endSec <= startSec) { startSec = 0; endSec = dur; }
    const playDur = endSec - startSec;

    const src = ctx.createBufferSource();
    src.buffer = buffer;
    if (loops > 1) {
      src.loop = true;
      src.loopStart = startSec;
      src.loopEnd = endSec;
    }
    const extraNodes = [];
    let tail = src;
    const env = Array.isArray(ev.env) ? ev.env : [];
    if (env.length > 0) {
      // Flash envelopes carry independent left/right levels; interpolate
      // linearly between points (marks are 44.1kHz sample positions), holding
      // the first point's level from sample 0 and the last point's level after.
      const gL = ctx.createGain();
      const gR = ctx.createGain();
      const merger = ctx.createChannelMerger(2);
      extraNodes.push(gL, gR, merger);
      const when0 = ctx.currentTime + 0.005;
      const firstL = envVol(env[0][1]);
      const firstR = envVol(env[0][2]);
      gL.gain.setValueAtTime(firstL, when0);
      gR.gain.setValueAtTime(firstR, when0);
      let lastT = when0;
      for (let i = 1; i < env.length; i++) {
        const mark = Math.max(0, env[i][0] | 0);
        let t = when0 + mark / 44100;
        if (t < lastT) t = lastT;
        lastT = t;
        gL.gain.linearRampToValueAtTime(envVol(env[i][1]), t);
        gR.gain.linearRampToValueAtTime(envVol(env[i][2]), t);
      }
      if (buffer.numberOfChannels >= 2) {
        const splitter = ctx.createChannelSplitter(buffer.numberOfChannels);
        extraNodes.push(splitter);
        src.connect(splitter);
        splitter.connect(gL, 0);
        splitter.connect(gR, 1);
      } else {
        src.connect(gL);
        src.connect(gR);
      }
      gL.connect(merger, 0, 0);
      gR.connect(merger, 0, 1);
      tail = merger;
    }
    tail.connect(ctx.destination);
    const entry = { src, gain: null, extra: extraNodes, id, group: grp, ended: false };
    src.onended = () => {
      entry.ended = true;
      grp.delete(entry);
      activeSounds.delete(entry);
      for (const n of extraNodes) { try { n.disconnect(); } catch (err) { /* ignore */ } }
    };
    grp.add(entry);
    activeSounds.add(entry);
    const when = ctx.currentTime + 0.005;
    try {
      if (loops > 1) {
        src.start(when, startSec);
        src.stop(when + playDur * loops + 0.02);
      } else {
        src.start(when, startSec, playDur);
      }
    } catch (err) { /* ignore scheduling errors */ }
  }

  function handleSoundEvent(ev, epoch) {
    if (!ev || typeof ev !== 'object') return;
    if (ev.t === 'stopall') { stopAllSounds(); return; }
    if (ev.t === 'play') obtainSound(ev.id | 0, ev, epoch);
  }

  function drainSounds() {
    if (!ex) return;
    const p = ex.rf_drain_sounds(), n = ex.rf_sounds_len();
    if (!n) return;
    const text = new TextDecoder().decode(mem().slice(p, p + n));
    if (!text || text === '[]') return;
    let evs;
    try { evs = JSON.parse(text); } catch (e) { return; }
    if (!Array.isArray(evs) || !evs.length) return;
    for (const ev of evs) handleSoundEvent(ev, soundEpoch);
  }

  // ---------- Streaming audio (SoundStreamHead / SoundStreamBlock) ----------
  // Flash "stream"-sync sounds live in SoundStreamBlock tags spread over the
  // timeline. The wasm side accumulates their MP3 payloads (4-byte per-block
  // header stripped) as frames play; here we feed the accumulated bytes to a
  // MediaSource('audio/mpeg') <audio> element and keep it locked to the
  // timeline. Any restart of the accumulation (new head tag, movie loop,
  // restart/seek) bumps the wasm-side epoch, which rebuilds the pipeline.
  const stream = {
    epoch: -1, ms: null, sb: null, audio: null, url: null,
    appended: 0, start: -1, queue: [], updating: false,
    ended: false, stale: 0, lastLen: -1, builtAt: 0, noMse: false,
    lastCur: -1, lastPollMs: 0, fps: 0,
    blocked: false, hintShown: false,
    fallback: false, web: null,
  };

  function streamTeardown() {
    const a = stream.audio, ms = stream.ms;
    const web = stream.web;
    stream.web = null;
    stream.fallback = false;
    if (web) {
      for (const src of [...web.sources]) {
        try { src.onended = null; src.stop(); } catch (e) { /* ignore */ }
      }
      web.sources.clear();
      web.chunks.length = 0;
      web.decodeQueue.length = 0;
      web.frameAcc.length = 0;
    }
    stream.audio = null; stream.ms = null; stream.sb = null;
    stream.queue.length = 0;
    stream.updating = false;
    stream.appended = 0;
    stream.ended = false;
    stream.stale = 0;
    stream.lastLen = -1;
    stream.epoch = -1;
    stream.blocked = false;
    if (a) {
      try { a.pause(); } catch (e) { /* ignore */ }
      try { a.removeAttribute('src'); a.load(); } catch (e) { /* ignore */ }
    }
    if (stream.url) { try { URL.revokeObjectURL(stream.url); } catch (e) { /* ignore */ } stream.url = null; }
    if (ms && ms.readyState === 'open') { try { ms.endOfStream(); } catch (e) { /* ignore */ } }
  }

  function streamPump() {
    if (stream.updating || !stream.sb || !stream.ms || stream.ms.readyState !== 'open') return;
    const next = stream.queue.shift();
    if (next === undefined) return;
    try {
      stream.sb.appendBuffer(next);
      stream.updating = true;
    } catch (e) {
      stream.updating = false;
      // Quota / state errors: force a full rebuild on the next poll.
      if (e && (e.name === 'QuotaExceededError' || e.name === 'InvalidStateError')) {
        stream.epoch = -1;
      }
    }
  }

  function streamOnUpdateEnd() {
    stream.updating = false;
    streamPump();
  }

  function streamMseSupported() {
    try { return !!(window.MediaSource && MediaSource.isTypeSupported('audio/mpeg')); }
    catch (e) { return false; }
  }

  // ---- Streaming MP3 fallback for browsers without MSE audio/mpeg (Firefox) ----
  // Firefox has no 'audio/mpeg' MediaSource support, but Web Audio's
  // decodeAudioData() decodes MP3 natively. We parse MPEG frame headers out of
  // the accumulated SoundStreamBlock bytes, decode small frame-aligned chunks
  // sequentially, and schedule them with AudioBufferSourceNodes locked to the
  // timeline (with the same playback-rate compensation as the MSE path).
  const WEB_CHUNK_FRAMES = 4;
  // MP3 Layer III frames can reference main-data from previous frames (bit
  // reservoir). Decoding a 4-frame chunk in isolation makes the decoder drop
  // or garble the first frames, which sounds like chopped audio. Keep this
  // many preceding frames as pre-roll and trim them off after decoding.
  const WEB_PREROLL_FRAMES = 8;
  // Audio runs slightly behind the timeline so every decoded chunk is ready
  // before its scheduled start (data for a chunk arrives only as the timeline
  // reaches it; 0.4 s leaves headroom for rAF/timer jitter and decoding).
  const WEB_LATENCY = 0.4;

  function mp3FrameLength(b, off) {
    if (off + 4 > b.length) return 0;
    if (b[off] !== 0xFF || (b[off + 1] & 0xE0) !== 0xE0) return -1;
    const ver = (b[off + 1] >> 3) & 3;      // 3 = MPEG1, 2 = MPEG2, 0 = MPEG2.5
    const layer = (b[off + 1] >> 1) & 3;    // 1 = Layer III
    if (ver === 1 || layer !== 1) return -1;
    const brIdx = (b[off + 2] >> 4) & 0xF;
    const srIdx = (b[off + 2] >> 2) & 3;
    const pad = (b[off + 2] >> 1) & 1;
    const bitrates = ver === 3
      ? [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0]
      : [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0];
    const srates = ver === 3 ? [44100, 48000, 32000]
      : (ver === 2 ? [22050, 24000, 16000] : [11025, 12000, 8000]);
    const br = bitrates[brIdx], sr = srates[srIdx];
    if (!br || !sr) return -1;
    const samples = ver === 3 ? 1152 : 576;
    const len = Math.floor((samples / 8) * br * 1000 / sr) + pad;
    return len > 0 && len < 8192 ? len : -1;
  }

  function mp3FrameInfo(b, off) {
    const ver = (b[off + 1] >> 3) & 3;
    const srIdx = (b[off + 2] >> 2) & 3;
    const srates = ver === 3 ? [44100, 48000, 32000]
      : (ver === 2 ? [22050, 24000, 16000] : [11025, 12000, 8000]);
    return { samples: ver === 3 ? 1152 : 576, rate: srates[srIdx] || 0 };
  }

  function webStopSources() {
    const web = stream.web;
    if (!web) return;
    for (const src of [...web.sources]) {
      try { src.onended = null; src.stop(); } catch (e) { /* ignore */ }
    }
    web.sources.clear();
    for (const c of web.chunks) { c.source = null; c.scheduled = false; c.ended = false; }
  }

  function webPumpDecode() {
    const web = stream.web;
    if (!web || web.decoding || !web.ctx || !web.decodeQueue.length) return;
    const entry = web.decodeQueue.shift();
    web.decoding = true;
    let settled = false;
    const fail = () => {
      if (settled || stream.web !== web) return;
      settled = true;
      web.decoding = false;
      webPumpDecode();
    };
    const ok = (buffer) => {
      if (settled || stream.web !== web) return;
      settled = true;
      web.decoding = false;
      if (!buffer || buffer.length <= 0) { webPumpDecode(); return; }
      let out = buffer;
      if (entry.pre > 0 && entry.rate > 0 && entry.samples > 0) {
        const skip = Math.round(entry.pre * entry.samples * buffer.sampleRate / entry.rate);
        if (skip > 0 && skip < buffer.length) {
          const len = buffer.length - skip;
          const nb = web.ctx.createBuffer(buffer.numberOfChannels, len, buffer.sampleRate);
          for (let c = 0; c < buffer.numberOfChannels; c++) {
            nb.getChannelData(c).set(buffer.getChannelData(c).subarray(skip));
          }
          out = nb;
        }
      }
      const offset = web.decodedEnd;
      web.decodedEnd += out.duration;
      web.chunks.push({ offset, dur: out.duration, buffer: out, source: null, scheduled: false, ended: false });
      if (web.playing && web.ctx && web.ctx.state === 'running') webScheduleChunks();
      webPumpDecode();
    };
    try {
      const pr = web.ctx.decodeAudioData(entry.bytes.buffer, ok, fail);
      if (pr && pr.catch) pr.catch(fail);
    } catch (e) { fail(); }
  }

  function webFlushChunk() {
    const web = stream.web;
    if (!web || !web.frameAcc.length) return;
    const frames = web.frameAcc;
    web.frameAcc = [];
    const preFrames = Math.min(web.history.length, WEB_PREROLL_FRAMES);
    const parts = web.history.slice(web.history.length - preFrames).concat(frames);
    let total = 0;
    for (const f of parts) total += f.length;
    const out = new Uint8Array(total);
    let o = 0;
    for (const f of parts) { out.set(f, o); o += f.length; }
    web.decodeQueue.push({
      bytes: out,
      pre: preFrames,
      samples: web.mp3Samples,
      rate: web.mp3Rate,
    });
    // Keep the most recent frames so the next chunk has decoder pre-roll.
    web.history = web.history.concat(frames);
    if (web.history.length > WEB_PREROLL_FRAMES) {
      web.history = web.history.slice(web.history.length - WEB_PREROLL_FRAMES);
    }
    webPumpDecode();
  }

  function webAppend(bytes) {
    const web = stream.web;
    if (!web) return;
    let data;
    if (web.left.length) {
      data = new Uint8Array(web.left.length + bytes.length);
      data.set(web.left);
      data.set(bytes, web.left.length);
    } else {
      data = bytes;
    }
    let pos = 0;
    while (pos < data.length) {
      if (data.length - pos < 4) break;
      const fl = mp3FrameLength(data, pos);
      if (fl <= 0) { pos++; continue; }
      if (data.length - pos < fl) break;
      const info = mp3FrameInfo(data, pos);
      if (info.rate > 0) { web.mp3Samples = info.samples; web.mp3Rate = info.rate; }
      web.frameAcc.push(data.slice(pos, pos + fl));
      pos += fl;
      if (web.frameAcc.length >= WEB_CHUNK_FRAMES) webFlushChunk();
    }
    web.left = data.slice(pos);
    web.lastBytesMs = Date.now();
  }

  function streamBuildWeb() {
    streamTeardown();
    const ctx = unlockAudio();
    if (!ctx) return false;
    stream.web = {
      ctx,
      left: new Uint8Array(0),
      frameAcc: [],
      history: [],
      mp3Samples: 576,
      mp3Rate: 11025,
      decodeQueue: [],
      decoding: false,
      chunks: [],
      decodedEnd: 0,
      sources: new Set(),
      anchorPos: 0,
      anchorCtx: 0,
      rateAdj: 1,
      playing: false,
      fpsSamples: [],
      fpsCur: -1,
      lastBytesMs: Date.now(),
    };
    stream.fallback = true;
    stream.epoch = ex.rf_stream_epoch();
    stream.start = ex.rf_stream_start();
    stream.builtAt = Date.now();
    return true;
  }

  function webScheduleChunks() {
    const web = stream.web;
    if (!web || !web.ctx) return;
    const ctx = web.ctx;
    const now = ctx.currentTime;
    const posNow = web.anchorPos + (now - web.anchorCtx) * web.rateAdj;
    for (const c of web.chunks) {
      if (c.scheduled) continue;
      const cEnd = c.offset + c.dur;
      if (cEnd <= posNow + 0.01) { c.scheduled = true; c.ended = true; continue; }
      let when = web.anchorCtx + (c.offset - web.anchorPos) / web.rateAdj;
      let offsetInto = 0;
      if (when < now + 0.01) {
        offsetInto = Math.max(0, Math.min(c.dur - 0.005, (now + 0.015 - when) * web.rateAdj));
        when = now + 0.015;
      }
      const src = ctx.createBufferSource();
      src.buffer = c.buffer;
      src.playbackRate.value = web.rateAdj;
      src.connect(ctx.destination);
      c.source = src;
      c.scheduled = true;
      src.onended = () => { c.ended = true; web.sources.delete(src); };
      web.sources.add(src);
      try { src.start(when, offsetInto); } catch (e) { /* ignore */ }
    }
  }

  function streamPollWeb(epoch) {
    if (!stream.fallback || epoch !== stream.epoch || !stream.web) {
      if (!streamBuildWeb()) return;
    }
    const web = stream.web;
    if (!web) return;
    const len = ex.rf_stream_len();
    const ptr = ex.rf_stream_ptr();
    if (ptr && len > stream.appended) {
      const bytes = new Uint8Array(ex.memory.buffer, ptr + stream.appended, len - stream.appended).slice();
      stream.appended = len;
      webAppend(bytes);
    }
    const cur = ex.rf_current_frame();
    const start = ex.rf_stream_start();
    if (start >= 0) stream.start = start;
    const rate = ex.rf_stream_rate();
    const spf = ex.rf_stream_spf();
    const tlPlaying = ex.rf_timeline_playing() !== 0;
    const shouldPlay = playing && tlPlaying && stream.start >= 0 && cur >= stream.start;
    const nowMs = Date.now();
    // Measure the real timeline frame rate from the very start of playback
    // (long before the stream starts at frame 93 in a1.swf), so playbackRate
    // is right from the first audio chunk instead of re-anchoring repeatedly.
    if (playing && tlPlaying) {
      if (web.fpsCur < 0 || cur < web.fpsCur) {
        web.fpsCur = cur;
        web.fpsSamples = [{ c: cur, ms: nowMs }];
      } else if (cur !== web.fpsCur) {
        const prev = web.fpsSamples[web.fpsSamples.length - 1];
        web.fpsCur = cur;
        if (!prev || nowMs - prev.ms > 500) {
          web.fpsSamples = [{ c: cur, ms: nowMs }];
        } else {
          web.fpsSamples.push({ c: cur, ms: nowMs });
          while (web.fpsSamples.length > 2 && nowMs - web.fpsSamples[0].ms > 2000) web.fpsSamples.shift();
          const s0 = web.fpsSamples[0], s1 = web.fpsSamples[web.fpsSamples.length - 1];
          if (s1.c > s0.c && s1.ms - s0.ms >= 1200) {
            const inst = ((s1.c - s0.c) * 1000) / (s1.ms - s0.ms);
            stream.fps = stream.fps ? stream.fps * 0.5 + inst * 0.5 : inst;
          }
        }
      }
    } else {
      web.fpsCur = -1;
      web.fpsSamples = [];
    }
    const ctx = web.ctx;
    if (!ctx) return;
    if (!shouldPlay) {
      if (web.playing || web.sources.size) { webStopSources(); web.playing = false; }
      return;
    }
    if (ctx.state !== 'running') {
      hintAudioBlocked();
      if (web.playing || web.sources.size) { webStopSources(); web.playing = false; }
      return;
    }
    let fps = stream.fps;
    if (!(fps > 1) && ex.rf_fps) {
      const nominal = ex.rf_fps();
      if (nominal > 1) fps = nominal;
    }
    const rateAdj = (rate > 0 && spf > 0 && fps > 1)
      ? Math.min(2, Math.max(0.5, (spf / rate) * fps)) : 1;
    const target = (rate > 0 && spf > 0)
      ? (cur - stream.start) * spf / rate - WEB_LATENCY : -WEB_LATENCY;
    const expected = web.anchorPos + (ctx.currentTime - web.anchorCtx) * web.rateAdj;
    if (!web.playing || Math.abs(expected - target) > 0.35 || Math.abs(rateAdj - web.rateAdj) > 0.12) {
      webStopSources();
      web.anchorPos = target;
      web.anchorCtx = ctx.currentTime + 0.04;
      web.rateAdj = rateAdj;
      web.playing = true;
    }
    webScheduleChunks();
  }

  function streamBuild() {
    if (!streamMseSupported()) return streamBuildWeb();
    streamTeardown();
    const ms = new MediaSource();
    const audio = new Audio();
    audio.preload = 'auto';
    audio.addEventListener('error', () => { stream.epoch = -1; });
    stream.ms = ms; // set before sourceopen can fire; the handler's staleness
                    // guard compares against it (teardown nulls it again).
    stream.url = URL.createObjectURL(ms);
    audio.src = stream.url;
    ms.addEventListener('sourceopen', () => {
      if (stream.ms !== ms) return;
      try {
        const sb = ms.addSourceBuffer('audio/mpeg');
        sb.addEventListener('updateend', streamOnUpdateEnd);
        stream.sb = sb;
      } catch (e) {
        stream.epoch = -1; // retry on a later poll
        return;
      }
      streamPump();
    }, { once: true });
    stream.audio = audio;
    stream.epoch = ex.rf_stream_epoch();
    stream.start = ex.rf_stream_start();
    stream.builtAt = Date.now();
    return true;
  }

  function streamPoll() {
    if (!loaded || !ex) return;
    if (!ex.rf_stream_active()) {
      if (stream.audio || stream.web || stream.epoch >= 0) streamTeardown();
      return;
    }
    const epoch = ex.rf_stream_epoch();
    if (!streamMseSupported() || stream.fallback) {
      streamPollWeb(epoch);
      return;
    }
    // Self-heal: if sourceopen never completed, rebuild after 2s.
    if (!stream.audio || epoch !== stream.epoch || (!stream.sb && Date.now() - stream.builtAt > 2000)) {
      if (!streamBuild()) return;
    }
    const len = ex.rf_stream_len();
    const ptr = ex.rf_stream_ptr();
    if (ptr && len > stream.appended) {
      // Bytes grow one whole SoundStreamBlock at a time, so a slice never
      // splits an MP3 frame. Copy the new tail out before memory can move.
      const bytes = new Uint8Array(ex.memory.buffer, ptr + stream.appended, len - stream.appended).slice();
      stream.appended = len;
      if (bytes.byteLength > 0) {
        stream.queue.push(bytes);
        streamPump();
      }
    }
    const cur = ex.rf_current_frame();
    const start = ex.rf_stream_start();
    if (start >= 0) stream.start = start;
    const rate = ex.rf_stream_rate();
    const spf = ex.rf_stream_spf();
    const audio = stream.audio;
    if (!audio) return;
    const tlPlaying = ex.rf_timeline_playing() !== 0;
    const shouldPlay = playing && tlPlaying && stream.start >= 0 && cur >= stream.start;
    if (shouldPlay) {
      if (audio.paused && !stream.blocked) {
        let pr = null;
        try { pr = audio.play(); } catch (e) { /* ignore */ }
        if (pr && pr.catch) pr.catch((e) => {
          if (e && e.name === 'NotAllowedError') {
            stream.blocked = true;
            if (!stream.hintShown) {
              stream.hintShown = true;
              showToast('Browser blocked autoplay audio: click anywhere on the stage to enable sound');
            }
          }
        });
      }
      // Timeline pace compensation: the player advances frames at
      // 1000/(fps*1.1) ms each, i.e. ~10% faster than nominal, so a
      // free-running element would drift behind the playhead. Measure the
      // actual timeline rate and match the element's playbackRate to it.
      const nowMs = Date.now();
      if (stream.lastCur >= 0) {
        const dFrames = cur - stream.lastCur;
        const dMs = nowMs - stream.lastPollMs;
        if (dFrames > 0 && dFrames <= 10 && dMs > 0) {
          const instFps = (dFrames * 1000) / dMs;
          stream.fps = stream.fps ? stream.fps * 0.7 + instFps * 0.3 : instFps;
        }
      }
      stream.lastCur = cur;
      stream.lastPollMs = nowMs;
      if (rate > 0 && spf > 0 && stream.fps > 1) {
        const targetRate = Math.min(2, Math.max(0.5, (spf / rate) * stream.fps));
        if (Math.abs(audio.playbackRate - targetRate) > 0.02) {
          try { audio.playbackRate = targetRate; } catch (e) { /* ignore */ }
        }
      }
      if (rate > 0 && spf > 0) {
        let target = (cur - stream.start) * spf / rate;
        if (stream.sb && stream.sb.buffered.length) {
          const end = stream.sb.buffered.end(stream.sb.buffered.length - 1);
          if (target > end) target = Math.max(0, end - 0.05);
        }
        if (Math.abs(audio.currentTime - target) > 0.3) {
          try { audio.currentTime = target; } catch (e) { /* ignore */ }
        }
      }
    } else if (!audio.paused) {
      // UI pause, before the stream start, movie stop or seek-back: the
      // element is timeline-driven, so it must not keep running.
      audio.pause();
    }
    if (!shouldPlay) { stream.lastCur = -1; }
    // Timeline stopped at/after the stream with no new data for ~1s: finalize
    // the source buffer so the element ends cleanly instead of stalling.
    if (!tlPlaying && stream.start >= 0 && cur >= stream.start && len === stream.lastLen) {
      stream.stale++;
      if (stream.stale >= 10 && !stream.ended && !stream.updating && stream.queue.length === 0 &&
          stream.sb && stream.ms && stream.ms.readyState === 'open') {
        stream.ended = true;
        try { stream.ms.endOfStream(); } catch (e) { /* ignore */ }
      }
    } else {
      stream.stale = 0;
    }
    stream.lastLen = len;
  }

  // Called from real user gestures (pointerdown / keydown). Browsers block
  // autoplay of the MediaSource <audio> element until the page has been
  // interacted with; resume it right in the gesture handler instead of
  // spamming play() every poll (which only yields NotAllowedError).
  function resumeStreamAudio() {
    if (stream.web && stream.web.ctx) {
      const ctx = stream.web.ctx;
      if (ctx.state !== 'running') {
        try { ctx.resume().then(() => { if (stream.web && stream.web.ctx === ctx) streamPoll(); }).catch(() => {}); } catch (e) { /* ignore */ }
      }
      streamPoll();
      return;
    }
    const audio = stream.audio;
    if (!audio || !loaded || !ex) return;
    stream.blocked = false;
    const tlPlaying = ex.rf_timeline_playing() !== 0;
    const shouldPlay = playing && tlPlaying && stream.start >= 0 &&
      ex.rf_current_frame() >= stream.start;
    if (shouldPlay && audio.paused) {
      let pr = null;
      try { pr = audio.play(); } catch (e) { /* ignore */ }
      if (pr && pr.catch) pr.catch((e) => {
        if (e && e.name === 'NotAllowedError') stream.blocked = true;
      });
    }
  }

  function userGesture() {
    unlockAudio();
    resumeStreamAudio();
  }

  setInterval(streamPoll, 100);
  // The Web Audio fallback needs tighter polling than MSE (it schedules
  // 2-frame MP3 chunks right as they arrive); MSE path keeps its 100 ms cadence.
  setInterval(() => { if (stream.fallback) streamPoll(); }, 25);

  // ---------- EditText (focus + keyboard + IME + clipboard) ----------
  const ime = document.createElement('textarea');
  ime.id = 'imeInput';
  ime.setAttribute('autocapitalize', 'off');
  ime.setAttribute('autocomplete', 'off');
  ime.setAttribute('autocorrect', 'off');
  ime.spellcheck = false;
  ime.setAttribute('aria-hidden', 'true');
  ime.style.cssText = 'position:fixed;left:0;top:0;width:1px;height:1px;opacity:0;border:0;padding:0;margin:0;resize:none;overflow:hidden;pointer-events:none;z-index:-1;font-size:16px;line-height:16px;color:transparent;caret-color:transparent;';
  document.body.appendChild(ime);

  let composing = false;
  let editKeyDown = false;
  let imeAnchorX = 0, imeAnchorY = 0;

  function editFocused() {
    return !!(loaded && ex && ex.rf_edit_focused() !== 0);
  }

  function syncEditFocus() {
    if (!ex || !loaded) {
      if (document.activeElement === ime) ime.blur();
      return;
    }
    const f = ex.rf_edit_focused() !== 0;
    if (f) {
      if (document.activeElement !== ime) {
        ime.value = '';
        ime.style.left = Math.max(0, Math.min(window.innerWidth - 2, imeAnchorX)) + 'px';
        ime.style.top = Math.max(0, Math.min(window.innerHeight - 2, imeAnchorY)) + 'px';
        try { ime.focus({ preventScroll: true }); } catch (e) { try { ime.focus(); } catch (e2) { /* ignore */ } }
      }
      scheduleDefaultChineseFont(0);
      canvas.style.cursor = 'text';
    } else {
      if (document.activeElement === ime) ime.blur();
      canvas.style.cursor = '';
    }
  }

  function afterEdit() {
    present();
    syncEditFocus();
    updateInfo();
  }

  // Release WASM EditText focus when an HTML control (sample/scale <select>,
  // toolbar button, etc.) takes focus. Without this, syncEditFocus() in the
  // animation loop would immediately refocus the hidden IME textarea and the
  // native dropdown could not open/stay open.
  function blurEditText() {
    if (!loaded || !ex || !ex.rf_edit_blur) return false;
    if (ex.rf_edit_blur() === 0) return false;
    canvas.style.cursor = '';
    present();
    updateInfo();
    return true;
  }

  function insertText(s) {
    if (!loaded || !ex || !s) return;
    const bytes = new TextEncoder().encode(s);
    const ptr = ex.rf_alloc(bytes.length);
    if (!ptr) return;
    mem().set(bytes, ptr);
    ex.rf_edit_insert(ptr, bytes.length);
    ex.rf_free(ptr, bytes.length);
    afterEdit();
  }

  function editKey(code, ctrl, shift) {
    if (!loaded || !ex) return;
    ex.rf_edit_key(code, ctrl ? 1 : 0, shift ? 1 : 0);
    afterEdit();
  }

  let enterHintMs = 0;
  // Enter in an EditText: explain single-line / read-only fields instead of
  // silently doing nothing (e.g. c_Text2 is single-line in the SWF itself).
  function editEnterKey(shift) {
    if (!loaded || !ex || !editFocused()) return;
    const multi = ex.rf_edit_multiline ? ex.rf_edit_multiline() !== 0 : true;
    const readOnly = ex.rf_edit_readonly ? ex.rf_edit_readonly() !== 0 : false;
    if (readOnly) {
      if (Date.now() - enterHintMs > 1500) {
        enterHintMs = Date.now();
        showToast('This text field is read-only in the SWF, so typing and newlines are disabled; use the _edit_multiline sample for multi-line editing');
      }
      return;
    }
    if (!multi) {
      if (Date.now() - enterHintMs > 1500) {
        enterHintMs = Date.now();
        showToast('This text field is single-line in the SWF (Multiline=0), so Enter will not insert a newline; use the _edit_multiline sample for multi-line editing');
      }
      return;
    }
    editKeyDown = true;
    editKey(10, false, shift);
  }

  function editClipboardText(cut) {
    if (!ex) return '';
    const ptr = cut ? ex.rf_edit_cut() : ex.rf_edit_copy();
    const len = ex.rf_edit_clip_len() | 0;
    if (!ptr || len <= 0) return '';
    return new TextDecoder().decode(mem().slice(ptr, ptr + len));
  }

  ime.addEventListener('compositionstart', () => { composing = true; });
  ime.addEventListener('compositionend', (ev) => {
    composing = false;
    // Some browsers deliver the committed text in the textarea value rather
    // than ev.data; read both so nothing is lost.
    const text = ev.data || ime.value || '';
    ime.value = '';
    if (text) insertText(text);
  });
  ime.addEventListener('beforeinput', (ev) => {
    if (composing || ev.isComposing) return;
    if (ev.inputType === 'insertLineBreak' || ev.inputType === 'insertParagraph') {
      // Enter/newline fallback for virtual keyboards and IME-committed Enter.
      ev.preventDefault();
      editEnterKey(ev.shiftKey);
      return;
    }
    if (ev.inputType === 'insertText' && ev.data) {
      ev.preventDefault();
      insertText(ev.data);
    }
  });
  ime.addEventListener('input', (ev) => {
    if (composing || ev.isComposing) return;
    const text = ime.value;
    ime.value = '';
    if (text) insertText(text);
  });
  ime.addEventListener('blur', () => {
    composing = false;
    blurEditText();
  });

  window.addEventListener('copy', (ev) => {
    if (!editFocused()) return;
    const txt = editClipboardText(false);
    if (ev.clipboardData) { ev.preventDefault(); ev.clipboardData.setData('text/plain', txt); }
    afterEdit();
  });
  window.addEventListener('cut', (ev) => {
    if (!editFocused()) return;
    const txt = editClipboardText(true);
    if (ev.clipboardData) { ev.preventDefault(); ev.clipboardData.setData('text/plain', txt); }
    afterEdit();
  });
  window.addEventListener('paste', (ev) => {
    if (editFocused()) {
      const txt = (ev.clipboardData && ev.clipboardData.getData('text/plain')) || '';
      ev.preventDefault();
      if (txt) insertText(txt);
      return;
    }
    if (loaded && ex && ex.rf_text_input) {
      const txt = (ev.clipboardData && ev.clipboardData.getData('text/plain')) || '';
      if (txt && textInputWasm(txt)) {
        ev.preventDefault();
        present();
        pollLogs();
      }
    }
  });

  const EDIT_KEYS = {
    ArrowLeft: 0, ArrowRight: 1, ArrowUp: 2, ArrowDown: 3,
    Home: 4, End: 5, PageUp: 6, PageDown: 7,
    Backspace: 8, Delete: 9, Enter: 10, NumpadEnter: 10, Insert: 11,
  };

  // ---------- AVM2 keyboard / text input bridge ----------
  // DOM `code` -> Flash keyCode (Keyboard.* constants / Ruffle key codes).
  const FLASH_KEY_CODES = {
    Backspace: 8, Tab: 9, Enter: 13, NumpadEnter: 13, ShiftLeft: 16, ShiftRight: 16,
    ControlLeft: 17, ControlRight: 17, AltLeft: 18, AltRight: 18, Pause: 19,
    CapsLock: 20, Escape: 27, Space: 32, PageUp: 33, PageDown: 34, End: 35, Home: 36,
    ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Insert: 45, Delete: 46,
    Digit0: 48, Digit1: 49, Digit2: 50, Digit3: 51, Digit4: 52, Digit5: 53, Digit6: 54,
    Digit7: 55, Digit8: 56, Digit9: 57, KeyA: 65, KeyB: 66, KeyC: 67, KeyD: 68, KeyE: 69,
    KeyF: 70, KeyG: 71, KeyH: 72, KeyI: 73, KeyJ: 74, KeyK: 75, KeyL: 76, KeyM: 77,
    KeyN: 78, KeyO: 79, KeyP: 80, KeyQ: 81, KeyR: 82, KeyS: 83, KeyT: 84, KeyU: 85,
    KeyV: 86, KeyW: 87, KeyX: 88, KeyY: 89, KeyZ: 90, MetaLeft: 91, MetaRight: 92,
    Numpad0: 96, Numpad1: 97, Numpad2: 98, Numpad3: 99, Numpad4: 100, Numpad5: 101,
    Numpad6: 102, Numpad7: 103, Numpad8: 104, Numpad9: 105, NumpadMultiply: 106,
    NumpadAdd: 107, NumpadSubtract: 109, NumpadDecimal: 110, NumpadDivide: 111,
    F1: 112, F2: 113, F3: 114, F4: 115, F6: 117, F7: 118, F8: 119, F9: 120,
    F10: 121, NumLock: 144, ScrollLock: 145, Semicolon: 186,
    Equal: 187, Comma: 188, Minus: 189, Period: 190, Slash: 191, Backquote: 192,
    BracketLeft: 219, Backslash: 220, BracketRight: 221, Quote: 222,
  };

  function flashKeyInfo(ev) {
    const code = ev.code || '';
    let keyCode = FLASH_KEY_CODES[code];
    if (keyCode === undefined && ev.keyCode) keyCode = ev.keyCode;
    if (!keyCode) return null;
    let location = 0;
    if (code.startsWith('Numpad') || code === 'NumLock') location = 3;
    else if (/Left$/.test(code) && /^(Shift|Control|Alt|Meta)Left$/.test(code)) location = 1;
    else if (/Right$/.test(code) && /^(Shift|Control|Alt|Meta)Right$/.test(code)) location = 2;
    else if (ev.location === 1 || ev.location === 2) location = ev.location;
    let charCode = 0;
    if (ev.key && ev.key.length === 1) charCode = ev.key.charCodeAt(0);
    else if (ev.key === 'Enter') charCode = 13;
    return { keyCode, charCode, location };
  }

  function textControlWasm(code) {
    if (!ex || !ex.rf_text_control) return false;
    const bytes = new TextEncoder().encode(code);
    const ptr = ex.rf_alloc(bytes.length);
    if (!ptr) return false;
    mem().set(bytes, ptr);
    const handled = ex.rf_text_control(ptr, bytes.length) !== 0;
    ex.rf_free(ptr, bytes.length);
    return handled;
  }

  function textInputWasm(text) {
    if (!ex || !ex.rf_text_input || !text) return false;
    const bytes = new TextEncoder().encode(text);
    const ptr = ex.rf_alloc(bytes.length);
    if (!ptr) return false;
    mem().set(bytes, ptr);
    const handled = ex.rf_text_input(ptr, bytes.length) !== 0;
    ex.rf_free(ptr, bytes.length);
    return handled;
  }

  function avm2TextControlFor(ev) {
    const mod = ev.ctrlKey || ev.metaKey;
    if (mod) {
      const k = (ev.key || '').toLowerCase();
      if (k === 'a') return 'SelectAll';
      return '';
    }
    if (ev.altKey) return '';
    switch (ev.code) {
      case 'ArrowLeft': return ev.shiftKey ? 'SelectLeft' : 'MoveLeft';
      case 'ArrowRight': return ev.shiftKey ? 'SelectRight' : 'MoveRight';
      case 'Home': return ev.shiftKey ? 'SelectLeftDocument' : 'MoveLeftDocument';
      case 'End': return ev.shiftKey ? 'SelectRightDocument' : 'MoveRightDocument';
      case 'Backspace': return 'Backspace';
      case 'Delete': return 'Delete';
      case 'Enter': case 'NumpadEnter': return 'Enter';
      default: return '';
    }
  }

  function forwardKeyDownToAvm2(ev) {
    if (!loaded || !ex || !ex.rf_key_down) return false;
    const info = flashKeyInfo(ev);
    if (!info) return false;
    let handled = ex.rf_key_down(info.keyCode, info.charCode, info.location) !== 0;
    if (!ev.ctrlKey && !ev.metaKey && !ev.altKey) {
      const control = avm2TextControlFor(ev);
      if (control) {
        if (textControlWasm(control)) handled = true;
      }
    }
    if (ev.key && ev.key.length === 1 && !ev.ctrlKey && !ev.metaKey && !ev.altKey) {
      if (textInputWasm(ev.key)) handled = true;
    }
    if (handled) {
      present();
      pollLogs();
    }
    return handled;
  }

  // ---------- Loading SWFs ----------
  function loadBytes(bytes, name) {
    if (!ex) { showToast('WASM not loaded', true); return; }
    const ptr = ex.rf_alloc(bytes.length);
    if (!ptr) { showToast('Memory allocation failed', true); return; }
    mem().set(bytes, ptr);
    const aa = $('aaCheck').checked ? 1 : 0;
    const mode = Number($('scaleSelect').value);
    clearSoundCache();
    // Stop any streaming audio from the previous movie (MSE element or Web
    // Audio fallback sources/chunks). A new movie starts its own stream epoch
    // at the same value, so leaving the old pipeline in place would let the
    // previous movie's scheduled audio keep playing.
    streamTeardown();
    stream.blocked = false;
    stream.hintShown = false;
    audioHintShown = false;
    if (gpuEnabled && gl) gpuResetTextures();
    editKeyDown = false;
    avm2Loaded = false;
    // Reset canvas to a sensible initial size before loading.
    fitCanvas();
    const t0 = performance.now();
    const rc = ex.rf_load(ptr, bytes.length, canvas.width, canvas.height, aa, mode);
    const dt = performance.now() - t0;
    ex.rf_free(ptr, bytes.length);
    if (rc !== 0) {
      const msg = wasmError() || `error code ${rc}`;
      showToast(`Load failed: ${msg}`, true);
      return;
    }
    avm2Loaded = !!(ex.rf_has_avm2 && ex.rf_has_avm2());
    loaded = true;
    loadedName = name;
    playing = true;
    ex.rf_set_playing(1);
    frameCount = Math.max(1, ex.rf_frame_count());
    movieW = ex.rf_movie_width();
    movieH = ex.rf_movie_height();
    logTotal = 0;
    $('logCount').textContent = '0';
    $('logOutput').textContent = '';
    emaRenderMs = 0;
    $('fileInfo').textContent = `${name} · ${avm2Loaded ? 'AVM2' : 'AVM1'}`;
    $('emptyHint').style.display = 'none';
    setControlsEnabled(true);
    fitCanvas();
    updatePerf(dt);
    updateInfo();
    blitDirty();
    drainSounds();
    pollLogs();
    syncEditFocus();
    triedFontSources.clear();
    autoLoadRequestedFonts();
    maybeScheduleDefaultFont(bytes);
  }

  async function loadUrl(url, name) {
    try {
      const res = await fetch(url, { cache: 'no-store' });
      if (!res.ok) throw new Error('HTTP ' + res.status);
      const buf = await res.arrayBuffer();
      loadBytes(new Uint8Array(buf), name);
    } catch (e) {
      const emb = window.RUSTFLASH_EMBED && window.RUSTFLASH_EMBED.samples && window.RUSTFLASH_EMBED.samples[name];
      if (emb) { loadBytes(b64ToBytes(emb), name); return; }
      showToast(`Failed to load ${name}: ${e.message}`, true);
    }
  }

  function loadFile(file) {
    if (!file) return;
    if (!/\.swf$/i.test(file.name)) { showToast('Please select a .swf file', true); return; }
    const reader = new FileReader();
    reader.onload = () => loadBytes(new Uint8Array(reader.result), file.name);
    reader.onerror = () => showToast('Failed to read file', true);
    reader.readAsArrayBuffer(file);
  }

  // ---------- Controls ----------
  function setPlaying(v) {
    if (!loaded || !ex) return;
    playing = !!v;
    ex.rf_set_playing(playing ? 1 : 0);
    updateInfo();
  }

  function doStep() {
    if (!loaded) return;
    const t0 = performance.now();
    ex.rf_step();
    updatePerf(performance.now() - t0);
    blitDirty();
    updateInfo();
    pollLogs();
    drainSounds();
  }

  function doRestart() {
    if (!loaded) return;
    const t0 = performance.now();
    ex.rf_restart();
    updatePerf(performance.now() - t0);
    playing = true;
    ex.rf_set_playing(1);
    blitDirty();
    updateInfo();
    pollLogs();
    drainSounds();
    syncEditFocus();
  }

  function doSeek(delta) {
    if (!loaded) return;
    const cur = ex.rf_current_frame();
    const target = Math.max(0, Math.min(frameCount - 1, cur + delta));
    const t0 = performance.now();
    ex.rf_seek(target);
    updatePerf(performance.now() - t0);
    ex.rf_set_playing(playing ? 1 : 0);
    blitDirty();
    updateInfo();
    pollLogs();
    drainSounds();
    syncEditFocus();
  }

  function applyQuality() {
    if (!loaded || !ex) return;
    ex.rf_set_quality($('aaCheck').checked ? 1 : 0);
    blitDirty();
    updateInfo();
    pollLogs();
  }

  function applyScaleMode() {
    if (!loaded || !ex) return;
    ex.rf_set_scale_mode(Number($('scaleSelect').value));
    blitDirty();
    updateInfo();
  }

  // ---------- Mouse input ----------
  // AVM2 hit testing works in stage pixels while the canvas is a scaled view.
  // Apply the inverse of the renderer's showAll/noBorder/exactFit/noScale
  // placement for AVM2 movies; AVM1 keeps view-pixel coordinates.
  function viewToStage(x, y) {
    if (!avm2Loaded) return [x, y];
    const sw = movieW / 20, sh = movieH / 20;
    if (!(sw > 0 && sh > 0)) return [x, y];
    const vw = canvas.width, vh = canvas.height;
    const sx = vw / sw, sy = vh / sh;
    const mode = Number($('scaleSelect').value) || 0;
    let ax, ay;
    if (mode === 1) { ax = ay = Math.max(sx, sy); }
    else if (mode === 2) { ax = sx; ay = sy; }
    else if (mode === 3) { ax = ay = 1; }
    else { ax = ay = Math.min(sx, sy); }
    const ox = vw * 0.5 - sw * 0.5 * ax;
    const oy = vh * 0.5 - sh * 0.5 * ay;
    return [(x - ox) / ax, (y - oy) / ay];
  }
  function mapMouse(ev) {
    const r = canvas.getBoundingClientRect();
    const x = Math.floor((ev.clientX - r.left) / r.width * canvas.width);
    const y = Math.floor((ev.clientY - r.top) / r.height * canvas.height);
    if (avm2Loaded) {
      const p = viewToStage(x, y);
      return [Math.round(p[0]), Math.round(p[1])];
    }
    return [Math.max(0, Math.min(canvas.width - 1, x)), Math.max(0, Math.min(canvas.height - 1, y))];
  }
  // Floating-point variant used by the AVM2 bridge (sub-pixel precision).
  function mapMouseF(ev) {
    const r = canvas.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return [0, 0];
    const x = (ev.clientX - r.left) / r.width * canvas.width;
    const y = (ev.clientY - r.top) / r.height * canvas.height;
    if (avm2Loaded) return viewToStage(x, y);
    return [Math.max(0, Math.min(canvas.width, x)), Math.max(0, Math.min(canvas.height, y))];
  }
  let mouseButtons = 0;
  // Flash button numbering: 0 left, 1 middle, 2 right.
  const flashButton = (b) => (b === 1 ? 1 : b === 2 ? 2 : 0);
  let clickStamp = { time: 0, x: 0, y: 0, button: -1, parity: 0 };
  let downClickIndex = 0;

  function mouseMoveWasm(ev, pressed) {
    if (ex.rf_mouse_move_precise) {
      const [x, y] = mapMouseF(ev);
      return ex.rf_mouse_move_precise(x, y, pressed) !== 0;
    }
    const [x, y] = mapMouse(ev);
    return ex.rf_mouse_move(x, y, pressed) !== 0;
  }

  function mouseButtonWasm(ev, down) {
    const [fx, fy] = mapMouseF(ev);
    const button = flashButton(ev.button);
    if (ex.rf_mouse_button_ex) {
      const clickIndex = down ? downClickIndex : downClickIndex;
      return ex.rf_mouse_button_ex(fx, fy, down ? 1 : 0, button, clickIndex) !== 0;
    }
    if (button !== 0) return false;
    const [x, y] = mapMouse(ev);
    return ex.rf_mouse_button(x, y, down ? 1 : 0) !== 0;
  }

  function attachCanvasEvents(c) {
  c.addEventListener('mousemove', (ev) => {
    if (!loaded) return;
    if (mouseMoveWasm(ev, mouseButtons ? 1 : 0)) present();
  });
  c.addEventListener('mousedown', (ev) => {
    if (!loaded) return;
    ev.preventDefault();
    userGesture();
    imeAnchorX = ev.clientX + 4;
    imeAnchorY = ev.clientY + 4;
    mouseButtons = ev.buttons || 1;
    // Double-click detection (odd click index = double click, as in Ruffle).
    const now = performance.now();
    const button = flashButton(ev.button);
    const near = Math.abs(ev.clientX - clickStamp.x) <= 4 && Math.abs(ev.clientY - clickStamp.y) <= 4;
    if (clickStamp.button === button && now - clickStamp.time <= 400 && near) {
      clickStamp.parity ^= 1;
    } else {
      clickStamp.parity = 0;
    }
    clickStamp = { time: now, x: ev.clientX, y: ev.clientY, button, parity: clickStamp.parity };
    downClickIndex = clickStamp.parity;
    if (mouseButtonWasm(ev, true)) present();
    else { syncEditFocus(); }
    pollLogs();
  });
  window.addEventListener('mouseup', (ev) => {
    if (!loaded) return;
    mouseButtons = 0;
    const r = canvas.getBoundingClientRect();
    if (ev.clientX < r.left || ev.clientX > r.right || ev.clientY < r.top || ev.clientY > r.bottom) return;
    if (mouseButtonWasm(ev, false)) present();
    pollLogs();
  });
  c.addEventListener('mouseleave', () => {
    if (!loaded) return;
    if (ex.rf_mouse_move_precise) {
      if (ex.rf_mouse_move_precise(-1, -1, 0) !== 0) present();
    } else if (ex.rf_mouse_move(-1, -1, 0)) present();
  });
  c.addEventListener('contextmenu', (ev) => {
    // Flash movies receive right clicks; keep the browser menu out of the way.
    if (loaded) ev.preventDefault();
  });
  c.addEventListener('wheel', (ev) => {
    if (!loaded) return;
    mouseMoveWasm(ev, mouseButtons ? 1 : 0);
    if (ex.rf_mouse_wheel) {
      // Browser: positive deltaY scrolls down; Flash: positive delta scrolls up.
      const unit = ev.deltaMode === 1 ? 1 : ev.deltaMode === 2 ? 10 : 40;
      const lines = -ev.deltaY / unit;
      if (lines !== 0 && ex.rf_mouse_wheel(lines, 0)) {
        ev.preventDefault();
        present();
        pollLogs();
      }
    }
  }, { passive: false });
  }
  attachCanvasEvents(canvas);
  window.addEventListener('blur', () => {
    mouseButtons = 0;
    if (ex && ex.rf_focus_lost) ex.rf_focus_lost();
  });
  window.addEventListener('focus', () => {
    if (ex && loaded && ex.rf_focus_gained) ex.rf_focus_gained();
  });

  // ---------- Drag & drop ----------
  let dragDepth = 0;
  const dropOverlay = $('dropOverlay');
  window.addEventListener('dragenter', (ev) => { ev.preventDefault(); dragDepth++; dropOverlay.classList.add('show'); });
  window.addEventListener('dragover', (ev) => { ev.preventDefault(); });
  window.addEventListener('dragleave', () => { dragDepth = Math.max(0, dragDepth - 1); if (!dragDepth) dropOverlay.classList.remove('show'); });
  window.addEventListener('drop', (ev) => {
    ev.preventDefault();
    dragDepth = 0;
    dropOverlay.classList.remove('show');
    const f = ev.dataTransfer && ev.dataTransfer.files && ev.dataTransfer.files[0];
    if (f) loadFile(f);
  });

  // ---------- Keyboard ----------
  window.addEventListener('pointerdown', (ev) => {
    if (!editFocused()) return;
    const t = ev.target;
    if (t === canvas || t === ime) return;
    // Clicking HTML chrome (selects/buttons/labels) exits EditText focus
    // before the control's default action, so dropdowns open normally.
    if (blurEditText()) {
      composing = false;
      if (document.activeElement === ime) ime.blur();
    }
  }, true);
  window.addEventListener('pointerdown', userGesture, true);
  window.addEventListener('keydown', (ev) => {
    userGesture();
    const t = ev.target;
    const isOtherForm = t && t !== ime && /^(INPUT|SELECT|TEXTAREA)$/.test(t.tagName);
    if (isOtherForm) return;
    const focused = editFocused();
    if (focused || t === ime) {
      if (ev.isComposing || composing) return;
      const mod = ev.ctrlKey || ev.metaKey;
      if (mod) {
        const k = (ev.key || '').toLowerCase();
        if (k === 'a') { ev.preventDefault(); editKey(12, true, ev.shiftKey); }
        // Ctrl+C/X/V are handled by the copy/cut/paste events (synchronous clipboard).
        return;
      }
      if (ev.altKey) return;
      let code = EDIT_KEYS[ev.code];
      if (code === undefined && ev.key === 'Enter') code = 10;
      if (code !== undefined) {
        ev.preventDefault();
        if (code === 10) { editEnterKey(ev.shiftKey); return; }
        editKeyDown = true;
        editKey(code, false, ev.shiftKey);
        return;
      }
      if (t !== ime && ev.key && ev.key.length === 1) {
        ev.preventDefault();
        insertText(ev.key);
      }
      return;
    }
    if (!ev.ctrlKey && !ev.metaKey && !ev.altKey && forwardKeyDownToAvm2(ev)) {
      ev.preventDefault();
      return;
    }
    if (ev.code === 'Space') { ev.preventDefault(); if (loaded) setPlaying(!playing); }
    else if (ev.code === 'ArrowRight') { ev.preventDefault(); doStep(); }
    else if (ev.code === 'KeyR') { doRestart(); }
  });
  window.addEventListener('keyup', (ev) => {
    editKeyDown = false;
    if (loaded && ex && ex.rf_key_up && document.activeElement !== ime) {
      const info = flashKeyInfo(ev);
      if (info) ex.rf_key_up(info.keyCode, info.charCode, info.location);
    }
  });

  // ---------- Animation loop ----------
  function loop(now) {
    if (ex && loaded) {
      const t0 = performance.now();
      const changed = ex.rf_tick(now) !== 0;
      const dt = performance.now() - t0;
      if (changed) {
        if ((ex.rf_dirty_count() | 0) > 0) blitDirty();
        updatePerf(dt);
        updateInfo();
        pollLogs();
        autoLoadRequestedFonts();
      }
      drainSounds();
      syncEditFocus();
    }
    requestAnimationFrame(loop);
  }

  // ---------- Wiring ----------
  const sel = $('sampleSelect');
  for (const [file, label] of SAMPLES) {
    const o = document.createElement('option');
    o.value = file; o.textContent = label;
    sel.appendChild(o);
  }
  sel.addEventListener('change', () => { if (sel.value) loadUrl('samples/' + sel.value, sel.value); });
  $('fontBtn').addEventListener('click', () => $('fontInput').click());
  $('fontInput').addEventListener('change', async (ev) => {
    const files = Array.from(ev.target.files || []);
    ev.target.value = '';
    for (const f of files) await registerFontFile(f);
  });
  $('openBtn').addEventListener('click', () => $('fileInput').click());
  $('fileInput').addEventListener('change', (ev) => {
    const f = ev.target.files && ev.target.files[0];
    if (f) { sel.value = ''; loadFile(f); }
    ev.target.value = '';
  });
  $('playBtn').addEventListener('click', () => setPlaying(!playing));
  $('stepBtn').addEventListener('click', doStep);
  $('restartBtn').addEventListener('click', doRestart);
  $('seekBack').addEventListener('click', () => doSeek(-1));
  $('seekFwd').addEventListener('click', () => doSeek(1));
  $('aaCheck').addEventListener('change', applyQuality);
  $('scaleSelect').addEventListener('change', applyScaleMode);
  $('logToggle').addEventListener('click', () => {
    logOpen = !logOpen;
    $('logPanel').hidden = !logOpen;
    if (logOpen) { $('logOutput').scrollTop = $('logOutput').scrollHeight; fitCanvas(); present(); }
  });
  $('logClear').addEventListener('click', () => { $('logOutput').textContent = ''; });

  let resizeTimer = 0;
  window.addEventListener('resize', () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => { fitCanvas(); present(); }, 80);
  });
  if (window.ResizeObserver) new ResizeObserver(() => { fitCanvas(); present(); }).observe(stageWrap);

  // Initial canvas aspect close to the 4:3 movies, then load wasm.
  canvas.width = 512; canvas.height = 384;
  fitCanvas();
  const query = new URLSearchParams(location.search);
  if (query.has('aa') && query.get('aa') === '0') $('aaCheck').checked = false;
  if (query.has('scale')) $('scaleSelect').value = String(Number(query.get('scale')) || 0);
  initWasm().then(() => {
    fitCanvas();
    requestAnimationFrame(loop);
    // Load the Chinese default font once so device-font EditText fields
    // (c_Text/c_Text2) can render CJK input through glyph fallback.
    const sm = query.get('sample') || 'c_speedy.swf';
    const embedded = window.RUSTFLASH_EMBED && window.RUSTFLASH_EMBED.samples;
    if (sm && (SAMPLES.some(([f]) => f === sm) || (embedded && embedded[sm]))) {
      if (SAMPLES.some(([f]) => f === sm)) $('sampleSelect').value = sm;
      loadUrl('samples/' + sm, sm);
    }
  });
})();
