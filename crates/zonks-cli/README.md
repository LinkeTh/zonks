# zonks (command line)

The `zonks` binary renders Mermaid diagrams to SVG with the `zonks` library: it loads the inputs into
`zonks::Options`, calls `render_with` once and writes the result, or rasterizes it to PNG. It runs no browser or
JavaScript.

```sh
cargo build -p zonks-cli --profile dist   # the shipped binary (LTO): target/dist/zonks
zonks render diagram.mmd -o diagram.svg
zonks render diagram.mmd -o diagram.png --scale 2
printf 'flowchart LR; A --> B' | zonks render > diagram.svg
zonks detect diagram.mmd                  # prints e.g. flowchart-v2
```

The bundled fonts are Noto Sans, Noto Serif and Noto Sans Mono (Latin, Greek and Cyrillic; `Arial`, `Helvetica`,
`Arimo`, `Liberation Sans`, `Times`, `Courier` and the generic families resolve to them). The binary also bundles Noto coverage fallbacks (math
symbols, emoji, symbols, Arabic, Devanagari, Hebrew, Coptic and a CJK subset; 3.7 MiB, see
`crates/zonks/assets/fonts/noto/README.md`; cargo feature `fallback-fonts`, on by default, formerly `noto`). Built
without them (`--no-default-features --features png`), such characters draw as the missing glyph with a
`missing-glyph` warning unless `--font` supplies a font covering them.

## `zonks render [INPUT]`

`INPUT` is a Mermaid source file, `-` (the default) reads stdin. Front matter and `%%{init}%%` directives work as in
Mermaid.

| Option                    | Meaning                                                                                                                                                                                                                                                                                                                                                                                                 |
|---------------------------|---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `-o, --output FILE`       | Output file; `-` (the default) writes stdout. Files are replaced atomically. On Unix, an existing regular file keeps its mode bits. A failed render writes nothing.                                                                                                                                                                                                                                |
| `-f, --format svg\|png`   | Output format; by default PNG for an output file ending in `.png` (any case), else SVG (also on stdout)                                                                                                                                                                                                                                                                                                 |
| `--scale FACTOR`          | PNG pixels per SVG pixel, above 0 and at most 16 (default 1); PNG output only                                                                                                                                                                                                                                                                                                                           |
| `-c, --config FILE`       | Mermaid configuration, a JSON object as `mermaid.initialize` takes it                                                                                                                                                                                                                                                                                                                                   |
| `-t, --theme NAME`        | Native palettes include `zonks`, `yeti`, `nord`, `dracula`, `tokyo-night`, `catppuccin`, `hornet`, and `phosphor`. Append `-dark` for the dark variant. Overrides the configuration file's `theme`                                                                                                                                                                                                      |
| `--container-colors`      | Colours each container (subgraph, composite state, lane, system boundary, composite block) from the native palette (`containerColors: true`); overrides the configuration file's setting                                                                                                                                                                                                                |
| `-b, --background COLOR`  | Background colour (a CSS Color 4/5 colour: name, `transparent`, `#` hex, `rgb()`, `hsl()`, `oklch()`, `color-mix()`, …; PNG output paints `rgb()`/`hsl()` only); defaults to the palette canvas for native themes and transparent for Mermaid themes                                                                                                                                                                                                                  |
| `--font FILE`             | TrueType/OpenType font file, repeatable; replaces the bundled fonts entirely                                                                                                                                                                                                                                                                                                                            |
| `--id ID`                 | The SVG's `id` and the prefix of its generated ids (default `mermaid`): an XML name of ASCII letters, digits, `_-.:`                                                                                                                                                                                                                                                                                    |
| `--width PX`              | Layout width where a diagram needs one: gantt charts without `gantt.useWidth` (default 1200), C4 wrapping (default 1440)                                                                                                                                                                                                                                                                                |
| `--no-embed-fonts`        | Leave the fonts out of SVG output. By default it embeds the faces the text uses, subset to the characters drawn, as `@font-face` rules, so viewers without them draw the text as laid out; PNG output never embeds them                                                                                                                                                                                                                                                                                             |
| `--icon-pack [NAME=]FILE` | An Iconify JSON icon set (e.g. an `@iconify-json/*` package's `icons.json`), registered under `NAME` (lowercase letters, digits, `-`) or else the set's `prefix`; repeatable. No icons are bundled: Font Awesome labels (`fa:fa-user`, `fab:fa-github`) need Font Awesome Free's `fa7-solid`, `fa7-regular`, `fa7-brands` sets or a set named by the label's prefix, Icon packs |

`SOURCE_DATE_EPOCH` (seconds since the Unix epoch) pins the clock that date-relative output reads (gantt's today
marker); unset or empty, the system clock is used. Sources and configuration files are read up to 1 MiB, font
files up to 64 MiB, icon sets up to 16 MiB together (at most 64, their expanded icon data up to 16 MiB; a pack name given twice fails) (also from
pipes and devices).

### PNG output

PNG output rasterizes the rendered SVG with [resvg](https://github.com/linebender/resvg) (cargo feature `png`, on
by default; without it `--format png` fails). The text is drawn with the render's own fonts (the bundled set, the
Noto fallbacks when built with them, or the `--font` files) and never with system fonts, so a character those
fonts lack draws as a missing glyph, where a browser showing the SVG would fall back to a system font. Each glyph
comes from the face the layout measured it with: a label line that draws with more than one face (`→` from Noto Sans
Math in a Noto Sans label, Arabic, Devanagari, emoji sequences) is split into one positioned run per face
(`zonks::split_text_by_face`), as resvg's own fallback would shape the whole line in one fallback face. The SVG
carries its colours as presentation attributes; before rasterizing, what is left of a stylesheet (a `themeCSS` rule
zonks could not resolve) is resolved into each element's `style` attribute (`zonks::inline_styles`; resvg matches
only part of CSS's selectors), a filter that references no `<filter>` element is dropped, as browsers
ignore it, and `rem` lengths (which resvg does not read) become px against the page root's 16 px. Images embedded as `data:` URIs (PNG, JPEG, GIF, WebP) are drawn; linked images are not loaded: a diagram with one (an `<img>` in a label or an image shape with a URL) fails for PNG output. The root's
background colour (`--background`, or the native palette's canvas) fills the image; without one it is
transparent. A colour usvg cannot paint exactly (`hwb()`, `lab()`, `lch()`, `oklab()`, `oklch()`, `color()`,
`color-mix()`, relative colours, `none` channels) fails for PNG output. Images above 67,108,864 pixels (256 MiB in memory) fail: lower `--scale`.

## `zonks detect [INPUT]`

Prints the diagram type Mermaid's detectors assign (`flowchart-v2`, `sequence`, `stateDiagram`, …) without rendering.
Malformed front matter or directives fail as in a render. Detection does not mean the diagram renders.

## Exit status and errors

0 on success, 1 when the input fails (a parse error, an unsupported feature, unreadable files; the message is the
library's `RenderError` text after `error: `), 2 for usage errors. Inputs the engine does not implement fail
explicitly; no fallback renderer is used.
