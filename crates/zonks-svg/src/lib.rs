//! Shared SVG building blocks of the zonks renderer: surface attributes
//! and number spelling, CSSOM numbers, path bounds and lengths,
//! d3 curves and arcs, Rough.js shapes and XML escaping. No diagram
//! parsing or rendering.
//!
//! - [`common`]: number spelling, `id`/`xlink` attributes.
//! - [`values`]: CSSOM serialization of style numbers.
//! - [`Bounds`], [`path`]: `getBBox()` boxes and exact path bounds (curve
//!   extrema of the private `bezier`, ported from kurbo).
//! - [`path_length`]: `getTotalLength()` of lines, Béziers and basis paths.
//! - [`curves`], [`d3_arc`]: d3-shape's basis curve and `arc()`.
//! - [`ids`]: one SVG's element ids, unique with repeated or look-alike
//!   source ids.
//! - [`sketch`]: seeded Rough.js shapes, on the vendored rough-rs
//!   generator (the private `rough_rs`).
//! - [`escape`]: XML escaping.
//!
//! Curve, arc and arc-length math (`bezier`) takes its transcendental
//! functions from `zonks_num::math` (`libm`), so it is the same on every
//! platform whatever features other crates enable; `svgtypes` only parses
//! path data here, which needs none.
mod bezier;
mod bounds;
pub mod common;
pub mod curves;
pub mod d3_arc;
pub mod ids;
pub mod path;
pub mod path_length;
mod rough_rs;
pub mod sketch;
pub mod values;
pub use bounds::Bounds;
/// Escape text for XML attribute and character data.
pub fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
