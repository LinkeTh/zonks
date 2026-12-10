<p align="center">
  <img src="https://raw.githubusercontent.com/LinkeTh/zonks/main/tools/assets/zonks_hero.png" alt="zonks: a sleepy dragon drawing a flowchart on a map" width="100%">
</p>

<p align="center">
  <a href="https://linketh.github.io/zonks/"><img src="https://img.shields.io/badge/%E2%96%B6%20Try%20it%20out-in%20your%20browser-E8590C?style=for-the-badge" alt="Try it out in your browser" height="40"></a>
</p>

# zonks

[![crates.io](https://img.shields.io/crates/v/zonks.svg)](https://crates.io/crates/zonks)
[![zonks-cli on crates.io](https://img.shields.io/crates/v/zonks-cli.svg?label=zonks-cli)](https://crates.io/crates/zonks-cli)
[![docs.rs](https://img.shields.io/docsrs/zonks)](https://docs.rs/zonks)
[![npm](https://img.shields.io/npm/v/@zonks/wasm.svg?label=%40zonks%2Fwasm)](https://www.npmjs.com/package/@zonks/wasm)
[![JetBrains Marketplace](https://img.shields.io/jetbrains/plugin/v/36656?label=JetBrains%20Marketplace&logo=jetbrains)](https://plugins.jetbrains.com/plugin/36656-zonks-mermaid)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/LinkeTh/zonks/blob/main/LICENSE)
[![downloads](https://img.shields.io/crates/d/zonks.svg)](https://crates.io/crates/zonks)

**Another Mermaid renderer. Sorry about that.**

zonks renders [Mermaid](https://mermaid.js.org) diagrams to SVG in native Rust: no JavaScript, no browser, no network
access and no host fonts. Syntax follows the pinned Mermaid 12.4.1. One engine serves the library, the
command line `zonks`, a WebAssembly build, the browser playground and the desktop app, and every graph family is laid
out by zonks' own layout engine, [zonks-flow](https://github.com/LinkeTh/zonks/blob/main/crates/zonks-flow/README.md).

[Playground](https://linketh.github.io/zonks/) · [Website](https://derzonk.de) · [Library docs](https://docs.rs/zonks) ·
[Command line](https://github.com/LinkeTh/zonks/blob/main/crates/zonks-cli/README.md) ·
[IDE plugin](https://plugins.jetbrains.com/plugin/36656-zonks-mermaid) ·
[Changelog](https://github.com/LinkeTh/zonks/blob/main/CHANGELOG.md)

> **Alpha (0.2.3).** Expect bugs. Output, the library API and the command line may still change.

## Install

The command line, from crates.io:

```sh
cargo install zonks-cli          # installs `zonks`
cargo install zonks-cli --features noto   # also bundles the Noto fallback fonts (math, emoji, symbols, CJK subset)
```

The library:

```toml
[dependencies]
zonks = "0.2.3"
```

JavaScript hosts (browsers, Web Workers, Node): `npm install @zonks/wasm`.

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

For many renders, keep a `zonks::EngineSession`: it caches shaped text and stylesheets across renders. See the
[library docs](https://docs.rs/zonks) for sessions, errors, fonts and diagram detection.

## WebAssembly

In Node:

```js
import init, { render } from '@zonks/wasm';

await init(); // loads the module and the Liberation fonts shipped in the package
const svg = render('flowchart LR\n A --> B');
```

The package is ESM and also works in browsers, bundlers and Web Workers, where the host loads the fonts from
`@zonks/wasm/fonts/` and passes them in; see
[crates/zonks-wasm](https://github.com/LinkeTh/zonks/blob/main/crates/zonks-wasm/README.md).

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
tidy tree. Native themes are `zonks`, `yeti`, `nord`, `dracula`, `tokyo-night` and `catppuccin`, each with a `-dark`
variant; Mermaid's own themes work too.

## Design rules

- **No silent fallback.** An input zonks does not implement fails with an explicit error, never a substitute
  drawing. Where a setting has a reasonable default (a mistyped number, `securityLevel: sandbox`), the render uses
  it and reports a warning.
- **Safe output.** Labels are checked against an allowlist and links against a scheme policy under every
  `securityLevel`; labels are SVG text, never `<foreignObject>` HTML.
- **Self-contained.** Fonts are bundled or passed in; nothing is read from the host or the network. Fonts can be
  embedded in the SVG (`--embed-fonts`) so it looks the same everywhere.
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
libraries, the Liberation and Noto fonts, and a fork of katex-rs; their licenses are listed in
[THIRD_PARTY_NOTICES.md](https://github.com/LinkeTh/zonks/blob/main/THIRD_PARTY_NOTICES.md).
