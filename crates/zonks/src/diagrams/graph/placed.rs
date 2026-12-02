//! The layout result the painter reads, independent of the engine: placed
//! nodes and edge routes in data order, plus the shapes' `intersect`
//! functions (edge ends on a node outline), shared by the graph families,
//! C4, block and the tree layouts.
use super::measure::Outline;

mod intersect;
#[cfg(test)]
mod tests;

pub(crate) use intersect::intersect_outline;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct P {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

const fn p(x: f64, y: f64) -> P {
    P { x, y }
}

/// A node after layout.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlacedNode {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// A group's title centre across its top, where the layout places it
    /// (`None`: centred on the node, as Mermaid places it).
    pub(crate) title_x: Option<f64>,
    /// How far the layout grew a node beyond the outline it was given, in
    /// width and height (zonks-flow's node growth; zero for groups and in
    /// the layouts that never grow a node).
    pub(crate) grown: (f64, f64),
}

impl PlacedNode {
    /// The x a group's top title is centred on.
    pub(crate) fn title_centre(&self) -> f64 {
        self.title_x.unwrap_or(self.x)
    }
}

/// An edge after layout: its route, label centre and curve.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlacedEdge {
    pub(crate) points: Vec<P>,
    pub(crate) x: Option<f64>,
    pub(crate) y: Option<f64>,
    pub(crate) curve: &'static str,
    /// The corner radius of a `rounded` curve.
    pub(crate) radius: f64,
    /// The points `data-points` records when they differ from `points`.
    pub(crate) data_points: Option<Vec<P>>,
    /// `terminalLabelCenters`, by `terminalLabelSizes` key, in insertion
    /// order.
    pub(crate) terminal_centers: Vec<(&'static str, P)>,
}

/// V8's `Math.hypot` (Kahan-compensated sum of squares scaled by the
/// largest magnitude).
pub(crate) fn hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    if a.is_infinite() || b.is_infinite() {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    let max = a.max(b);
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0_f64, 0.0_f64);
    for v in [a, b] {
        let n = v / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// A measured node as the layout reads it: the shape outline (`None` for
/// groups) and the measured size (for groups the title's `labelBBox`).
pub(crate) struct NodeInput {
    pub(crate) outline: Option<Outline>,
    pub(crate) size: (f64, f64),
    /// The layout keeps the size (`flow::NodeMeasurement::fixed_size`).
    pub(crate) fixed_size: bool,
}

/// The layout result: nodes and edges in data order and the paint order.
pub(crate) struct Placed {
    pub(crate) nodes: Vec<PlacedNode>,
    pub(crate) edges: Vec<PlacedEdge>,
    pub(crate) order: Vec<usize>,
    /// zonks-flow's own quality metrics.
    pub(crate) metrics: Option<zonks_flow::QualityMetrics>,
}
