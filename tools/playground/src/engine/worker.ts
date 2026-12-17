// The render Worker: owns one WebAssembly instance with one `Renderer` (one
// long-lived engine session: the fonts and icon packs are passed in once, and
// its caches make each keystroke's render faster) and renders one request at
// a time, off the page's thread. After a crash it posts `crashed` and stops
// answering; the page replaces the Worker (and registers the packs again).
import init, { Renderer, detect, looks, themes, version } from 'zonks-wasm/zonks_wasm.js';
import wasmUrl from 'zonks-wasm/zonks_wasm_bg.wasm?url';
import { FONTS, fontBytes } from '../fonts';
import type { Detected, ErrorDetail, Fonts, FromWorker, RenderWarning, ToWorker, Version } from './protocol';

/** Passes the package's fonts (the default Noto set, and with `fallback` the
 * Noto fallbacks after it) to a module built without them. */
async function loadFonts(renderer: Renderer, v: Version, fallback: boolean): Promise<Fonts> {
  if (v.bundledFonts) return { source: 'bundled' };
  const t0 = performance.now();
  const chosen = FONTS.filter((font) => fallback || !font.fallback);
  const files = await Promise.all(chosen.map(async ({ file }) => new Uint8Array(await fontBytes(file))));
  renderer.setFonts(files);
  const bytes = files.reduce((n, f) => n + f.byteLength, 0);
  return { source: 'files', files: files.length, bytes, ms: performance.now() - t0, fallback };
}

const post = (message: FromWorker) => self.postMessage(message);

// The engine's panic hook writes to console.error; keep the last line for
// the crash report.
let lastConsoleError = '';
const consoleError = console.error.bind(console);
console.error = (...args: unknown[]) => {
  lastConsoleError = args.map(String).join(' ');
  consoleError(...args);
};

/** The engine session (fonts and icon packs included), once started. */
let renderer: Renderer | null = null;
let crashed = false;

const isEngineError = (e: unknown): e is Error & { detail: ErrorDetail } =>
  e instanceof Error && e.name === 'zonksError';

function crash(reqId: number, e: unknown) {
  crashed = true;
  post({ type: 'crashed', reqId, message: lastConsoleError || String(e) });
}

async function start(fallbackFonts: boolean) {
  try {
    const t0 = performance.now();
    const response = await fetch(wasmUrl);
    if (!response.ok) throw new Error(`${wasmUrl}: HTTP ${response.status}`);
    const bytes = await response.arrayBuffer();
    const t1 = performance.now();
    await init({ module_or_path: await WebAssembly.compile(bytes) });
    const t2 = performance.now();
    const v = version() as Version;
    const created = new Renderer();
    const fonts = await loadFonts(created, v, fallbackFonts);
    renderer = created;
    post({
      type: 'ready',
      version: v,
      themes: themes(),
      looks: looks(),
      wasmBytes: bytes.byteLength,
      fetchMs: t1 - t0,
      compileMs: t2 - t1,
      fonts,
    });
  } catch (e) {
    post({ type: 'initError', message: String(e) });
  }
}

self.onmessage = (event: MessageEvent<ToWorker>) => {
  if (crashed) return;
  const message = event.data;
  if (message.type !== 'init' && !renderer) {
    // The page sends nothing else before `ready`.
    crash(message.reqId, new Error(`${message.type} before the engine was ready`));
    return;
  }
  switch (message.type) {
    case 'init':
      void start(message.fallbackFonts);
      return;
    case 'render': {
      const { reqId, source } = message;
      lastConsoleError = '';
      let detected: Detected | null = null;
      const t0 = performance.now();
      try {
        detected = detect(source) as Detected | null;
        const svg = renderer!.render(source, JSON.stringify(message.options));
        const warnings = renderer!.lastRenderWarnings() as RenderWarning[];
        post({ type: 'rendered', reqId, ms: performance.now() - t0, detected, svg, warnings });
      } catch (e) {
        if (isEngineError(e)) {
          post({ type: 'failed', reqId, ms: performance.now() - t0, detected, error: e.detail });
        } else {
          crash(reqId, e);
        }
      }
      return;
    }
    case 'iconPack': {
      const { reqId, name, iconify } = message;
      lastConsoleError = '';
      try {
        const icons = renderer!.registerIconifyPack(name, iconify);
        post({ type: 'iconPackAdded', reqId, name, icons });
      } catch (e) {
        if (isEngineError(e)) post({ type: 'iconPackFailed', reqId, name, error: e.detail });
        else crash(reqId, e);
      }
      return;
    }
    case 'removeIconPack':
      renderer!.removeIconPack(message.name);
      post({ type: 'iconPackRemoved', reqId: message.reqId, name: message.name });
      return;
  }
};

