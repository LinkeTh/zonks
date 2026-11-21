//! Deterministic layered and grid layout of measured graphs.
//!
//! The caller resolves syntax and measures text. This crate owns numerical layout,
//! routing, and validation; it does not depend on a renderer or host services.
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

// The attribution's types and recording code are compiled in both builds
// (`recorder`: without the feature nothing runs them); they are public
// with the feature.
#[cfg(feature = "attribution")]
pub mod attribution;
#[cfg(not(feature = "attribution"))]
mod attribution;
pub mod diagnostics;
pub mod geometry;
mod hierarchy;
pub mod meter;
pub mod model;
pub mod validate;

pub use diagnostics::{Diagnostic, LayoutError, LayoutFeedback, QualityMetrics, RoutingMethods};
pub use geometry::{Insets, Point, Rect, Size};
pub use model::*;

mod ix;
mod order;
mod place;
mod rank;
mod recorder;

mod attach;
mod border;
mod components;
mod engine;
mod labels;
mod route;
mod routing;
mod scope;
mod select;
pub use components::layout;

mod spacing;

mod terminals;

mod repair;

mod spatial;

mod alignment;

mod ancestry;

mod channel;

mod clusters;

mod docks;

mod flat;

mod grow;
