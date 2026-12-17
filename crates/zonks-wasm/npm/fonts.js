// The font loader of @zonks/wasm (`cargo xtask wasm build` copies it into
// the package): reads `fonts/fonts.json` and the files it lists, in the
// order `setFonts` takes them. The web entry reads with `fetch`, the Node
// entry reads `file:` URLs from disk.

// Not a literal in `new URL(…, import.meta.url)`: bundlers rewrite that
// pattern into an asset, and a directory is none.
const FONTS = './fonts/';

/** A `loadFonts` that reads URLs with `readUrl` (a Response or bytes) and
 * resolves a `from` text to a URL with `resolve`. */
export function fontLoader(readUrl, resolve = relativeToLocation) {
  return async function loadFonts({ fallback = true, from } = {}) {
    const read = typeof from === 'function' ? from : urlReader(readUrl, resolve, from);
    const manifest = JSON.parse(new TextDecoder().decode(await bytes(await read('fonts.json'), 'fonts.json')));
    if (!Array.isArray(manifest)) throw new TypeError('fonts.json: expected an array');
    return Promise.all(
      manifest
        .filter((font) => fallback || !font.fallback)
        .map(async ({ file }) => bytes(await read(file), file)),
    );
  };
}

function relativeToLocation(text) {
  const location = globalThis.location?.href;
  if (location === undefined && !URL.canParse(text)) {
    throw new TypeError(`loadFonts: \`from\` ${JSON.stringify(text)} is relative and there is no \`location\`; pass an absolute URL or a reader`);
  }
  return new URL(text, location);
}

function urlReader(readUrl, resolve, from) {
  const base = from === undefined ? new URL(FONTS, import.meta.url) : resolve(String(from));
  // Always a directory (`fonts` and `fonts/` alike); a query stays on every file.
  if (!base.pathname.endsWith('/')) base.pathname += '/';
  return (file) => {
    const url = new URL(file, base);
    url.search = base.search;
    return readUrl(url);
  };
}

async function bytes(value, file) {
  if (value instanceof Uint8Array) return value;
  // Also an ArrayBuffer of another realm (an iframe, `vm`).
  if (value instanceof ArrayBuffer || Object.prototype.toString.call(value) === '[object ArrayBuffer]') {
    return new Uint8Array(value);
  }
  if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
  if (value && typeof value.arrayBuffer === 'function') {
    if (value.ok === false) throw new Error(`font ${file}: HTTP ${value.status}`);
    return new Uint8Array(await value.arrayBuffer());
  }
  throw new TypeError(`font ${file}: expected a Response, an ArrayBuffer or a Uint8Array`);
}

/** The package's fonts (`fonts/`) as `setFonts` takes them: the default set,
 * then the Noto fallbacks unless `fallback` is false. */
export const loadFonts = fontLoader((url) => fetch(url));
