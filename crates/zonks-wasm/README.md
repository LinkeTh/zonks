# zonks-wasm

zonks as WebAssembly for JavaScript hosts (browsers, Workers, Node). The
module is the library itself: no browser measurement, no fallback renderer;
inputs it does not support fail with the library's explicit errors.

```sh
cargo xtask wasm build [--no-opt] [--bundled-fonts|--noto]   # -> target/wasm-pkg (wasm-bindgen --target web, wasm-opt -Os)
```

`build` needs the `wasm32-unknown-unknown` target, the `wasm-bindgen` command
at the version `Cargo.lock` pins (`cargo install wasm-bindgen-cli --locked
--version =0.2.130`) and binaryen's `wasm-opt` (or `--no-opt`). The `wasm` profile builds at `opt-level = "s"`: `"z"` is about 14 %
smaller but about 43 % slower, and an editor renders on every pause in
typing.

## npm package

`target/wasm-pkg` is the npm package `@zonks/wasm` (version, license,
repository and homepage from the workspace's `Cargo.toml`): ESM only, one
`wasm-bindgen --target web` build, no fonts bundled; `fonts/` (see Fonts)
ships with it. `package.json` `exports` give Node the Node entry
(`node.js`, kept in `crates/zonks-wasm/npm/`) and everything else the web
glue (`zonks_wasm.js`); `@zonks/wasm/zonks_wasm_bg.wasm` and
`@zonks/wasm/fonts/*` are exported for hosts that load them themselves.

In Node, the glue's own `init()` fetches the module by a `file:` URL, which
Node's `fetch` refuses; the Node entry's default export reads the module and
the fonts from the package instead:

```js
import init, { createInstance, render, Renderer } from '@zonks/wasm';

const { fonts } = await init(); // the Liberation set; init({ fallbackFonts: true }) adds the Noto fallbacks
render('flowchart LR\n A --> B'); // the free render, with those fonts
const renderer = new Renderer();
renderer.setFonts(fonts);

// A panic traps the instance for good (the glue initialises once per module):
const { api } = await createInstance(); // a new instance, its own memory and fonts
```

`init` is an explicit call rather than a top-level await on import, so an
import costs nothing, the host chooses the fonts, and recovery has the same
shape: `createInstance` loads a fresh copy of the glue (a distinct module
URL) and returns its API (`api`) with the fonts it set (`fonts`). The
module is compiled once and shared by every instance. Node's module cache
keeps every instance, its memory and its fonts until the process exits
(about 11 MiB each, 16 MiB with `fallbackFonts`), so recover sparingly and restart the process after
repeated panics.

TypeScript picks the types by the same conditions: `moduleResolution`
`node16`/`nodenext` types the Node entry; under `bundler` (Bun, Vite SSR,
tsx) add `"customConditions": ["node"]` to `compilerOptions` for server
code, or the import is typed as the web glue.

In a browser or a bundler, use the web glue as in API below: its default
`init()` fetches `zonks_wasm_bg.wasm` beside itself; a bundler that does not
copy it takes `@zonks/wasm/zonks_wasm_bg.wasm` through its URL import (Vite's
`?url`, as `tools/playground` does) for `init({ module_or_path })`, and the
fonts the same way from `@zonks/wasm/fonts/`.

The installed-tarball smoke test packs the package, installs it into a new
directory and renders in Node (`import '@zonks/wasm'`) and in headless
Chromium (the web entry, served over local HTTP), and recovers from a real
trap through `createInstance()`; it uses the playground's Playwright and
TypeScript and installs nothing else. The Pages workflow runs it after the
package build:

```sh
cargo xtask wasm build
(cd tools/playground && bun install --frozen-lockfile)
node crates/zonks-wasm/npm/smoke.mjs [<new directory>]
```

## Fonts

By default the module bundles no fonts. The build reports the module size and
writes the fonts beside it, `target/wasm-pkg/fonts/`, to ship with the module:
the Liberation set (12 files, 3.9 MiB), then the Noto fallbacks (math,
symbols, emoji, a CJK subset: 6 files, 5.2 MiB) in the order the library's
`noto` feature uses (`zonks::fonts::NOTO_FILES`); `fonts.json` lists
them in that order, each `{file, family, weight, style, fallback}`
(`fallback` marks the Noto files); the
licenses (`LICENSE`: SIL OFL 1.1; Liberation Serif Regular's `COPYRIGHT` and
`GPL-2`; `OFL-*.txt` for Noto). The host fetches the files it wants (the
Liberation set, optionally the fallbacks after it) and passes them in once,
in that order:

```ts
const files: { file: string; fallback: boolean }[] = await (await fetch(`${base}/fonts/fonts.json`)).json();
const get = async (n: string) => {
  const response = await fetch(`${base}/fonts/${n}`);
  if (!response.ok) throw new Error(`font ${n}: HTTP ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
};
setFonts(await Promise.all(files.filter((f) => withNoto || !f.fallback).map(({ file }) => get(file))));
```

`renderer.setFonts(files)` (or the free `setFonts` for the free `render`)
replaces the fonts for every later render (returns the number of faces;
invalid data throws a `ConfigurationError` and keeps the previous set). The
number of files, each element's type (`Uint8Array`) and their total size
are checked on the JavaScript side before any byte is copied into the module (at most 128 files of 256 MiB together, `zonks::fonts::MAX_FONT_FILES`
and `MAX_FONT_BYTES`), so oversized or mistyped input throws the same
`ConfigurationError` instead of exhausting the module's memory. Lengths are
read once, as JavaScript numbers, and the bytes are copied from snapshots (`new Uint8Array(file)`), so a buffer detached or resized meanwhile, or a
throwing getter or a revoked proxy, is a `ConfigurationError` too and the
renderer stays usable (a host that patches the `Uint8Array` or `Array`
globals is out of reach). Any fonts work, e.g. the web font a page also
displays with (set `fontFamily` to it); the Liberation set gives the
library's own measurements. Until fonts are set, text fails explicitly ("no
supplied font matches font-family …"); diagrams without text render. The
page draws SVG text with its own fonts: `tools/playground` registers the
Liberation files through `FontFace` under the CSS names the engine resolves
to them (Arial, Helvetica, Times, Courier and the theme fonts that fall
through to Arial), so text displays as measured without `embedFonts`; other
hosts need the same step. Characters only a Noto fallback covers draw with
the browser's own fallback unless the fonts are embedded.
`--bundled-fonts` compiles the Liberation set in instead (11.8 MiB, 5.4 MB
gzipped; `version().bundledFonts`), `--noto` the Noto fallbacks too.

## API

```ts
import init, { Renderer, detect, version } from './zonks_wasm.js';
await init(); // or init({ module_or_path }) / initSync({ module })
const renderer = new Renderer();
renderer.setFonts(fontFiles); // Uint8Array[], see Fonts
renderer.registerIconifyPack('fa7-solid', iconifyJsonText); // once, not per render

const svg = renderer.render(source, JSON.stringify({ id: 'd1', config: { theme: 'dark' } }));
```

- `new Renderer()`: one long-lived engine session, for an editor or any
  host that renders more than once. It keeps its fonts, icon packs and
  caches (shaped text, stylesheets, theme variables) between renders, so
  its warm renders are faster than fresh ones (which also take any icon
  packs in their options each time); every render equals a fresh
  session's with the same fonts, packs and options, whatever was rendered
  before. Methods:
    - `render(source, options)`: as the free `render` below, except that
      `iconPacks` throws (register packs once instead).
    - `setFonts(files)`: see Fonts; empties the caches, keeps the packs.
    - `registerIconifyPack(name, iconifyJsonText)`: registers an Iconify set
      without the resolved pack crossing to JavaScript;
      `registerIconPack(JSON.stringify(pack))` registers a resolved pack (`iconPackFromIconify`'s). Both replace a pack of that name and return
      its number of icons; an invalid pack throws and changes nothing (the
      library's limits: 64 packs, 4,096 icons and 4 MiB per pack, 16 MiB in
      all, 256 KiB per icon body). `removeIconPack(name)` (whether there was one), `clearIconPacks()`.
    - `setCacheBudget(bytes)` (a whole number, 0 keeps nothing, 16 MiB by
      default; empties the caches; anything else throws), `clearCaches()`,
      `cacheBytes()` (the estimate the budget counts).
    - `lastRenderWork()`: the work units the last render spent (see
      `workBudget`).
    - `lastRenderWarnings()`: the last render's warnings, an array of
      `{kind, message, location}` (`kind` a stable code such as
      `invalid-setting`; `location` `{line, column}` as errors carry it, or
      `null`); a render with a fallback still returns its SVG.
    - `free()` releases it. One renderer belongs to one thread (a Worker).
- `render(source, options)`: SVG from a fresh session with the instance's
  fonts (the free `setFonts`). `options` is a JSON string (or empty) with
  `id` (default `mermaid`), `config` (Mermaid site configuration, an object),
  `background` (CSS colour), `width` (layout width for gantt and C4),
  `nowUnixMs` (integer; `Date.now()` when absent), `embedFonts`,
  `iconPacks` (resolved packs) and `workBudget` (the render's work units, a
  whole number up to 2^53, `null` for unlimited; when absent the library's
  default, 2^25 units per 50,000 characters of `maxTextSize`: a render beyond
  it throws a `LimitError` instead of running on). Unknown keys fail.
- Failures throw an `Error` named `zonksError`; its `detail` carries the
  library's `RenderError` fields: `category` (`Error`, `UnknownDiagramError`,
  `PreprocessError`, `ConfigurationError`, `UnsupportedFeature`,
  `NativeRenderError`, `LimitError`), `message`, `display`, `location` (`{line, column}`,
  1-based, columns in characters), `node`, `edge`, `subgraph`, `config`,
  `stage`, `diagram`, `configured`. The instance and its renderers stay
  usable.
- `detect(source)`: `{keyword, family}` or `null`.
- `setFonts(files)`: the free `render`'s fonts, see Fonts.
- `version()`: `{zonks, mermaidSyntax, bundledFonts, noto}`.
- `themes()`: the built-in theme names `config.theme` accepts (`zonks`, `zonks-dark`, …, then Mermaid's).
- `looks()`: the look names `config.look` accepts, `default` first; any other value draws `default`.
- `iconPackFromIconify(name, iconifyJsonText)`: a resolved pack for
  `iconPacks` (or `Renderer.registerIconPack`, stringified).

Arguments are checked before anything is copied into the module, and a bad
one throws a `ConfigurationError` with the instance usable: text (sources,
options, packs, Iconify sets, names) must be a primitive string; other than a
source to render (below), at most 64 MiB of UTF-8 (`zonks_wasm::api::MAX_TEXT_BYTES`). Lengths are checked
in UTF-16 units first: text of more units than its limit is never copied in;
text within it is copied (at most three bytes per unit) and its UTF-8 length
checked then. A source to render over the library's 1 MiB limit (`zonks::engine::MAX_SOURCE_BYTES`) fails as the library fails it (a
`PreprocessError`, after the options and the render id): one of more than
1 Mi units is not copied (a stand-in fails in its place), a shorter one is
copied and refused by the library; `detect` takes sources up to the 64 MiB
text limit; `setCacheBudget` takes a number; font files must be genuine
`Uint8Array`s (a proxy or a forged prototype is refused). Options may be
omitted. No host object is converted; the only host code that can run is
what the module reads with caught reads: a font array's length and elements (proxy traps, getters) and a caught exception's `message`. `free()` called
from inside one of a `Renderer`'s own calls (a host getter) throws
wasm-bindgen's "attempted to take ownership of Rust value while it was
borrowed" yet releases the renderer when that call returns; later calls
throw "null pointer passed to rust", as for any freed object.

A panic (a bug) traps the instance: its message goes to `console.error`,
every `Renderer` of the instance is lost with it, and the host creates a new
instance and renderer and passes its fonts and packs in again (`tools/playground` replaces its Worker). Runaway input is not a panic: the
work budget (`workBudget`) stops it with a `LimitError` and the instance
stays usable. Nesting is walked without recursion, or bounded where a
parser recurses (math labels, railroad groups: a `LimitError` too), so deep
input fits within the module's 1 MiB stack.
