//! Swimlane diagrams on zonks-flow's lane mode: the layout data's
//! top-level subgraphs become lanes (`swimlane` clusters), nodes outside
//! every subgraph go to a default lane, as `prepareSwimlaneLayout` does; the
//! painter then draws the lanes from the placed boxes (`paint::lanes`).
use super::data::{LayoutData, LayoutNode};
use super::measure::{LabelBox, Measure};
use super::placed::PlacedNode;
use anyhow::Result;
use serde_json::Value;

/// What the painter needs beyond the shared layout result.
pub(crate) struct Extras {
    /// Per node: `direction` and `swimlaneContentTop` of a lane.
    pub(crate) lanes: Vec<Option<Lane>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Lane {
    pub(crate) direction: Option<String>,
    pub(crate) content_top: Option<f64>,
    /// The title as the layout measured and reserved it (unwrapped; `None`:
    /// no title), drawn so within the placed box.
    pub(crate) title: Option<LabelBox>,
}

/// The lane Mermaid adds for nodes outside every subgraph.
pub(crate) const DEFAULT_LANE: &str = "__swimlane_default__";

/// The space between a horizontal lane's rotated title and its strip's
/// edges (`clusters/swimlane.js`: 4px on each side).
pub(crate) const STRIP_PADDING: f64 = 8.0;

/// `data` with its lanes: top-level subgraphs become `swimlane` clusters and
/// nodes outside every subgraph join the default lane, appended last (the
/// lanes stand in reverse data order: the default lane first).
pub(crate) fn prepare(data: &mut LayoutData, config: &Value) -> Result<()> {
    for node in data.nodes.iter_mut().filter(|n| n.parent_id.is_none()) {
        if node.is_group {
            node.shape = "swimlane".into();
        }
    }
    let loose: Vec<usize> = (0..data.nodes.len())
        .filter(|&i| !data.nodes[i].is_group && data.nodes[i].parent_id.is_none())
        .collect();
    if loose.is_empty() {
        return Ok(());
    }
    // A top-level subgraph with the default lane's identity is that lane
    // (with its title and styles), as `prepareLayoutForSwimlanes` reuses it.
    // Mermaid makes an ordinary node or nested subgraph of that name its own
    // lane and recurses without end; zonks gives the lane a fresh id instead.
    let taken = |id: &str| data.nodes.iter().find(|n| n.id == id);
    let reuse = taken(DEFAULT_LANE).is_some_and(|n| n.is_group && n.parent_id.is_none());
    let mut lane = DEFAULT_LANE.to_owned();
    for k in 1.. {
        if reuse || taken(&lane).is_none() {
            break;
        }
        lane = format!("{DEFAULT_LANE}{k}");
    }
    let color_index = data.nodes.iter().filter_map(|n| n.color_index).max().map_or(0, |c| c + 1);
    for i in loose {
        data.nodes[i].parent_id = Some(lane.clone());
    }
    if reuse {
        return Ok(());
    }
    data.nodes.push(LayoutNode {
        dom_id: Some(lane.clone()),
        id: lane,
        is_group: true,
        shape: "swimlane".into(),
        padding: Value::from(20),
        look: config.get("look").cloned(),
        color_index: Some(color_index),
        ..LayoutNode::default()
    });
    Ok(())
}

/// Whether node `node` of the prepared data is a lane.
pub(crate) fn is_lane(node: &LayoutNode) -> bool {
    node.is_group && node.parent_id.is_none()
}

/// Each lane's title as the lane painter draws it, measured unwrapped (the
/// layout reserves it, the painter draws it unchanged); `None` without one.
pub(crate) fn titles(measure: &Measure, data: &LayoutData) -> Result<Vec<Option<LabelBox>>> {
    data.nodes
        .iter()
        .map(|node| {
            if is_lane(node) {
                measure.markdown_cluster_title(node, f64::INFINITY)
            } else {
                Ok(None)
            }
        })
        .collect()
}

/// The painter's lane data: per lane its orientation (`LR` draws the title
/// as a rotated strip on the left, otherwise a band on top), its title as
/// the layout measured it (`titles`) and, on top, where its content starts
/// below the title.
pub(crate) fn extras(data: &LayoutData, nodes: &[PlacedNode], titles: &[Option<LabelBox>], horizontal: bool) -> Extras {
    let lanes = data
        .nodes
        .iter()
        .zip(nodes)
        .zip(titles)
        .map(|((node, placed), title)| {
            let height = title.as_ref().map_or(0.0, |t| t.height);
            is_lane(node).then(|| Lane {
                direction: Some(if horizontal { "LR" } else { "TB" }.into()),
                content_top: Some(placed.y - placed.height / 2.0 + height),
                title: title.clone(),
            })
        })
        .collect();
    Extras { lanes }
}

#[cfg(test)]
mod tests {
    use crate::engine::EngineSession;

    /// The SVG, or the error's message.
    fn render(source: &str) -> Result<String, String> {
        let mut session = EngineSession::new(crate::fonts::default());
        session.initialize(Some(&serde_json::json!({})));
        session.render_svg(source, "s").map_err(|e| e.message)
    }

    /// The numeric attribute `name` of every element starting with `tag`.
    fn attributes(svg: &str, tag: &str, name: &str) -> Vec<f64> {
        svg.match_indices(tag)
            .map(|(at, _)| {
                let rest = &svg[at..];
                let element = &rest[..rest.find('>').unwrap()];
                let key = format!(" {name}=\"");
                let start = element.find(&key).unwrap() + key.len();
                let value = &element[start..];
                value[..value.find('"').unwrap()].parse().unwrap()
            })
            .collect()
    }

    /// A lane title wider than its lane is drawn as the layout measured it
    /// (unwrapped), inside the placed box: every lane keeps the layout's
    /// extent along the flow, with no lane widened past its neighbours.
    #[test]
    fn lane_titles_are_drawn_within_the_placed_lanes() {
        let long = "A lane title much wider than everything inside its lane";
        for direction in ["TB", "LR"] {
            let svg = render(&format!(
                "swimlane-beta {direction}\nsubgraph L1 [{long}]\n  A\nend\nsubgraph L2 [B]\n  B\nend\n"
            ))
            .unwrap();
            assert!(svg.contains(long), "{direction}: the title wraps");
            let tag = "<rect class=\"swimlane-title\"";
            let (xs, widths) = (attributes(&svg, tag, "x"), attributes(&svg, tag, "width"));
            let (ys, heights) = (attributes(&svg, tag, "y"), attributes(&svg, tag, "height"));
            assert_eq!(xs.len(), 2, "{direction}");
            if direction == "LR" {
                // Lanes stacked across: one left edge, one title strip.
                assert!((xs[0] - xs[1]).abs() < 1e-6, "{direction}: {xs:?}");
                assert!((widths[0] - widths[1]).abs() < 1e-6, "{direction}");
                let bodies = "<rect class=\"swimlane-body\"";
                let (bx, bw) = (attributes(&svg, bodies, "x"), attributes(&svg, bodies, "width"));
                assert!((bx[0] + bw[0] - bx[1] - bw[1]).abs() < 1e-6, "{direction}");
            } else {
                // Lanes side by side: the first ends where the second starts.
                assert!((ys[0] - ys[1]).abs() < 1e-6, "{direction}: {ys:?}");
                assert!((heights[0] - heights[1]).abs() < 1e-6, "{direction}");
                let (a, b) = if xs[0] < xs[1] { (0, 1) } else { (1, 0) };
                assert!((xs[a] + widths[a] - xs[b]).abs() < 1e-6, "{direction}: {xs:?} {widths:?}");
            }
        }
    }

    /// A top-level subgraph named like the default lane is that lane: loose
    /// nodes join it, and it keeps its title; an ordinary node or a nested
    /// subgraph of that name leaves the lane a fresh id.
    #[test]
    fn an_existing_default_lane_takes_the_loose_nodes() {
        let svg =
            render("swimlane-beta TB\nsubgraph __swimlane_default__ [Others]\n  B\nend\nsubgraph L [Lane]\n  C\nend\nA --> B\nB --> C\n").unwrap();
        assert!(svg.contains("Others"));
        assert_eq!(svg.matches("<rect class=\"swimlane-title\"").count(), 2);
        let svg = render("swimlane-beta TB\n__swimlane_default__ --> A\n").unwrap();
        assert!(svg.contains("id=\"__swimlane_default__1\""), "{svg}");
        let svg = render("swimlane-beta TB\nsubgraph L\n  subgraph __swimlane_default__\n    B\n  end\nend\nA --> B\n").unwrap();
        assert_eq!(svg.matches("<rect class=\"swimlane-title\"").count(), 2, "{svg}");
    }
}
