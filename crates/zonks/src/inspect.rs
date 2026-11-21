//! The layout inputs, placed geometry, and counters of an inspected render.
//!
//! [`capture`] runs a closure and returns, with its result, every
//! [`Graph`] (the layout input: parsed nodes and edges of the families on
//! the shared graph renderer, groups, services, junctions and edges of architecture diagrams)
//! and every [`Layout`] (the placed geometry, whatever the engine) recorded
//! on this thread meanwhile. Recording never changes a render; without the
//! feature it compiles to nothing, and without an active capture it costs a
//! thread-local check.
use std::cell::RefCell;

#[cfg(any(test, feature = "inspect"))]
thread_local! {
    /// [`with_shared_groups`]'s setting on this thread.
    static SHARED_GROUPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with shared layers on or off for diagrams using zonks-flow's
/// layered placement. With shared layers a linked group joins its parent's
/// layering. The default uses nested groups. Architecture grid placement
/// always uses nested groups. The previous setting is restored afterwards,
/// also when `f` panics. Unstable tooling API (also in the crate's tests).
#[cfg(any(test, feature = "inspect"))]
pub fn with_shared_groups<T>(shared: bool, f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            SHARED_GROUPS.with(|n| n.set(self.0));
        }
    }
    let _restore = Restore(SHARED_GROUPS.with(|n| n.replace(shared)));
    f()
}

/// Whether layered renders on this thread use nested groups.
#[cfg(any(test, feature = "inspect"))]
pub(crate) fn nested_groups() -> bool {
    !SHARED_GROUPS.with(std::cell::Cell::get)
}
#[cfg(not(any(test, feature = "inspect")))]
pub(crate) const fn nested_groups() -> bool {
    true
}

/// What one [`capture`] recorded, in call order.
#[derive(Clone, Debug, Default)]
pub struct Inspection {
    /// The layout inputs (`data4Layout`).
    pub graphs: Vec<Graph>,
    /// The placed layouts, one per laid-out diagram.
    pub layouts: Vec<Layout>,
    /// zonks-flow's own metrics, one per graph it laid out.
    pub flow_metrics: Vec<zonks_flow::QualityMetrics>,
    /// Candidate decisions and phase timings for each zonks-flow layout.
    #[cfg(feature = "trace")]
    pub candidates: Vec<Vec<zonks_flow::attribution::CandidateRecord>>,
}

/// One layout input of a render (`data4Layout`).
#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    /// The renderer's diagram type (`flowchart-v2`, `classDiagram`, ...).
    pub diagram_type: String,
    /// The layout algorithm the renderer chose (`zonks-flow`,
    /// `tidy-tree`, `block`).
    pub layout: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    /// The element id the renderer writes (after the render id prefix), when
    /// it differs from `id`.
    pub dom_id: Option<String>,
    pub parent: Option<String>,
    pub is_group: bool,
    pub shape: String,
    pub has_label: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub id: String,
    pub start: String,
    pub end: String,
    pub invisible: bool,
    pub has_label: bool,
    /// The minimum rank span (`---->`), when the edge sets one.
    pub minlen: Option<f64>,
}

/// One placed graph.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// The layout that placed it (`zonks-flow`, `tidy-tree`, `block`).
    pub engine: String,
    pub nodes: Vec<PlacedNode>,
    pub edges: Vec<PlacedEdge>,
}

/// A node's box, centred on `x`, `y`.
#[derive(Clone, Debug, Default)]
pub struct PlacedNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// A group (subgraph, cluster, compound): it contains other nodes.
    pub group: bool,
    /// The group it is a direct member of, as an index into
    /// [`Layout::nodes`].
    pub parent: Option<usize>,
    /// A group's top title across the flow: its centre x and measured width
    /// (`None` where the family paints no top title from the placement).
    pub title: Option<(f64, f64)>,
}

/// An edge's placed route.
#[derive(Clone, Debug, Default)]
pub struct PlacedEdge {
    /// The route's points before curving.
    pub points: Vec<(f64, f64)>,
    /// The end nodes, as indices into [`Layout::nodes`].
    pub from: Option<usize>,
    pub to: Option<usize>,
    /// The centre label's box (centre `x`, `y`, `width`, `height`).
    pub label: Option<(f64, f64, f64, f64)>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Inspection>> = const { RefCell::new(None) };
}

/// The advance of `text` (one run) in the CSS font `families` at `weight`,
/// italic or not, `size` px, as the text layout measures it with
/// `fonts` (`None` when no supplied face covers it): what the checker reads
/// from the SVG text labels.
pub fn text_advance(fonts: &crate::fonts::FontSet, font: (&str, u16, bool, f64), text: &str) -> Option<f64> {
    let (families, weight, italic, size) = font;
    let book = fonts.book().ok()?;
    let face = book.font_or_standard(families, weight, italic, size).ok()?;
    crate::text::measure::advance(&book, face, text).ok()
}

/// Runs `f` and returns its result with everything the renders on this
/// thread recorded meanwhile. Nested captures each see their own records;
/// the outer capture is restored even when `f` panics.
pub fn capture<T>(f: impl FnOnce() -> T) -> (T, Inspection) {
    struct Restore(Option<Option<Inspection>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(outer) = self.0.take() {
                ACTIVE.with(|a| *a.borrow_mut() = outer);
            }
        }
    }
    let outer = ACTIVE.with(|a| a.borrow_mut().replace(Inspection::default()));
    let mut restore = Restore(Some(outer));
    let value = f();
    let outer = restore.0.take().expect("set above");
    let inspection = ACTIVE.with(|a| std::mem::replace(&mut *a.borrow_mut(), outer));
    (value, inspection.unwrap_or_default())
}

/// Builds and stores a record when a capture is active. `build` runs
/// without the thread-local borrowed, so it may render (and record) itself.
fn record<R>(build: impl FnOnce() -> R, store: impl FnOnce(&mut Inspection, R)) {
    if !cfg!(any(test, feature = "inspect")) || ACTIVE.with(|a| a.borrow().is_none()) {
        return;
    }
    let value = build();
    ACTIVE.with(|a| {
        if let Some(inspection) = a.borrow_mut().as_mut() {
            store(inspection, value);
        }
    });
}

/// Records the layout input `graph` builds.
pub(crate) fn record_graph(graph: impl FnOnce() -> Graph) {
    record(graph, |i, g| i.graphs.push(g));
}

/// Records the placed layout `layout` builds.
pub(crate) fn record_layout(layout: impl FnOnce() -> Layout) {
    record(layout, |i, l| i.layouts.push(l));
}

/// Records zonks-flow's metrics of a layout.
pub(crate) fn record_metrics(metrics: impl FnOnce() -> zonks_flow::QualityMetrics) {
    record(metrics, |i, m| i.flow_metrics.push(m));
}

/// Records the decisions made during one layout when a capture is active.
#[cfg(feature = "trace")]
pub(crate) fn record_candidates(result: &zonks_flow::LayoutResult) {
    record(|| result.attribution.clone(), |i, candidates| i.candidates.push(candidates));
}

/// Records the shared renderer's layout data.
pub(crate) fn record_data(diagram_type: &str, layout: &str, data: &crate::diagrams::graph::data::LayoutData) {
    record_graph(|| Graph {
        diagram_type: diagram_type.into(),
        layout: layout.into(),
        nodes: data
            .nodes
            .iter()
            .map(|n| Node {
                id: n.id.clone(),
                dom_id: n.dom_id.clone(),
                parent: n.parent_id.clone(),
                is_group: n.is_group,
                shape: n.shape.clone(),
                has_label: !n.label.trim().is_empty(),
            })
            .collect(),
        edges: data
            .edges
            .iter()
            .map(|e| Edge {
                id: e.id.clone(),
                start: e.start.clone(),
                end: e.end.clone(),
                invisible: e.thickness.as_deref() == Some("invisible"),
                has_label: !e.label.trim().is_empty(),
                minlen: e.minlen,
            })
            .collect(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(engine: &str) -> Layout {
        Layout {
            engine: engine.into(),
            ..Default::default()
        }
    }

    #[test]
    fn records_only_inside_a_capture() {
        record_layout(|| unreachable!("no capture is active"));
        let ((), inspection) = capture(|| record_layout(|| layout("test")));
        assert_eq!(inspection.layouts.len(), 1);
        assert_eq!(inspection.layouts[0].engine, "test");
        assert!(inspection.graphs.is_empty());
    }

    #[test]
    fn builders_may_record_and_captures_nest() {
        let ((), outer) = capture(|| {
            record_layout(|| {
                // A builder that records while the outer record is pending.
                record_layout(|| layout("inner"));
                layout("outer")
            });
            let ((), nested) = capture(|| record_layout(|| layout("nested")));
            assert_eq!(nested.layouts.len(), 1);
        });
        let engines: Vec<&str> = outer.layouts.iter().map(|l| l.engine.as_str()).collect();
        assert_eq!(engines, ["inner", "outer"]);
    }

    #[test]
    fn a_panic_restores_the_outer_capture() {
        let ((), outer) = capture(|| {
            let caught = std::panic::catch_unwind(|| {
                capture(|| {
                    record_layout(|| layout("lost"));
                    panic!("render failed");
                })
            });
            assert!(caught.is_err());
            record_layout(|| layout("kept"));
        });
        let engines: Vec<&str> = outer.layouts.iter().map(|l| l.engine.as_str()).collect();
        assert_eq!(engines, ["kept"]);
        record_layout(|| unreachable!("the capture ended"));
    }
}
