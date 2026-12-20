# Third-party notices

## Bundled fonts

The playground and desktop UI use DM Sans and Spectral italic from the Fontsource 5.3.0 Latin distributions under the SIL Open Font License 1.1. Their notices ship in `fonts/DM-Sans-OFL.txt` and `fonts/Spectral-OFL.txt` in each frontend build.

The default set, the Noto faces in `crates/zonks/assets/fonts/core` (Noto Sans, Noto Serif and Noto Sans Mono: Copyright 2022 The Noto Project Authors), is modified (static instances, hinting, control characters and the Devanagari blocks removed) under the SIL Open Font License 1.1; each family's license is the `OFL-*.txt` file next to the faces.

With the cargo feature `fallback-fonts` (on by default; formerly `noto`), the binary also contains the Noto faces in `crates/zonks/assets/fonts/noto` (Noto Sans Arabic, Noto Sans Devanagari (Noto Sans' Devanagari, renamed), Noto Sans Math, Noto Emoji, Noto Sans Symbols and Symbols 2, Noto Sans Hebrew, Noto Sans Coptic: Copyright 2013 Google LLC / 2022 The Noto Project Authors; Noto Sans CJK SC: © 2014-2021 Adobe, with Reserved Font Name 'Source'), modified (static instances, hinting and control characters removed, the Noto Sans, Arabic and CJK faces subset, the Devanagari subset of Noto Sans renamed Noto Sans Devanagari) under the SIL Open Font License 1.1; each family's license is the `OFL-*.txt` file next to the faces. Both sets are built by the development-only `tools/noto-fonts/build.py` with fontTools (MIT, not distributed).

The fonts in `crates/zonks/fixtures/fonts` are test fixtures, neither published with the crate nor compiled into any build; their license notices are next to them.

With `embed_fonts` (on by default; `--no-embed-fonts` turns it off), the SVG carries the used faces as `data:` URLs, each subset to the characters it draws (a face that cannot be subset whole): an SVG embedding the bundled fonts redistributes them, modified, under the OFL, which allows it. The subsets keep the fonts' names (none of them uses a Reserved Font Name; Noto Sans CJK reserves 'Source') and their copyright, license description and license URL records; the OFL text itself is the `OFL-*.txt` file beside each face. Subsetting uses skera (Google's fontations, MIT OR Apache-2.0, recorded in Cargo.lock). For fonts an application supplies, zonks refuses faces whose OS/2 `fsType` forbids embedding ("restricted license embedding"); the licenses themselves are the caller's responsibility.

The WebAssembly module `crates/zonks-wasm` builds (`target/wasm-pkg`) contains the same assets (and, with `--bundled-fonts`, the fonts), so the notices of this file apply to it as well; the font files written beside it (`fonts/`) carry their licenses (`OFL-*.txt`, one per Noto family); its binding crates (`wasm-bindgen`, `js-sys`, MIT/Apache-2.0) are recorded in Cargo.lock. The browser playground and Zonks Desktop share a React frontend with CodeMirror, Web Awesome and lucide. Its build contains Font Awesome Free's icons (Fonticons, Inc., by Dave Gandy; CC BY 4.0, https://creativecommons.org/licenses/by/4.0/) as the `@iconify-json/fa7-*` packs publish them (converted to Iconify JSON by the Iconify project), not modified further; the library ships none. The build credits them in the page's footer and ships the license (`tools/playground/licenses/Font-Awesome-Free-LICENSE`, with the CC BY 4.0 text) in `dist/licenses/`, beside the Web Awesome and lucide licenses; every font it emits travels with its license files in `dist/fonts/` (the build fails for a font without one).

## PNG output of the command line

The `zonks` command line (crate `zonks-cli`, cargo feature `png`, on by default) rasterizes the rendered SVG with resvg 0.51.0 and usvg 0.51.0 (Apache-2.0 OR MIT, used under MIT), tiny-skia 0.12.0 and tiny-skia-path 0.12.0 (BSD-3-Clause), harfrust 0.15.0 (MIT), skrifa 0.49.0, read-fonts 0.46.0 and font-types 0.12.7 (MIT OR Apache-2.0), simplecss 0.2.2 and svgtypes 0.16.2 (Apache-2.0 OR MIT) the PNG encoder png 0.18.1 (MIT OR Apache-2.0) with its compression crates, and resvg's decoders for images embedded as `data:` URIs, gif 0.14.2, image-webp 0.2.4 and zune-jpeg 0.5.15 (MIT OR Apache-2.0, zune-jpeg also Zlib, used under MIT); their remaining dependencies are MIT, Apache-2.0, BSD-2-Clause or Unicode-3.0 licensed. Beyond those, it contains Zlib `foldhash` 0.2.0 (through `read-fonts`). The library and WebAssembly build also use font-types 0.12.7 and foldhash 0.2.0 through their own shaping stack (harfrust 0.16.2 and read-fonts 0.47.0). Versions and checksums are recorded in Cargo.lock.

## Zonks Desktop

`tools/desktop` builds Zonks Desktop: the engine (with the Noto fallbacks, so the font notices above apply), the shared frontend and the Tauri 2 stack. The frontend build (`tools/playground/dist-desktop`, embedded in the executable) ships `licenses/React-LICENSE` (React and React DOM, MIT), `licenses/Web-Awesome-LICENSE`, `licenses/Lucide-LICENSE` and `licenses/Font-Awesome-Free-LICENSE` (as above), and `licenses/Frontend.md`, the notices of every JavaScript package the bundle contains. Bundles also install this file and the asset licenses (`licenses/` in the app's resources; `tauri.conf.json`).

Its Rust dependencies and their checksums are recorded in `tools/desktop/Cargo.lock`; Tauri, wry, tao and the platform bindings are MIT/Apache-2.0. Beyond the MIT, Apache-2.0, BSD and Unicode-3.0 licenses, the executable contains code under:

- MPL-2.0: `cssparser` 0.37.0 and 0.38.0, `dtoa-short` 0.3.5, `option-ext` 0.2.0, `selectors` 0.38.0 and 0.41.0 (unmodified; their source is published on crates.io, https://www.mozilla.org/MPL/2.0/; the build also runs the MPL-2.0 procedural macro `cssparser-macros` 0.7.1, which the executable does not contain);
- Zlib: `foldhash` 0.2.0, `slotmap` 1.1.1, `zlib-rs` 0.6.8;
- ISC: `libloading` 0.7.4 (Linux, through `libappindicator-sys`).

The executable uses the system webview (WebKitGTK and GTK on Linux, WebView2 on Windows, WKWebView on macOS), which it links against but does not ship.

## Assets derived from Mermaid 12.2.0 and its libraries

`crates/zonks/assets` holds data derived from the pinned Mermaid 12.2.0 sources (MIT) and the libraries it bundles: static CSS, markers, icons and palettes; each directory keeps the licenses it derives from: `MERMAID-LICENSE`, D3 (`mermaid-xychart/D3-*-LICENSE`, `mermaid-pie/D3-SHAPE-LICENSE` and `D3-PATH-LICENSE`, `mermaid-sankey/D3-SANKEY-LICENSE` (BSD), `mermaid-treemap/D3-HIERARCHY-LICENSE` (ISC)), Rough.js (`mermaid-flow-shapes/ROUGHJS-LICENSE`), venn.js (`mermaid-venn/VENN-JS-LICENSE`), Iconify utils (`mermaid-architecture/ICONIFY-UTILS-LICENSE`) and the formel MathML operator dictionary (`mathml-core/LICENSE`). The graph families' edge markers are zonks' own drawings (`crates/zonks/src/diagrams/graph/paint/marker_shapes.rs`), not derived from Mermaid's. The icon symbols and arrow markers the sequence and C4 renderers insert as static definitions (`crates/zonks/src/diagrams/sequence/svg_draw/defs.rs`, `crates/zonks/src/diagrams/c4/render/defs.rs`) are zonks' own drawings, not derived from Mermaid's.

The diagram renderers port parsing, layout and SVG construction from the corresponding Mermaid renderers; production code reads no reference output. `crates/zonks/src/diagrams/graph/measure/rough.rs` ports the zero-roughness node-shape drawing of Rough.js (MIT, Copyright (c) 2019 Preet Shihn; `rough/ROUGHJS-LICENSE`). The built-in architecture icons (`cloud`, `database`, `disk`, `server`, `internet`, `blank`, `unknown`) are zonks' own drawings. `crates/zonks/src/icons` and the icon names and markup of the diagrams follow Iconify utils (MIT, Copyright (c) 2021-PRESENT Vjacheslav Trushkin; `crates/zonks/src/icons/ICONIFY-UTILS-LICENSE`). `crates/zonks-svg/src/bezier.rs` ports the Bézier extrema, SVG arc conversion and arc lengths of kurbo 0.13.1 (MIT OR Apache-2.0, used under MIT, Copyright (c) 2018 Raph Levien; `bezier/KURBO-LICENSE`). `crates/zonks-katex` (the published fork `zonks-katex`) is katex-rs 0.3.0 (MIT, Copyright (c) 2025 katex-rs; `crates/zonks-katex/LICENSE`, from the upstream repository's `katex-rs-v0.3.0` tag, since the crates.io package omits it), the math labels' TeX parser and MathML builder, vendored with a nesting bound (`crates/zonks-katex/README-VENDORED.md`); it ports KaTeX (MIT, Copyright (c) 2013-2020 Khan Academy and other contributors; `crates/zonks-katex/KATEX-LICENSE`) and its data. Native dependencies (among them `libm` 0.2.16, MIT; `zmij` 1.0.23, MIT; `serde-saphyr` 2.2.0, MIT OR Apache-2.0) and their checksums are recorded in Cargo.lock. Beyond MIT, Apache-2.0, BSD and Unicode-3.0, the engine contains MPL-2.0 `cssparser` 0.38.0 and `dtoa-short` 0.3.5 (through `zonks-html`; unmodified, source on crates.io, https://www.mozilla.org/MPL/2.0/; the build also runs the MPL-2.0 procedural macro `cssparser-macros` 0.7.1) and the Zlib-licensed crates `slotmap` 1.1.1 (through `fontdb`) and `foldhash` 0.2.0 (through `read-fonts`).

## Test data

The unit-test fixtures in `crates/*/fixtures` were recorded from the pinned Mermaid and its libraries (Langium, stylis, DOMPurify, KaTeX, Rough.js). `crates/zonks/fixtures/fonts` holds unchanged Debian bookworm builds of DejaVu Sans and Serif and Noto Sans Math with their package copyright files. None of this is compiled into a product crate. The fixtures are not in the published crates.io packages.


## jison-lex 0.3.4

`crate::parse::jison_lex` and the hand-written parsers on it (such as `diagrams/flowchart/parser`) reproduce jison-lex's scanning rules. jison is distributed under the MIT License:

```text
Copyright (c) 2009-2014 Zachary Carter

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## @braintree/sanitize-url 7.1.2

`crates/zonks-html/src/sanitize.rs` ports `sanitizeUrl`, which Mermaid applies to flowchart links. It is distributed under the MIT License:

```text
MIT License

Copyright (c) 2017 Braintree

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

The same file reproduces DOMPurify 3.4.12's (Apache-2.0 or MPL-2.0) attribute value checks without copying its code.

## stylis 4.3.6

`crates/zonks/src/theme/stylesheet/sheet.rs` writes rules in the minified form of stylis 4.3.6 (its token classes, `src/Tokenizer.js`), the CSS compiler Mermaid namespaces its stylesheets with. stylis is distributed under the MIT License:

```text
MIT License

Copyright (c) 2016-present Sultan Tarimo

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Mermaid themes and stylesheet functions

`crates/zonks/src/theme/themes` ports Mermaid's theme classes (`themes/theme-*.js`) and `crates/zonks/src/theme/stylesheet` its stylesheet (`styles.ts`, every diagram's styles provider and the helpers they use) to Rust; `crates/zonks/src/theme` keeps Mermaid's MIT license (`MERMAID-LICENSE`). `crates/zonks/src/config/keys.rs` holds Mermaid 12.2.0's `configKeys` and `getDiagramConfigKey`'s aliases; `crates/zonks/src/config/defaults.json`, zonks's default configuration, keeps the values of Mermaid 12.2.0's `defaultConfig`; `crates/zonks/src/config` keeps the same license (`MERMAID-LICENSE`).

## khroma 2.1.0

`crates/zonks-css/src/khroma.rs` ports the khroma 2.1.0 color functions Mermaid's themes and stylesheets use. khroma is distributed under the MIT License:

```text
The MIT License (MIT)

Copyright (c) 2019-present Fabio Spampinato, Andrew Maney

Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```
