# Test fixtures

Expectations the unit tests compare against, recorded from the pinned mermaid.js 12.2.0 and its libraries (Langium, stylis, DOMPurify, KaTeX,
Rough.js) in Chromium 151; they are not regenerated.
`mermaid-stylesheets.json` holds the upstream stylesheet of every style module under two site configurations. The
`cases`/`tests` fixtures carry the case sources they were recorded for.

`fonts/` holds the faces the MathML captures were measured with that the Liberation default set lacks: DejaVu Sans and
Serif (`fonts-dejavu-core`) and Noto Sans Math (`fonts-noto-core`, SIL OFL 1.1), unmodified from Debian bookworm;
the `.copyright` files are the packages' license notices. The native measurement is compared with the MathML
captures only horizontally (advances), within a pixel.
