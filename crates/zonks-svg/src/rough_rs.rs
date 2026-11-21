//! rough-rs 0.1.0 (MIT, `rough_rs/LICENSE`), vendored: a Rust port of
//! rough.js 4.6.6's generator (lines, rectangles, ellipses, circles,
//! polygons and SVG paths), reduced to the hachure and solid fills, as its
//! `svg_path` feature without `rand` built it. Seeded output follows rough.js; without
//! a seed the random source is 0. [`crate::sketch`] is its only user. Its
//! transcendental math goes through `zonks_num::math` (libm), the same
//! on every platform.
pub mod core;
pub mod generator;
pub mod geometry;
pub mod math;
pub mod renderer;

pub(crate) use self::core::{Config, Drawable, OpSet, OpSetType, OpType, Options, ShapeType};
pub(crate) use self::generator::Generator;
