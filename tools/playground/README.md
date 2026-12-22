# Playground

A browser editor for Mermaid on the WebAssembly build (`crates/zonks-wasm`):
the Mermaider desktop editor's frontend (CodeMirror with Mermaid highlighting,
search and diagnostics; a zoom/pan preview; palettes; split panes; samples),
ported to run on the engine in a Web Worker instead of its Tauri backend.
React, Vite, TypeScript, Web Awesome and lucide icons; run with bun.

[Zonks Desktop](../desktop/README.md) builds this editor with a native Rust worker and native file dialogs.

```sh
cargo xtask wasm build   # the package in target/wasm-pkg (also `bun run wasm`)
cd tools/playground
bun install
bun run dev              # http://localhost:5173
bun run build            # static site in dist/ (tsc + vite build)
bun run test             # client unit tests (bun test) + Playwright smoke tests (Chromium, own dev server)
bun run test:dist        # the smoke tests against the production build (vite build + preview)
```

Rebuild the package after library changes, then reload the page.

- Rendering: the Worker (`src/engine/worker.ts`) owns one instance with one
  `Renderer` (one engine session: the fonts and icon packs are passed in once
  and its caches make each keystroke's render faster; renders equal fresh
  ones); the client (`src/engine/client.ts`) gives each render its own
  promise, keeps one in flight, replaces a waiting preview with a newer one
  (exports wait in order, never replaced), sends icon pack adds and removes
  one at a time, acknowledged, before any render, and replaces a crashed
  Worker (its packs replayed the same way; the input that crashed is not
  rendered again until it, or a pack, changes).
- Fresh sessions use the Zonks palette at night. The palette picker and
  day/night toggle restore the saved appearance. With Automatic selected in
  Rendering settings, diagrams follow the light or dark version of Zonks,
  Yeti, Nord, Dracula, Tokyo Night, Catppuccin, Hornet, or Phosphor. Each native theme paints
  its own SVG canvas. Choose a theme in Rendering settings to pin it across
  appearance changes, or set a theme in the source for an individual diagram.
  Explicit themes and background overrides apply to exports too. PNG export paints the diagram over the preview surface at 2×,
  within 8192 px per side and 16 Mpx.
- Fonts: the module bundles none; the Worker passes the package's default Noto
  files in (`Renderer.setFonts`), with the Noto fallbacks after them unless Settings →
  Fallback fonts is off (it saves 3.7 MiB; characters only they cover then warn `missing-glyph`;
  switching restarts the Worker). The page registers the default files under the CSS
  names the engine resolves to them (`src/fonts.ts`: Arial, Helvetica, Arimo,
  Liberation Sans, Trebuchet MS, Verdana → Noto Sans; Times → Noto Serif; Courier → Noto Sans Mono), so
  the preview draws text as measured. Exports embed the fonts.
- Editor: line wrapping is on by default; the wrap button in the Source
  header or Alt+Z (where the layout
  still reads Alt+Z as z; not on macOS's Option+Z) switches it (kept in the session; undo history stays).
- Completion (`src/completion.ts`, `@codemirror/autocomplete`): diagram
  headers (`src/diagram-types.ts`; a unit test checks them against the
  engine's `detect`), the family's keywords, directions, shape names in
  `@{ shape: … }` and the ids already in the diagram; in an embedded
  `mermaid id {` block, those of the block's own diagram; not in strings, comments or
  frontmatter or labels (ids only up to 256 KiB of source); Ctrl+Space
  anywhere. Tab accepts, Enter always starts a new line (most lines end in
  an id the list would otherwise replace).
- Format (`src/format.ts`, button or Shift+Alt+F): re-indents by block
  structure (`subgraph`/`alt`/… `end`, `{ }`), trims trailing spaces and
  blank runs; frontmatter, directives, multi-line strings and
  indentation-structured families (mindmap, kanban, …) keep their layout. It
  applies only whitespace changes, as one undo step, and only when the old
  and the new source render the same SVG; otherwise the status says why.
- Mermaider's parts (`src/app-controller.ts`, `editor.ts`, `preview.ts`,
  `theme.ts`, `dropdown.ts`, `components/`, `samples/`) keep their structure;
  `src/host.ts` stands in for the Tauri commands (`src/host.desktop.ts`):
  the session in localStorage (each field checked), files through the
  file input and downloads, PNG export through a canvas; `src/backend.ts`
  holds the render client, settings and the Font Awesome packs.
- Settings (gear button): the theme writes into the configuration JSON,
  and so does "Lift Mermaid's size limits" (`maxTextSize` 100,000,000 and
  `maxEdges` 1,000,000; Mermaid takes them from the
  site configuration only, not from front matter; the engine's own limit of
  1 MiB of source stays);
  Font Awesome Free icons (a missing icon is shown as written with a warning,
  which names this setting when it is off; on by default: `@iconify-json/fa7-solid`,
  `fa7-regular` and `fa7-brands`, CC BY 4.0, registered as the engine looks
  `fa:`/`fas:`, `far:` and `fab:` up; registered with the Worker's
  `Renderer` once, so they cost nothing per render);
  plus background (automatic by default, see above), layout width, a pinned
  clock, fonts embedded in the preview, Iconify packs (registered under their
  `prefix`).

The locally bundled DM Sans UI face and Spectral italic wordmark come from
Fontsource 5.3.0 under the SIL Open Font License 1.1. Their notices ship in
`dist/fonts/`. The dragon icon comes from `tools/assets/zonks_icon.png`.

Licenses: Web Awesome (MIT), lucide (ISC) and Font Awesome Free's icons in
`licenses/`; CodeMirror, React and Vite are MIT. The Font Awesome Free icons
(Fonticons, Inc., by Dave Gandy; https://fontawesome.com) are CC BY 4.0
(https://creativecommons.org/licenses/by/4.0/), used as the Iconify packs
publish them (converted to Iconify JSON by the Iconify project), not
modified further; the production build contains them, and the
footer credits them ("Icons: Font Awesome Free by Fonticons, Inc., CC BY
4.0"). `bun run build` writes `licenses/` to `dist/licenses/` and, to
`dist/fonts/`, the diagram font licenses (Noto: its
`OFL-*.txt`), derived from the font assets in the bundles
(`vite.config.ts`); a font without a known license fails the build. The
playground is a development tool; none of it is distributed with the
library.
