# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.1] - 2026-12-20

### Added

- Themes: the native theme `phosphor`, in terminal style. `phosphor-dark` draws phosphor green lines and text on a
  near-black screen, with amber notes and twelve series colours (pie slices, git branches, chart lines, container
  colours) in ANSI-like hues as bright as the green; `phosphor` draws deep green ink on pale paper with light green
  nodes and a darker set of the same hues. Colours only: the theme keeps the default font. The playground and the
  desktop app offer it as the Phosphor palette.

### Fixed

- Fonts: the `fallback-fonts` feature also bundles Noto Sans Arabic (`NotoSansArabic-Regular.ttf`, first in
  `fonts::FALLBACK_FILES`; the Arabic blocks only, 130 KiB, the feature 3.7 MiB), so Arabic labels draw joined with
  the default fonts. Before, Noto Sans Math drew 62 Arabic letters unjoined without a warning, and teh marbuta,
  the Persian and Urdu letters and the vowel marks as missing glyphs. `fonts::FALLBACK_FILES` (and the deprecated
  `NOTO_FILES`) now hold 9 names, so their type changes from `[&str; 8]` to `[&str; 9]` (code that names the
  array type or destructures it needs the new length); the `@zonks/wasm` package ships the face (19 font files) with its OFL text.
- Text: a base character with a combining mark, joiner or variation selector its face lacks no longer fails the render
  (`no supplied font shapes "…"`, exit 1 since 0.3.0 for `محمّد`, `한` or `😀` with U+0301). The cluster takes the first
  face that shapes it whole (keycaps such as `1️⃣` and `9⃣` from Noto Emoji, which failed in 0.2.6 too); without one
  its base draws in its own face and the mark as the missing glyph, with a `missing-glyph` warning.
- PNG output: text that needs more than one face draws each character with the face the layout measured it with, as
  the SVG does (since 0.3.0 a label with `→`, `≥`, `≤` or `∞` came out entirely in Noto Sans Mono, wider than its box;
  multi-word Devanagari and Arabic, and emoji flag, ZWJ and skin-tone sequences inside text drew missing glyphs).
  The command line splits each such label line of the inlined SVG into one positioned span per face (an internal,
  hidden helper of the library, `split_text_by_face`) and rasterizes that with usvg's own fallback off for those
  spans.
- Documentation: the native theme `hornet` (yellow on white, `hornet-dark` yellow on charcoal; built in since 0.1.2)
  is named in every theme list: the README, the command line's `-t, --theme` help in its README, the library's crate
  documentation, the playground README and the desktop app's session. A test keeps these lists equal to the native
  themes of `zonks::themes()`.
- Themes: a colour variable that is not a string (`gradientStart: [null]`, an array, `true`, an object) is written
  into its attribute as Mermaid writes it, JavaScript's `String(value)` (`[null]` empty, `["#f00","#0f0"]` as
  `#f00,#0f0`, an object `[object Object]`). Before, a timeline gradient failed the render
  (`themeVariables.gradientStart`), gitGraph wrote JSON (`[null]`) and the other families left the attribute out.
- Themes: class-diagram notes draw their text in the theme's note text colour (`noteTextColor`), as Mermaid's HTML
  note labels show it; before, they took the class text colour, light on the light note of `hornet-dark`. The
  journey title no longer carries an empty `fill=""` (Mermaid's default `journey.titleColor`), which resvg and the
  command line's PNG output painted black; it takes the diagram's text colour in every viewer.
- Math: the labels of `\xrightarrow`, `\xleftarrow` and the other extensible arrows stretch the arrow under them, and
  the next symbol starts after the label. A `+`/`-`-signed `mpadded` width, height or depth is read as an increment
  over the content's size (MathML 3); before, a label wider than the arrow overlapped the following symbols and the
  node border, as in Chromium.
- Configuration: an explicit `elk.lineHops`, `layered.lineHops` or `swimlane.lineHops` other than `false` for the
  layout in use warns `unsupported-setting` (line hops are not drawn yet; crossings stay plain). Front matter and
  directives keep Mermaid's `layered` and `edgeRouting` sections, which they used to drop. Under `layout: grid` an
  explicit `grid.lineHops` other than `false` warns the same way. Front matter and directives also keep
  `flowchart.stepDuration` and `flowchart.stepNumbers`, and the default configuration gains Mermaid's `layered`
  section (no rendering change).
- Math: `\colorbox`, `\fcolorbox` (with its border), `\raisebox`, `\llap`/`\rlap`/`\clap` and their `\math…` forms,
  `\phantom`/`\hphantom`/`\vphantom` and `\begin{CD}` render instead of failing the label. Lengths take the CSS
  absolute units (`pt`, `pc`, `in`, `cm`, `mm`, `Q`) and the MathML 3 pseudo-units (`width`, `height`, `depth`), so
  `\llap` and `\clap` overlap as in TeX (Chromium, without pseudo-units, draws them as `\rlap`). `scriptlevel` is
  honoured, so `\displaystyle` inside a script returns to full size as in Mermaid.
- Math: `\raisebox` lengths in `ex` render (the font's x-height), and TeX-only units (`mu`, `bp`, `dd`, `sp`, …) are
  ignored as in Chromium instead of failing the label. A leading `\llap`/`\clap` or a `CD` left label stays inside its
  node: the label grows by the part left of the formula.

## [0.3.0] - 2026-12-17

### Added

- Themes: `containerColors: true` colours containers with the native themes: subgraphs, swimlanes, collapsed
  subgraphs, composite states, use-case system boundaries, composite blocks and agentflow groups each take the next
  colour in rotation, as under Mermaid's `redux-color` (which still colours them on its own). Borders are the palette's
  twelve series colours (those of its pie and XY charts), fills the same colour mixed into the canvas (12 % in light
  variants, 22 % in dark ones); `themeVariables.containerBorderColors` and `containerFillColors` override them, also
  with a Mermaid theme. Without such colours the setting warns (`unsupported-setting`); a value other than `true` or
  `false` warns `invalid-setting`. The command line takes `--container-colors`, the playground and the desktop app a
  "Container colours" setting. Off by default: no output changes.
- WebAssembly: `loadFonts({ fallback, from })` in `@zonks/wasm` (web and Node entries) reads the packaged fonts in the
  order `setFonts` takes them, the Noto fallbacks included unless `fallback: false`: from `fonts/` beside the module
  by default, or from a directory URL (a path in Node) or a reader function. The package's web entry is now
  `index.js` (the glue and `loadFonts`). The Node entry's `init()` and `createInstance()` pass the Noto fallbacks by
  default (`fallbackFonts: false` leaves them out).
- Fonts: embedded faces are subset to the characters the SVG draws with them (skera, the fontations subsetter; the
  glyphs those characters reach through the default layout features stay), so an embedded face is a few KiB instead
  of its whole file: over the playground samples an SVG grows by 8 KB (median) instead of 470 KB, a flowchart with
  CJK, emoji and math labels is 42 KB instead of 4.1 MB, and embedding costs about 0.4 ms per render. Chromium draws
  the subsets with the advances of the whole files. Tabs and line breaks keep the space they draw as. CSS in the
  diagram that changes the drawn characters widens the subsets: `text-transform` and small caps keep the case
  variants, `content` and `quotes` strings, emphasis marks and `text-overflow: ellipsis` their characters,
  `font-variant`/`font-feature-settings` every layout feature. Where the characters cannot be
  determined (`content: attr(…)`, a `var()` in these properties), and for faces that cannot be subset (OS/2 `fsType`
  forbidding it, OpenType-SVG glyphs, bitmap glyphs only, AAT or Graphite layout, kerning from a `kern` table without a
  GPOS `kern` feature, a subsetting error), the face is embedded whole with the new `whole-font` warning
  (`WarningKind::WholeFont`).

- Fonts: the `fallback-fonts` feature also bundles Noto Sans Hebrew and Noto Sans Coptic (`NotoSansHebrew-Regular.ttf`,
  `NotoSansCoptic-Regular.ttf` in `fonts::NOTO_FILES`, after the symbol faces and before the CJK subset; 103 KiB
  together, the feature 3.6 MiB), so Hebrew and the Coptic letters the Liberation set had draw again with it. The
  `@zonks/wasm` package and the desktop fonts ship them with their OFL texts.
- Architecture: an `align` statement that conflicts with the earlier ones, the groups or the edge sides is left out
  with the new `conflicting-constraint` warning (`WarningKind::ConflictingConstraint`) at its source position instead
  of failing the render. The statements are added in declaration order, each kept while the layout still has a
  solution; diagrams whose alignments all hold render as before.

### Changed

- `zonks-katex` 0.3.1: code cleanups for Clippy 1.100, no change in behaviour.

- Fonts: the cargo feature `noto` is renamed `fallback-fonts` and is on by default in `zonks` and `zonks-cli`, so the
  library and the command line draw math, emoji, symbols, Devanagari, Hebrew, Coptic and the CJK subset without a
  supplied font (3.6 MiB more; `--no-default-features --features png` builds the CLI without them). `noto` stays as an
  alias of `fallback-fonts`; `fonts::FALLBACK_FILES` and `fonts::BUNDLES_FALLBACKS` replace the deprecated
  `fonts::NOTO_FILES` and `fonts::BUNDLES_NOTO`; the WebAssembly `version()` reports `fallbackFonts` (and still
  `noto`), and `cargo xtask wasm build --fallback-fonts` replaces `--noto`. `zonks-wasm` still bundles no fonts by
  default.

- Fonts (breaking): font embedding is on by default (`Options::embed_fonts`, `EngineSession::set_embed_fonts`, the
  WebAssembly `embedFonts` option), so an SVG draws as laid out in viewers without the fonts. The command line
  embeds in SVG output and takes `--no-embed-fonts` to leave the fonts out (`--embed-fonts` is still accepted); PNG
  output never embeds them. An SVG whose fonts cannot be embedded (a CSS value or selector the embedding cannot
  resolve, a font collection, a face whose licence forbids embedding, more than 32 MiB of font data) is returned
  without them and the new `fonts-not-embedded` warning (`WarningKind::FontsNotEmbedded`) instead of failing the
  render. Embedding is not charged to the work budget, so a render that fits its budget keeps its fonts and spends
  the same units with or without them. The playground and desktop previews still register the fonts with the page
  and embed nothing; their exports embed subsets.

- Fonts: the bundled Noto faces keep only the layout features and language systems zonks's shaping can reach
  (harfrust's default features, each script's default language system; no user features, buffer language or vertical
  text), and Noto Sans Math drops its MATH table, which zonks never reads: 1.8 MiB less in all (the CJK subset 1.4
  instead of 2.5 MiB). Every character and its shaping stay as they were, so renders do not change; embedded faces
  (`embed_fonts`) are smaller by as much.
- Fonts (breaking): the bundled default set (`bundled-fonts`) is Noto Sans and Noto Serif (regular, bold, italic,
  bold italic) and Noto Sans Mono (regular, bold) instead of Liberation Sans, Serif and Mono, subset to Latin, Greek
  and Cyrillic (`crates/zonks/assets/fonts/core`, 3.7 MiB). The generic families and `Arial`, `Helvetica`, `Times`,
  `Times New Roman`, `Courier` and `Courier New` resolve to them, in any font set (a set without the Noto families
  leaves them unresolved). Noto is not metric-compatible with Arial, Times or Courier: text measures wider than in a
  browser with those fonts, so every diagram with text changes width. Italic monospace is synthesized (Noto
  Sans Mono has no italic). The default set no longer covers Hebrew, the Coptic letters of the Greek block, the
  private-use glyphs and a few symbols Liberation had (∏ ∑ ∫ ∟ ∕ ↨ ⌂, ☺ ☻ ☼, the planet and gender signs, the card
  suits, the notes); the Noto fallbacks draw the symbols, Hebrew and Coptic. The `fallback-fonts` feature's `NotoSans-Regular.ttf` becomes
  `NotoSansDevanagari-Regular.ttf` (`fonts::NOTO_FILES`), Noto Sans' Devanagari, which the default faces leave out,
  under its own family name Noto Sans Devanagari (a fallback face, never a face of the Noto Sans family);
  the feature is 3.6 MiB instead of 5.2 MiB. The `@zonks/wasm` package and the desktop fonts ship the Noto files and
  their OFL texts, 18 font files as before.
- Fonts: the bundled default faces (Noto Sans, Noto Serif, Noto Sans Mono) carry Arial's line metrics (ascent 0.905,
  descent 0.212, line gap 0.033 em in hhea and OS/2 typo metrics, instead of upstream Noto's 1.069 + 0.293 em), the
  line box Mermaid's spacing assumes: `line-height: normal` is 18 px at 16 px again, and sequence, timeline, C4,
  railroad, zenuml and other line-height-driven diagrams have the heights they had with Liberation. Accented capitals
  reach slightly above the ascent, as in Arial. The Noto fallbacks keep their metrics.
- Fonts: a character a label's families lack is drawn with a dedicated fallback face before a face of another
  default family (`sans-serif`, `serif`, `monospace`: Noto Sans, Noto Serif, Noto Sans Mono). With the `fallback-fonts`
  feature, arrows and math symbols (`→`, `∈`, `∞`) in Noto Sans and Noto Serif labels and math text come from Noto
  Sans Math (or Noto Sans Symbols 2) instead of Noto Sans Mono; without it Noto Sans Mono still draws them.
  Caller-supplied sets follow the same rule by family name; in a set without these families supply order decides as
  before.
- Git graphs: a theme lacking `gradientStart`, `gradientStop` or `dropShadow` falls back to the default theme's value
  instead of writing Mermaid's `undefined` into `stop-color` or the branch labels' `filter`; a missing `filterColor`
  (which the default theme lacks too) leaves `flood-color` out, so the drop shadow is SVG's black. Built-in themes
  render as before.
- Errors name where the failing element is declared (line and column) in every graph family: requirement, use case,
  mindmap, ER, state and agentflow diagrams now do as flowcharts and class nodes did, and class diagrams also for
  relation edges, notes and namespaces. Rendered SVG output is unchanged.
- Treemap: a leaf label or value whose inline style Mermaid re-writes (`style("font-size", …)` to a new size, or
  hidden) carries its colours as Chromium's CSSOM serializes them: hex and `hsl()` colours become `rgb()`/`rgba()`,
  colour keywords lower case (`fill: rgb(255, 255, 255);` instead of `fill: #ffffff;`). Colour forms whose serialization zonks
  does not port (`oklch()`, `lab()`, `color()`, `color-mix()`, relative colours) stay as written with an
  `unsupported-style` warning.
- Venn: subset ids named like `Object.prototype` members (`constructor`, `toString`, …) render as in Mermaid 12.4.1
  instead of failing: venn.js finds them through the prototype chain, so the layout counts them as positioned early and
  inside every label area, their venn.js colour is dropped, and an unlabelled one fails as Mermaid does
  (`label.split is not a function`). `__proto__` still fails, as it does in Mermaid.
- Venn: `fill-opacity` and `stroke-width` style values follow Chromium's CSSOM for comments, escapes, the newer length
  units (`lh`, `cap`, `svh`, `cqw`, …), `var()` (kept as written) and `calc()`, `min()`, `max()`, `clamp()` (simplified
  as Chromium serializes them, e.g. `calc(1in + 1em)` → `calc(1em + 96px)`) instead of failing. Values Chromium keeps
  unsimplified (`min(1px, 2em)`, typed division, `pi`), other functions and typed products still fail explicitly.
- Wrapped HTML labels keep their white space, as Chromium does under Mermaid's `white-space: break-spaces`: runs of
  spaces, leading and trailing spaces and tabs (advanced to their tab stops, eight spaces apart) are measured and drawn,
  a line may break between spaces and after a space before punctuation such as `!` or `)`, and segment breaks force a
  line break. Labels at their natural width still collapse white space. Graph layouts with wrapped labels that hold
  such white space can change.

### Removed

- The Liberation fonts, among them the GNU GPL Liberation Serif 1.07.4 regular face of the default set: the bundled
  fonts are all under the SIL Open Font License 1.1. Liberation is gone entirely: no family name resolves to it any
  more, and the tests compare against Chromium measurements made with the bundled Noto faces.
- `zonks_flow::LayoutOptions::nested_groups` and the shared-layer group layout it switched to outside lane mode:
  nested groups have been the default since 0.1.0, and every layered layout outside lane mode now nests linked groups.
  Lane mode keeps shared layers (lanes, and the groups in them linked to the outside, stay open). Rendered output is
  unchanged. Code that names the field (struct literals, field access) no longer compiles; an options JSON that still
  carries `nested_groups` deserializes, the key ignored. Also removed: the tooling switch
  `zonks::inspect::with_shared_groups` (feature `inspect`).

### Fixed

- Themes: a `theme` that names no built-in theme (`zonks render -t nope`, `theme: nope` in front matter or a directive,
  or in a diagram's section) now warns `invalid-setting` and names the theme the render uses instead; it was ignored
  silently. As in Mermaid, an unknown name at initialization draws the `default` theme, one in front matter or a
  directive the theme that applies without it. `theme: null` stays silent.
- Looks: a `look` that names neither a zonks look nor one of Mermaid's (`classic`, `handDrawn`, `neo`, which are
  skipped silently as before: the site look, else `default`) now warns `invalid-setting` and names the look drawn instead; it was ignored silently.
- Labels: a node label `font-weight` of any whole number from 1 to 1000, `bolder` or `lighter` (not only `normal`,
  `bold`, 400 and 700) is measured and drawn with the face CSS font matching picks (with the bundled Regular and Bold
  faces: up to 500 the regular face, from 600 the bold one; a variable face at the weight itself) instead of warning
  `unsupported-style` and laying the label out regular; the SVG keeps the value. `<b>` and `<strong>` in such a label
  are `bolder` than it. Class definitions accept any such weight (they failed for values other than the multiples of
  100), and so do requirement styles, use case `actorFontWeight`/`usecaseFontWeight` and treemap classes.
- Fonts: of two supplied faces of one family, weight and style, CSS font matching takes the first supplied also when
  the requested weight falls back to a lighter face (it took the last; an exact or heavier match took the first).
- Layout: a subgraph is only as large across its flow as its members and the edges crossing its border need. Each
  side reserved room for every crossing edge's arrowhead plus two spare slots, so a subgraph with several edges
  leaving it, or with one node fanning out through its border, stood far taller or wider than its nodes (a box of
  66 px nodes was 347 px tall, now under 180 px). Graph layouts with subgraphs can change.
- Layout: edges between nested subgraphs run straight through their borders where they can. The places where an
  edge crosses a subgraph's border follow those of the subgraph inside it, and sibling subgraphs are aligned on the
  edges' real crossing places instead of even slots below the title. Edges through several nested boxes no longer
  zigzag at each border, and links between two subgraphs no longer take a small Z step.
- Layout: an edge end a fraction of a clearance off the node or border place facing it moves onto that line instead
  of taking a small Z step, also where the other edges of its side do not fit.
- Layout: two edges that leave a subgraph through its border and meet at one node outside it are ordered at the
  border as they arrive there, so they no longer cross inside the subgraph and loop around their shared node.
- Layout: in grid layouts (architecture diagrams, forced `grid` layouts), two labelled edges sharing their groups'
  sides find a straight path instead of detouring around the drawing.

## [0.2.6] - 2026-12-14

### Added

- Gantt: `dateFormat` follows dayjs's strict parse and formatting for every token as Mermaid 12.4.1 loads it
  (unanchored token search, JavaScript `Date` defaults and overflow, the round trip; odd runs such as `YYY` split, and
  `w`, `gggg` and `z` fail where Mermaid's missing plugins throw). A date the strict parse rejects is read as
  `new Date` reads it.
- C4: `$key=value` pairs in alias and label slots are kept as objects in their slot, as Mermaid's c4Db does, instead of
  failing; `c4.textPlacement: "old"` draws relationship and boundary texts by text.
- Use case: a `font-size` label style sizes the label, stereotype and JSON table text; JSON table borders take
  Mermaid's numeric stroke width.
- ER: angled labels with line breaks, icons and entity placeholders render (as their text content, as in Mermaid)
  instead of failing.
- Block: a redeclared `block:g … end` and padded class ids (`class a, b foo`) follow Mermaid instead of failing.

### Changed

- Wrapped HTML labels keep the space before each line break, as Chromium does under Mermaid's
  `white-space: break-spaces`: wrapped lines sit about half a space further left, a line must fit with its trailing
  space, and a box widened by a long word is one space wider. Graph layouts with wrapped labels can change.
- No `undefined` class token any more: kanban items (`node`) and sections (`cluster section-N`), class namespaces
  (`cluster`), notes and interfaces (`node`). Mermaid writes this JavaScript artefact; zonks deliberately leaves it out.
  Class notes fall back to the default theme's note colours when the theme lacks them, and sequence `create`/`destroy`
  errors name the participant instead of `undefined`.
- Block diagrams: nested blocks size in linear time (1,000 levels in milliseconds; 28 levels used to exceed the work
  budget), with identical output.
- Limits of the input: the label sanitizer's resource bounds fail as `LimitError` (stage `label sanitizing`); math
  labels bound the tokens macro expansions produce (65,536), so a `\def`-amplified formula fails in milliseconds
  instead of seconds; the MathML node bound rises to 32,768, so dense formulas without macros render.
- `zonks-katex` is versioned on its own and is now 0.3.0: `Settings` gains `max_expanded_tokens`, `ParseErrorKind`
  gains `TooManyExpandedTokens`, and both are `#[non_exhaustive]` (build `Settings` with `Settings::builder()`).
- `zonks-html`: `sanitize::sanitize_text` keeps its `String` error; the new `sanitize_text_classified` returns the typed
  `SanitizeError`.

### Fixed

- Gantt: with `dateFormat GGGG-MM-DD`, a date takes its own year instead of the clock's.

## [0.2.5] - 2026-12-13

### Added

- CSS Color 4/5 colour grammar for every colour check: `hwb`, `lab`, `lch`, `oklab`, `oklch`, `color()` (predefined RGB
  and XYZ spaces), `color-mix()`, relative colours (`from <color>`) and `none` channels, numeric arguments only (no
  `calc()`/`var()`). Class definitions, inline styles, pie legends, renderer-set paints and the HTML label sanitizer use
  it; the canvas background rejects colours built on `currentColor`. PNG output rewrites space-separated `rgb()`/`hsl()`
  to the form the rasterizer reads and fails for paints it cannot evaluate exactly.
- A character no supplied font covers (also in math) draws as the font's missing glyph with the new `missing-glyph`
  warning (`WarningKind::MissingGlyph`) instead of failing the render; the SVG keeps the character.
- ZenUML: `@Starter(name)`, quoted participant names, typed assignments (`Type x = A.m()`) and empty fragments, drawn
  around the participant their statements run at.
- Treemap: `titleFontSize` in em, rem, % and pt; class `font-weight`, `font-style` and `font-size` are measured and drawn
  as Mermaid does in Chromium; an empty `classDef` is a no-op.
- d3-format: `d` formats integers from 1e21 and the binary, octal and hex types any integer exactly; a specifier with a
  character outside the BMP is invalid (as in d3).

### Changed

- Rendering is much faster, with byte-identical output: the base layout of large flowcharts (100 nodes and more about a quarter
  faster; ordering, routing, label alignment, the flowchart lexer and HTML labels), and the other
  families about 2x faster (sequence, C4, gantt, kanban, timeline, xychart and others: no copies of the configuration per
  render, C4 lookups linear in its boundaries instead of quadratic, a cheaper SVG tree, and the final XML check made
  while the SVG is written instead of by re-reading it).
- Layered layout: hierarchies of 1,024 or more vertices try three seeded orderings instead of six (no suite output
  changes).
- The final SVG check removes attributes whose values Mermaid's DOMPurify URI check removes (e.g. a link style
  `stroke:foo:bar` no longer reaches a marker clone), keeping the element.
- `flowchart.wrappingWidth`, node wrapping and minimum widths, `flowchart.subGraphTitleMargin.top` and node padding
  given as numeric strings (`"80"`) are read as numbers. A negative C4 per-kind font size warns
  `out-of-range-setting` and falls back to the theme size.

### Fixed

- Math labels lay out every formula the parser accepts: the MathML tree is no longer cut at 64 levels (63 nested
  scripts, fractions or `\left` pairs, 120 combining accents), and deep scripts and fractions shrink below 1 px as in
  Chromium instead of failing.
- Use cases with colliding DOM ids (`A` and `_A`) render as in Mermaid (the id written twice, the first element
  annotated) instead of failing.
- Treemap: a one-character `classDef` name fails with an error that says so (Mermaid needs two or more characters).
- Layered routing: shared trunks whose corners drift by less than the tolerance no longer count as separate tracks.

## [0.2.4] - 2026-12-12

### Added

- Right-to-left text: Hebrew and Arabic labels shape and measure per run (Unicode bidirectional algorithm via
  `unicode-bidi`), Arabic letters join, and mixed-direction lines measure as the viewer draws them. The SVG keeps
  logical order; browsers and the CLI's PNG output reorder it. The bundled fonts cover Hebrew; Arabic needs a supplied
  font.
- Crowded class, entity, requirement and use-case boxes grow instead of merging their connectors' ports, and are laid
  out again at the grown size (compartments, columns and rows share the room; no text is scaled).
- Registered icon packs: bodies with `g`, `circle`, `ellipse`, `rect`, `line`, `polyline` and `polygon` elements and
  stroke attributes draw (path arcs too), and Iconify `left`/`top` offsets shift the icon's `viewBox` as Mermaid does
  (set, icon and alias levels).
- Icon shapes: `assetWidth`/`assetHeight` size the icon, and every paragraph of an icon label gets Mermaid's padding.
- Architecture: bare URLs and email addresses in Markdown labels are links, as Mermaid's Markdown parser makes them;
  `iconText` words wider than the icon are clipped as Chromium clips them.
- Warnings: `out-of-range-setting` (negative graph spacings and C4 sizes); `invalid-setting` for non-finite front-matter
  values (`.inf`, `.nan`) with their position, for non-numeric `nodeSpacing`/`rankSpacing` and unreadable pie font
  sizes; `unsupported-style` for label paragraph line heights and margins the layout does not measure. An unsupported
  registered icon body draws the unknown icon with an `unsupported-markup` warning instead of failing the render.
- zonks-flow: `QualityMetrics::shared_track`, the track length distinct routes run along together.

### Changed

- `nodeSpacing`/`rankSpacing` given as numeric strings (`'100'`) are read as numbers, as Mermaid reads them.
- Grown shapes are written with their own scaled coordinates instead of a scale transform, so strokes keep their width
  in every renderer, PNG output included.
- Sequence actor links with number or boolean values draw as their string with a `non-text-value` warning (falsy values
  give no link); objects and arrays still fail.
- Use-case diagrams report parse problems (unknown statements, styles without a value, invalid JSON) as parse errors at
  their position.
- Use-case edge-label backgrounds take Mermaid's 2 px horizontal padding; flowchart composite shapes no longer write an
  empty `style` attribute.
- Library API: `IconPackData` and `IconData` are `#[non_exhaustive]` (build them with `from_iconify_json` or by
  deserializing), and so is zonks-flow's `QualityMetrics` (it gained `shared_track`; read its fields, as before).

### Fixed

- Layered layouts: a loop no longer crosses itself (its label stays between its ports; a route's search counts crossing
  its own stubs); facing stubs of two connectors part where their lines differ only by rounding, and a group-to-member
  link's facing stubs meet; labels beside a dock keep off other nodes' stubs and leave lanes for the side's other ends;
  stacked beside-labels leave a lane between them; nodes regrow sides the growth prediction missed; an edge between
  sibling boxes docks on its facing portal; edges to a titled group itself centre on its top.
- A port on a group title's edge keeps its side at every scale (uniformly scaled diagrams lay out alike).
- `layout: grid` (authored cells): the label shelf lies below the bottom padding, so bottom stubs no longer run through
  shelf labels; the shared-track retry also runs in release builds, so release and debug layouts agree. Grid placement
  without cells (library API) grows nodes to their ends and keeps group-end arrowheads apart.
- Labels: control characters render (as U+FFFD) instead of failing; empty SVG label lines and a lone `$$` render;
  graph labels mixing HTML and math draw as raw text with a warning; numeric shape-data labels draw as their string with
  a warning; shape-data YAML scalars resolve as js-yaml's JSON schema.
- Swimlanes accept a node named `__swimlane_default__`; tree views draw bold italic labels; user journeys order numeric
  and `__proto__` actors as Mermaid does and never split a surrogate pair when wrapping; Sankey diagrams with no flow in
  any column render; XY charts draw plots shorter than the category list; Kanban items keep inside narrow sections;
  ER attributes with formulas, treemap labels in a class's font family, block-diagram composite and arrow styles and
  `font-family` in `classDef`, Venn diagram debug layouts and `Object.prototype` names, architecture backtick titles and
  edge-label midpoints, and empty math tokens render as Mermaid does.

## [0.2.3] - 2026-12-10

### Added

- zonks's own `info` and `error` drawings: the zonks dragon with the zonks version and the Mermaid syntax version (12.4.1;
  was v12.2.0), and for `error` a warning badge and "Syntax error in text" (Mermaid draws a bomb).
- PNG output draws images embedded as `data:` URIs (linked images still fail).
- Flowchart shapes `console`, `browser` and `bucket`, and `composite` outside block diagrams.
- Math: stretchy arrows, bars and braces (`\mapsto`, `\implies`, `\xrightarrow`, `\overline`, `\underbrace`, …),
  vertical delimiters (‖, ⟨⟩, ⌊⌋, ⌈⌉), `mpadded`, operators of any length and Chromium's spacing of the `<mo>` solidus.
- Sequence diagrams: formulas measured at the body's 16 px as Mermaid does, and labels mixing formulas with `<br/>`
  lines.
- Architecture: `iconSize` and `padding` settings, service `iconText`, self-loops, edge labels wrapped at Mermaid's
  edge length and turned as Mermaid turns them, group titles beside the group icon.
- Block diagrams: chained edges and edges in a block header (Mermaid's `undefined` block), double circles, and font
  styles in `classDef default`.
- Treemaps draw their title (also from front matter), accessibility statements and empty treemaps.
- Warnings: `unsupported-style` (label styles the layout does not measure), `unsupported-markup` (ignored label
  attributes) and `collapsed-white-space` (tree views). Warnings carry a source location where known; the WebAssembly
  `lastRenderWarnings()` returns `{kind, message, location}`.

### Changed

- Duplicate YAML keys (front matter and `@{…}` metadata) are rejected, as js-yaml does, with the key and its line.
- Fixed-box text lines (architecture `iconText`, journey, Venn, event modeling, sequence formulas) use Blink's rounded
  `line-height: normal` (18 px at 16 px, was 18.4).
- Use-case diagrams with colliding DOM ids (`A` and `_A`) fail explicitly.

### Fixed

- XY chart text containing `&`; Kanban ticket links with `$` patterns; empty pies; soft hyphens in HTML labels; wide
  treemap labels; click links on composite states are dropped as in Mermaid; the pixel look's small rings.
- Layered layouts: loop labels in lanes and open groups no longer cover nodes, labels or group titles; lane members keep
  clear of a shared lane border (lane and shared-layer fuzz seeds now lay out, except contradictory constraints).
- `layout: grid`: gaps keep room for every connector, groups grow their portal sides, labels keep clear of crowded
  stub tips, and a last pass shelves labels, so more large diagrams lay out within the work budget.

## [0.2.2] - 2026-12-09

### Added

- Render warnings: a render that accepts input with a fallback records a warning instead of staying silent.
  `EngineSession::warnings()` returns the last render's (`Warning`, `WarningKind` with stable codes such as
  `invalid-setting`); `Options::render_with_warnings` returns them with a one-shot render. The CLI prints them to stderr
  (`warning: …`, exit code unchanged); the WebAssembly `Renderer` returns them from `lastRenderWarnings()`. Reported:
  mistyped numeric settings, `securityLevel: sandbox` drawn as `strict`, KaTeX drawn as raw text, front-matter titles a
  family does not draw, and grid's unknown keys, unknown placement targets and extra placement entries. Output is
  unchanged.
- The playground and Zonks Desktop show render warnings beside the rendered diagram (and as editor diagnostics when
  a warning names a line); the desktop's render worker returns them with the SVG.
- Math labels mix formulas and text: `text $$x^2$$ more` (several formulas per label) lays out as Mermaid's flex row in
  every graph family.
- Sequence diagrams draw KaTeX (`$$…$$`) in actor descriptions, messages, notes and loop and section titles as
  formulas, where Mermaid's `drawKatex` places them. Formulas beside line breaks or markup still draw as raw text, with a
  warning.
- `\tilde` accents in math labels (drawn at their natural size, like `\hat`).
- HTML labels follow `text-align: right` and `end`; `justify` draws left-aligned lines (a multi-line label warns), and
  other values keep the centred lines with a warning. Icon-shape labels can be aligned left or right.
- Architecture services and groups, tree views and use-case icon actors draw icons from registered icon packs.
- Gantt task dates outside the `dateFormat` are read as JavaScript's `new Date` reads them (`5/1/24`, `May 1, 2024`,
  `1 May 2024 10:30 PM`, `GMT+0200`), and formats with weekday, week, hour (`k`) and timestamp tokens parse.

### Changed

- Wardley maps keep their stylesheet (Mermaid removes it): `themeVariables.wardley.*` colours and the theme font apply,
  and annotation boxes are measured in the theme font instead of serif.
- `layout: grid` grows crowded nodes to fit their connector ends, as the layered layout does, so a grid node with many
  ends on one side is taller or wider than before.
- `detect` no longer recognises uppercase `RAILROAD-BETA` and `WARDLEY-BETA` headers, which rendering rejects.

### Fixed

- Cynefin diagrams render with the Neo and Redux themes, which lack `themeVariables.cynefin` (each missing value comes
  from the default theme).
- Flowchart edge ids are unique: `A_B --> C` and `A --> B_C` no longer both get `L_A_B_C_0`.
- An uppercase `ISHIKAWA` header renders, as `detect` already accepted it.
- Gantt sections named after `Object.prototype` members (`constructor`) render outside compact mode, and a string
  `gantt.sectionFontSize` (`"24px"`) is written as given.
- Layered layouts no longer let routes share a connector's stub, part facing stubs of two connectors, keep loops off a
  side holding a flat edge's end, and keep a loop label's open group box off other labels.
- `layout: grid` widens the gaps between items stacked in one cell when routes need room.

## [0.2.1] - 2026-12-09

### Changed

- update serde (1.0.229 was yanked)

## 0.2.0 (alpha) - 07-12-2026

### Added

- `zonks_flow::LayoutOptions::refinement` and `zonks::engine::EngineSession::set_layout_refinement`: the layered layout's
  quality passes can be turned off to measure its base layout (on by default; output unchanged).
- `zonks_svg::path::PathBounds` (the bounds of a path from its coordinates) and `zonks_html::label::plain_paragraph`
  are public.
- Looks: `look: cutwork` draws the shared node shapes (flowchart, swimlane, agentflow, state, block, mindmap, C4) from
  the Cutwork symbol set: cut corners and planar edges, BPMN elements at their specified sizes with a caption below,
  icon shapes in a frame. Class, ER and requirement boxes and the architecture and kanban drawings keep their shapes.
- Look `softform` draws the shared node shapes from the Softform symbol set (sculpted curves, a corner curl on the
  process, decision and terminal shapes), as `cutwork` does.
- `zonks::themes()` and `zonks::looks()`, and the WebAssembly `themes()` and `looks()`: the built-in theme and look
  names the configuration accepts. The playground's settings list them (a Look choice next to the theme).
- Looks `relief`, `fillet`, `pixel`, `inline`, `comic`, `weighted` and `askew` draw the default shapes with a rule or
  their own stroke and shadow: an offset shadow (`relief`), every corner rounded (`fillet`), outlines stepped on a 5 px
  grid (`pixel`), bodies as a double rule (`inline`), heavy ink with a hard shadow (`comic`), a hairline heavy below
  and to the right (`weighted`), shapes slanted over a soft shadow with the label upright (`askew`, which docks on and
  makes room for the slanted outline). A redrawn shape is a `<path data-shape="rect">` (its former tag) that keeps its
  tag's stylesheet rules. A look
  is data (`crates/zonks/assets/looks/*.json`) compiled into the engine by `cargo xtask looks`; `default` stays the
  default, and an unknown `look` still draws it. Image nodes (`img`) remain unsupported in every look.

### Fixed

- Node shadows show in the desktop app on Linux: WebKitGTK dropped CSS `drop-shadow()` on SVG shapes in the zoomed
  preview. The looks' shadows and a theme's `drop-shadow()` (graph families and kanban) are SVG filters (`{id}-look-shadow`, `{id}-theme-shadow`) now.
- Kanban section titles no longer overlap the first item: the items start below the title margin (`flowchart.subGraphTitleMargin.top`, 10 by default)
  as the title does.
- Edge labels sit on their routes again: they were moved down by half the subgraph title margins (Mermaid's
  `positionRenderedEdgeLabel`), 5 px with the default `flowchart.subGraphTitleMargin.top` of 10, though the
  layout already places them.
- The label of an invisible link (`~~~`) or of an invisible self-loop takes room in the layout instead of being
  painted over its neighbours.
- With `flowchart.inheritDir`, a nested subgraph without a direction of its own takes the nearest direction a
  subgraph around it states, not the diagram's (flowchart and agentflow).

### Changed

- The layered layout no longer compacts or balances the finished drawing (and drops the `compaction-skipped` and
  `balance-skipped` diagnostics) and orders one layering instead of choosing between two (the dense one only where
  the label-ranked one cannot be placed; `QualityMetrics::exploration_expansions` is gone): drawings may be wider or
  taller and take more bends (still fewer than the base layout), route pairs crossing twice fall and crossings rise
  slightly on average; layouts take about 40 % less time.
- A node that is shorter than its rank and has exactly one visible link to a neighbouring rank moves toward that link inside the
  rank, so the link is drawn straight (nested layouts without lanes).
- Among the layouts it tries, the engine now picks by route pairs crossing more than once, then crossings, bends
  and area, in that order, and a labelled link gets ranks of its own for its label; some diagrams are drawn
  differently.
- `zonks_flow::validate::scene` requires every measured connector label exactly once, also on an invisible
  connector, and `validate::input` names the connector (`edge`, `provenance`) whose minimum span takes a
  layout over its extent.
- The layered layout places each graph once in the Brandes–Köpf alignment whose links run straight most often and
  routes another alignment only where that one fails (about 10 % faster; some diagrams take fewer bends, some a
  crossing more).
- A release build of `zonks-flow` no longer validates the scene it returns (about 5 % of a layout); a debug build
  still does, and a caller that needs the guarantee calls `zonks_flow::validate::scene` itself.
- Work units changed (`--work-budget`, `workBudget`, `last_render_work()`): placement and routing work weigh more and
  cached layout results are charged once, so a layout spends about 1.4 times the units it did and they follow its
  time more closely. A budget sized from the old units may need raising; the default budget is unchanged.
  `zonks_flow::meter::charge` applies the stage weights, `Meter::charge` does not.
- The pinned Mermaid syntax version is now 12.4.1 (`MERMAID_SYNTAX_VERSION`, the WebAssembly `version().mermaidSyntax`
  and the playground's status line).
- Every diagram renders with zonks' `default` look (Mermaid's `neo` look), including the families that defaulted to
  `classic`. Any `look` value (`neo`, `classic`, `handDrawn` or another) is accepted and draws `default`;
  `handDrawnSeed` is accepted and ignored. Drawn elements carry `data-look="default"`, the stylesheet selects
  `[data-look]`, and the class diagram's divider class `neo-line` is now `solid-line`.
- `securityLevel: sandbox` renders as `strict` instead of failing; an unknown level fails in every diagram family (before, only the graph families
  checked it).
- Settings of the wrong type (a numeric string reads as its number) and some out-of-range settings fall back to their defaults, and
  unknown or invalid styles, label markup and collapsible white space are ignored or collapsed, instead of failing
  the render.
- KaTeX (`$$…$$`) in sequence diagrams draws as its raw text.
- A front-matter title on a family that draws none (block, kanban, Ishikawa, mindmap, tree view, treemap, railroad)
  is ignored instead of failing.

### Removed

- `zonks_flow::LayoutOptions::large_layout_connectors` and the layout structure it switched to from 100 connectors
  on (line spacing between the vertices of long links): every diagram is laid out by the same rules. Diagrams
  with 100 or more links are drawn slightly differently and 3 to 22 % faster.
- The `handDrawn` look, and with it the `zonks-svg` `sketch` module and the vendored rough-rs generator.
- `zonks_flow::attribution::CandidateRecord::phase` (feature `attribution`): with one layering ordered there is no
  exploration phase left to name.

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
