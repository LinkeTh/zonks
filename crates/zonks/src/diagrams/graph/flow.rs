//! The zonks-flow adapter. Parsing, fonts, labels, styles and painting stay shared.
use super::{
    data::LayoutData,
    layout::{Item, ItemKind},
    measure::Outline,
    placed::{P, Placed, PlacedEdge, PlacedNode},
};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;
use zonks_flow as flow;

/// Both adapters number nodes as they build a fresh graph, so each ID is
/// inserted once and needs no replacement lookup.
pub(crate) fn append_node(graph: &mut flow::MeasuredGraph, node: flow::Node, measurement: flow::NodeMeasurement) {
    graph.semantic.nodes.push(node);
    graph.nodes.push(measurement);
}

/// Index placements by their adapter-assigned dense IDs. Some kinds (such
/// as groups or edge labels) may be entirely absent.
pub(crate) fn indexed<'a, T>(entries: &'a [T], len: usize, id: impl Fn(&T) -> usize) -> impl Fn(usize) -> Option<&'a T> {
    let mut by_id = if entries.is_empty() { vec![] } else { vec![None; len] };
    for entry in entries {
        by_id[id(entry)] = Some(entry);
    }
    move |i| by_id.get(i).copied().flatten()
}

/// The measured graph of `items` (without edges): in lane mode the lanes
/// first, in their order.
pub(super) fn graph(data: &LayoutData, items: &[Item], lanes: &[usize]) -> flow::MeasuredGraph {
    let mut graph = flow::MeasuredGraph::default();
    let declared = lanes
        .iter()
        .copied()
        .chain((0..items.len()).filter(|&i| lanes.is_empty() || !super::lanes::is_lane(&data.nodes[i])));
    for i in declared {
        let item = &items[i];
        let id = i as u32;
        let parent = item.parent.map(|p| flow::GroupId(p as u32));
        let label = data.nodes[i].label.clone();
        match &item.kind {
            ItemKind::Group { title, padding, direction } => {
                let mut group = flow::Group::new(id);
                group.parent = parent;
                group.label = label;
                // The engine ignores the direction of a subgraph linked to
                // the outside, as Mermaid does.
                group.direction = *direction;
                let mut m = flow::GroupMeasurement::new(id);
                m.title = *title;
                m.padding = *padding;
                graph.add_group(group, m);
            }
            ItemKind::Node { size, outline, fixed_size } => {
                let mut node = flow::Node::new(id);
                node.parent = parent;
                node.label = label;
                let (w, h) = (size.width, size.height);
                let mut m = flow::NodeMeasurement::new(id, w, h);
                m.shape = match outline {
                    Outline::Rect => flow::Shape::Rectangle,
                    Outline::Question => flow::Shape::Diamond,
                    Outline::Circle(radius) => {
                        m.size = flow::Size::new(radius * 2.0, radius * 2.0);
                        flow::Shape::Ellipse
                    }
                    Outline::Ellipse { rx, ry } => {
                        m.size = flow::Size::new(rx * 2.0, ry * 2.0);
                        flow::Shape::Ellipse
                    }
                    Outline::Cylinder { ry, .. } => flow::Shape::Cylinder { depth: ry / h },
                    Outline::TiltedCylinder { rx, .. } => flow::Shape::HorizontalCylinder { depth: rx / w },
                    Outline::Body { w, h, diamond } => {
                        m.size = flow::Size::new(*w, *h);
                        if *diamond { flow::Shape::Diamond } else { flow::Shape::Rectangle }
                    }
                    Outline::BodyPolygon { w, h, points } => {
                        m.size = flow::Size::new(*w, *h);
                        polygon(points, *w, *h)
                    }
                    Outline::Polygon(points) => polygon(points, w, h),
                };
                m.margins = flow::Insets {
                    left: (w - m.size.width).max(0.0) / 2.0,
                    right: (w - m.size.width).max(0.0) / 2.0,
                    top: (h - m.size.height).max(0.0) / 2.0,
                    bottom: (h - m.size.height).max(0.0) / 2.0,
                };
                m.fixed_size = *fixed_size;
                append_node(&mut graph, node, m);
            }
            ItemKind::Wrapper { .. } => {}
        }
    }
    graph
}

/// A polygon outline in its `w` × `h` box, as unit coordinates.
fn polygon(points: &[(f64, f64)], w: f64, h: f64) -> flow::Shape {
    let x = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let y = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    flow::Shape::Polygon(
        points
            .iter()
            .map(|p| flow::Point::new(((p.0 - x) / w).clamp(0.0, 1.0), ((p.1 - y) / h).clamp(0.0, 1.0)))
            .collect(),
    )
}

/// `graph` laid out by zonks-flow, validated, with the paint order: per
/// data node (`items`) its box, per data edge (`ends`, `end_labels`: the
/// measured terminal slots) its route; `grid_curve`: every edge's curve and
/// corner radius under `layout: grid`.
pub(super) fn apply(
    graph: &flow::MeasuredGraph,
    options: &flow::LayoutOptions,
    data: &LayoutData,
    items: &[Item],
    ends: &[(usize, usize)],
    end_labels: &[[Option<flow::Size>; 4]],
    grid_curve: Option<(&'static str, f64)>,
) -> Result<Placed> {
    #[cfg(any(test, feature = "inspect"))]
    capture(graph, options);
    // The render's work meter, passed on explicitly.
    let mut request = flow::LayoutRequest::new(graph, options);
    request.meter = flow::meter::current();
    let result = flow::layout(request)?;
    #[cfg(feature = "trace")]
    crate::inspect::record_candidates(&result);
    // zonks-flow validates every scene it returns in a debug build (`validate::scene`); a release build trusts it.
    let node = indexed(&result.scene.nodes, items.len(), |n| n.id.0 as usize);
    let node_box = |i| node(i).map(|n| n.bounds);
    let group = indexed(&result.scene.groups, items.len(), |g| g.id.0 as usize);
    let nodes: Vec<PlacedNode> = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let r = match &item.kind {
                ItemKind::Group { .. } => group(i).map(|g| g.bounds),
                ItemKind::Node { .. } => node_box(i),
                // Its members' box plus its padding.
                ItemKind::Wrapper { members, padding } => {
                    let mut boxes = members.iter().map(|&m| node_box(m));
                    boxes
                        .next()
                        .flatten()
                        .and_then(|first| boxes.try_fold(first, |r, next| Some(r.union(next?))))
                        .map(|r| {
                            flow::Rect::new(
                                r.x - padding.left,
                                r.y - padding.top,
                                r.width + padding.left + padding.right,
                                r.height + padding.top + padding.bottom,
                            )
                        })
                }
            }
            .with_context(|| format!("{} missing from the layout", data.nodes[i].id))?;
            Ok(PlacedNode {
                x: r.center().x,
                y: r.center().y,
                width: r.width,
                height: r.height,
                title_x: group(i).and_then(|g| g.title).map(|t| t.center().x),
                grown: match &item.kind {
                    ItemKind::Node { size, outline, .. } => {
                        // Against the bounds `graph` gave it (a circle or
                        // ellipse wider than its box sticks out of it); the
                        // layout grows only the outline, so the difference
                        // is the outline's growth.
                        let (ow, oh) = match outline {
                            Outline::Circle(radius) => (radius * 2.0, radius * 2.0),
                            Outline::Ellipse { rx, ry } => (rx * 2.0, ry * 2.0),
                            Outline::BodyPolygon { w, h, .. } => (*w, *h),
                            _ => (0.0, 0.0),
                        };
                        (r.width - size.width.max(ow), r.height - size.height.max(oh))
                    }
                    _ => (0.0, 0.0),
                },
            })
        })
        .collect::<Result<_>>()?;
    let route = indexed(&result.scene.edges, data.edges.len(), |e| e.id.0 as usize);
    let label = indexed(&result.scene.labels, data.edges.len(), |l| l.edge.0 as usize);
    let terminals: HashMap<_, _> = result
        .scene
        .terminal_labels
        .iter()
        .map(|l| ((l.edge, l.end), l.bounds.center()))
        .collect();
    let edges = data
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let (source, target) = ends[i];
            let visible = e.thickness.as_deref() != Some("invisible");
            let route = route(i);
            // An invisible edge has no route; a visible one without a route
            // would silently disappear from the drawing.
            ensure!(
                route.is_some() || !visible,
                "zonks-flow returned no route for the visible edge {} --> {}",
                data.nodes[source].id,
                data.nodes[target].id
            );
            // An invisible link has no route; as in Mermaid it is still
            // drawn (unstroked), between its ends' centers.
            let center = |i: usize| flow::Point::new(nodes[i].x, nodes[i].y);
            let endpoints;
            let points = match route {
                Some(r) => r.points.as_slice(),
                None => {
                    endpoints = [center(source), center(target)];
                    &endpoints
                }
            };
            let label = match label(i) {
                Some(l) => Some(l.bounds.center()),
                None if graph.edge(flow::EdgeId(i as u32)).label.is_some() => {
                    anyhow::bail!("missing measured label for edge {}", e.id)
                }
                // A zero-area label such as a lone line break still needs a paint anchor.
                None if !e.label.is_empty() => route_midpoint(points),
                None => None,
            };
            let line: Vec<P> = points.iter().map(|p| P { x: p.x, y: p.y }).collect();
            let (curve, radius) = match grid_curve {
                // The grid's curve on every routed edge.
                Some((curve, radius)) if route.is_some() => (curve, radius),
                _ if route.is_some() && e.curve.as_ref().and_then(serde_json::Value::as_str) != Some("linear") => ("rounded", 5.0),
                _ => ("linear", 5.0),
            };
            // `fixCorners` before a smoothing curve (`skipCornerFix` only
            // for linear grid edges).
            let (line, data_points) = if matches!(curve, "linear" | "rounded") {
                (line, None)
            } else {
                (crate::diagrams::block::fix_corners(&line), Some(line))
            };
            Ok(PlacedEdge {
                points: line,
                x: label.map(|p| p.x),
                y: label.map(|p| p.y),
                curve,
                radius,
                data_points,
                terminal_centers: terminal_centers(&terminals, i, &end_labels[i], points)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    // Paint order: data order, except that a group follows the groups that
    // contain it (a subgraph first named as a node inside another one comes
    // first in the data, and its parent's frame would cover it).
    let is_group = |i: usize| matches!(items[i].kind, ItemKind::Group { .. });
    let mut order = Vec::with_capacity(items.len());
    let mut done = vec![false; items.len()];
    let mut chain = Vec::new();
    for start in 0..items.len() {
        chain.clear();
        chain.push(start);
        let mut current = start;
        while let Some(parent) = items[current].parent {
            if chain.contains(&parent) {
                break;
            }
            chain.push(parent);
            current = parent;
        }
        for &i in chain.iter().rev() {
            if !done[i] && (i == start || is_group(i)) {
                done[i] = true;
                order.push(i);
            }
        }
    }
    Ok(Placed {
        nodes,
        edges,
        order,
        metrics: Some(result.metrics),
    })
}

/// Whether a measured terminal label is collapsed: finite but without area
/// (`<br>` alone measures zero wide), so there is nothing to keep clear of.
/// The engine gets no box for it; the painter puts it at its end's dock.
fn collapsed(size: flow::Size) -> bool {
    size.width.is_finite() && size.height.is_finite() && (size.width <= 0.0 || size.height <= 0.0)
}

/// The slot (in [`super::layout::TERMINAL_KEYS`] order) of the terminal
/// label the engine lays out at each end, collapsed ones left out: at most
/// one per end.
pub(super) fn terminal_slots(slots: &[Option<flow::Size>; 4]) -> Result<[Option<usize>; 2]> {
    let one = |range: std::ops::Range<usize>, end: &str| {
        let mut laid = range.filter(|&k| slots[k].is_some_and(|s| !collapsed(s)));
        let first = laid.next();
        ensure!(
            laid.next().is_none(),
            "zonks-flow lays out one terminal label per edge end, not two at the {end}"
        );
        Ok(first)
    };
    Ok([one(0..2, "start")?, one(2..4, "end")?])
}

/// The centres of edge `i`'s terminal labels, by their measured key: the
/// engine's boxes, and the dock (the end of `points`) for collapsed labels.
fn terminal_centers(
    terminals: &HashMap<(flow::EdgeId, flow::EdgeEnd), flow::Point>,
    i: usize,
    slots: &[Option<flow::Size>; 4],
    points: &[flow::Point],
) -> Result<Vec<(&'static str, P)>> {
    use super::layout::TERMINAL_KEYS;
    let laid = terminal_slots(slots)?;
    let mut out = vec![];
    for (k, size) in slots.iter().enumerate() {
        let Some(size) = size else { continue };
        let (end, dock) = if k < 2 {
            (flow::EdgeEnd::Source, points.first())
        } else {
            (flow::EdgeEnd::Target, points.last())
        };
        let centre = if collapsed(*size) {
            dock.copied()
        } else {
            (laid[k / 2] == Some(k))
                .then(|| terminals.get(&(flow::EdgeId(i as u32), end)).copied())
                .flatten()
        };
        let c = centre.with_context(|| format!("zonks-flow placed no {} terminal label", TERMINAL_KEYS[k]))?;
        out.push((TERMINAL_KEYS[k], P { x: c.x, y: c.y }));
    }
    Ok(out)
}

/// Diagnostics of test and `inspect` builds: with
/// `FLOW_CAPTURE=<dir>`, writes every measured graph and its options as
/// `<dir>/<n>.graph.json` / `<n>.options.json` (replay with the `layout_json`
/// example).
#[cfg(any(test, feature = "inspect"))]
fn capture(graph: &flow::MeasuredGraph, options: &flow::LayoutOptions) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let Some(dir) = std::env::var_os("FLOW_CAPTURE") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    std::fs::create_dir_all(&dir).expect("capture directory");
    fn write(path: std::path::PathBuf, value: &impl serde::Serialize) {
        let json = serde_json::to_string(value).expect("capture serialization");
        std::fs::write(path, json).expect("capture write");
    }
    write(dir.join(format!("{n}.graph.json")), graph);
    write(dir.join(format!("{n}.options.json")), options);
}

fn route_midpoint(points: &[flow::Point]) -> Option<flow::Point> {
    let length: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = length / 2.0;
    for w in points.windows(2) {
        let d = w[0].distance(w[1]);
        if left <= d && d > 0.0 {
            let t = left / d;
            return Some(flow::Point::new(w[0].x + (w[1].x - w[0].x) * t, w[0].y + (w[1].y - w[0].y) * t));
        }
        left -= d;
    }
    points.first().copied()
}

#[cfg(test)]
mod tests;
