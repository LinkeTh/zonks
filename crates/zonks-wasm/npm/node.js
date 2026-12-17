// The Node entry of @zonks/wasm (`cargo xtask wasm build` copies it into the
// package): the web glue's API, plus an `init` that reads the module and the
// fonts from the package directory, since Node's `fetch` takes no file: URLs.
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';
import { fontLoader } from './fonts.js';
import initGlue, * as glue from './zonks_wasm.js';

export * from './zonks_wasm.js';

/** `loadFonts` of the web entry, reading `file:` URLs from disk; a `from`
 * that is no URL is a directory path. */
export const loadFonts = fontLoader(
  (url) => (url.protocol === 'file:' ? readFile(url) : fetch(url)),
  // A scheme of two letters or more: `C:\fonts\` is a Windows path.
  (dir) => (/^[a-z][a-z\d+.-]+:/i.test(dir) ? new URL(dir) : pathToFileURL(dir)),
);

const file = (name) => new URL(name, import.meta.url);
let compiled;
let instances = 0;

async function setUp(api, initApi, { fallbackFonts = true } = {}) {
  compiled ??= readFile(file('./zonks_wasm_bg.wasm')).then((bytes) => WebAssembly.compile(bytes));
  compiled.catch(() => (compiled = undefined));
  await initApi({ module_or_path: await compiled });
  const fonts = await loadFonts({ fallback: fallbackFonts });
  api.setFonts(fonts);
  return { api, fonts };
}

/** Initialises the instance behind this module's exports and sets its fonts. */
export default function init(options) {
  return setUp(glue, initGlue, options);
}

/** A new instance with its own memory, e.g. after a panic trapped the last one.
 * Each instance stays loaded until the process exits (about 16 MiB, 11 MiB with `fallbackFonts: false`). */
export async function createInstance(options) {
  // A distinct URL is a distinct glue module, and so a distinct instance.
  const api = await import(file(`./zonks_wasm.js?instance=${++instances}`).href);
  return setUp(api, api.default, options);
}
