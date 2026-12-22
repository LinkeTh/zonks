<p align="center">
  <img src="https://raw.githubusercontent.com/LinkeTh/zonks/main/tools/assets/zonks_hero.png" alt="zonks: a sleepy dragon drawing a flowchart on a map" width="100%">
</p>

<p align="center">
  <a href="https://linketh.github.io/zonks/"><img src="https://img.shields.io/badge/%E2%96%B6%20Try%20it%20out-in%20your%20browser-E8590C?style=for-the-badge" alt="Try it out in your browser" height="40"></a>
</p>

# <img src="https://raw.githubusercontent.com/LinkeTh/zonks/main/tools/assets/zonks_icon.png" alt="" width="36" height="36" align="center"> zonks

[![crates.io](https://img.shields.io/crates/v/zonks.svg)](https://crates.io/crates/zonks)
[![zonks-cli on crates.io](https://img.shields.io/crates/v/zonks-cli.svg?label=zonks-cli)](https://crates.io/crates/zonks-cli)
[![docs.rs](https://img.shields.io/docsrs/zonks)](https://docs.rs/zonks)
[![npm](https://img.shields.io/npm/v/@zonks/wasm.svg?label=%40zonks%2Fwasm)](https://www.npmjs.com/package/@zonks/wasm)
[![JetBrains Marketplace](https://img.shields.io/jetbrains/plugin/v/36656?label=JetBrains%20Marketplace&logo=jetbrains)](https://plugins.jetbrains.com/plugin/36656-zonks-mermaid)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/LinkeTh/zonks/blob/main/LICENSE)
[![downloads](https://img.shields.io/crates/d/zonks.svg)](https://crates.io/crates/zonks)

**Another Mermaid renderer. Sorry about that.**

zonks renders [Mermaid](https://mermaid.js.org) diagrams to SVG in native Rust: no JavaScript, no browser, no network
access and no host fonts. Syntax follows the pinned Mermaid 13.0.0. One engine serves the library, the
command line `zonks`, a WebAssembly build, the browser playground and the desktop app, and every graph family is laid
out by zonks' own layout engine, [zonks-flow](https://github.com/LinkeTh/zonks/blob/main/crates/zonks-flow/README.md).

[Playground](https://linketh.github.io/zonks/) · [Website](https://derzonk.de) · [Library docs](https://docs.rs/zonks) ·
[Command line](https://github.com/LinkeTh/zonks/blob/main/crates/zonks-cli/README.md) ·
[IDE plugin](https://plugins.jetbrains.com/plugin/36656-zonks-mermaid) ·
[Changelog](https://github.com/LinkeTh/zonks/blob/main/CHANGELOG.md)

> **Alpha (0.4.0).** Expect bugs. Output, the library API and the command line may still change.

## Install

| For | Install |
|---|---|
| The command line `zonks` | `cargo install zonks-cli` |
| Rust programs | `zonks = "0.4.0"` in `Cargo.toml` |
| JavaScript (browsers, Workers, Node) | `npm install @zonks/wasm` |
| RustRover, IntelliJ IDEA and other JetBrains IDEs | [zonks Mermaid](https://plugins.jetbrains.com/plugin/36656-zonks-mermaid) from the Marketplace |

The command line and the library bundle their fonts (see [Fonts](#fonts)); nothing else needs installing.

## Command line

```sh
zonks render diagram.mmd -o diagram.svg
zonks render diagram.mmd -o diagram.png --scale 2      # PNG, rasterized from the SVG
printf 'flowchart LR; A --> B' | zonks render > diagram.svg
zonks render diagram.mmd -t tokyo-night-dark -o dark.svg
zonks detect diagram.mmd                               # prints e.g. flowchart-v2
```

Front matter and `%%{init}%%` directives work as in Mermaid; `-c config.json` takes a configuration as
`mermaid.initialize` does. All options are in the
[command line documentation](https://github.com/LinkeTh/zonks/blob/main/crates/zonks-cli/README.md).

## Library

```rust
let svg = zonks::render("flowchart LR; A[Source] --> B{Native}", "my-diagram")?;

let options = zonks::Options {
    config: serde_json::json!({ "theme": "nord" }),
    now_unix_ms: Some(0), // pin the clock for reproducible output
    ..Default::default()
};
let svg = zonks::render_with("pie title Pets\n\"Dogs\": 3\n\"Cats\": 2", &options)?;
```

For many renders, keep a `zonks::EngineSession`: it caches shaped text and theme values across renders. See the
[library docs](https://docs.rs/zonks) for sessions, warnings, errors, fonts and diagram detection.

## WebAssembly

In Node:

```js
import init, { render } from '@zonks/wasm';

await init(); // loads the module and the fonts shipped in the package
const svg = render('flowchart LR\n A --> B');
```

In a browser, a bundler or a Web Worker:

```js
import init, { loadFonts, render, setFonts } from '@zonks/wasm';

await init();                  // fetches zonks_wasm_bg.wasm beside the module
setFonts(await loadFonts());   // the package's fonts/; loadFonts({ from }) where you serve them elsewhere
const svg = render('flowchart LR\n A --> B');
```

The module itself bundles no fonts, so they are cached separately and a page can reuse them for display. See
[crates/zonks-wasm](https://github.com/LinkeTh/zonks/blob/main/crates/zonks-wasm/README.md) for bundlers, renderer
instances and recovery after a panic.

## Playground and desktop app

The browser playground ([try it](https://linketh.github.io/zonks/),
[source](https://github.com/LinkeTh/zonks/blob/main/tools/playground/README.md)) and
[Zonks Desktop](https://github.com/LinkeTh/zonks/blob/main/tools/desktop/README.md) (Linux, Windows, macOS) share one
editor: Mermaid highlighting and diagnostics, a zoom and pan preview, palettes, and SVG or PNG export. The desktop
app adds native files and draft recovery. The playground runs entirely in your browser (nothing is uploaded); the
desktop app is built from source for now.

## IDE plugin

[zonks Mermaid](https://plugins.jetbrains.com/plugin/36656-zonks-mermaid) brings the same engine to RustRover,
IntelliJ IDEA and the other IntelliJ-based IDEs with JCEF (2026.3 and later). It previews `.mmd` and `.mermaid` files beside
their source, renders every `mermaid` and `zonks` fence of a Markdown document inline as you type, and exports PNGs.
It works offline: the WebAssembly engine and its fonts are bundled. Install it from the
[JetBrains Marketplace](https://plugins.jetbrains.com/plugin/36656-zonks-mermaid) or in the IDE under
**Settings → Plugins → Marketplace** (search for "zonks Mermaid"). The source is in
[zonks-intellij](https://github.com/LinkeTh/zonks-intellij).

## Supported diagrams

Flowchart (`graph`, `flowchart`, `flowchart-elk`), sequence, class, state, entity relationship, requirement, gantt,
pie, git graph, user journey, timeline, mindmap, kanban, quadrant chart, XY chart, sankey, packet, block, C4,
architecture, radar, treemap, tree view, railroad (plain, EBNF, ABNF, PEG), Venn, Wardley map, Cynefin, use case,
agent flow, swimlane, event modeling, Ishikawa, ZenUML, `info` and `error`.

Mermaid's layout names (`dagre`, `elk`, …) are accepted as aliases: graph families always use zonks-flow, mindmaps a
tidy tree.

Native themes are `zonks`, `yeti`, `nord`, `dracula`, `tokyo-night`, `catppuccin`, `hornet` and `phosphor`, each
with a `-dark` variant; Mermaid's own themes work too. The `look` setting changes how node shapes are drawn: `askew`, `comic`,
`cutwork`, `fillet`, `inline`, `pixel`, `relief`, `softform` and `weighted`, besides `default`.

## Fonts

Text is measured and drawn with bundled fonts, never with the fonts of the machine it runs on, so a diagram lays out
the same everywhere:

- **Default set:** Noto Sans, Noto Serif and Noto Sans Mono (Latin, Greek, Cyrillic). `Arial`, `Helvetica`, `Arimo`,
  `Liberation Sans`, `Times`, `Courier` and the generic families map to them.
- **Fallbacks:** Noto Sans Math, Noto Emoji, Noto Sans Symbols, Arabic, Devanagari, Hebrew, Coptic and a CJK subset,
  for the characters the default set lacks. They are on by default (cargo feature `fallback-fonts`, 3.7 MiB);
  `cargo install zonks-cli --no-default-features --features png` builds a smaller command line without them.
- **Your own fonts** replace the bundled ones entirely (`--font`, `Options::fonts`, `setFonts`).

SVG output embeds the faces its text uses, subset to the characters drawn (about 8 KB more per diagram at the median), so viewers draw it as
laid out. `--no-embed-fonts`, `Options::embed_fonts` and the WebAssembly `embedFonts: false` leave them out.

## Design rules

- **No silent fallback.** An input zonks does not implement fails with an explicit error, never a substitute
  drawing. Where a setting has a reasonable default (a mistyped number, `securityLevel: sandbox`), the render uses
  it and reports a warning.
- **Safe output.** Labels are checked against an allowlist and links against a scheme policy under every
  `securityLevel` (`stricter` keeps relative links only, `linkSchemes` replaces the allowed schemes); labels are SVG text, never `<foreignObject>` HTML.
- **Self-contained.** Fonts are bundled or passed in, and the SVG embeds the subset faces it uses; nothing is read
  from the host or the network.
- **Bounded work.** Every render has a deterministic work budget, so hostile or huge inputs fail instead of running
  on.

## Building from source

```sh
cargo build --profile dist -p zonks-cli --locked   # the shipped binary (LTO): target/dist/zonks
cargo test --workspace --locked
cargo xtask wasm build                             # the npm package in target/wasm-pkg
```

Rust 1.95 or later. The playground and the desktop app have their own build instructions in their READMEs.

## Contributing

zonks is alpha. Bug reports are welcome as
[GitHub issues](https://github.com/LinkeTh/zonks/issues); please include the diagram source and the zonks version.

## License

[MIT](https://github.com/LinkeTh/zonks/blob/main/LICENSE). zonks includes assets derived from Mermaid and its
libraries, the Noto fonts, and a fork of katex-rs; their licenses are listed in
[THIRD_PARTY_NOTICES.md](https://github.com/LinkeTh/zonks/blob/main/THIRD_PARTY_NOTICES.md).
