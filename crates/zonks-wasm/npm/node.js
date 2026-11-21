// The Node entry of @zonks/wasm (`cargo xtask wasm build` copies it into the
// package): the web glue's API, plus an `init` that reads the module and the
// fonts from the package directory, since Node's `fetch` takes no file: URLs.
import { readFile } from 'node:fs/promises';
import initGlue, * as glue from './zonks_wasm.js';

export * from './zonks_wasm.js';

const file = (name) => new URL(name, import.meta.url);
let compiled;
let instances = 0;

async function setUp(api, initApi, { fallbackFonts = false } = {}) {
  compiled ??= readFile(file('./zonks_wasm_bg.wasm')).then((bytes) => WebAssembly.compile(bytes));
  compiled.catch(() => (compiled = undefined));
  await initApi({ module_or_path: await compiled });
  const manifest = JSON.parse(await readFile(file('./fonts/fonts.json'), 'utf8'));
  const fonts = await Promise.all(
    manifest
      .filter((font) => fallbackFonts || !font.fallback)
      .map((font) => readFile(file(`./fonts/${font.file}`))),
  );
  api.setFonts(fonts);
  return { api, fonts };
}

/** Initialises the instance behind this module's exports and sets its fonts. */
export default function init(options) {
  return setUp(glue, initGlue, options);
}

/** A new instance with its own memory, e.g. after a panic trapped the last one.
 * Each instance stays loaded until the process exits (about 11 MiB, 16 MiB with fallbackFonts). */
export async function createInstance(options) {
  // A distinct URL is a distinct glue module, and so a distinct instance.
  const api = await import(file(`./zonks_wasm.js?instance=${++instances}`).href);
  return setUp(api, api.default, options);
}
