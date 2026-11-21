# zonks-svg

Shared SVG building blocks of the zonks renderer, so that native code writes and measures SVG as
Mermaid does in the reference browser. No diagram parsing or rendering.

It owns:

- `common`: `String(number)` for attributes (from `zonks-num`), `id`/`xlink` attributes.
- `values`: CSSOM serialization of style numbers (six significant digits).
- `Bounds` and `path`: `getBBox()` boxes and exact path bounds (line, Bézier and arc extrema; the private `bezier` ports kurbo's curve math).
- `path_length`: `getTotalLength()` of lines, Béziers and basis paths (f64, kurbo's adaptive arc lengths, ported).
- `curves`, `d3_arc`: d3-shape's basis curve and `arc()`.
- `sketch`: seeded Rough.js shapes, on rough-rs 0.1.0 (vendored as the private `rough_rs` module with its MIT license, its math on libm).
- `ids`: one SVG's element id allocator (source ids reserved first, so repeats' suffixes and derived ids never collide).
- `escape()`: XML escaping.

Arc centres, angles, extrema and arc lengths take their transcendental functions from `zonks_num::math` (`libm`), not
the platform's math, whatever features other crates enable (the CLI's PNG output builds `svgtypes` with `std`);
`svgtypes` itself only parses path data here, which needs no transcendental math.

The tests compare with Chromium and Rough.js captures checked in under `fixtures/`.
