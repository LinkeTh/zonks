# Chromium captures

`capture.mjs` measures in headless Chromium the reference values that zonks' unit tests compare against, with the
bundled Noto faces (`crates/zonks/assets/fonts/core`) and the math fixture faces (`crates/zonks/fixtures/fonts`). Each
face is loaded through `@font-face` from the repository, under explicit family names (`Noto Sans`, and `arial`,
`trebuchet ms`, `verdana`, `Open Sans`, `courier` mapped to the bundled faces as zonks maps them), so no host font
takes part; every run checks with the DevTools call `CSS.getPlatformFontsForNode` that each measured or drawn text node
used only those faces, and fails otherwise. Mermaid text hidden after its measurement (treemap labels with
`display: none`) has no layout and is not checked.

```sh
cd tools/playground && bun install            # playwright-core (or set PLAYWRIGHT_FROM to a directory that has it)
node tools/chromium-captures/capture.mjs math    # rewrites crates/zonks/fixtures/mathml-{metrics,ink,extended,depth,padded,forms,units}.json
node tools/chromium-captures/capture.mjs probes  # prints the text and Mermaid probes as JSON
node tools/chromium-captures/capture.mjs config  # rewrites crates/zonks/fixtures/mermaid-config-keys.json
```

Environment: `CHROMIUM` (default `/usr/bin/chromium`), `MERMAID` (default
`../zonks-suite/web/vendor/mermaid-12.4.1.min.js.gz` next to the main checkout; set it in a worktree), `OUT_DIR`
(`math` and `config` write there instead of the fixtures), `FILES` (`math`: a comma-separated subset), `ONLY` (`probes`: only the
Mermaid probes whose name contains it). The page is 1600 × 1000 px, so treemaps render at scale 1.

- `math` keeps each case's MathML (`measurement.xml`, KaTeX's output, font-independent) and measures it again in two
  fresh pages, which must agree (`attempts` holds both hashes): every element's box relative to the `<math>` element,
  the tokens' platform fonts, and for `mathml-ink.json` the canvas `measureText` ink of each element's text. The math
  family is Noto Serif (regular), DejaVu Sans, DejaVu Serif, Noto Sans Math, the order of `math::fixture_fonts`.
- `config` writes Mermaid's `configKeys`: `keyify` of `mermaidAPI.defaultConfig` (`src/defaultConfig.ts`, repeated in
  the page because the bundle does not export it; it skips keys whose value is an array). No fonts take part.
- `probes` measures the plain HTML cases of `text::measure::tests` (16px Noto Sans; line boxes, the left edge of each
  line of a centred `display: table` box, tab stops), the MathML layouts quoted in `math::layout::tests`, the math
  spaces' advances in a face with and one without their glyphs (`math::metrics::tests`), and renders
  Mermaid 12.4.1 for the ER, treemap (`engine::tests::families`) and use case (`tests.rs`) tests. The tests quote
  the numbers; the probe list names the test each probe is for.

Measured with Chromium 159 (Arch Linux). Checked against the earlier captures (made with the fonts zonks bundled
before Noto, in Chromium 151 with host fonts): the same faces per token, every horizontal value within 0.9 px and the
plain HTML and Mermaid probes equal; vertical values and canvas ink differ by up to a pixel or more (rasterized ink and
rounded line metrics), which the tests compare only loosely.
