//! zonks for JavaScript hosts (browsers, Workers, Node) as WebAssembly.
//!
//! [`api`] is the host-free boundary: render options and results as JSON,
//! the same on every target. [`bindings`] exports it through wasm-bindgen and
//! supplies what only the host has: the clock when the caller does not pin
//! it, and the panic message on the console.
//!
//! The fonts are the host's: the build bundles none unless asked
//! (`bundled-fonts`), and the host passes its files in (`setFonts`). A
//! `Renderer` keeps one engine session with its fonts, icon packs and
//! caches across renders; the free `render` runs each render in a fresh
//! session, as [`zonks::render_with`] does. Both render the same bytes
//! for the same inputs.
pub mod api;
pub mod bindings;
