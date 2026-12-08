//! Crossing attribution of a judged candidate (the `attribution` feature).
use super::*;

/// Each visible connector segment's straight polyline after placement and
/// ports: its docks, stubs and corridor dummies (crossing attribution).
pub(super) fn placement_routes(
    graph: &MeasuredGraph,
    h: &Hierarchy,
    docks: &Docks,
    corridors: &BTreeMap<(ScopeId, EdgeId), Vec<Point>>,
) -> BTreeMap<(EdgeId, ScopeId), Vec<Point>> {
    let mut routes = BTreeMap::new();
    for edge in &h.edges {
        if !graph.semantic.edges.iter().any(|e| e.id == edge.edge && e.visible) {
            continue;
        }
        for segment in &edge.segments {
            let (a, b) = (docks.dock(segment, true), docks.dock(segment, false));
            let mut points = vec![a.point, a.stub];
            if let Some(corridor) = corridors.get(&(segment.scope, edge.edge)) {
                let mut corridor = corridor.clone();
                if a.stub.distance(*corridor.last().unwrap()) < a.stub.distance(corridor[0]) {
                    corridor.reverse();
                }
                points.extend(corridor);
            }
            points.extend([b.stub, b.point]);
            routes.insert((edge.edge, segment.scope), points);
        }
    }
    routes
}
/// The placement, channel and routed stages' events and each connector
/// segment's routing facts (crossing attribution). `routed`: the scene
/// holds the routed connectors (else only the placement and channel stages
/// are attributed).
pub(super) fn attribute(
    attach: &crate::attach::Attach<'_>,
    placement: &crate::attach::Placement,
    routed: bool,
    ports: (&Docks, &SceneIndex),
    routes: &BTreeMap<(EdgeId, ScopeId), Vec<Point>>,
    probe: &crate::attribution::RouteProbe,
    record: &mut crate::attribution::CandidateRecord,
) {
    let (docks, index) = ports;
    let crate::attach::Placement {
        geometries,
        scene,
        regions,
        reservations,
        ..
    } = placement;
    let scene = routed.then_some(scene);
    let crate::attach::Attach { request, h, .. } = *attach;
    use crate::attribution::{EdgeRecord, Locator, ScopeLayers};
    record.layers = geometries
        .iter()
        .map(|(&scope, g)| {
            let d = h[scope].direction;
            let origin = regions[&scope];
            let shift = crate::channel::to_frame(d, Point::new(origin.x, origin.y)).1;
            let r = g.record.get().expect("scope records exist with the feature");
            ScopeLayers {
                scope,
                layers: r.layers.iter().map(|&(r, a)| (r, a + shift)).collect(),
            }
        })
        .collect();
    let locator = Locator {
        scopes: record
            .layers
            .iter()
            .map(|l| (l.scope, regions[&l.scope], h[l.scope].direction, l.layers.as_slice()))
            .collect(),
    };
    let visible = |e: EdgeId| request.graph.semantic.edges.iter().any(|s| s.id == e && s.visible);
    let joined = |pick: &dyn Fn(EdgeId, ScopeId) -> Vec<Point>| -> Vec<(EdgeId, Vec<Point>)> {
        h.edges
            .iter()
            .filter(|e| visible(e.edge))
            .map(|e| {
                let points = e.segments.iter().flat_map(|s| pick(e.edge, s.scope)).collect();
                (e.edge, points)
            })
            .collect()
    };
    let straight = |e: EdgeId, s: ScopeId| routes.get(&(e, s)).cloned().unwrap_or_default();
    // Stages not reached (routing failed before or while planning, or
    // before the scene was complete) stay absent.
    let mut stages = vec![("placement", joined(&straight))];
    if probe.planned_done {
        stages.push((
            "channels",
            joined(&|e, s| probe.planned.get(&(e, s)).cloned().unwrap_or_else(|| straight(e, s))),
        ));
    }
    if let Some(scene) = scene {
        stages.push(("routed", scene.edges.iter().map(|e| (e.id, e.points.clone())).collect()));
    }
    for (name, routes) in stages {
        let routes = routes.iter().filter(|(_, p)| p.len() >= 2).map(|(id, p)| (*id, p.as_slice()));
        record.stages.insert(name.into(), locator.events(routes, Point::default()));
    }
    for edge in h.edges.iter().filter(|e| visible(e.edge)) {
        for segment in &edge.segments {
            // Working ranks (items on even ranks, labels between).
            let rank = |term| h.project(segment.scope, term).and_then(|item| index.items.get(&item).map(|i| 2 * i.rank));
            let (source, target) = (rank(segment.source), rank(segment.target));
            let key = (edge.edge, segment.scope);
            let reversed = matches!((source, target), (Some(a), Some(b)) if b < a);
            let (upper, lower) = if reversed { (target, source) } else { (source, target) };
            let placed = geometries[&segment.scope].record.get().expect("scope records exist with the feature");
            record.edges.push(EdgeRecord {
                edge: edge.edge,
                scope: segment.scope,
                upper,
                lower,
                reversed,
                labeled: reservations.contains_key(&edge.edge),
                docks: [true, false].map(|source| docks.get(segment, source).map(|p| (p.side, p.dock.point))),
                order_segments: placed.order_segments.get(&edge.edge).cloned().unwrap_or_default(),
                carrier: reservations
                    .get(&edge.edge)
                    .filter(|l| l.scope == segment.scope)
                    .map(|l| crate::attribution::CarrierRecord {
                        rank: placed.label_ranks.get(&edge.edge).copied(),
                        envelope: l.envelope,
                        start: l.carrier_start,
                        end: l.carrier_end,
                    }),
                method: probe.methods.get(&key).cloned().unwrap_or_default(),
                flags: probe.flags.get(&key).cloned().unwrap_or_default(),
                middles: probe.middles.get(&key).map_or(vec![], |m| m.iter().map(|r| 2 * r).collect()),
            });
        }
    }
    // After the edges: only connectors with order segments can mismatch.
    if let Some(events) = record.stages.get("routed") {
        record.first_mismatch = record.mismatch(events);
    }
}

/// Adds the scopes' ordering events, scorer totals and hashes to `record`,
/// and the phase timings of the scopes placed now (`fresh`).
pub(super) fn add_scope_records(
    record: &mut crate::attribution::CandidateRecord,
    geometries: &BTreeMap<ScopeId, ScopeGeometry>,
    fresh: &std::collections::BTreeSet<ScopeId>,
) {
    // Cached scopes keep the ordering they were placed with; only scopes
    // placed now add time.
    let mut hashes = vec![];
    for (id, geometry) in geometries {
        geometry.record.read(|r| {
            if fresh.contains(id) {
                for (key, ms) in &r.timings.0 {
                    *record.timings.0.entry(key.clone()).or_default() += ms;
                }
            }
            hashes.push((*id, r.rank_hash, r.order_hash));
            record.stages.entry("order".into()).or_default().extend(r.events.iter().cloned());
            record.scorer_crossings += r.scorer.0;
            record.scorer_detours += r.scorer.1;
        });
    }
    let ranks: Vec<_> = hashes.iter().map(|h| (h.0, h.1)).collect();
    let orders: Vec<_> = hashes.iter().map(|h| (h.0, h.2)).collect();
    record.rank_hash = crate::attribution::hash(ranks);
    record.order_hash = crate::attribution::hash(orders);
}
