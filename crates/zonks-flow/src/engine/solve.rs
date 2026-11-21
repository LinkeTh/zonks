//! One complete candidate: every scope placed (or reused from the repair cache),
//! routed, measured and validated.
use super::*;
use crate::attach::Placement;
use crate::recorder::{RECORDING, Recorded, Stamp};
use crate::scope::{PlacedChild, PortalEnd};
use crate::select::Unchecked;

/// One complete, validated candidate as `spec` describes it, or a replay of
/// `replay`'s layer orders.
#[cfg(test)]
pub(super) fn solve(
    cx: &Component<'_>,
    repairs: &Repairs,
    cache: &mut BTreeMap<ScopeId, ScopeGeometry>,
    spec: CandidateSpec,
    replay: Option<&BTreeMap<ScopeId, OrderTrace>>,
    router: &mut Router,
) -> Result<Candidate, LayoutError> {
    solve_unchecked(cx, repairs, Some(cache), spec, replay, None, router)?.check(cx.request)
}

/// Work units per item and segment of a placed scope (`place`).
const SCOPE_WEIGHT: u64 = 32;

/// Every layout scope of one spec placed, nothing routed yet (`place`).
#[derive(Clone)]
pub(super) struct Placed {
    pub spec: CandidateSpec,
    /// The sides the closed children's portals face by their layout
    /// scope's ranks (`scope::portal_faces`).
    pub faces: BTreeMap<PortalId, Side>,
    /// Each placed layout scope's layer orders.
    pub traces: BTreeMap<ScopeId, OrderTrace>,
    /// What placing the scopes recorded (`scope::place`'s metrics and
    /// diagnostics).
    pub metrics: QualityMetrics,
    pub diagnostics: Vec<Diagnostic>,
    pub geometries: BTreeMap<ScopeId, ScopeGeometry>,
    /// The crossings of the layer orders, summed over the layout scopes
    /// (`ScopeGeometry::order_crossings`).
    pub order_crossings: usize,
    /// The root scope's placed area, before routing.
    pub area: f64,
    /// The candidate's record so far (feature `attribution`).
    record: Recorded<crate::attribution::CandidateRecord>,
}

/// Every layout scope of `spec` placed in postorder, or a replay of
/// `replay`'s layer orders. With a `cache` (the single candidate's repair
/// rounds), a scope no repair touched since (`Repairs::dirty`) reuses its
/// cached geometry unless replayed, and every placed scope is cached.
pub(super) fn place(
    cx: &Component<'_>,
    repairs: &Repairs,
    mut cache: Option<&mut BTreeMap<ScopeId, ScopeGeometry>>,
    spec: CandidateSpec,
    replay: Option<&BTreeMap<ScopeId, OrderTrace>>,
) -> Result<Placed, LayoutError> {
    let (request, h) = (cx.request, cx.h);
    if request.options.placement == crate::model::Placement::Grid {
        let start = Stamp::now();
        let size = h
            .scopes
            .iter()
            .map(|s| crate::meter::count_units([s.items.len(), s.segments.len()]))
            .fold(0u64, u64::saturating_add);
        crate::meter::charge(SCOPE_WEIGHT.saturating_mul(size), crate::meter::Stage::Placement)?;
        let (geometries, faces) = crate::scope::grid::place(request, h, repairs)?;
        let mut record = Recorded::new(|| crate::select::record_of(&spec));
        record.with(|r| {
            crate::attribution::add_time(&mut r.timings, "scopes", start);
            add_scope_records(r, &geometries, &geometries.keys().copied().collect());
        });
        let root = geometries[&ScopeId(0)].size;
        return Ok(Placed {
            spec,
            faces,
            geometries,
            record,
            traces: BTreeMap::new(),
            metrics: QualityMetrics::default(),
            diagnostics: vec![],
            order_crossings: 0,
            area: root.width * root.height,
        });
    }
    let mut metrics = QualityMetrics::default();
    let mut traces = BTreeMap::new();
    let mut diagnostics = vec![];
    let mut geometries: BTreeMap<ScopeId, ScopeGeometry> = BTreeMap::new();
    let mut fresh = Recorded::<std::collections::BTreeSet<ScopeId>>::default();
    let start = Stamp::now();

    // The sides of the closed children's portals, from each layout scope's
    // ranks before its children are placed (`scope::portal_faces`), parents
    // first: a transit's inner part faces as its outer portal does. One
    // meter for all of them, charged nothing: every unit is charged again by
    // the placements below (`ranking::ranks_ahead`).
    let mut faces = BTreeMap::new();
    crate::meter::uncharged(|| {
        for id in h.postorder().into_iter().rev().filter(|&id| !h[id].open) {
            crate::scope::portal_faces(request, cx.orders, h, id, repairs, &spec, cx.structure, &mut faces);
        }
    });
    // With a cache (a repair round), a scope no repair touched is reused,
    // unless it was swept in a hierarchy one of whose members is dirty: a
    // changed member changes its parent's ports, and so every member's
    // order. A replay places every scope (reused geometry would skip its
    // order).
    let reused: BTreeMap<ScopeId, ScopeGeometry> = match cache.as_deref() {
        Some(cache) if replay.is_none() => {
            let dirty_roots: std::collections::BTreeSet<ScopeId> = (cache.iter())
                .filter(|(id, _)| repairs.dirty.contains(id))
                .filter_map(|(_, g)| g.swept_root)
                .collect();
            (cache.iter())
                .filter(|(id, g)| !repairs.dirty.contains(id) && g.swept_root.is_none_or(|r| !dirty_roots.contains(&r)))
                .map(|(id, g)| (*id, g.clone()))
                .collect()
        }
        _ => BTreeMap::new(),
    };
    // A nested layout orders the closed scopes of each linked hierarchy in
    // one sweep (`scope::hierarchy_traces`), but the reused ones; the
    // placements replay those orders.
    let hierarchical = crate::scope::hierarchy_sweep(request.options);
    let swept = match replay {
        None if hierarchical => crate::scope::hierarchy_traces(request, cx.orders, h, repairs, &faces, &spec, cx.structure, &reused)?,
        _ => None,
    };
    // Each placed scope's own metrics and diagnostics, summed in postorder
    // at the end.
    let mut placements = BTreeMap::<ScopeId, (QualityMetrics, Vec<Diagnostic>)>::new();
    // Open groups have no layout of their own: their layout scope places them.
    for id in h.postorder().into_iter().filter(|&id| !h[id].open) {
        if let Some(geometry) = reused.get(&id) {
            metrics.reused_repair_scopes += 1;
            geometries.insert(id, geometry.clone());
            continue;
        }
        // A scope's placement visits its items and segments many times
        // (layering, ports, docks, channels, spacing): charged per item and
        // segment, with a weight for those passes.
        let size = crate::meter::count_units([h[id].items.len(), h[id].segments.len()]);
        crate::meter::charge(SCOPE_WEIGHT.saturating_mul(size), crate::meter::Stage::Placement)?;
        let ordered = (replay.or(swept.as_ref().map(|s| &s.traces))).and_then(|r| r.get(&id));
        let mut trace = None;
        let placement = placements.entry(id).or_default();
        let geom = crate::scope::place(
            request,
            cx.orders,
            h,
            id,
            &geometries,
            repairs,
            &faces,
            &spec,
            cx.structure,
            ordered,
            &mut trace,
            &mut placement.0,
            &mut placement.1,
        )?;
        // The hierarchy that ordered the scope, kept through replays.
        let swept_root = ordered.and_then(|t| t.swept_root);
        traces.extend(trace.map(|t| (id, OrderTrace { swept_root, ..t })));
        let mut geom = geom;
        geom.swept_root = swept_root;
        fresh.with(|p| {
            p.insert(id);
        });
        if let Some(cache) = cache.as_deref_mut() {
            cache.insert(id, geom.clone());
        }
        geometries.insert(id, geom);
    }
    for id in h.postorder() {
        if let Some((m, d)) = placements.remove(&id) {
            metrics.feedback_arcs += m.feedback_arcs;
            metrics.rank_pivots += m.rank_pivots;
            metrics.working_nodes += m.working_nodes;
            metrics.declaration_displacement += m.declaration_displacement;
            diagnostics.extend(d);
        }
    }
    let mut record = Recorded::new(|| crate::attribution::CandidateRecord {
        replayed: replay.is_some(),
        ..crate::select::record_of(&spec)
    });
    record.with(|r| {
        crate::attribution::add_time(&mut r.timings, "scopes", start);
        fresh.read(|fresh| add_scope_records(r, &geometries, fresh));
    });
    let root = geometries[&ScopeId(0)].size;
    Ok(Placed {
        spec,
        faces,
        traces,
        metrics,
        diagnostics,
        order_crossings: geometries.values().map(|g| g.order_crossings).sum(),
        area: root.width * root.height,
        geometries,
        record,
    })
}

/// [`solve`] with the validation left to the selection (`Unchecked`):
/// `place`, then `route`. With a `screen` (`screen_bound`), a solve whose
/// layer orders cross more often ends once its scopes are placed, unrouted:
/// a `SearchExhausted` (`order-screened`) that discards only this solve.
pub(super) fn solve_unchecked(
    cx: &Component<'_>,
    repairs: &Repairs,
    cache: Option<&mut BTreeMap<ScopeId, ScopeGeometry>>,
    spec: CandidateSpec,
    replay: Option<&BTreeMap<ScopeId, OrderTrace>>,
    screen: Option<usize>,
    router: &mut Router,
) -> Result<Unchecked, LayoutError> {
    let placed = place(cx, repairs, cache, spec, replay)?;
    if screen.is_some_and(|bound| placed.order_crossings > bound) {
        return Err(LayoutError::SearchExhausted(Diagnostic::new(
            "order-screened",
            "The layer orders cross more often than the incumbent's: not routed",
        )));
    }
    route(cx, repairs, placed, router)
}

/// `placed` routed with its own spec, measured and, in a build that records
/// attribution, validated (so its record keeps a failure); otherwise the
/// selection validates it only when it would choose it (`Unchecked`).
pub(super) fn route(cx: &Component<'_>, repairs: &Repairs, placed: Placed, router: &mut Router) -> Result<Unchecked, LayoutError> {
    let (request, h) = (cx.request, cx.h);
    let Placed {
        spec,
        faces,
        mut metrics,
        diagnostics,
        geometries,
        order_crossings,
        mut record,
        ..
    } = placed;
    use crate::attribution::add_time;
    let start = Stamp::now();
    let border_ports: std::collections::BTreeSet<PortalId> = (geometries.values()).flat_map(|g| g.border_ports.keys().copied()).collect();
    let mut placement = assemble(request, h, geometries);
    // Keep the conservative candidate available. Quality candidates may
    // align carriers and portals before reserving routes.
    let align = spec.align_attachments;
    let facts = EdgeFacts::new(request.graph);
    let attach = crate::attach::Attach {
        request,
        h,
        facts: &facts,
        repairs,
        faces: &faces,
    };
    crate::attach::assign_portals(&attach, &mut placement, align);
    let index = SceneIndex::new(&placement.scene);
    let docks = Docks::build(&attach, &index, &placement.corridors, &placement.orders);
    // Grid geometry reserves its carrier at the measured port or on a free shelf.
    if align && request.options.placement == crate::model::Placement::Layered {
        crate::attach::align_labels(&attach, &mut placement, &docks, &index);
    }
    record.with(|r| add_time(&mut r.timings, "ports", start));
    let routes = Recorded::new(|| placement_routes(request.graph, h, &docks, &placement.corridors));
    let start = Stamp::now();
    keep_partial(router, &record);
    let inputs = crate::routing::Inputs {
        protect_portal_stubs: repairs.protect_portal_stubs,
        request,
        h,
        regions: &placement.regions,
        reservations: &placement.reservations,
        corridors: &placement.corridors,
        docks: &docks,
        index: &index,
        facts: &facts,
        border_ports: &border_ports,
    };
    let routing = crate::routing::route_scene(&inputs, &mut placement.scene, router);
    // Routing has ended: the candidate waits for its judgement without its
    // search tables (a round's routed candidates wait together), which go
    // to the next router.
    let scratch = router.release_scratch();
    cx.scratch.borrow_mut().push(scratch);
    // A failed routing keeps the placement and, once planned, the channels.
    if routing.is_err() {
        record.with(|r| {
            routes.read(|routes| {
                router.probe.read(|probe| {
                    attribute(&attach, &placement, false, &index, routes, probe, r);
                });
            });
        });
        keep_partial(router, &record);
    }
    metrics.routing = routing?;
    crate::routing::stairs::flatten(request.graph, request.options.edge_clearance, &mut placement.scene);
    record.with(|r| add_time(&mut r.timings, "route", start));
    // Public output follows declaration order, never traversal order or ID ordering.
    sort_declared(request.graph, &mut placement.scene);
    crate::terminals::place(request.graph, request.options, &request.budget, h, &mut placement.scene)?;
    // Attributed before validation, so a rejected scene keeps its stages.
    record.with(|r| {
        routes.read(|routes| {
            router.probe.read(|probe| {
                attribute(&attach, &placement, true, &index, routes, probe, r);
            });
        });
        r.crossings = r.stages["routed"].len();
        r.bends = placement.scene.edges.iter().map(|e| e.points.len().saturating_sub(2)).sum();
    });
    keep_partial(router, &record);
    let mut scene = placement.scene;
    // Validation and measurement, without the attribution's own work.
    let start = Stamp::now();
    // The bounds hold everything painted, terminal labels included, before
    // the validator checks that they do.
    scene.bounds = crate::components::content_bounds(&scene).inflate(request.options.edge_clearance);
    if RECORDING {
        validate::built(request.graph, request.options, &scene)?;
    }
    measure(&scene, &mut metrics)?;
    record.with(|r| {
        add_time(&mut r.timings, "measure", start);
        r.crossings = metrics.crossings;
        r.bends = metrics.bends;
    });
    let candidate = Candidate {
        scene,
        metrics,
        diagnostics,
        order_crossings,
        record: record.map(Box::new),
    };
    Ok(Unchecked::new(candidate, RECORDING))
}

/// The candidate's record as far as it got, kept by the router in case the
/// candidate fails (`attribution::RouteProbe::partial`).
fn keep_partial(router: &mut Router, record: &Recorded<crate::attribution::CandidateRecord>) {
    router.probe.with(|probe| {
        record.read(|r| probe.partial = Some(Box::new(r.clone())));
    });
}
/// The placed scopes joined into one scene at their origins, with each
/// scope's region, the labels, corridors and open-group endpoints they
/// reserved (in scene coordinates) and their port orders.
fn assemble(request: &LayoutRequest<'_>, h: &Hierarchy, geometries: BTreeMap<ScopeId, ScopeGeometry>) -> Placement {
    let mut scene = LayoutScene::default();
    let root = &geometries[&ScopeId(0)];
    scene.bounds = Rect::new(0.0, 0.0, root.size.width, root.size.height);
    let mut regions = BTreeMap::new();
    let mut reservations = BTreeMap::new();
    let mut corridors = BTreeMap::<(ScopeId, EdgeId), Vec<Point>>::new();
    let mut endpoints = BTreeMap::new();
    let mut stack = vec![(ScopeId(0), Point::default())];
    while let Some((scope, origin)) = stack.pop() {
        let geometry = &geometries[&scope];
        regions.insert(scope, Rect::new(origin.x, origin.y, geometry.size.width, geometry.size.height));
        for label in &geometry.labels {
            let label = label.translated(origin);
            scene.labels.push(LabelPlacement {
                edge: label.edge,
                // Labels belong to their edge's containment owner; the
                // reservation keeps the layout scope that routes it.
                scope: h.edges.iter().find(|e| e.edge == label.edge).unwrap().owner,
                bounds: label.envelope,
            });
            reservations.insert(label.edge, label);
        }
        for (&edge, points) in &geometry.corridors {
            corridors.insert((scope, edge), points.iter().map(|p| p.translated(origin)).collect());
        }
        for &PortalEnd { portal, side, point } in &geometry.endpoints {
            endpoints.insert(portal, (side, point.translated(origin)));
        }
        for group in &geometry.groups {
            let group = group.translated(origin);
            regions.insert(h.scope(Some(group.id)), group.bounds);
            scene.groups.push(GroupPlacement {
                id: group.id,
                bounds: group.bounds,
                title: group.title,
                rank: group.rank,
                order: group.order,
            });
        }
        for &PlacedChild {
            item,
            bounds: rect,
            rank,
            order,
        } in &geometry.children
        {
            let rect = rect.translated(origin);
            match item {
                Endpoint::Node(id) => {
                    let m = request.graph.node(id);
                    scene.nodes.push(NodePlacement {
                        id,
                        bounds: rect,
                        outline: rect.inset(m.margins),
                        rank,
                        order,
                    });
                }
                Endpoint::Group(id) => {
                    let child = h.scope(Some(id));
                    let title = geometries[&child].title.map(|r| r.translated(Point::new(rect.x, rect.y)));
                    scene.groups.push(GroupPlacement {
                        id,
                        bounds: rect,
                        title,
                        rank,
                        order,
                    });
                    stack.push((child, Point::new(rect.x, rect.y)));
                }
            }
        }
    }
    let orders: crate::docks::PortOrders = geometries
        .iter()
        .flat_map(|(&scope, g)| g.port_order.iter().map(move |(&(item, side), list)| ((scope, item, side), list.clone())))
        .collect();
    Placement {
        geometries,
        scene,
        regions,
        reservations,
        corridors,
        endpoints,
        orders,
    }
}
/// Order scene objects by declaration, never by traversal or identity.
pub(crate) fn sort_declared(graph: &MeasuredGraph, scene: &mut LayoutScene) {
    let nodes: BTreeMap<_, _> = graph.semantic.nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let groups: BTreeMap<_, _> = graph.semantic.groups.iter().enumerate().map(|(i, g)| (g.id, i)).collect();
    let edges: BTreeMap<_, _> = graph.semantic.edges.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
    scene.nodes.sort_by_key(|n| nodes[&n.id]);
    scene.groups.sort_by_key(|g| groups[&g.id]);
    scene.edges.sort_by_key(|e| edges[&e.id]);
    scene.labels.sort_by_key(|l| edges[&l.edge]);
    scene.terminal_labels.sort_by_key(|l| (edges[&l.edge], l.end));
}
