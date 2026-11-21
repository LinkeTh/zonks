//! The hierarchy sweep (nested layouts, `hierarchy_sweep`): every closed
//! scope of a nested layout ranked and layered before any is placed, then
//! ordered in one sweep over the hierarchy (`order::hierarchy`); the
//! placement replays the orders.
//!
//! Ranking and layering read no placed child but for its size
//! (`Scope::item_size`, which ordering never reads) and the places of its
//! ports (`layering::link_ports`, `order::Link::source_port`): here the
//! sweep gives those places from the child's current border-port order.
//! A scope that wraps its isolated items ranks them by their sizes
//! (`ranking::wrap_isolated`): it is left out and orders itself when placed,
//! against its linked children's placed ports; a child of it is swept only
//! as the root of a hierarchy of its own.
//!
//! The placements replay the swept orders, so `ordering::sibling_labels`
//! (which sibling's ports parallel labels follow) does not run: the sweep
//! orders the labels with both siblings' ports and the members with their
//! ports (`parallel_labels_follow_the_sibling_with_constrained_members`,
//! `members_follow_the_port_order_when_both_fans_agree`). A link at a
//! child's portal beside the group counts at the child's centre while
//! sweeping (its side is decided only when the parent is placed); a
//! hierarchy with a portal a repair turned there is not swept.
use super::*;
use crate::order::{Nest, OrderTrace};

/// Whether a layout with `options` orders its closed scopes in one
/// hierarchy sweep: every nested layout (shared layers and lanes have no
/// closed linked groups).
pub(crate) fn hierarchy_sweep(options: &LayoutOptions) -> bool {
    options.nested()
}

/// The orders of one hierarchy sweep (`hierarchy_traces`).
pub(crate) struct Swept {
    /// Each swept scope's layer orders.
    pub traces: BTreeMap<ScopeId, OrderTrace>,
}

/// The layer orders of every closed scope of `spec` that is linked into
/// another one or has a linked child (but wrapping ones, and those `reused`
/// from a repair round's cache), from one sweep over each such hierarchy,
/// or `None` where no closed scope is linked into another one taking part
/// (the scopes order themselves, each on its own). A reused scope is no
/// nest: the others read its placed geometry as a placement would.
#[expect(clippy::too_many_arguments)]
pub(crate) fn hierarchy_traces(
    request: &LayoutRequest<'_>,
    orders: &Orders,
    h: &Hierarchy,
    repairs: &Repairs,
    faces: &BTreeMap<PortalId, Side>,
    spec: &CandidateSpec,
    structure: Structure,
    reused: &BTreeMap<ScopeId, ScopeGeometry>,
) -> Result<Option<Swept>, LayoutError> {
    if h.scopes.len() == 1 {
        return Ok(None); // No child scope can participate in a hierarchy sweep.
    }
    let mut ids = vec![];
    let mut layerings = vec![];
    for id in h
        .postorder()
        .into_iter()
        .filter(|&id| !h[id].open && !h[id].wraps && !reused.contains_key(&id))
    {
        let cx = Scope::new(request, orders, h, id, reused, repairs, faces, spec, structure, None);
        // Charged nothing, as `portal_faces` ranks ahead: the placements
        // that replay the orders rank and layer every scope again.
        let layering = crate::meter::uncharged(|| {
            let (mut metrics, mut diagnostics) = (QualityMetrics::default(), vec![]);
            layer(&cx, ranked(&cx, &mut metrics, &mut diagnostics)?)
        })?;
        layerings.push(layering);
        ids.push(id);
    }
    let index: BTreeMap<ScopeId, usize> = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
    let mut nests: Vec<Nest> = (layerings.iter_mut())
        .map(|l| Nest {
            g: std::mem::take(&mut l.layered),
            parent: None,
            children: vec![],
            outer: vec![],
        })
        .collect();
    // The linked children with a transit at a portal a repair turned.
    let mut loose = vec![false; ids.len()];
    for (k, &id) in ids.iter().enumerate() {
        let Some(group) = h[id].group else {
            continue;
        };
        let outer_scope = h.outer(group);
        let Some(&p) = index.get(&outer_scope) else {
            continue;
        };
        let pl = &layerings[p];
        let Some(v) = (pl.terms.iter()).position(|t| *t == Terminal::Item(Endpoint::Group(group))) else {
            continue;
        };
        let v = VertexIx::new(v);
        let mut outer = vec![];
        for port in &layerings[k].ports {
            for (si, segment) in h[outer_scope].segments.iter().enumerate() {
                for source in [true, false] {
                    if segment.terminal(source) != Terminal::Boundary(port.portal) {
                        continue;
                    }
                    let Some(a) = pl.segment_arc[si] else {
                        continue;
                    };
                    let Some((first, last)) = pl.arc_links[a] else {
                        continue;
                    };
                    // As `layering::link_ports` puts the port on the link.
                    let at_source = source != pl.arcs[a].reversed;
                    let link = if at_source { first } else { last };
                    let l = &nests[p].g.links[link];
                    let end = if at_source { l.source } else { l.target };
                    if end == v {
                        outer.push((port.vertex, link, at_source));
                    }
                }
            }
        }
        // A child without border ports orders on its own.
        if outer.is_empty() {
            continue;
        }
        // A transit at a portal a repair turned off its border-port side
        // would count at the child's centre: the sweep cannot know its
        // place before the child is placed. One beside the group from the
        // start counts there too.
        let ported: BTreeSet<PortalId> = layerings[k].ports.iter().map(|p| p.portal).collect();
        loose[k] = (h[outer_scope].segments.iter())
            .flat_map(|s| [s.terminal(true), s.terminal(false)])
            .any(|t| match t {
                Terminal::Boundary(portal) => {
                    let portal = &h.portals[portal.0 as usize];
                    portal.group == group
                        && portal.kind == PortalKind::Transit
                        && !ported.contains(&portal.id)
                        && faces.contains_key(&portal.id)
                        && repairs.turned(portal.id)
                }
                Terminal::Item(_) => false,
            });
        nests[k].parent = Some(p);
        nests[k].outer = outer;
        nests[p].children.push((k, v));
    }
    // A hierarchy with such a child is not swept: its scopes order
    // themselves when placed, bottom-up, reading the children's placed ports.
    for root in 0..nests.len() {
        if nests[root].parent.is_some() || nests[root].children.is_empty() {
            continue;
        }
        let mut members = vec![root];
        let mut k = 0;
        while k < members.len() {
            members.extend(nests[members[k]].children.iter().map(|c| c.0));
            k += 1;
        }
        if members.iter().any(|&m| loose[m]) {
            for m in members {
                nests[m].parent = None;
                nests[m].children.clear();
                nests[m].outer.clear();
            }
        }
    }
    if nests.iter().all(|n| n.parent.is_none()) {
        return Ok(None);
    }
    let budget = request.budget;
    // The layering flags only shape the layerings: options alike in the
    // rest sweep once (`OrderInput`).
    // Each hierarchy (a nest without a parent and its linked children,
    // recursively) sweeps on its own, with a cache entry of its own.
    let roots: Vec<usize> = (0..nests.len())
        .filter(|&k| nests[k].parent.is_none() && !nests[k].children.is_empty())
        .collect();
    for root in roots {
        let mut members = vec![root];
        let mut k = 0;
        while k < members.len() {
            members.extend(nests[members[k]].children.iter().map(|c| c.0));
            k += 1;
        }
        let local: BTreeMap<usize, usize> = members.iter().enumerate().map(|(j, &m)| (m, j)).collect();
        let mut part: Vec<Nest> = (members.iter())
            .map(|&m| {
                let n = &mut nests[m];
                Nest {
                    g: std::mem::take(&mut n.g),
                    parent: n.parent.map(|p| local[&p]),
                    children: n.children.iter().map(|&(c, v)| (local[&c], v)).collect(),
                    outer: n.outer.clone(),
                }
            })
            .collect();
        match orders.find_swept(&part, budget) {
            (_, Some((layers, units))) => {
                // A known sweep costs what sweeping it charged.
                crate::meter::charge(units, crate::meter::Stage::Ordering)?;
                for (n, layers) in part.iter_mut().zip(layers) {
                    n.g.layers = layers;
                }
            }
            (hash, None) => {
                let unswept = part.clone();
                // The sweep's units, counted apart and then charged.
                crate::meter::check(crate::meter::Stage::Ordering)?;
                let meter = crate::meter::child();
                let swept = crate::meter::scope(meter.clone(), || crate::order::hierarchy(&mut part, budget));
                let units = meter.map_or(0, |m| m.spent());
                crate::meter::charge(units, crate::meter::Stage::Ordering)?;
                swept?;
                let layers = part.iter().map(|n| n.g.layers.clone()).collect();
                orders.insert_swept(hash, &unswept, budget, layers, units);
            }
        }
        for (&m, n) in members.iter().zip(part) {
            nests[m].g = n.g;
        }
    }
    let root_of = |mut k: usize| {
        while let Some(p) = nests[k].parent {
            k = p;
        }
        ids[k]
    };
    let root: BTreeMap<ScopeId, ScopeId> = (0..nests.len())
        // The scopes in no hierarchy order themselves when placed (and
        // reuse the reductions known so far, `Orders`).
        .filter(|&k| nests[k].parent.is_some() || !nests[k].children.is_empty())
        .map(|k| (ids[k], root_of(k)))
        .collect();
    let traces = (ids.into_iter().zip(nests))
        .filter(|(id, _)| root.contains_key(id))
        .map(|(id, n)| {
            let trace = OrderTrace {
                layers: n.g.layers,
                graph: None,
                swept_root: root.get(&id).copied(),
            };
            (id, trace)
        })
        .collect();
    Ok(Some(Swept { traces }))
}
