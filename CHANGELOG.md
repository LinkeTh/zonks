# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

### Changed

- The pinned Mermaid syntax version is now 12.4.1 (`MERMAID_SYNTAX_VERSION`, the WebAssembly `version().mermaidSyntax`
  and the playground's status line).

## 0.1.2 (pre-alpha) - 03-12-2026

### Added

- Mermaid 12.4 grid layout (`layout: grid`) lets you place nodes in specific rows and columns.
- Flowcharts support Mermaid 12.4 BPMN shapes, including events, activities, gateways and data stores.

### Changed

- zonks now draws flowchart shapes, edge markers and built-in architecture icons directly in SVG,
  replacing the corresponding vendored Mermaid assets.
- Text shaping moved from `rustybuzz` to `harfrust`, and font parsing moved from `ttf-parser` to `read-fonts`.
- YAML front matter and `@{...}` diagram metadata now use `serde-saphyr` in place of `serde_yaml_ng`.
  Remove explicit `!!timestamp` tags from dates. Quote very large numeric IDs or labels to preserve their exact spelling.

## 0.1.1 (pre-alpha) - 02-12-2026

### Fixed

- Sequence and ZenUML diagrams accept a front matter `title` and paint it like a `title` statement.
- Sequence notes, actor boxes and messages are sized in the font their text is drawn in. Mermaid measures a `;`-ended
  `fontFamily` in the page's serif, so text overflowed its box. An unwrapped note over two actors now also widens
  to fit its text, centred on the span between them; Mermaid lets that text overflow.

## 0.1.0 (pre-alpha) - 01-12-2026

The first public release. zonks is a native Rust Mermaid renderer: the library `zonks` and its command line
`zonks` (crate `zonks-cli`) render Mermaid source to SVG (the CLI also to PNG) without JavaScript, a browser,
network access or host fonts. Syntax follows the pinned Mermaid 12.2.0. Every graph family is laid out
by zonks' own engine, `zonks-flow`.

### Added

- Diagram families: flowchart (`graph`, `flowchart`, `flowchart-elk`), sequence, class, state, entity
  relationship, requirement, gantt, pie, git graph, user journey, timeline, mindmap, kanban, quadrant chart,
  XY chart, sankey, packet, block, C4, architecture, radar, treemap, tree view, railroad (plain, EBNF, ABNF, PEG),
  Venn, Wardley map, Cynefin, use case, agent flow, swimlane, event modeling, Ishikawa, ZenUML and `info`.
- The `zonks` command line: `render` (SVG or PNG, themes, configuration, fonts, icon packs, a work budget)
  and `detect`.
- A WebAssembly build, a browser playground and the Zonks Desktop app.
- The npm package `@zonks/wasm` (ESM, `cargo xtask wasm build` writes it to `target/wasm-pkg`): the web glue for browsers
  and bundlers, a Node entry whose `init()` loads the module and the Liberation fonts from the package (Noto fallbacks
  on request) and `createInstance()` for a new instance after a panic, and the fonts with their licenses. An
  installed-tarball smoke test renders in Node and headless Chromium (`node crates/zonks-wasm/npm/smoke.mjs`).
- Crowded nodes grow: in layered layouts a node too small for its connectors grows along the crowded side so that
  each end gets its own port instead of a shared trunk, and its shape paints at the grown size. zonks-flow's
  validation checks each outline against the size the layout grows the node to. Class, entity, requirement and
  use-case boxes and the small symbols (pseudo states, fork and join bars) keep their size.
- Crowded sides pack filled arrowheads: connectors ending in a filled arrowhead (flowchart, state, use case and agent
  flow points and barbs) dock a quarter clearance (2 px) apart on a crowded side, their arrowheads overlapping as
  Mermaid's ELK layout draws them, so a node grows far less for many parallel connectors (100 parallel flowchart
  connectors: 236 instead of 786 px wide). Hollow and composite markers (circles, crosses, class, ER and requirement
  markers) keep their spacing. zonks-flow's `Marker` gains `stacks`.
- `RenderError` holds its sites as one public field, `sites: Sites` (`node`, `edge`, `subgraph`, `config`,
  `stage`, `diagram`, `configured`); `error.node` is now `error.sites.node`. `RenderError::new(category, message)`
  is public, for adapters reporting their own input failures. The WebAssembly error object is unchanged.
- `zonks render --font`: the library's limits on font files (count and total size) apply as the files are read,
  and a file the library cannot read is named.
- `zonks render -o` through a symbolic link writes the link's target and keeps the link (it replaced the link
  with a regular file); a dangling link fails.
- Links are checked against the link policy on the written and the decoded value, so a refused scheme is caught
  behind character references, percent-encoding, leading characters or non-ASCII white space; a refused or empty
  link's `href` is left out.
- Entities (`#quot;`, `#9829;`) are written as the characters they stand for.
- Numbers are written plain in [1e-5, 1e16) and in exponent form (`1.5e-7`) outside it.
- Labels of neighbouring Ishikawa cause pairs no longer overlap: a pair whose labels would overlap those of an
  earlier pair moves further along the spine, so the diagram grows wider instead.

### Known limitations

- Inputs zonks does not implement fail with an explicit error; there is no fallback renderer.
- `htmlLabels` (also `flowchart.htmlLabels`) is accepted and ignored: every label takes one layout and is written as
  SVG text.
- `securityLevel` only changes how label markup is sanitized: every level writes the same SVG (no link `target`s,
  no click handlers), and every link is checked against the link policy (`http:`, `https:`, `mailto:`, `tel:` or
  relative).
