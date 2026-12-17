//! Phase 2: the layered working graph (anchors for edges to open groups, border
//! ports of a closed group's own portals, label
//! vertices, long-edge links, open-group border vertices).
use super::*;

/// Phase 2: the layered working graph.
pub(super) fn layer(cx: &Scope<'_>, ranked: Ranked) -> Result<Layering, LayoutError> {
    let Scope {
        h,
        id,
        scope,
        graph,
        direction,
        clearance,
        repairs,
        ..
    } = *cx;
    let Ranked {
        terms,
        clusters,
        mut arcs,
        mut segment_arc,
        mut ranks,
    } = ranked;
    let n = terms.len();
    let sizes: Vec<_> = terms.iter().map(|&term| cx.item_size(term)).collect();
    let mut layered = Layered {
        nodes: terms
            .iter()
            .enumerate()
            .map(|(i, _)| WorkNode {
                size: if direction.horizontal() {
                    Size::new(sizes[i].height, sizes[i].width)
                } else {
                    sizes[i]
                },
                rank: ranks[i],
                original: Some(i),
            })
            .collect(),
        links: vec![],
        layers: IxVec::new(),
        semantic_count: scope.items.len(),
        cross_clearance: IxVec::new(),
        precedence: graph
            .semantic
            .order_constraints
            .iter()
            .filter_map(|c| {
                // The first vertices are the terms, in order.
                Some((
                    VertexIx::new(terms.iter().position(|t| *t == Terminal::Item(c.before))?),
                    VertexIx::new(terms.iter().position(|t| *t == Terminal::Item(c.after))?),
                ))
            })
            .collect(),
        clusters: clusters.parent.iter().map(|&parent| crate::order::Cluster { parent }).collect(),
        cluster: IxVec::from_raw(clusters.items.clone()),
        border: IxVec::filled(terms.len(), None),
        separation: vec![],
        transits: IxVec::new(),
        line_room: IxVec::new(),
        ports: IxVec::new(),
        held_ports: IxVec::new(),
        port_fan: IxVec::new(),
        lanes: IxVec::from_raw(clusters.lanes.clone()),
    };
    ranks.truncate(n);
    let anchors = anchor_open_ends(cx, &clusters, &segment_arc, &mut arcs, &mut layered, &mut ranks);
    let ports = border_ports(cx, &mut segment_arc, &mut arcs, &mut layered, &mut ranks);
    let label_vertex = label_vertices(cx, &clusters, &arcs, &ranks, &mut layered);
    // A hidden loop or boundary link may have no rank arc. Its text still
    // needs a vertex inside its owner, including a shared layer or lane.
    let mut hidden_labels = BTreeMap::new();
    for (segment, arc) in scope.segments.iter().zip(&segment_arc) {
        if arc.is_some() {
            continue;
        }
        let edge = graph.semantic_edge(segment.edge).expect("validated edge");
        if edge.visible || !owns_label(cx, edge) {
            continue;
        }
        let plan = h.edge_plan(edge.id).expect("validated edge");
        let owner = clusters.of_scope(plan.owner);
        let anchor = [segment.source, segment.target]
            .into_iter()
            .filter_map(|end| h.project(id, end))
            .find_map(|item| terms.iter().position(|&t| t == Terminal::Item(item)));
        let rank = anchor
            .map(|i| ranks[i])
            .or_else(|| owner.map(|c| clusters.spans[c.index()].0))
            .unwrap_or(0);
        let size = graph.edge(edge.id).label.expect("owned label");
        hidden_labels.insert(edge.id, push_label(&mut layered, size, direction, rank, owner));
    }
    let mut occupied: Vec<i64> = layered.nodes.iter().map(|n| n.rank).collect();
    occupied.sort_unstable();
    occupied.dedup();
    // Lanes without any member still get a layer for their borders (and
    // title separation): their span, the whole layout's, is one rank.
    if occupied.is_empty()
        && let Some(&(first, _)) = clusters.spans.iter().zip(&clusters.lanes).find_map(|(span, lane)| lane.map(|_| span))
    {
        occupied.push(first);
    }
    let open_ranks: BTreeMap<GroupId, i64> = clusters
        .scopes
        .iter()
        .zip(&clusters.spans)
        .map(|(s, span)| (h.group_of(*s), span.0))
        .collect();
    let reservations = spacing::plan(graph, h, id, &terms, &ranks, &open_ranks, clearance, repairs, cx.faces);
    let arc_links = link_long_edges(cx, &clusters, &arcs, &label_vertex, &occupied, &mut layered)?;
    // Shared layers (lane mode) keep counting a closed group's links at
    // its centre: a reorder that ports buy there moves open groups' members
    // apart and stretches their boxes (one public diagram, crossing-neutral,
    // grew 29 % in area, when shared layers were the default); nested,
    // every linked group is closed and the ports are what its parent
    // orders against.
    if cx.o.nested() {
        link_ports(cx, &segment_arc, &arcs, &arc_links, &mut layered);
    }
    build_layers(cx, &clusters, &occupied, &terms, &reservations, &mut layered)?;
    Ok(Layering {
        terms,
        clusters,
        arcs,
        segment_arc,
        ranks,
        sizes,
        layered,
        anchors,
        label_vertex,
        hidden_labels,
        occupied,
        reservations,
        arc_links,
        ports,
        uncertain_places: false,
    })
}

/// With nested groups, a closed group's own transit portal on a side along
/// its flow (`spacing::portal_face`) becomes a border port: a zero-size
/// vertex in a layer of its own, before the first rank (the incoming side)
/// or after the last (the outgoing side), and an arc
/// to the portal's inner end, which the long-edge links then carry through
/// the layers between (`link_long_edges`). Its arc runs from upstream to
/// downstream, reversed where the edge runs against the flow
/// (`spacing::inward`), and it is the segment's arc, so the inner end's
/// port is ordered by it (`ordering::port_offsets`). The sweeps order the
/// ports with every other vertex: the border layer's order is the port
/// order, and coordinate assignment places the ports, spaced by their
/// lines alone (`Layered::ports`, `place::pair_gap`; a lone item's fan by
/// clearances, `Layered::port_fan`); their places are the
/// portals' (`ScopeGeometry::ports`). Along the flow a border layer takes
/// only the room its stubs and markers need beyond the group's padding
/// (`position::along`). A portal beside the group or on a side across its
/// flow, an invisible edge, an edge to the group itself and an inner end
/// this layering does not hold keep the inner end's place
/// (`scope::port_points`).
fn border_ports(
    cx: &Scope<'_>,
    segment_arc: &mut [Option<usize>],
    arcs: &mut Vec<rank::Arc>,
    layered: &mut Layered,
    ranks: &mut Vec<i64>,
) -> Vec<BorderPort> {
    let Scope {
        h,
        id,
        scope,
        graph,
        direction,
        repairs,
        ..
    } = *cx;
    let mut ports = vec![];
    let Some(group) = scope.group.filter(|_| cx.o.nested()) else {
        return ports;
    };
    // Whether the outgoing and the incoming side take a visible edge to the
    // group itself (`Layered::held_ports`).
    let mut held = [false; 2];
    for portal in h.portals.iter().filter(|p| p.group == group && p.kind == PortalKind::GroupEndpoint) {
        if !graph.semantic_edge(portal.edge).is_some_and(|e| e.visible) {
            continue;
        }
        if let spacing::PortalFace::Side(side) = spacing::portal_face(h, repairs, cx.faces, portal) {
            if side == direction.incoming() {
                held[1] = true;
            } else if side == direction.outgoing() {
                held[0] = true;
            }
        }
    }
    let n = layered.semantic_count;
    let (Some(&first), Some(&last)) = (ranks[..n].iter().min(), ranks[..n].iter().max()) else {
        return ports;
    };
    // Whether each item is the only one on its rank.
    let mut per_rank = rustc_hash::FxHashMap::<i64, usize>::default();
    for &rank in &ranks[..n] {
        *per_rank.entry(rank).or_default() += 1;
    }
    let alone: Vec<bool> = ranks[..n].iter().map(|r| per_rank[r] == 1).collect();
    for (order, segment) in scope.segments.iter().enumerate() {
        // An invisible edge docks nowhere (`spacing::plan`, the border's
        // capacity): it takes no port either.
        let Some(edge) = graph.semantic_edge(segment.edge).filter(|e| e.visible) else {
            continue;
        };
        if segment_arc[order].is_some() {
            continue;
        }
        for portal_is_source in [true, false] {
            let end = segment.terminal(portal_is_source);
            let Terminal::Boundary(portal_id) = end else {
                continue;
            };
            let portal = &h.portals[portal_id.0 as usize];
            if h.project(id, end).is_some() || portal.kind != PortalKind::Transit {
                continue;
            }
            let Some(inner) = h
                .project(id, segment.terminal(!portal_is_source))
                .and_then(|item| scope.items.iter().position(|&i| i == item))
            else {
                continue;
            };
            let spacing::PortalFace::Side(side) = spacing::portal_face(h, repairs, cx.faces, portal) else {
                continue;
            };
            let start = if side == direction.incoming() {
                true
            } else if side == direction.outgoing() {
                false
            } else {
                continue;
            };
            let rank = if start { first - 1 } else { last + 1 };
            let vertex = layered.nodes.next_index();
            layered.nodes.push(WorkNode {
                size: Size::default(),
                rank,
                original: None,
            });
            layered.cluster.push(None);
            layered.border.push(None);
            layered.ports.resize(vertex.index(), false);
            layered.ports.push(true);
            layered.held_ports.resize(vertex.index(), false);
            // An edge to a group itself docks in a free slot, and a link at
            // a closed child at an even slot of its side
            // (`ordering::port_offsets`), not at the offset placement sees:
            // their ports are held too.
            let to_group = matches!(edge.source, Endpoint::Group(_)) || matches!(edge.target, Endpoint::Group(_));
            let at_child = matches!(scope.items[inner], Endpoint::Group(_));
            let estimated = at_child && !(held[usize::from(start)] || to_group);
            layered.held_ports.push(held[usize::from(start)] || to_group || at_child);
            // Neighbouring ports keep their markers and a clearance each
            // apart, as portal assignment spaces them.
            let measured = graph.edge(segment.edge);
            let marker = measured.source_marker.width.max(measured.target_marker.width);
            if layered.line_room.len() <= vertex.index() {
                layered.line_room.resize(vertex.index() + 1, 0.0);
            }
            layered.line_room[vertex] = marker / 2.0 + cx.clearance;
            // A fan of an item alone on its rank stretches the box across
            // the flow by its ports' spread: its ports keep a clearance
            // each apart, as portal assignment keeps their places
            // (`attach::keep_border_places`), not their markers too (a
            // transit draws none at its portal). Packed beside other items
            // on the rank, they moved the parent's connectors into new
            // crossings (jdi #371); held ports take their places later.
            let fan = alone[inner] && !layered.held_ports[vertex];
            layered.port_fan.resize(vertex.index(), None);
            layered.port_fan.push(fan.then_some((VertexIx::new(inner), cx.clearance)));
            ranks.push(rank);
            let (source, target) = if start { (vertex.index(), inner) } else { (inner, vertex.index()) };
            segment_arc[order] = Some(arcs.len());
            arcs.push(rank::Arc {
                edge: Some(segment.edge),
                source,
                target,
                span: 1,
                weight: edge.weight as i64,
                reversed: start != portal_is_source,
            });
            ports.push(BorderPort {
                vertex,
                portal: portal_id,
                start,
                estimated,
            });
        }
    }
    ports
}

/// Anchors for edges to an open group itself, on the group's first layer
/// (from above) or last layer (from below): an anchor orders the connector
/// among the group's members and marks where it docks on the box. Returns
/// (vertex, cluster, on the top side, portal, marker length) per anchor.
fn anchor_open_ends(
    cx: &Scope<'_>,
    clusters: &crate::clusters::Clusters,
    segment_arc: &[Option<usize>],
    arcs: &mut [rank::Arc],
    layered: &mut Layered,
    ranks: &mut Vec<i64>,
) -> Vec<Anchor> {
    let Scope { h, id, scope, graph, .. } = *cx;
    let n = layered.semantic_count;
    let mut arc_segment = vec![None; arcs.len()];
    for (order, k) in segment_arc.iter().enumerate() {
        if let Some(k) = *k {
            arc_segment[k] = Some(order);
        }
    }
    let mut anchors = Vec::new();
    for (k, a) in arcs.iter_mut().enumerate() {
        for top in [true, false] {
            let end = if top { &mut a.target } else { &mut a.source };
            if *end < n {
                continue;
            }
            let c = ClusterIx::of_node(*end, n);
            let rank = if top { clusters.spans[c.index()].0 } else { clusters.spans[c.index()].1 };
            let segment = &scope.segments[arc_segment[k].expect("group arcs come from segments")];
            let Terminal::Boundary(portal) = segment.terminal(top == a.reversed) else {
                unreachable!("an open group end is a portal");
            };
            *end = layered.nodes.len();
            layered.nodes.push(WorkNode {
                size: Size::default(),
                rank,
                original: None,
            });
            layered.cluster.push(Some(c));
            layered.border.push(None);
            ranks.push(rank);
            let measured = graph.edge(segment.edge);
            let marker = if top == a.reversed {
                measured.source_marker
            } else {
                measured.target_marker
            };
            // The arc's end is the anchor vertex (during ranking, rank nodes
            // past the items stand for open groups).
            let vertex = VertexIx::new(*end);
            anchors.push(Anchor {
                vertex,
                cluster: c,
                top,
                portal,
                marker: marker.length,
            });
            line_room(layered, vertex, marker, cx.clearance);
        }
    }
    // A segment from this scope's own boundary to an open group has no arc;
    // its group end still gets an anchor to dock beside.
    for (order, segment) in scope.segments.iter().enumerate() {
        if segment_arc[order].is_some() {
            continue;
        }
        for source in [true, false] {
            let Terminal::Boundary(portal) = segment.terminal(source) else {
                continue;
            };
            let Some(c) = h.project(id, segment.terminal(source)).and_then(|item| match item {
                Endpoint::Group(g) => clusters.of_scope(h.scope(Some(g))),
                Endpoint::Node(_) => None,
            }) else {
                continue;
            };
            let top = !source;
            let rank = if top { clusters.spans[c.index()].0 } else { clusters.spans[c.index()].1 };
            let measured = graph.edge(segment.edge);
            let marker = if source { measured.source_marker } else { measured.target_marker };
            anchors.push(Anchor {
                vertex: layered.nodes.next_index(),
                cluster: c,
                top,
                portal,
                marker: marker.length,
            });
            line_room(layered, layered.nodes.next_index(), marker, cx.clearance);
            layered.nodes.push(WorkNode {
                size: Size::default(),
                rank,
                original: None,
            });
            layered.cluster.push(Some(c));
            layered.border.push(None);
            ranks.push(rank);
        }
    }
    anchors
}

/// An anchor's line docks on the box border at the anchor: its neighbours
/// in the layer stay out of its arrowhead (`Layered::line_room`).
fn line_room(layered: &mut Layered, v: VertexIx, marker: Marker, clearance: f64) {
    if layered.line_room.len() <= v.index() {
        layered.line_room.resize(v.index() + 1, 0.0);
    }
    layered.line_room[v] = (marker.width + clearance) / 2.0;
}

/// Whether `edge` has a label that this scope lays out (an invisible edge's
/// label is drawn too, so it takes its room like a visible one's).
pub(super) fn owns_label(cx: &Scope<'_>, edge: &Edge) -> bool {
    let plan = cx.h.edge_plan(edge.id).unwrap();
    cx.graph.edge(edge.id).label.is_some() && cx.h.layout_owner(plan) == cx.id
}

/// A labeled connector owned by this scope gets a label vertex on the odd
/// rank nearest its middle. Crossing reduction orders it with the other
/// vertices and placement puts it on its own edge's line.
fn label_vertices(
    cx: &Scope<'_>,
    clusters: &crate::clusters::Clusters,
    arcs: &[rank::Arc],
    ranks: &[i64],
    layered: &mut Layered,
) -> Vec<Option<VertexIx>> {
    let Scope { h, graph, direction, .. } = *cx;
    let mut label_vertex = vec![None; arcs.len()];
    for (k, a) in arcs.iter().enumerate() {
        let Some(edge) = a.edge else {
            continue;
        };
        let semantic = graph.semantic_edge(edge).expect("a validated edge");
        let plan = h.edge_plan(edge).unwrap();
        let Some(size) = graph.edge(edge).label.filter(|_| owns_label(cx, semantic)) else {
            continue;
        };
        let (low, high) = (ranks[a.source], ranks[a.target]);
        // Arcs end on vertices (their items' or anchors').
        let (source, target) = (VertexIx::new(a.source), VertexIx::new(a.target));
        // The label-ranked layering puts the label on an item rank (as ELK's
        // label dummies share layers with nodes): no layer of its own for
        // every connector to cross.
        let rank = clusters.label_rank(layered.cluster[source], layered.cluster[target], low, high, cx.variant.label_ranks);
        debug_assert!(low < rank && rank < high);
        // The label belongs to its edge's owner: inside an open owner's box.
        // In lane mode an edge between lanes is owned by the layout itself,
        // whose every vertex lies in a lane: its label stays in the lane its
        // long-edge dummy would take there (not in a group inside it). A
        // group's own scope has no lanes: its label stays outside its groups.
        let owner = match clusters.of_scope(plan.owner) {
            None if !h.lanes.is_empty() => clusters
                .chain(clusters.dummy(layered.cluster[source], layered.cluster[target], rank))
                .last()
                .copied()
                .filter(|c| clusters.lanes[c.index()].is_some()),
            owner => owner,
        };
        label_vertex[k] = Some(push_label(layered, size, direction, rank, owner));
    }
    label_vertex
}

fn push_label(layered: &mut Layered, size: Size, direction: Direction, rank: i64, owner: Option<ClusterIx>) -> VertexIx {
    let v = layered.nodes.next_index();
    layered.cluster.push(owner);
    layered.border.push(None);
    layered.nodes.push(WorkNode {
        size: if direction.horizontal() {
            Size::new(size.height, size.width)
        } else {
            size
        },
        rank,
        original: None,
    });
    v
}

/// Links for each arc, sparse across empty rank intervals: numeric minimum
/// spans never allocate O(span) dummies. Returns each arc's first and last
/// link.
fn link_long_edges(
    cx: &Scope<'_>,
    clusters: &crate::clusters::Clusters,
    arcs: &[rank::Arc],
    label_vertex: &[Option<VertexIx>],
    occupied: &[i64],
    layered: &mut Layered,
) -> Result<Vec<Option<(usize, usize)>>, LayoutError> {
    let request = cx.request;
    let mut arc_links = vec![None; arcs.len()];
    // Visible connectors get a transit at every occupied interior rank, so
    // ordering counts their crossings exactly and routing plans each layer
    // gap instead of searching across several ranks; invisible ones stay
    // sparse.
    let visible: std::collections::BTreeSet<EdgeId> = request.graph.semantic.edges.iter().filter(|e| e.visible).map(|e| e.id).collect();
    for (arc_index, a) in arcs.iter().enumerate() {
        let Some(edge) = a.edge else {
            continue;
        };
        let dense = visible.contains(&edge);
        let first_link = layered.links.len();
        let mut last = VertexIx::new(a.source);
        // A label vertex splits the arc. Each piece gets one entry and one
        // exit vertex; its middle is an interval link that crossing sweeps
        // evaluate without expanding it.
        let stops: Vec<VertexIx> = label_vertex[arc_index].into_iter().chain([VertexIx::new(a.target)]).collect();
        for stop in stops {
            let interior = occupied.partition_point(|&r| r <= layered.nodes[last].rank)..occupied.partition_point(|&r| r < layered.nodes[stop].rank);
            let mut ends = Vec::new();
            if dense {
                ends.extend(occupied[interior.clone()].iter().copied());
            } else if !interior.is_empty() {
                ends.push(occupied[interior.start]);
                if interior.len() > 1 {
                    ends.push(occupied[interior.end - 1]);
                }
            }
            for rank in ends {
                if layered.nodes.len() >= request.budget.grid_vertices {
                    return Err(LayoutError::BudgetExhausted(Diagnostic::new(
                        "working-graph-budget",
                        "Long-edge participation exceeds the working vertex budget",
                    )));
                }
                let next = layered.nodes.next_index();
                let cluster = clusters.dummy(layered.cluster[last], layered.cluster[stop], rank);
                layered.nodes.push(WorkNode {
                    size: Size::default(),
                    rank,
                    original: None,
                });
                layered.cluster.push(cluster);
                layered.border.push(None);
                layered.transits.resize(next.index(), false);
                layered.transits.push(true);
                layered.links.push(Link {
                    source: last,
                    target: next,
                    edge,
                    source_offset: 0.0,
                    target_offset: 0.0,
                    source_port: None,
                    target_port: None,
                });
                last = next;
            }
            layered.links.push(Link {
                source: last,
                target: stop,
                edge,
                source_offset: 0.0,
                target_offset: 0.0,
                source_port: None,
                target_port: None,
            });
            last = stop;
        }
        arc_links[arc_index] = Some((first_link, layered.links.len() - 1));
    }
    Ok(arc_links)
}

/// The ports of the links that end at a closed child's portal: where along
/// the child's side across this scope's flow the portal's inner end lies
/// (`ScopeGeometry::ports`), so ordering counts their crossings there.
fn link_ports(cx: &Scope<'_>, segment_arc: &[Option<usize>], arcs: &[rank::Arc], arc_links: &[Option<(usize, usize)>], layered: &mut Layered) {
    let Scope {
        h,
        id,
        scope,
        direction,
        completed,
        ..
    } = *cx;
    for (segment, arc) in scope.segments.iter().zip(segment_arc) {
        let Some(k) = *arc else {
            continue;
        };
        let Some((first, last)) = arc_links[k] else {
            continue;
        };
        for source in [true, false] {
            let end = segment.terminal(source);
            let (Terminal::Boundary(portal), Some(Endpoint::Group(g))) = (end, h.project(id, end)) else {
                continue;
            };
            let Some(at) = completed.get(&h.scope(Some(g))).and_then(|child| child.ports.get(&portal)) else {
                continue;
            };
            let port = Some(if direction.horizontal() { at.y } else { at.x });
            // The arc runs from the segment's source unless reversed.
            if source != arcs[k].reversed {
                layered.links[first].source_port = port;
            } else {
                layered.links[last].target_port = port;
            }
        }
    }
}

/// Border vertices for open groups, the layers in a contiguous starting
/// order, title separations and cross clearances.
fn build_layers(
    cx: &Scope<'_>,
    clusters: &crate::clusters::Clusters,
    occupied: &[i64],
    terms: &[Terminal],
    reservations: &spacing::Reservations,
    layered: &mut Layered,
) -> Result<(), LayoutError> {
    let Scope { h, graph, direction, .. } = *cx;
    // Every layer an open group spans gets its start and end border vertex,
    // sized by the group's cross padding (and title in horizontal flows).
    let title_band = |g: GroupId| cx.title_band(g);
    for (c, &(first, last)) in clusters.spans.iter().enumerate() {
        let c = ClusterIx::new(c);
        let g = h.group_of(clusters.scopes[c.index()]);
        // A horizontal flow's lane title stands at its left, not across.
        let band = if clusters.lanes[c.index()].is_some() { 0.0 } else { title_band(g) };
        let (start, end) = crate::clusters::cross_pads(direction, graph.group(g).padding, band);
        for &rank in &occupied[occupied.partition_point(|&r| r < first)..occupied.partition_point(|&r| r <= last)] {
            for (size, is_start) in [(start, true), (end, false)] {
                layered.nodes.push(WorkNode {
                    size: Size::new(size, 0.0),
                    rank,
                    original: None,
                });
                layered.cluster.push(Some(c));
                layered.border.push(Some(Border { cluster: c, start: is_start }));
            }
        }
    }
    let mut by_rank = BTreeMap::<i64, Vec<VertexIx>>::new();
    for (i, n) in layered.nodes.iter_enumerated() {
        by_rank.entry(n.rank).or_default().push(i);
    }
    // Each cluster's first member in the layer being built.
    let mut first: IxVec<ClusterIx, VertexIx> = IxVec::filled(layered.clusters.len(), VertexIx::new(usize::MAX));
    for &rank in occupied {
        let layer = by_rank.get(&rank).cloned().unwrap_or_default();
        // Start contiguous: a cluster sits where its first member is.
        let layer = if clusters.is_empty() {
            layer
        } else {
            for &v in layer.iter().filter(|&&v| layered.border[v].is_none()) {
                let mut current = layered.cluster[v];
                while let Some(c) = current {
                    first[c] = first[c].min(v);
                    current = layered.parent(c);
                }
            }
            // Lanes stand in their declared order: `Layered::arrange`.
            let arranged = layered.arrange(&layer, &mut |_, units| {
                units.sort_by_key(|u| match *u {
                    crate::order::Unit::Vertex(v) => v,
                    crate::order::Unit::Cluster(c) => first[c],
                })
            })?;
            for &v in layer.iter().filter(|&&v| layered.border[v].is_none()) {
                let mut current = layered.cluster[v];
                while let Some(c) = current {
                    first[c] = VertexIx::new(usize::MAX);
                    current = layered.parent(c);
                }
            }
            arranged
        };
        layered.layers.push(layer);
    }
    // A vertical flow's title sits above the first layer: the box must be
    // as wide as the title plus padding. A horizontal flow's lane title
    // stands upright at its left: the lane must be as high as the title.
    {
        for (c, &(first, _)) in clusters.spans.iter().enumerate() {
            let c = ClusterIx::new(c);
            let g = h.group_of(clusters.scopes[c.index()]);
            let Some(title) = graph.group(g).title else {
                continue;
            };
            let across = match (direction.horizontal(), clusters.lanes[c.index()].is_some()) {
                (false, _) => title.width,
                (true, true) => title.height,
                (true, false) => continue,
            };
            let layer = &layered.layers[LayerIx::new(occupied.partition_point(|&r| r < first))];
            let border = |start: bool| *layer.iter().find(|&&v| layered.border[v] == Some(Border { cluster: c, start })).unwrap();
            let (s, e) = (border(true), border(false));
            let distance = across + (layered.nodes[s].size.width + layered.nodes[e].size.width) / 2.0;
            layered.separation.push(Separation {
                before: s,
                after: e,
                distance,
            });
        }
    }
    // A loop across the flow from a member of an open group turns beyond
    // its stubs: the member's innermost border keeps that reach inside. In
    // lane mode, so does any other end across the flow (a lane cannot grow:
    // its neighbour shares its border).
    let (before, after) = if direction.horizontal() {
        (Side::Top, Side::Bottom)
    } else {
        (Side::Left, Side::Right)
    };
    for layer in &layered.layers {
        for &v in layer {
            let (Some(c), None) = (layered.cluster[v], layered.border[v]) else {
                continue;
            };
            let Some((i, &Terminal::Item(item))) = layered.nodes[v].original.and_then(|i| Some((i, terms.get(i)?))) else {
                continue;
            };
            let border = |start: bool| *layer.iter().find(|&&u| layered.border[u] == Some(Border { cluster: c, start })).unwrap();
            let loops = &reservations.loops;
            for (side, start) in [(before, true), (after, false)] {
                let ends = !h.lanes.is_empty() && reservations.ends.iter().any(|&(at, _, _, s, _)| at == i && s == side);
                let end = if ends {
                    spacing::get(reservations.arrowheads[i], side) + 3.0 * cx.clearance
                } else {
                    0.0
                };
                let reach = loops.loop_reach(graph, item, side, cx.clearance).max(end);
                if reach > 0.0 {
                    let b = border(start);
                    let distance = (layered.nodes[v].size.width + layered.nodes[b].size.width) / 2.0 + reach;
                    let (before, after) = if start { (b, v) } else { (v, b) };
                    layered.separation.push(Separation { before, after, distance });
                }
            }
        }
    }
    // A member keeps a clearance inside a border its lane shares with the
    // next lane (lanes touch, so only their paddings part neighbouring
    // members): else a stub at its corner runs within a clearance of the
    // neighbour across the border.
    let last_lane = layered.clusters.indices().filter_map(|c| layered.lane(c)).max();
    for layer in &layered.layers {
        for &v in layer {
            if layered.border[v].is_some() || !matches!(layered.nodes[v].original.and_then(|i| terms.get(i)), Some(Terminal::Item(_))) {
                continue;
            }
            let Some(lane) = std::iter::successors(layered.cluster[v], |&c| layered.parent(c)).find(|&c| layered.lane(c).is_some()) else {
                continue;
            };
            let index = layered.lane(lane);
            for start in [true, false] {
                let shared = if start { index > Some(0) } else { index != last_lane };
                let Some(&b) = layer.iter().find(|&&u| layered.border[u] == Some(Border { cluster: lane, start })) else {
                    continue;
                };
                let reach = cx.clearance - layered.nodes[b].size.width;
                if shared && reach > 0.0 {
                    let distance = (layered.nodes[v].size.width + layered.nodes[b].size.width) / 2.0 + reach;
                    let (before, after) = if start { (b, v) } else { (v, b) };
                    layered.separation.push(Separation { before, after, distance });
                }
            }
        }
    }
    // Across the flow, the markers reserved there and the whole stubs of
    // ends spilled there: an open group's border keeps them inside.
    let loops = super::content::self_loops(graph);
    layered.cross_clearance = layered
        .nodes
        .indices()
        .map(|v| {
            // The first vertices are the terms, in order.
            let i = v.index();
            let margins = reservations.terminals.get(i).copied().unwrap_or_default();
            let reach = |side: Side| match terms.get(i) {
                Some(&Terminal::Item(item)) => reservations.loops.reach(item, side),
                _ => 0.0,
            };
            // A lane cannot grow over a loop's label beside a member (its
            // neighbour shares its border): placement reserves it.
            let label = match terms.get(i) {
                Some(&Terminal::Item(item)) if !h.lanes.is_empty() => super::content::loop_label_room(cx, reservations, &loops, i, item),
                _ => (0.0, 0.0),
            };
            if direction.horizontal() {
                (
                    margins.top.max(reach(Side::Top)).max(label.0),
                    margins.bottom.max(reach(Side::Bottom)).max(label.1),
                )
            } else {
                (
                    margins.left.max(reach(Side::Left)).max(label.0),
                    margins.right.max(reach(Side::Right)).max(label.1),
                )
            }
        })
        .collect();
    Ok(())
}
