//! Architecture services, junctions, group boundaries and explicit row/column
//! alignments on the zonks-flow grid. Each edge keeps its declared end order
//! and port sides.
use super::db::{Db, Dir, Kind};
use super::paint::{Painter, Service};
use super::{Conf, EdgePath, GroupBox, LABEL_WIDTH, Placement};
use crate::diagrams::graph::flow::{append_node, indexed};
use crate::svg::Bounds;
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;
use zonks_flow as flow;

/// A junction's size: a point the edges meet at (ports on one of its sides
/// merge).
const JUNCTION: f64 = 1.0;

fn side(d: Dir) -> flow::Side {
    match d {
        Dir::L => flow::Side::Left,
        Dir::R => flow::Side::Right,
        Dir::T => flow::Side::Top,
        Dir::B => flow::Side::Bottom,
    }
}

fn bounds(r: flow::Rect) -> Bounds {
    Bounds {
        x: r.x,
        y: r.y,
        w: r.width,
        h: r.height,
    }
}

/// Extend a boundary dock into the 1px junction. Opposite roles sharing a
/// crowded side can have distinct port offsets; keep their short turns inside
/// the junction so the visible segment outside it stays orthogonal.
fn meet_junction(points: &mut Vec<(f64, f64)>, first: bool, side: Dir, junction: Bounds) {
    let center = (junction.x + junction.w / 2.0, junction.y + junction.h / 2.0);
    let i = if first { 0 } else { points.len() - 1 };
    let dock = points[i];
    let corner = if side.x() { (dock.0, center.1) } else { (center.0, dock.1) };
    if (corner.0 - dock.0).abs() + (corner.1 - dock.1).abs() < 1e-9 {
        points[i] = center;
    } else if first {
        points.splice(..0, [center, corner]);
    } else {
        points.extend([corner, center]);
    }
}

pub(super) fn layout(db: &Db, conf: &Conf, painter: &Painter<'_>, services: &[Service]) -> Result<Placement> {
    let node_ids: HashMap<_, _> = db.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let group_ids: HashMap<_, _> = db.groups.iter().enumerate().map(|(i, g)| (g.id.as_str(), i)).collect();
    let node_of = |id: &str| node_ids.get(id).copied().with_context(|| format!("unknown architecture node {id}"));
    let group_of = |id: &str| group_ids.get(id).copied();
    let service = indexed(services, db.nodes.len(), |s| s.index);
    let parent = |i: usize| db.nodes[i].parent.as_deref().and_then(group_of);
    let mut graph = flow::MeasuredGraph::default();
    // Groups: their icon and title, measured from the group's corner (where
    // `drawGroups` draws them), as the title.
    for (gi, g) in db.groups.iter().enumerate() {
        let mut group = flow::Group::new(gi as u32);
        group.parent = g.parent.as_deref().and_then(group_of).map(|p| flow::GroupId(p as u32));
        group.label = g.title.clone().unwrap_or_default();
        // Drawn apart (the icon's warnings come in this order), only the box kept.
        let mut scratch = crate::output::dom::Fragment::new();
        let title = painter.group_title(&mut scratch, crate::output::dom::Fragment::ROOT, g, (0.0, 0.0), LABEL_WIDTH)?;
        let mut m = flow::GroupMeasurement::new(gi as u32);
        m.title = title.map(|b| flow::Size::new(b.x + b.w, b.y + b.h));
        m.padding = flow::Insets::uniform(conf.padding / 2.0);
        graph.add_group(group, m);
    }
    // Top and bottom docks clear the caption; the side docks meet the icon.
    // A wide caption extends the routing obstacle to either side.
    for (i, n) in db.nodes.iter().enumerate() {
        let mut node = flow::Node::new(i as u32);
        node.parent = parent(i).map(|p| flow::GroupId(p as u32));
        node.label = n.title.clone().unwrap_or_default();
        let mut m = match n.kind {
            Kind::Junction => flow::NodeMeasurement::new(i as u32, JUNCTION, JUNCTION),
            Kind::Service => {
                let b = service(i).context("an undrawn service")?.bounds;
                let size = conf.icon_size;
                let mut m = flow::NodeMeasurement::new(i as u32, size, b.h);
                m.margins.left = -b.x;
                m.margins.right = (b.x + b.w - size).max(0.0);
                if b.h > size {
                    m.shape = flow::Shape::CaptionedRectangle {
                        body_top: -b.y / b.h,
                        body_bottom: (size - b.y) / b.h,
                    };
                }
                m
            }
        };
        // Services and junctions paint at their measured size: no growth.
        m.fixed_size = true;
        append_node(&mut graph, node, m);
    }
    // Edges.
    let arrow = conf.icon_size / 6.0;
    let node = |i: usize| flow::Endpoint::Node(flow::NodeId(i as u32));
    let endpoint = |i, group| match parent(i).filter(|_| group) {
        Some(g) => flow::Endpoint::Group(flow::GroupId(g as u32)),
        None => node(i),
    };
    let marker = |into| {
        if into {
            flow::Marker {
                length: arrow,
                width: arrow,
                stacks: false,
            }
        } else {
            flow::Marker::default()
        }
    };
    // Each edge's ends; loops stay out of the layout (`self_loop`).
    let mut ends = vec![];
    // Per edge its label's turned box and offset from the midpoint (`Painter::label_box`).
    let mut drawn = vec![];
    for (k, e) in db.edges.iter().enumerate() {
        let mut edge = flow::Edge::new(k as u32, endpoint(node_of(&e.lhs)?, e.lhs_group), endpoint(node_of(&e.rhs)?, e.rhs_group));
        ends.push((edge.source, edge.target));
        drawn.push(match e.title.as_deref().filter(|t| !t.is_empty()) {
            Some(t) => {
                let (_, b, _, from_mid) = painter.label_box(e, t)?;
                Some((b, from_mid))
            }
            None => None,
        });
        if e.lhs == e.rhs {
            continue;
        }
        edge.source_side = Some(side(e.lhs_dir));
        edge.target_side = Some(side(e.rhs_dir));
        edge.label = e.title.clone();
        let mut m = flow::EdgeMeasurement::new(k as u32);
        m.source_marker = marker(e.lhs_into);
        m.target_marker = marker(e.rhs_into);
        m.label = drawn[k].map(|(b, _)| flow::Size::new(b.w, b.h));
        graph.add_edge(edge, m);
    }
    // Per `align` statement its chain of pairs.
    let hints = db
        .hints
        .iter()
        .map(|hint| {
            hint.members
                .windows(2)
                .map(|pair| {
                    Ok(flow::AlignConstraint {
                        first: node(node_of(&pair[0])?),
                        second: node(node_of(&pair[1])?),
                        row: hint.row,
                    })
                })
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    graph.semantic.align_constraints = hints.concat();
    let options = flow::LayoutOptions {
        placement: flow::Placement::Grid,
        node_spacing: conf.padding,
        rank_spacing: conf.padding,
        ..Default::default()
    };
    let result = match grid_layout(&graph, &options) {
        Err(flow::LayoutError::ConstraintConflict(d)) if !hints.is_empty() => relax(db, &mut graph, &options, &hints, d),
        result => result,
    }
    .context("architecture layout (zonks-flow)")?;
    #[cfg(feature = "trace")]
    crate::inspect::record_candidates(&result);
    // zonks-flow validates every scene it returns in a debug build (`validate::scene`); a release build trusts it.
    let scene = &result.scene;
    // Paint and inspection both read the measured service or junction box.
    let node = indexed(&scene.nodes, db.nodes.len(), |n| n.id.0 as usize);
    let group = indexed(&scene.groups, db.groups.len(), |g| g.id.0 as usize);
    let route = indexed(&scene.edges, db.edges.len(), |e| e.id.0 as usize);
    let label = indexed(&scene.labels, db.edges.len(), |l| l.edge.0 as usize);
    let nodes = (0..db.nodes.len())
        .map(|i| node(i).map(|n| bounds(n.bounds)).context("a node missing from the layout"))
        .collect::<Result<Vec<_>>>()?;
    let group_rects = (0..db.groups.len())
        .map(|i| group(i).context("a group missing from the layout"))
        .collect::<Result<Vec<_>>>()?;
    let groups = group_rects
        .iter()
        .map(|g| {
            let rect = bounds(g.bounds);
            GroupBox {
                rect,
                title: g.title.map_or((rect.x, rect.y), |t| (t.x, t.y)),
                title_width: LABEL_WIDTH,
            }
        })
        .collect();
    let mut edges = vec![];
    for (k, e) in db.edges.iter().enumerate() {
        if e.lhs == e.rhs {
            let i = node_of(&e.lhs)?;
            edges.push(self_loop(e, nodes[i], service(i).map(|s| s.bounds), conf.icon_size));
            continue;
        }
        let route = route(k).with_context(|| format!("no route for the edge {}--{}", e.lhs, e.rhs))?;
        let mut points: Vec<(f64, f64)> = route.points.iter().map(|p| (p.x, p.y)).collect();
        ensure!(points.len() >= 2, "a degenerate route for {}--{}", e.lhs, e.rhs);
        // The invisible 1px junction is drawn as lines meeting at its center.
        let (source, target) = ends[k];
        for (first, endpoint, side) in [(true, source, e.lhs_dir), (false, target, e.rhs_dir)] {
            if let flow::Endpoint::Node(id) = endpoint
                && db.nodes[id.0 as usize].kind == Kind::Junction
            {
                meet_junction(&mut points, first, side, nodes[id.0 as usize]);
            }
        }
        let label = label(k).map(|l| l.bounds.center()).map_or(points[points.len() / 2], |c| (c.x, c.y));
        edges.push(EdgePath { points, label });
    }
    mermaid_labels(db, &drawn, &nodes, &group_rects, &mut edges, options.edge_clearance);
    record(db, &nodes, &group_rects, &edges, &ends, &drawn);
    Ok(Placement { nodes, groups, edges })
}

/// One zonks-flow layout, charged to the render's work meter (passed on
/// explicitly).
fn grid_layout(graph: &flow::MeasuredGraph, options: &flow::LayoutOptions) -> Result<flow::LayoutResult, flow::LayoutError> {
    let mut request = flow::LayoutRequest::new(graph, options);
    request.meter = flow::meter::current();
    flow::layout(request)
}

/// The layout of `graph` whose `align` statements (`hints`, one chain of
/// pairs per `db.hints` entry) conflict: without the alignments, then
/// adding the statements in declaration order, each kept when the layout
/// still has a solution with it and the ones kept before. A statement left
/// out warns `conflicting-constraint` at its source position. When the
/// diagram has no layout even without alignments, its `conflict` stands.
/// Only conflicting diagrams get here, so every diagram that lays out with
/// all its alignments keeps its layout.
fn relax(
    db: &Db,
    graph: &mut flow::MeasuredGraph,
    options: &flow::LayoutOptions,
    hints: &[Vec<flow::AlignConstraint>],
    conflict: flow::Diagnostic,
) -> Result<flow::LayoutResult, flow::LayoutError> {
    graph.semantic.align_constraints.clear();
    let mut result = match grid_layout(graph, options) {
        Err(flow::LayoutError::ConstraintConflict(_)) => return Err(flow::LayoutError::ConstraintConflict(conflict)),
        result => result?,
    };
    for (hint, pairs) in db.hints.iter().zip(hints) {
        let kept = graph.semantic.align_constraints.len();
        graph.semantic.align_constraints.extend_from_slice(pairs);
        match grid_layout(graph, options) {
            Ok(r) => result = r,
            Err(flow::LayoutError::ConstraintConflict(_)) => {
                graph.semantic.align_constraints.truncate(kept);
                let direction = if hint.row { "row" } else { "column" };
                crate::engine::warn_at(
                    crate::engine::WarningKind::ConflictingConstraint,
                    format!(
                        "`align {direction} {}` conflicts with the earlier alignments, the groups or the edge sides; the layout leaves it out",
                        hint.members.join(" ")
                    ),
                    hint.location,
                );
            }
            Err(e) => return Err(e),
        }
    }
    Ok(result)
}

/// `drawEdges` puts a label beside its edge's midpoint (below, right of a
/// turned one), a mixed-side one diagonally inside its corner. A label moves
/// there from its laid-out place when its edge is straight (one corner for
/// mixed sides) and the box keeps `clear` off the nodes, group borders and
/// titles, the other labels and the other routes; when that spot is taken,
/// to the mirrored spot on the edge's other side under the same test. The
/// laid-out place, zonks-flow's box centred on the route, is the last resort:
/// architecture labels have no background, so their edge runs through them
/// there (jdi #321).
fn mermaid_labels(
    db: &Db,
    drawn: &[Option<(Bounds, (f64, f64))>],
    nodes: &[Bounds],
    groups: &[&flow::GroupPlacement],
    edges: &mut [EdgePath],
    clear: f64,
) {
    let rect = |(x, y): (f64, f64), b: Bounds| flow::Rect::new(x - b.w / 2.0, y - b.h / 2.0, b.w, b.h);
    let mut boxes: Vec<_> = drawn.iter().zip(edges.iter()).map(|(d, p)| d.map(|(b, _)| rect(p.label, b))).collect();
    for (k, e) in db.edges.iter().enumerate() {
        let Some((b, (dx, dy))) = drawn[k].filter(|_| e.lhs != e.rhs) else {
            continue;
        };
        let Some(mid) = midpoint(&edges[k].points, e.lhs_dir.x() != e.rhs_dir.x()) else {
            continue;
        };
        for center in [(mid.0 + dx, mid.1 + dy), (mid.0 - dx, mid.1 - dy)] {
            let candidate = rect(center, b);
            let r = candidate.inflate(clear);
            let segment = |a: &(f64, f64), b: &(f64, f64)| {
                let (a, b) = (flow::Point::new(a.0, a.1), flow::Point::new(b.0, b.1));
                let span = flow::Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
                // A loop's diagonal segments count where their extent meets the box.
                (r.overlaps(span) || r.contains(a)) && r.intersects_segment(a, b)
            };
            let free = nodes.iter().all(|n| !r.overlaps(flow::Rect::new(n.x, n.y, n.w, n.h)))
                && groups
                    .iter()
                    .all(|g| (g.bounds.contains_rect(r) || !g.bounds.overlaps(r)) && g.title.is_none_or(|t| !t.overlaps(r)))
                && boxes.iter().enumerate().all(|(j, o)| j == k || o.is_none_or(|o| !o.overlaps(r)))
                && edges
                    .iter()
                    .enumerate()
                    .all(|(j, p)| j == k || !p.points.windows(2).any(|w| segment(&w[0], &w[1])));
            if free {
                edges[k].label = center;
                boxes[k] = Some(candidate);
                break;
            }
        }
    }
}

/// Cytoscape's midpoint of an edge as `drawEdges` draws it: a straight
/// route's middle, the corner of a mixed-side route with one bend. `None`
/// for a route of any other shape.
fn midpoint(points: &[(f64, f64)], mixed: bool) -> Option<(f64, f64)> {
    let mut corners: Vec<(f64, f64)> = vec![];
    for &p in points {
        if corners.last().is_some_and(|&q| (p.0 - q.0).abs() + (p.1 - q.1).abs() < 1e-9) {
            continue;
        }
        if let [.., a, b] = corners[..]
            && ((a.0 - b.0).abs() < 1e-9 && (b.0 - p.0).abs() < 1e-9 || (a.1 - b.1).abs() < 1e-9 && (b.1 - p.1).abs() < 1e-9)
        {
            corners.pop();
        }
        corners.push(p);
    }
    match (mixed, &corners[..]) {
        (false, &[a, b]) => Some(((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)),
        (true, &[_, c, _]) => Some(c),
        _ => None,
    }
}

/// An edge from a node to itself as cytoscape leaves it to `drawEdges`:
/// from the declared side's port to its loop's midpoint, up and left of the
/// node, and back to the other port. A junction's ports are its center
/// (Mermaid moves junction ends half an icon inwards).
fn self_loop(e: &super::db::Edge, placed: Bounds, service: Option<Bounds>, size: f64) -> EdgePath {
    let (cx, cy, half) = match service {
        Some(b) => (placed.x - b.x + size / 2.0, placed.y - b.y + size / 2.0, size / 2.0),
        None => (placed.x + placed.w / 2.0, placed.y + placed.h / 2.0, 0.0),
    };
    let port = |d: Dir| match d {
        Dir::L => (cx - half, cy),
        Dir::R => (cx + half, cy),
        Dir::T => (cx, cy - half),
        Dir::B => (cx, cy + half),
    };
    // cytoscape's loop midpoint: 0.7 of its 40px control-point step beyond the node's corner.
    let mid = (cx - size / 2.0 - 28.0, cy - size / 2.0 - 28.0);
    EdgePath {
        points: vec![port(e.lhs_dir), mid, port(e.rhs_dir)],
        label: mid,
    }
}

/// Tooling: the drawn services, the laid-out boxes and routes, and each edge
/// label's box where it is drawn (`drawn`, the turned box's bounds, centred
/// on the label's final spot after [`mermaid_labels`]), not zonks-flow's.
fn record(
    db: &Db,
    nodes: &[Bounds],
    groups: &[&flow::GroupPlacement],
    edges: &[EdgePath],
    endpoints: &[(flow::Endpoint, flow::Endpoint)],
    drawn: &[Option<(Bounds, (f64, f64))>],
) {
    crate::inspect::record_graph(|| {
        let name = |end| match end {
            flow::Endpoint::Node(n) => &db.nodes[n.0 as usize].id,
            flow::Endpoint::Group(g) => &db.groups[g.0 as usize].id,
        };
        let groups = db.groups.iter().map(|g| crate::inspect::Node {
            id: g.id.clone(),
            dom_id: Some(format!("group-{}", g.id)),
            parent: g.parent.clone(),
            is_group: true,
            shape: "group".into(),
            has_label: g.title.as_ref().is_some_and(|t| !t.is_empty()),
        });
        let nodes = db.nodes.iter().map(|n| {
            let (shape, prefix) = match n.kind {
                Kind::Service => ("service", "service"),
                Kind::Junction => ("junction", "node"),
            };
            crate::inspect::Node {
                id: n.id.clone(),
                dom_id: Some(format!("{prefix}-{}", n.id)),
                parent: n.parent.clone(),
                is_group: false,
                shape: shape.into(),
                has_label: n.title.as_ref().is_some_and(|t| !t.is_empty()),
            }
        });
        crate::inspect::Graph {
            diagram_type: "architecture".into(),
            layout: "zonks-flow".into(),
            nodes: groups.chain(nodes).collect(),
            edges: db
                .edges
                .iter()
                .zip(endpoints)
                .map(|(e, ends)| crate::inspect::Edge {
                    id: e.dom_id.clone(),
                    start: name(ends.0).clone(),
                    end: name(ends.1).clone(),
                    invisible: false,
                    has_label: e.title.as_ref().is_some_and(|t| !t.is_empty()),
                    minlen: None,
                })
                .collect(),
        }
    });
    crate::inspect::record_layout(|| {
        use crate::inspect::{Layout, PlacedEdge, PlacedNode};
        let group_index = |id: Option<&str>| id.and_then(|id| db.groups.iter().position(|g| g.id == id));
        let placed = |id: &str, b: Bounds, group: bool, parent: Option<usize>| PlacedNode {
            id: id.to_owned(),
            x: b.x + b.w / 2.0,
            y: b.y + b.h / 2.0,
            width: b.w,
            height: b.h,
            group,
            parent,
            title: None,
        };
        let offset = db.groups.len();
        let mut list: Vec<PlacedNode> = db
            .groups
            .iter()
            .zip(groups)
            .map(|(g, p)| placed(&g.id, bounds(p.bounds), true, group_index(g.parent.as_deref())))
            .collect();
        list.extend(
            db.nodes
                .iter()
                .zip(nodes)
                .map(|(n, &b)| placed(&n.id, b, false, group_index(n.parent.as_deref()))),
        );
        let index = |end| match end {
            flow::Endpoint::Node(n) => offset + n.0 as usize,
            flow::Endpoint::Group(g) => g.0 as usize,
        };
        Layout {
            engine: "zonks-flow".into(),
            nodes: list,
            edges: endpoints
                .iter()
                .zip(edges)
                .zip(drawn)
                .map(|((e, path), d)| PlacedEdge {
                    points: path.points.clone(),
                    from: Some(index(e.0)),
                    to: Some(index(e.1)),
                    label: d.map(|(b, _)| (path.label.0, path.label.1, b.w, b.h)),
                })
                .collect(),
        }
    });
}

#[cfg(test)]
mod tests;
