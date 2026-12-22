# Test fixtures

Expectations the unit tests compare against, recorded from the pinned mermaid.js 12.2.0 and its libraries (Langium, stylis, DOMPurify, KaTeX,
Rough.js) in Chromium 151; they are not regenerated. The MathML measurements (`mathml-metrics.json`, `mathml-ink.json`,
`mathml-extended.json`, `mathml-depth.json`, `mathml-padded.json`, `mathml-forms.json`, `mathml-units.json`) are the exception: [`tools/chromium-captures`](../../../tools/chromium-captures/README.md)
measures them again in Chromium 159 with the bundled Noto Serif and the faces below (`mathml-labels.json`, KaTeX's
MathML, is not font-dependent).
`mermaid-stylesheets.json` holds the upstream stylesheet of every style module under two site configurations.
`mermaid-config-keys.json` holds Mermaid 12.4.1's `configKeys` (the keys directives keep), captured in Chromium 159 with
`tools/chromium-captures/capture.mjs config`. The `cases`/`tests` fixtures carry the case sources they were recorded for.

`fonts/` holds the math faces the bundled set lacks, unmodified: DejaVu Sans and Serif (`fonts-dejavu-core`) and Noto
Sans Math (`fonts-noto-core`, SIL OFL 1.1) from Debian bookworm, after the bundled Noto Serif in the MathML captures'
family list (`math::fixture_fonts`). The `.copyright` files are the packages' license notices. The fixtures are not
part of the published crate. The native measurement is compared with the MathML captures only horizontally (advances),
within a pixel.

`embedded/` holds Mermaid 13.0.0's end-to-end cases of embedded diagram blocks (`e2e/diagrams/flowchart/*/embedded`,
`e2e/diagrams/state-diagram-v2/baseline/embedded`, MIT), unmodified: every one renders.
