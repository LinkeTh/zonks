//! The element groups of a `root` (`createLayoutElementGroups`): clusters,
//! edge paths, edge labels and nodes with their bounding box.
use super::Painting;
use super::clusters::cluster;
use super::edges::{ColoredMarker, EdgeShape, edge_path, edge_site};
use super::labels::{append_html_label, edge_labels};
use super::nodes::paint_node;
use super::style::Groups;
use crate::diagnostics::{At, Site};
use crate::diagrams::graph::measure::Painted;
use crate::output::dom::bbox::grow;
use crate::output::dom::{Dom, Fragment, NodeId};
use crate::svg::Bounds as Rect;
use crate::svg::common::number as n;
use anyhow::{Context, Result, ensure};

/// The groups of a `root` element (`createLayoutElementGroups`: clusters,
/// edge paths, edge labels, nodes), outside the tree, and their bounding
/// box. The group they go into states what `groups.root` says.
pub(crate) fn root_content(p: &Painting, dom: &mut Dom, groups: &Groups) -> Result<(Vec<NodeId>, Option<Rect>)> {
    crate::inspect::record_layout(|| captured(p));
    // The element being painted, named by a failure.
    let current = std::cell::RefCell::new(None);
    root_elements(p, dom, groups, &current).map_err(|e| match current.take() {
        Some(site) => Err::<(), _>(e).at(site).unwrap_err(),
        None => e,
    })
}

fn root_elements(p: &Painting, dom: &mut Dom, groups: &Groups, current: &std::cell::RefCell<Option<Site>>) -> Result<(Vec<NodeId>, Option<Rect>)> {
    let data = p.data;
    // About what a flowchart's elements take.
    let (nodes, edges, labels) = (data.nodes.len(), data.edges.len(), p.edge_labels.iter().flatten().count());
    dom.reserve(
        7 * nodes + 4 * edges + 8 * labels,
        28 * (nodes + edges) + 45 * labels,
        450 * (nodes + edges) + 600 * labels,
    );
    let mut clones: Vec<ColoredMarker> = vec![];
    // Chromium unites each container's children in DOM order: the four
    // groups first on their own, then the groups.
    let (mut clusters_box, mut paths_box, mut labels_box, mut nodes_box): (Option<Rect>, Option<Rect>, Option<Rect>, Option<Rect>) =
        (None, None, None, None);

    // Each visible edge's path, outside the tree, and its box.
    let mut paths: Vec<EdgeShape> = vec![];
    for (edge, placed) in data.edges.iter().zip(p.edges) {
        *current.borrow_mut() = Some(edge_site(edge));
        paths.push(edge_path(p, dom, edge, placed, &mut clones)?);
    }
    *current.borrow_mut() = None;
    for edge in &paths {
        grow(&mut paths_box, edge.bbox);
    }

    let labels = edge_labels(p, dom, &groups.labels.settled.inner, current, &mut labels_box)?;

    let clusters = dom.detached("g");
    let nodes = node_elements(p, dom, groups, current, clusters, &mut clusters_box, &mut nodes_box)?;

    if p.settings.layout_algorithm == "block" {
        let (content, bbox) = block_content(p, dom, groups, &nodes, &paths, &labels, clusters)?;
        let assets = super::markers::marker_assets(super::marker_shapes::BLOCK, p.config, p.id, None)?;
        for edge in &paths {
            paint_edge(p, dom, groups, edge, &assets, &clones)?;
        }
        return Ok((vec![content], bbox));
    }
    let mut bbox: Option<Rect> = None;
    *current.borrow_mut() = None;
    for group in [clusters_box, paths_box, labels_box, nodes_box].into_iter().flatten() {
        grow(&mut bbox, group);
    }
    // `createLayoutElementGroups`; the tidy-tree renderer inserts its own
    // groups.
    let tidy = p.settings.layout_algorithm == "tidy-tree";
    let (clusters_class, paths_class) = if tidy {
        ("subgraphs", "edgePaths")
    } else {
        ("clusters", "edges edgePaths")
    };
    dom.attr(clusters, "class", clusters_class);
    let paths_group = dom.detached_with("g", &[("class", paths_class)]);
    groups.paths.settled.write(dom, paths_group);
    let assets = super::markers::marker_assets(
        super::chrome(&p.settings.diagram_type)?.markers,
        p.config,
        p.id,
        (p.settings.diagram_type == "swimlane").then_some(p.settings.diagram_type.as_str()),
    )?;
    // Each path with its arrowheads after it: they are appended, as the
    // path is the group's last child when they are drawn.
    for edge in &paths {
        dom.adopt(paths_group, edge.path);
        paint_edge(p, dom, groups, edge, &assets, &clones)?;
    }
    let labels_group = dom.detached_with("g", &[("class", "edgeLabels")]);
    groups.labels.settled.write(dom, labels_group);
    for (_, elements) in labels {
        for element in elements {
            dom.adopt(labels_group, element);
        }
    }
    let nodes_group = dom.detached_with("g", &[("class", "nodes")]);
    groups.nodes.settled.write(dom, nodes_group);
    for element in nodes.into_iter().filter_map(|(_, element)| element) {
        dom.adopt(nodes_group, element);
    }
    Ok((vec![clusters, paths_group, labels_group, nodes_group], bbox))
}

/// A placed edge's path painted, its arrowheads drawn after it.
fn paint_edge(p: &Painting, dom: &mut Dom, groups: &Groups, edge: &EdgeShape, assets: &Fragment, clones: &[ColoredMarker]) -> Result<()> {
    let above = &groups.paths.settled.inner;
    let painted = p.style.paint_edge_path(dom, edge.path, edge.dash.as_deref(), above);
    super::arrowheads(p, dom, above, edge.path, &painted.paint, &edge.marks, assets, clones)
}

/// The nodes (`insertNode` output, `positionNode`, outside the tree) in
/// insertion order with their data index (`None` for a cluster, painted
/// into `clusters`).
fn node_elements(
    p: &Painting,
    dom: &mut Dom,
    groups: &Groups,
    current: &std::cell::RefCell<Option<Site>>,
    clusters: NodeId,
    clusters_box: &mut Option<Rect>,
    nodes_box: &mut Option<Rect>,
) -> Result<Vec<(usize, Option<NodeId>)>> {
    let id = p.id;
    let data = p.data;
    let mut nodes = vec![];
    *current.borrow_mut() = None;
    // DOM order: the nodes in paint order.
    for &i in p.order {
        let (node, placed) = (&data.nodes[i], &p.nodes[i]);
        *current.borrow_mut() = Some(if node.is_group {
            Site::Subgraph { id: node.id.clone() }
        } else {
            Site::Node { id: node.id.clone() }
        });
        if node.is_group {
            nodes.push((i, None));
            cluster(dom, clusters, clusters_box, p, i)?;
            if let Some(&group) = dom.children(clusters).last() {
                p.style.paint_cluster(dom, group, &groups.root.settled.inner);
            }
            continue;
        }
        let measured = p.measured[i].as_ref().context("node measurement")?;
        if let Painted::LabelRect = measured.painted {
            // `labelHelper` keeps the raw `domId`; the shape renames the
            // group's class.
            let (tx, ty) = measured.label_translate;
            let g = dom.detached_with(
                "g",
                &[
                    ("class", "label edgeLabel"),
                    ("id", node.dom_id.as_deref().unwrap_or(&node.id)),
                    ("transform", &format!("translate({}, {})", n(placed.x), n(placed.y))),
                ],
            );
            nodes.push((i, Some(g)));
            dom.append_with(g, "rect", &[("width", "0.1"), ("height", "0.1")]);
            let label = dom.append_with(g, "g", &[("class", "label")]);
            dom.attr(label, "transform", format!("translate({}, {})", n(tx), n(ty)));
            dom.append(label, "rect");
            append_html_label(dom, label, &measured.label, "nodeLabel", crate::output::svg_text::Background::None, "")?;
            p.style.paint_label_node(dom, g, &groups.nodes.settled.inner);
            grow(nodes_box, measured.bbox.translated(placed.x, placed.y));
            continue;
        }
        let element = paint_node(dom, p.config, id, node, measured, placed, false)?;
        p.style.paint_node(dom, element, &groups.nodes.settled.inner);
        nodes.push((i, Some(element)));
        // A grown shape's box scales with it, about the node's centre.
        let mut bbox = measured.bbox;
        if let Some((sx, sy)) = super::nodes::grown_scale(measured, placed) {
            bbox = Rect {
                x: bbox.x * sx,
                y: bbox.y * sy,
                w: bbox.w * sx,
                h: bbox.h * sy,
            };
        }
        grow(nodes_box, bbox.translated(placed.x, placed.y));
    }
    Ok(nodes)
}

/// `blockRenderer`: nodes, then each edge's path and label, straight in
/// `<g class="block">` (Chromium unites them in that order).
fn block_content(
    p: &Painting,
    dom: &mut Dom,
    groups: &Groups,
    nodes: &[(usize, Option<NodeId>)],
    paths: &[EdgeShape],
    labels: &[(usize, Vec<NodeId>)],
    clusters: NodeId,
) -> Result<(NodeId, Option<Rect>)> {
    let data = p.data;
    ensure!(dom.children(clusters).is_empty(), "block clusters are not painted");
    let content = dom.detached_with("g", &[("class", "block")]);
    groups.root.settled.write(dom, content);
    let mut bbox: Option<Rect> = None;
    for &(i, element) in nodes {
        if let Some(element) = element {
            dom.adopt(content, element);
        }
        let measured = p.measured[i].as_ref().context("node measurement")?;
        ensure!(data.nodes[i].link.is_none(), "linked block nodes are not implemented");
        grow(&mut bbox, measured.bbox.translated(p.nodes[i].x, p.nodes[i].y));
    }
    ensure!(labels.len() == paths.len(), "one label slot per block edge");
    for (edge, (k, elements)) in paths.iter().zip(labels) {
        dom.adopt(content, edge.path);
        grow(&mut bbox, edge.bbox);
        for &element in elements {
            dom.adopt(content, element);
        }
        if let Some(label) = &p.edge_labels[*k] {
            let placed = &p.edges[*k];
            let (x, y) = (placed.x.context("edge label position")?, placed.y.context("edge label position")?);
            let local = Rect {
                x: 0.0,
                y: 0.0,
                w: label.width,
                h: label.height,
            };
            grow(&mut bbox, local.translated(-label.width / 2.0, -label.height / 2.0).translated(x, y));
        }
    }
    Ok((content, bbox))
}

/// The placed geometry `root_content` paints, for [`crate::inspect`]:
/// visible edges and the placed nodes.
fn captured(p: &Painting) -> crate::inspect::Layout {
    use crate::inspect::{Layout, PlacedEdge as Edge, PlacedNode as Node};
    let data = p.data;
    // Placement is per data item; a mismatch is a tooling bug, not a
    // shorter layout (this runs only inside an active capture).
    assert_eq!(data.nodes.len(), p.nodes.len(), "placed nodes per data node");
    assert_eq!(data.edges.len(), p.edges.len(), "placed edges per data edge");
    let mut index = vec![None; data.nodes.len()];
    let mut nodes = vec![];
    for (i, (node, at)) in data.nodes.iter().zip(p.nodes).enumerate() {
        if at.width == 0.0 && at.height == 0.0 && at.x == 0.0 && at.y == 0.0 {
            continue;
        }
        index[i] = Some(nodes.len());
        nodes.push(Node {
            id: node.id.clone(),
            x: at.x,
            y: at.y,
            width: at.width,
            height: at.height,
            group: node.is_group,
            parent: None,
            title: (p.group_labels[i].as_ref()).map(|l| (at.title_centre(), l.width)),
        });
    }
    // The first node of an id, as a search from the start finds it.
    let mut by_id = std::collections::HashMap::<&str, usize>::new();
    for (i, n) in data.nodes.iter().enumerate() {
        by_id.entry(n.id.as_str()).or_insert(i);
    }
    let position = |id: &str| by_id.get(id).and_then(|&i| index[i]);
    for (node, &at) in data.nodes.iter().zip(&index) {
        if let Some(at) = at {
            nodes[at].parent = node.parent_id.as_deref().and_then(position);
        }
    }
    let edges = data
        .edges
        .iter()
        .zip(p.edges)
        .enumerate()
        .filter(|(_, (edge, _))| edge.thickness.as_deref() != Some("invisible"))
        .map(|(k, (edge, placed))| Edge {
            points: placed.points.iter().map(|q| (q.x, q.y)).collect(),
            from: position(&edge.start),
            to: position(&edge.end),
            label: match (placed.x, placed.y, p.edge_labels.get(k)) {
                (Some(x), Some(y), Some(Some(label))) if !edge.label.is_empty() => Some((x, y, label.width, label.height)),
                _ => None,
            },
        })
        .collect();
    Layout {
        engine: p.settings.layout_algorithm.clone(),
        nodes,
        edges,
    }
}
