//! Phase 3: crossing reduction, node sides and port offsets.
use super::*;

/// Phase 3: crossing reduction, with the reduced orders' `order::scored`
/// crossings and detours where a reduction (or its cached result) counted
/// them (not for a replay).
pub(super) fn order(cx: &Scope<'_>, l: &mut Layering) -> Result<Option<(usize, usize)>, LayoutError> {
    let Scope { request, id, .. } = *cx;
    let Layering { layered, .. } = l;
    let order_budget = request.budget;
    let mut scored = None;
    if let Some(trace) = cx.replay {
        // A replay rebuilds the layering its trace was taken from: an order
        // that does not fit it is an engine invariant failure.
        if !layered.replay(trace) {
            let mut d = Diagnostic::new("order-replay", "A replayed order does not fit this scope's layering");
            d.scope = Some(id);
            return Err(LayoutError::Internal(d));
        }
    } else {
        // `reduce` changes only the layers' orders, a function of its input;
        // the layering flags only shape `layered`, which the input holds:
        // options whose layerings come out alike reduce once.
        let input = OrderInput {
            layered,
            budget: order_budget,
        };
        let (hash, known) = cx.orders.find(&input);
        match known {
            Some((layers, counted)) => {
                // A known reduction is free: its work was charged once.
                crate::meter::check(crate::meter::Stage::Ordering)?;
                layered.layers = layers;
                scored = Some(counted);
            }
            None => {
                let input = input.owned();
                // The reduction's units, counted apart and then charged.
                crate::meter::check(crate::meter::Stage::Ordering)?;
                let meter = crate::meter::child();
                let reduced = crate::meter::scope(meter.clone(), || crate::order::reduce(layered, order_budget));
                let units = meter.map_or(0, |m| m.spent());
                crate::meter::charge(units, crate::meter::Stage::Ordering)?;
                let counted = reduced?;
                cx.orders.insert(hash, input, layered.layers.clone(), counted);
                scored = Some(counted);
            }
        }
    }
    // Every arrangement keeps the lanes in their declared order; a replayed
    // or searched order that does not is an internal error.
    if !crate::order::lanes_in_order(layered) {
        let mut d = Diagnostic::new("lane-order", "An order breaks the lanes' declared order");
        d.scope = Some(id);
        return Err(LayoutError::Internal(d));
    }
    Ok(scored)
}

/// A rightward alignment can put a box link after the member links on both
/// facing sides. Other alignments try the ordinary opposite-end order.
pub(super) fn parallel_box_links(cx: &Scope<'_>) -> BTreeSet<EdgeId> {
    if !cx.o.nested() || cx.alignment.is_multiple_of(2) {
        return BTreeSet::new();
    }
    let mut boxes = vec![];
    let mut members = BTreeSet::new();
    for s in &cx.scope.segments {
        let (Terminal::Boundary(a), Terminal::Boundary(b)) = (s.source, s.target) else {
            continue;
        };
        let (Some(&sa), Some(&sb)) = (cx.faces.get(&a), cx.faces.get(&b)) else {
            continue;
        };
        if cx.repairs.portal_side(a, sa) != sa || cx.repairs.portal_side(b, sb) != sb || sa == sb {
            continue;
        }
        let (a, b) = (&cx.h.portals[a.0 as usize], &cx.h.portals[b.0 as usize]);
        if a.kind != b.kind
            || a.group == b.group
            || Some(a.group) == cx.scope.group
            || Some(b.group) == cx.scope.group
            || !cx.graph.semantic_edge(s.edge).expect("a scope segment's edge").visible
        {
            continue;
        }
        let pair = (a.group.min(b.group), a.group.max(b.group));
        match a.kind {
            PortalKind::GroupEndpoint => boxes.push((s.edge, pair)),
            PortalKind::Transit => {
                members.insert(pair);
            }
        }
    }
    boxes
        .into_iter()
        .filter_map(|(edge, pair)| members.contains(&pair).then_some(edge))
        .collect()
}

/// Order parallel labels by the sibling with the more constrained interior
/// (a scope that orders itself, outside the hierarchy sweep).
pub(super) fn sibling_labels(cx: &Scope<'_>, l: &mut Layering, score: (usize, usize)) -> Result<(usize, usize), LayoutError> {
    if score.0 == 0 || !cx.o.nested() || cx.replay.is_some() {
        return Ok(score);
    }
    let mut bundles = BTreeMap::<(GroupId, GroupId, i64), Vec<(VertexIx, f64, f64)>>::new();
    for (k, label) in l.label_vertex.iter().enumerate() {
        let (Some(label), Some((first, last))) = (label, l.arc_links[k]) else {
            continue;
        };
        let (Some(a), Some(b)) = (l.layered.links[first].source_port, l.layered.links[last].target_port) else {
            continue;
        };
        let arc = &l.arcs[k];
        let (Some(Terminal::Item(Endpoint::Group(source))), Some(Terminal::Item(Endpoint::Group(target)))) =
            (l.terms.get(arc.source), l.terms.get(arc.target))
        else {
            continue;
        };
        bundles
            .entry((*source, *target, l.layered.nodes[*label].rank))
            .or_default()
            .push((*label, a, b));
    }
    let constrained: BTreeSet<_> = cx.graph.semantic.order_constraints.iter().flat_map(|c| [c.before, c.after]).collect();
    let mut flexible = BTreeMap::new();
    let mut movable_ports = |group| *flexible.entry(group).or_insert_with(|| movable_port_count(cx.h, group, &constrained));
    let mut changes = vec![];
    let mut positions = None;
    for ((source, target, rank), mut peers) in bundles.into_iter().filter(|(_, p)| p.len() > 1) {
        peers.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)));
        if peers.windows(2).all(|w| w[0].2 <= w[1].2) {
            continue;
        }
        // Only this bundle's slots move. Other ports keep their relative order.
        let mut free = |group| movable_ports(group).is_some_and(|count| count >= peers.len());
        let (source_free, target_free) = (free(source), free(target));
        if source_free == target_free {
            continue;
        }
        if source_free {
            peers.sort_by(|a, b| a.2.total_cmp(&b.2));
        }
        let positions = positions.get_or_insert_with(|| l.layered.positions());
        let mut slots: Vec<_> = peers.iter().map(|p| positions[p.0]).collect();
        slots.sort_unstable();
        let layer = LayerIx::new(l.occupied.binary_search(&rank).expect("a label occupies its layer"));
        for (slot, (v, _, _)) in slots.into_iter().zip(peers) {
            let old = std::mem::replace(&mut l.layered.layers[layer][slot], v);
            if old != v {
                changes.push((layer, slot, old));
            }
        }
    }
    if changes.is_empty() {
        return Ok(score);
    }
    let after = crate::order::scored(&l.layered)?;
    if after <= score {
        return Ok(after);
    }
    for (layer, slot, v) in changes {
        l.layered.layers[layer][slot] = v;
    }
    Ok(score)
}

/// Count the ports that can follow an external order. They either reach one
/// terminal or reach members without internal links or hard order constraints.
fn movable_port_count(h: &Hierarchy, group: GroupId, constrained: &BTreeSet<Endpoint>) -> Option<usize> {
    let child = &h[h.scope(Some(group))];
    let mut first = None;
    let mut same_end = true;
    let mut ports = 0;
    let mut internal = false;
    for segment in &child.segments {
        let inner = [true, false].into_iter().find_map(|source| match segment.terminal(source) {
            Terminal::Boundary(p) if h.portals[p.0 as usize].group == group => Some(segment.terminal(!source)),
            _ => None,
        });
        if let Some(inner) = inner {
            ports += 1;
            same_end &= *first.get_or_insert(inner) == inner;
        } else {
            internal = true;
        }
    }
    (same_end || !internal && !child.items.iter().any(|item| constrained.contains(item))).then_some(ports)
}

/// What `ports` gives: the port fractions, the exact sides' port orders,
/// the closed children's portal sides, their sides' outer orders and the
/// coordinates.
type Ported = (PortFractions, PortOrder, PortalSides, OuterOrder, IxVec<VertexIx, f64>);
/// Phases 3b and 4: the port offsets placement aligns to, and coordinates
/// across the flow. Ports are first ordered by normalized layer positions;
/// where a side's peers lie in different layers, that order can disagree
/// with the coordinates, so the side is ordered again by them (an exact key)
/// and placement repeats until the order holds (at most `PORT_ORDER_ROUNDS`
/// times; a side the last coordinates would still reorder is not exact).
/// Docking keeps the exact sides' order.
///
/// Where a closed child's side of border ports had uncertain places
/// (`certain_places`) and docking keeps border ports' places (aligned
/// attachments), placement is tried again with those places. The even
/// slots only guessed where the ports dock, so both placements are judged
/// at the ports' places: the try is kept where more of its links run
/// straight, none the first ran straight bends, and its jogs are no
/// longer in all; else (ties too) the first placement stays. A compact
/// box's side can then line up with a run of outer ends the slots missed
/// (fuzz-elk-random-370: two connectors through a nested box each jogged
/// twice).
pub(super) fn ports(cx: &Scope<'_>, l: &mut Layering, box_links: &BTreeSet<EdgeId>) -> Result<Ported, LayoutError> {
    let bordered = cx.align_attachments
        && (cx.scope.items.iter()).any(|&item| match item {
            Endpoint::Group(g) => cx.completed.get(&cx.h.scope(Some(g))).is_some_and(|c| !c.border_ports.is_empty()),
            Endpoint::Node(_) => false,
        });
    let fresh = bordered.then(|| l.clone());
    let guessed = place_ports(cx, l, box_links)?;
    let Some(mut tried) = fresh.filter(|_| l.uncertain_places) else {
        return Ok(guessed);
    };
    let real = Scope { real_places: true, ..*cx };
    let placed = place_ports(&real, &mut tried, box_links)?;
    // Both layerings hold the same links; the try's offsets are the places
    // docking gives the ports in either placement.
    let tried_links = &tried.layered.links;
    let jog = |x: &IxVec<VertexIx, f64>, e: &crate::order::Link| (x[e.source] + e.source_offset - x[e.target] - e.target_offset).abs();
    let bent = |x: &IxVec<VertexIx, f64>| tried_links.iter().filter(|e| jog(x, e) > EPSILON).count();
    let length = |x: &IxVec<VertexIx, f64>| tried_links.iter().map(|e| jog(x, e)).sum::<f64>();
    let (first, try_x) = (&guessed.4, &placed.4);
    // Straighter, bending no link the first placement ran straight, and
    // with jogs no longer in all: a try that only trades jogs, or lengthens
    // them where it straightens a few, leaves corridors as far from their
    // ports as before (dev-performance-flowcharts-medium3: two boxes' long
    // links crossed twice).
    let keeps = (tried_links.iter()).all(|e| jog(first, e) > EPSILON || jog(try_x, e) <= EPSILON);
    if keeps && bent(try_x) < bent(first) && length(try_x) <= length(first) + EPSILON {
        *l = tried;
        return Ok(placed);
    }
    Ok(guessed)
}

/// `ports` with the places `cx` admits.
fn place_ports(cx: &Scope<'_>, l: &mut Layering, box_links: &BTreeSet<EdgeId>) -> Result<Ported, LayoutError> {
    // Coordinate assignment adds title separations; a repeat starts afresh.
    let separations = l.layered.separation.len();
    let (mut ports, mut order, mut ties) = port_offsets(cx, l, box_links, None, true);
    marker_room(cx, l, &ports, &order);
    let mut x = coordinates(cx, l)?;
    let mut unsettled = None;
    for round in 0..=PORT_ORDER_ROUNDS {
        // The outer orders are the final coordinates' on every exit.
        let (_, again, outer) = port_offsets(cx, l, box_links, Some(&x), false);
        ties = outer;
        // Sides with a stand-in key take part too: their offsets shape the
        // coordinates (and the portals anchored to them) like the others.
        if again == order {
            break;
        }
        if round == PORT_ORDER_ROUNDS {
            unsettled = Some(again);
            break;
        }
        (ports, order, ties) = port_offsets(cx, l, box_links, Some(&x), true);
        l.layered.separation.truncate(separations);
        marker_room(cx, l, &ports, &order);
        x = coordinates(cx, l)?;
    }
    // The side each closed child's portal was filed on, for docking.
    let mut portal_sides = PortalSides::new();
    for (&(item, side), (list, _)) in &order {
        if !matches!(item, Endpoint::Group(_)) {
            continue;
        }
        for &(edge, source) in list {
            let segment = cx.scope.segments.iter().find(|s| s.edge == edge);
            if let Some(Terminal::Boundary(p)) = segment.map(|s| s.terminal(source)) {
                portal_sides.insert(p, side);
            }
        }
    }
    Ok((ports, exact_sides(order, unsettled.as_ref()), portal_sides, ties, x))
}
/// Room across the flow for arrowheads that reach past their node's corner:
/// an end on an incoming or outgoing side docks on its port's line
/// (`ports`), and an arrowhead wider than twice that line's distance from
/// the side's end overhangs the node's box into the node gap. Where the
/// overhang and a clearance exceed the gap, the node and the nearest item
/// beyond it in its layer keep it apart (`Separation`). Every end of the
/// side counts at its outermost port, as docking may order a side's ends
/// otherwise. A gap that holds the overhang adds nothing (fuzz seed 3562:
/// a diamond's stacked arrowhead overlapped the node beside it).
fn marker_room(cx: &Scope<'_>, l: &mut Layering, ports: &PortFractions, order: &SideOrders) {
    let Layering { terms, layered, .. } = l;
    let (graph, direction, clearance) = (cx.graph, cx.h[cx.id].direction, cx.clearance);
    // Each term's reach across the flow from its center, before and after.
    let mut reach: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
    let index: BTreeMap<Endpoint, usize> = (terms.iter().enumerate())
        .filter_map(|(i, t)| match t {
            Terminal::Item(e) => Some((*e, i)),
            Terminal::Boundary(_) => None,
        })
        .collect();
    for (&(item, side), (ends, _)) in order {
        let Endpoint::Node(n) = item else {
            continue;
        };
        // Only a side along the flow spreads its ends across it.
        if matches!(side, Side::Top | Side::Bottom) == direction.horizontal() {
            continue;
        }
        let Some(&v) = index.get(&item) else {
            continue;
        };
        let node = graph.node(n);
        let (length, start, end) = if matches!(side, Side::Top | Side::Bottom) {
            (node.size.width, node.margins.left, node.margins.right)
        } else {
            (node.size.height, node.margins.top, node.margins.bottom)
        };
        // The ports' lines from the vertex's center (as the link offsets).
        let offsets = (ends.iter())
            .filter_map(|&(edge, source)| ports.get(&(v, edge, source)))
            .map(|f| (f - 0.5) * length + (start - end) / 2.0);
        let (low, high) = offsets.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), o| (lo.min(o), hi.max(o)));
        let widest = (ends.iter())
            .map(|&(edge, source)| {
                let m = graph.edge(edge);
                if source { m.source_marker.width } else { m.target_marker.width }
            })
            .fold(0.0, f64::max);
        if widest <= 0.0 || low > high {
            continue;
        }
        let half = layered.nodes[VertexIx::new(v)].size.width / 2.0;
        let at = reach.entry(v).or_insert((half, half));
        at.0 = at.0.max(widest / 2.0 - low);
        at.1 = at.1.max(high + widest / 2.0);
    }
    if reach.iter().all(|(&v, &(before, after))| {
        let half = layered.nodes[VertexIx::new(v)].size.width / 2.0;
        before <= half + EPSILON && after <= half + EPSILON
    }) {
        return;
    }
    let item = |v: VertexIx| matches!(terms.get(v.index()), Some(Terminal::Item(_)));
    let extent = |v: VertexIx| {
        let half = layered.nodes[v].size.width / 2.0;
        reach.get(&v.index()).copied().unwrap_or((half, half))
    };
    let mut added = Vec::new();
    for layer in &layered.layers {
        let items: Vec<VertexIx> = layer.iter().copied().filter(|&v| item(v)).collect();
        for pair in items.windows(2) {
            let (before, after) = (pair[0], pair[1]);
            let half = |v: VertexIx| layered.nodes[v].size.width / 2.0;
            let distance = extent(before).1 + extent(after).0 + clearance;
            // Only an overhang the gap does not hold.
            if distance > half(before) + half(after) + cx.gap + EPSILON {
                added.push(Separation { before, after, distance });
            }
        }
    }
    layered.separation.extend(added);
}
/// The sides whose order docking keeps: those placement ordered exactly and,
/// when the rounds ran out, that the last coordinates (`placed`) order the
/// same way. Docking orders the others by the real positions of their ends.
pub(super) fn exact_sides(order: SideOrders, placed: Option<&SideOrders>) -> PortOrder {
    order
        .into_iter()
        .filter(|(side, (ports, exact))| *exact && placed.is_none_or(|p| p.get(side).is_some_and(|(o, _)| o == ports)))
        .map(|(side, (ports, _))| (side, ports))
        .collect()
}

/// Screen a placed order at its settled group ports. A direct group end
/// has no child-side fraction during the sweep, but here has a slot among
/// the transits. Keep the sweep's estimate on every unsettled side.
pub(super) fn score_placed_ports(
    cx: &Scope<'_>,
    l: &mut Layering,
    fractions: &PortFractions,
    orders: &PortOrder,
    sides: &PortalSides,
    previous: (usize, usize),
) -> Result<(usize, usize), LayoutError> {
    if !cx.o.nested() || cx.o.placement != Placement::Layered || sides.is_empty() || orders.is_empty() {
        return Ok(previous);
    }
    let mut kinds = BTreeMap::new();
    for (&id, &side) in sides {
        let portal = &cx.h.portals[id.0 as usize];
        let key = (Endpoint::Group(portal.group), side);
        if orders.contains_key(&key) {
            let (direct, transit) = kinds.entry(key).or_insert((false, false));
            match portal.kind {
                PortalKind::GroupEndpoint => *direct = true,
                PortalKind::Transit => *transit = true,
            }
        }
    }
    if !kinds.values().any(|&pair| pair == (true, true)) {
        return Ok(previous);
    }
    let mut changed = false;
    for (s, &arc) in cx.scope.segments.iter().zip(&l.segment_arc) {
        let Some(k) = arc else { continue };
        let Some((first, last)) = l.arc_links[k] else { continue };
        for source in [true, false] {
            let Terminal::Boundary(id) = s.terminal(source) else { continue };
            let group = cx.h.portals[id.0 as usize].group;
            let forward = source != l.arcs[k].reversed;
            let side = if forward { cx.direction.outgoing() } else { cx.direction.incoming() };
            if sides.get(&id) != Some(&side) || kinds.get(&(Endpoint::Group(group), side)) != Some(&(true, true)) {
                continue;
            }
            let (v, slot) = if forward {
                let link = &mut l.layered.links[first];
                (link.source, &mut link.source_port)
            } else {
                let link = &mut l.layered.links[last];
                (link.target, &mut link.target_port)
            };
            if let Some(&fraction) = fractions.get(&(v.index(), s.edge, source)) {
                changed |= *slot != Some(fraction);
                *slot = Some(fraction);
            }
        }
    }
    if changed {
        crate::meter::charge(
            crate::meter::count_units([l.layered.nodes.len(), l.layered.links.len()]),
            crate::meter::Stage::Ordering,
        )?;
        crate::order::scored(&l.layered)
    } else {
        Ok(previous)
    }
}
/// Placements repeated at most for an exact port order (`ports`).
const PORT_ORDER_ROUNDS: usize = 3;

/// One end on an item side, as `port_offsets` orders them: its key
/// across the flow, its segment, whether its source end, its link (with
/// whether from the link's source), its spec and its closed child's key.
type Peer = (f64, usize, bool, Option<(usize, bool)>, PortSpec, Option<crate::scope::PortalSideKey>);

/// The places of a closed child's side, as fractions of the side, where
/// they are certain, with the side's outer end where that is a closed
/// child too (`port_offsets` then wants that box's facing side certain as
/// well). A border port's place is where portal assignment docks the
/// portal (`attach::assign_portals`): the outer end aligns with it, not
/// with an even slot, where that end is one vertex whose links on this
/// layer side all end here. The alignment then puts it at one of these
/// places, as no other link of its pulls it elsewhere. With several outer
/// ends only one aligns, and the side's places, often packed far tighter
/// than those ends can stand, would shift the box for one link.
///
/// The last element tells whether the places are certain. Uncertain places
/// (several outer ends, none of them a closed child, or no port on its
/// inner end's line) are where docking keeps the ports all the same: the
/// even slots only guess the alignment's lines, and the box can line up
/// with a run of outer ends the guess misses (`ports` tries both).
fn certain_places(
    cx: &Scope<'_>,
    terms: &[Terminal],
    layered: &Layered,
    v: usize,
    side: Side,
    peers: &[Peer],
) -> Option<(Vec<f64>, Option<VertexIx>, bool)> {
    let Scope {
        h,
        scope,
        completed,
        clearance,
        ..
    } = *cx;
    let Terminal::Item(Endpoint::Group(g)) = terms[v] else {
        return None;
    };
    let child = &completed[&h.scope(Some(g))];
    let extent = if matches!(side, Side::Top | Side::Bottom) {
        child.size.width
    } else {
        child.size.height
    };
    let outer = |p: &Peer| {
        p.3.map(|(l, from_source)| {
            let link = &layered.links[l];
            if from_source { link.target } else { link.source }
        })
    };
    let from_source = peers.first()?.3.is_some_and(|(_, s)| s);
    // Cheap checks first; the links are counted only for a side that
    // passes them.
    let o = outer(&peers[0])?;
    let is_group = |o: VertexIx| matches!(terms.get(o.index()), Some(Terminal::Item(Endpoint::Group(_))));
    let one_end = peers.iter().all(|p| outer(p) == Some(o))
        && (layered.links.iter())
            .filter(|k| if from_source { k.target == o } else { k.source == o })
            .take(peers.len() + 1)
            .count()
            == peers.len();
    // A box facing this side wants its own side's places too
    // (`facing_certain`), which only one outer end can tell.
    if !one_end && peers.iter().any(|p| outer(p).is_none_or(is_group)) {
        return None;
    }
    let places: Vec<f64> = peers
        .iter()
        .map(|p| match scope.segments[p.1].terminal(p.2) {
            Terminal::Boundary(portal) => child.border_ports.get(&portal).map(|at| across_side(side, *at)),
            Terminal::Item(_) => None,
        })
        .collect::<Option<_>>()?;
    // One certain peer admits the side: an uncertain one can still be the
    // peer the outer end aligns with (the price of the straight lone ends).
    if !places.windows(2).all(|w| (w[1] - w[0]) * extent >= clearance * 2.0 - EPSILON) {
        return None;
    }
    let certain = one_end
        && peers.iter().zip(&places).any(|(p, &place)| {
            matches!(scope.segments[p.1].terminal(p.2),
                Terminal::Boundary(portal) if on_inner_line(h, completed, g, portal, side, place))
        });
    let group = (one_end && is_group(o)).then_some(o);
    Some((places, group, certain))
}

/// A closed child's side's outer ends that are border ports of the scope
/// (one per peer, `None` for another end), and the child's places they
/// follow (`ported_places`), if any.
type Following = (Vec<Option<VertexIx>>, Option<Vec<f64>>);

/// The places of closed child `g`'s `side` (fractions of the side) where
/// every peer has a border port's place in the child, in the peers' order
/// and a clearance's two sides apart.
fn ported_places(cx: &Scope<'_>, g: GroupId, side: Side, peers: &[Peer]) -> Option<Vec<f64>> {
    let Scope {
        h,
        scope,
        completed,
        clearance,
        ..
    } = *cx;
    let child = completed.get(&h.scope(Some(g)))?;
    let extent = if matches!(side, Side::Top | Side::Bottom) {
        child.size.width
    } else {
        child.size.height
    };
    let places: Vec<f64> = peers
        .iter()
        .map(|p| match scope.segments[p.1].terminal(p.2) {
            Terminal::Boundary(portal) => child.border_ports.get(&portal).map(|at| across_side(side, *at)),
            Terminal::Item(_) => None,
        })
        .collect::<Option<_>>()?;
    places
        .windows(2)
        .all(|w| (w[1] - w[0]) * extent >= clearance * 2.0 - EPSILON)
        .then_some(places)
}

/// A point's coordinate along a side (across the flow for the sides along it).
fn across_side(side: Side, at: Point) -> f64 {
    match side {
        Side::Top | Side::Bottom => at.x,
        Side::Left | Side::Right => at.y,
    }
}

/// Whether the place where closed group `g`'s `portal` docks for certain
/// is `place` (a fraction of the group's `side`): a border port on its
/// inner node's centre line (a node's middle dock lies there), or on the
/// line of a closed grandchild's border port that the edge continues
/// through and that docks there for certain in turn. Elsewhere (off a
/// node's centre, where its dock spreads beside other connectors) portal
/// assignment can move the portal off it (`attach::onto_docks`), and the
/// place may change with the child's alignment.
fn on_inner_line(h: &Hierarchy, completed: &BTreeMap<ScopeId, ScopeGeometry>, g: GroupId, portal: PortalId, side: Side, place: f64) -> bool {
    let Some(child) = completed.get(&h.scope(Some(g))) else {
        return false;
    };
    let at = Terminal::Boundary(portal);
    let Some(segment) = (h[h.scope(Some(g))].segments.iter()).find(|s| s.source == at || s.target == at) else {
        return false;
    };
    let inner = if segment.source == at { segment.target } else { segment.source };
    let extent = if matches!(side, Side::Top | Side::Bottom) {
        child.size.width
    } else {
        child.size.height
    };
    let on_line = |line: f64| (line - place * extent).abs() <= EPSILON;
    match inner {
        Terminal::Item(item @ Endpoint::Node(_)) => {
            let line = child
                .children
                .iter()
                .find(|c| c.item == item)
                .map(|c| across_side(side, c.bounds.center()));
            line.is_some_and(on_line)
        }
        Terminal::Boundary(inner) => {
            // A grandchild's border port at the same line. Border ports lie
            // only on the incoming and outgoing sides, and a linked child
            // has its parent's direction, so the grandchild's port shares
            // `side`'s axis (its place is inside the box, at the corridor's
            // end, so only the coordinate across the side is compared).
            let grand = h.portals[inner.0 as usize].group;
            let Some(port) = completed.get(&h.scope(Some(grand))).and_then(|c| c.border_ports.get(&inner)) else {
                return false;
            };
            let fraction = across_side(side, *port);
            let Some(c) = child.children.iter().find(|c| c.item == Endpoint::Group(grand)) else {
                return false;
            };
            let line = match side {
                Side::Top | Side::Bottom => c.bounds.x + fraction * c.bounds.width,
                Side::Left | Side::Right => c.bounds.y + fraction * c.bounds.height,
            };
            on_line(line) && on_inner_line(h, completed, grand, inner, side, fraction)
        }
        Terminal::Item(_) => false,
    }
}

/// Size/port-aware alignment uses the offsets the routed docks will use: one
/// side per segment end and ports ordered by their opposite end after
/// crossing reduction, so aligned blocks meet the real attachments. With
/// `across` (placed coordinates), opposite ends compare exactly across layers.
/// Without `apply`, only the order is derived: no offsets, no link changes.
fn port_offsets(
    cx: &Scope<'_>,
    l: &mut Layering,
    box_links: &BTreeSet<EdgeId>,
    across: Option<&IxVec<VertexIx, f64>>,
    apply: bool,
) -> (PortFractions, SideOrders, OuterOrder) {
    let Scope {
        h,
        id,
        graph,
        clearance,
        completed,
        repairs,
        ..
    } = *cx;
    let Layering {
        terms,
        clusters,
        arcs,
        segment_arc,
        ranks,
        layered,
        arc_links,
        reservations,
        ports: border,
        uncertain_places: uncertain,
        ..
    } = l;
    let loops = &reservations.loops;
    let mut ports = BTreeMap::new();
    let mut sides_order = SideOrders::new();
    let mut ties = OuterOrder::new();
    let mut guessed = BTreeSet::new();
    let scope = &h[id];
    let direction = scope.direction;
    let index: BTreeMap<Endpoint, usize> = terms
        .iter()
        .enumerate()
        .filter_map(|(i, t)| match t {
            Terminal::Item(e) => Some((*e, i)),
            Terminal::Boundary(_) => None,
        })
        .collect();
    let positions = layered.positions();
    let width = layered.widths();
    // Across the flow: the placed coordinate when known, else the position
    // normalized by the layer's width (exact only within one layer).
    let across_key = |v: VertexIx| across.map_or((positions[v] as f64 + 0.5) / width[v] as f64, |x| x[v]);
    // A closed child's port across the flow (`ScopeGeometry::ports`): its
    // offset from the child's own key, inside the child's slot.
    // `None` without a port: a key is then left exactly as it was (adding
    // zero would turn a -0.0 into 0.0, which `total_cmp` orders apart).
    let port_offset = |term: Terminal, v: VertexIx| {
        let (Terminal::Boundary(portal), Some(Endpoint::Group(g))) = (term, h.project(id, term)) else {
            return None;
        };
        let at = completed.get(&h.scope(Some(g))).and_then(|child| child.ports.get(&portal))?;
        let p = if direction.horizontal() { at.y } else { at.x } - 0.5;
        Some(match across {
            Some(_) => p * layered.nodes[v].size.width,
            None => p * crate::order::PORT_SPREAD / width[v] as f64,
        })
    };
    // A zero offset (a port at the centre) is not added either: it would
    // turn a -0.0 key into 0.0.
    let shifted = |key: f64, offset: Option<f64>| match offset {
        Some(o) if o != 0.0 => key + o,
        _ => key,
    };
    // Order along a side's axis: layer position across the flow, rank along
    // it, oriented like the physical axis. `v` is an item's term index (its
    // vertex: the first vertices are the terms, in order).
    let axis_value = |v: usize, side: Side| {
        let side_x = matches!(side, Side::Top | Side::Bottom);
        if side_x != direction.horizontal() {
            across_key(VertexIx::new(v))
        } else if matches!(direction, Direction::Down | Direction::Right) {
            ranks[v] as f64
        } else {
            -(ranks[v] as f64)
        }
    };
    // Edge identities are unique (validated): the lookups find what maps
    // over all edges would.
    let visible = |edge: EdgeId| graph.semantic_edge(edge).expect("a scope segment's edge is a semantic edge").visible;
    let measured = |edge: EdgeId| graph.edge(edge);
    // The vertex standing for a portal's other end beside its closed child
    // `own`: its item, or for an open group the first of its vertices in
    // `own`'s layer (else in any layer), where its members line up.
    let beside = |own: VertexIx, other: Endpoint| -> Option<VertexIx> {
        if let Some(&v) = index.get(&other) {
            return Some(VertexIx::new(v));
        }
        let Endpoint::Group(g) = other else {
            return None;
        };
        let c = clusters.of_scope(h.scope(Some(g)))?;
        let inside = |v: VertexIx| layered.within(v, c);
        let layer = layered.layers.iter().find(|layer| layer.contains(&own));
        layer
            .and_then(|layer| layer.iter().copied().find(|&v| inside(v)))
            .or_else(|| layered.layers.iter().flatten().copied().find(|&v| inside(v)))
    };
    // Initially order a closed child's portals on a side across the flow
    // by the same key as portal assignment (`scope::portal_side_key`): by their inner
    // places, then by their other ends, taken as fractions of the child's
    // box (placed coordinates, or the slot `PORT_SPREAD` spans). A side
    // along the flow has no inner places (a linked child has this scope's
    // direction, so its border ports face the incoming or the outgoing
    // side): its peers keep the other ends' order (below).
    let group_key = |v: usize, side: Side, end: Terminal, key: f64, between_groups| {
        if matches!(side, Side::Top | Side::Bottom) == direction.horizontal() {
            return None;
        }
        let Terminal::Item(Endpoint::Group(g)) = terms[v] else {
            return None;
        };
        let child = completed.get(&h.scope(Some(g)))?;
        let portal = match end {
            Terminal::Boundary(p) => Some(p),
            Terminal::Item(_) => None,
        };
        let v = VertexIx::new(v);
        let other = match across {
            Some(x) => (key - x[v]) / layered.nodes[v].size.width + 0.5,
            None => (key - across_key(v)) * width[v] as f64 / crate::order::PORT_SPREAD + 0.5,
        };
        Some(crate::scope::portal_side_key(child, portal, side, other, between_groups))
    };
    let mut sides = BTreeMap::<(usize, Side), Vec<Peer>>::new();
    // The sides in their final peer order, for the offsets (`apply`).
    let mut settled = Vec::new();
    for (order, segment) in scope.segments.iter().enumerate() {
        if !visible(segment.edge) {
            continue;
        }
        // An open group's end docks on its box, not on an item here.
        let a = h.project(id, segment.source).and_then(|e| index.get(&e).copied());
        let b = h.project(id, segment.target).and_then(|e| index.get(&e).copied());
        let same = a == b;
        let feedback = match (a, b) {
            (Some(x), Some(y)) => x != y && ranks[x] > ranks[y],
            _ => segment_arc[order].is_some_and(|k| arcs[k].reversed) || loops.inward(segment.edge),
        };
        // A closed child's portal faces by the portal rule; beside the
        // child, toward its other end in the layer order.
        let side_of = |source: bool| match segment.terminal(source) {
            Terminal::Boundary(p) => {
                let portal = &h.portals[p.0 as usize];
                match spacing::portal_face(h, repairs, cx.faces, portal) {
                    spacing::PortalFace::Side(side) => side,
                    spacing::PortalFace::Beside { sides: [low, high], other } => {
                        let own = VertexIx::new((if source { a } else { b }).expect("a closed child is a term"));
                        // Without a vertex for it, the lower side.
                        let other = beside(own, other).map(&across_key);
                        if other < Some(across_key(own)) { low } else { high }
                    }
                }
            }
            Terminal::Item(_) => loops
                .end(segment.edge, source)
                .unwrap_or_else(|| repairs.terminal_side(id, segment.edge, spacing::side(direction, feedback, same, source))),
        };
        for source in [true, false] {
            let Some(v) = (if source { a } else { b }) else {
                continue;
            };
            let side = side_of(source);
            // The end on the arc's source leaves along the flow and owns the
            // first link; the other end owns the last. A feedback edge's arc
            // is reversed, so its semantic ends swap roles.
            let link = segment_arc[order].and_then(|k| {
                let at_arc_source = source != arcs[k].reversed;
                let flow = if at_arc_source { direction.outgoing() } else { direction.incoming() };
                (side == flow).then_some(())?;
                arc_links[k].map(|(first, last)| if at_arc_source { (first, true) } else { (last, false) })
            });
            let other_end = segment.terminal(!source);
            let key = if let Some((l, from_source)) = link {
                let link = &layered.links[l];
                let other = if from_source { link.target } else { link.source };
                // A link spans layers: only when its far end is the other
                // end's item does that end's port shift the key.
                let at_port = (if source { b } else { a }).is_some_and(|o| VertexIx::new(o) == other);
                let port = at_port.then(|| port_offset(other_end, other)).flatten();
                shifted(across_key(other), port)
            } else if same {
                let n = side_of(!source).normal();
                let toward = if matches!(side, Side::Top | Side::Bottom) { n.x } else { n.y };
                axis_value(v, side) + toward * 1e12
            } else if let Some(other) = if source { b } else { a } {
                let side_x = matches!(side, Side::Top | Side::Bottom);
                let port = (side_x != direction.horizontal())
                    .then(|| port_offset(other_end, VertexIx::new(other)))
                    .flatten();
                shifted(axis_value(other, side), port)
            } else {
                // No item of this scope (the scope's own boundary, or an
                // open group's box): its portal is placed later, so the own
                // position only stands in for it.
                guessed.insert((v, side));
                axis_value(v, side)
            };
            let own_key = group_key(v, side, segment.terminal(source), key, box_links.contains(&segment.edge));
            sides.entry((v, side)).or_default().push((
                key,
                order,
                source,
                link,
                PortSpec {
                    source,
                    marker: if source {
                        measured(segment.edge).source_marker
                    } else {
                        measured(segment.edge).target_marker
                    },
                    joined: false,
                },
                own_key,
            ));
        }
    }
    for ((v, side), mut peers) in sides {
        // The child's key orders a side only where every peer has it.
        if peers.iter().any(|p| p.5.is_none()) {
            for p in &mut peers {
                p.5 = None;
            }
        }
        peers.sort_by(|x, y| {
            let by_group = match (x.5, y.5) {
                (Some(a), Some(b)) => a.cmp(&b),
                _ => std::cmp::Ordering::Equal,
            };
            by_group.then(x.0.total_cmp(&y.0)).then(x.1.cmp(&y.1)).then(y.2.cmp(&x.2))
        });
        // Loops around a labeled one nest, as docking orders them.
        crate::docks::nest_loops(&mut peers, |p| p.0, |p| (scope.segments[p.1].edge, p.2), |e| measured(e).label.is_some());
        if let Terminal::Item(item) = terms[v] {
            // A closed child's side by its other ends alone, with ties
            // (ordered by declaration only): the order its border ports
            // take from the hierarchy sweep (nested groups only).
            if cx.o.nested() && matches!(item, Endpoint::Group(_)) {
                let mut outer: Vec<&Peer> = peers.iter().collect();
                outer.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(y.2.cmp(&x.2)));
                let tied = (outer.iter().enumerate())
                    .map(|(i, p)| {
                        let next = outer.get(i + 1);
                        OuterEnd {
                            edge: scope.segments[p.1].edge,
                            tied: next.is_some_and(|q| p.0.total_cmp(&q.0).is_eq()),
                        }
                    })
                    .collect();
                ties.insert((item, side), tied);
                if across.is_some() && !guessed.contains(&(v, side)) && peers[0].5.is_some() {
                    // Sibling box links reserved at the end keep their slots.
                    let movable = peers.partition_point(|p| p.5.is_some_and(|key| !key.between_groups));
                    let peers = &mut peers[..movable];
                    let transit = |peer: &Peer| {
                        matches!(scope.segments[peer.1].terminal(peer.2),
                        Terminal::Boundary(p) if h.portals[p.0 as usize].kind == PortalKind::Transit)
                    };
                    if peers.iter().any(transit) && peers.iter().any(|p| !transit(p)) {
                        // Only transits have an inner order to preserve. Sort the slots
                        // by their placed outer approaches, then put the transits back
                        // in child order. Equal approaches keep the existing order.
                        let inner: Vec<_> = peers.iter().copied().filter(transit).collect();
                        // Across a lone label, use the outside item. A carrier between
                        // that item and the box can cross a neighbour on either leg.
                        // Longer corridors keep their adjacent vertex as the approach.
                        let beyond_label = |p: &Peer| {
                            let (_, from_source) = p.3?;
                            let k = segment_arc[p.1]?;
                            let label = l.label_vertex[k]?;
                            let (first, last) = arc_links[k]?;
                            let (first, last) = (&layered.links[first], &layered.links[last]);
                            let other = if from_source { last.target } else { first.source };
                            let end = scope.segments[p.1].terminal(!p.2);
                            (first.target == label && last.source == label && h.project(id, end).and_then(|e| index.get(&e)) == Some(&other.index()))
                                .then(|| shifted(across_key(other), port_offset(end, other)))
                        };
                        for peer in peers.iter_mut().filter(|p| !transit(p)) {
                            if let Some(key) = beyond_label(peer) {
                                peer.0 = key;
                            }
                        }
                        peers.sort_by(|a, b| a.0.total_cmp(&b.0));
                        for (slot, port) in peers.iter_mut().filter(|p| transit(p)).zip(inner) {
                            *slot = port;
                        }
                    }
                }
            }
            sides_order.insert(
                (item, side),
                (
                    peers.iter().map(|p| (scope.segments[p.1].edge, p.2)).collect(),
                    !guessed.contains(&(v, side)),
                ),
            );
        }
        if apply {
            settled.push(((v, side), peers));
        }
    }
    if !apply {
        return (ports, sides_order, ties);
    }
    // A closed child's side whose outer ends are this scope's own border
    // ports, one per peer: those ports, and the child's ports' places where
    // the ports can follow them (`ported_places`). Outer ends that stand
    // apart by their lines alone can each follow its peer's place, which
    // portal assignment keeps (where it does not move it onto an inner
    // dock's line), better than an even slot or where compaction packs them.
    let mut follows: BTreeMap<(usize, Side), Following> = BTreeMap::new();
    for ((v, side), peers) in &settled {
        let Terminal::Item(Endpoint::Group(g)) = terms[*v] else {
            continue;
        };
        let outer_ports: Vec<Option<VertexIx>> = (peers.iter())
            .map(|p| {
                let (_, from_source) = p.3?;
                let (first, last) = arc_links[segment_arc[p.1]?]?;
                let o = if from_source {
                    layered.links[last].target
                } else {
                    layered.links[first].source
                };
                layered.ports.get(o).copied().unwrap_or(false).then_some(o)
            })
            .collect();
        let places = (outer_ports.iter().all(Option::is_some))
            .then(|| ported_places(cx, g, *side, peers))
            .flatten();
        follows.insert((*v, *side), (outer_ports, places));
    }
    // A closed child's side whose ports' places are certain, with them
    // (`certain_places`); its outer end where that is a closed child too.
    // Uncertain places count only where the scope tries them
    // (`Scope::real_places`); elsewhere their side is marked for that try,
    // unless its border ports follow those places anyway (`follows`): the
    // try would place it alike.
    let mut certain: BTreeMap<(usize, Side), (Vec<f64>, Option<VertexIx>)> = BTreeMap::new();
    for ((v, side), peers) in &settled {
        if let Some((places, outer, sure)) = certain_places(cx, terms, layered, *v, *side, peers) {
            if sure || cx.real_places {
                certain.insert((*v, *side), (places, outer));
            } else if follows.get(&(*v, *side)).is_none_or(|(_, ported)| ported.is_none()) {
                *uncertain = true;
            }
        }
    }
    // Two boxes align their facing sides' places only where both sides
    // have them: against the other box's even slots the line would only
    // move its jog.
    let facing_certain = |v: usize, outer: VertexIx| {
        certain
            .iter()
            .any(|(&(w, _), (_, back))| w == outer.index() && *back == Some(VertexIx::new(v)))
    };
    let estimated: BTreeSet<VertexIx> = (border.iter()).filter(|b| b.estimated).map(|b| b.vertex).collect();
    for ((v, side), peers) in settled {
        // Same capacity rule as docking, so merged ports align as one port.
        // A node's ports lie on its outline, without its margins.
        let length = match terms[v] {
            Terminal::Item(Endpoint::Node(n)) if matches!(side, Side::Top | Side::Bottom) => graph.node(n).size.width,
            Terminal::Item(Endpoint::Node(n)) => graph.node(n).size.height,
            _ => {
                let size = layered.nodes[VertexIx::new(v)].size;
                if matches!(side, Side::Top | Side::Bottom) != direction.horizontal() {
                    size.width
                } else {
                    size.height
                }
            }
        };
        let specs: Vec<_> = peers
            .iter()
            .enumerate()
            .map(|(i, p)| PortSpec {
                joined: peers.get(i + 1).is_some_and(|q| q.1 == p.1),
                ..p.4
            })
            .collect();
        let slots: Vec<f64> = if let Terminal::Item(Endpoint::Group(g)) = terms[v] {
            // Portals on a child group follow portal assignment: distinct
            // ports, beside the title on top, below it on the vertical sides.
            let child = &completed[&h.scope(Some(g))];
            let marker = peers
                .iter()
                .map(|p| {
                    let m = measured(scope.segments[p.1].edge);
                    m.source_marker.width.max(m.target_marker.width)
                })
                .fold(0.0, f64::max);
            let even = crate::docks::fractions(peers.len());
            let places = certain
                .get(&(v, side))
                .filter(|(_, outer)| outer.is_none_or(|o| facing_certain(v, o)))
                .map(|(places, _)| places.clone());
            // Else where its border ports can follow the child's places
            // (`follows`).
            let (outer_ports, ported) = follows.remove(&(v, side)).unwrap_or_default();
            let places = places.or(ported);
            // Such ports are held (`Layered::held_ports`) only while their
            // offsets are estimates; the rounds can change a side's verdict.
            let ported = places.is_some();
            for &o in outer_ports.iter().flatten() {
                if estimated.contains(&o) {
                    layered.held_ports[o] = !ported;
                }
            }
            if let Some(places) = places {
                places
            } else {
                match side {
                    Side::Top | Side::Bottom => {
                        // An edge from outside to the group itself ends on the border,
                        // above the title band: only a side a connector crosses (a
                        // transit, or an edge from the group to a member) keeps its
                        // hole, as in `attach::assign_portals`.
                        let transit = peers.iter().any(|p| {
                            matches!(scope.segments[p.1].terminal(p.2),
                                Terminal::Boundary(portal) if h.portals[portal.0 as usize].kind == PortalKind::Transit)
                        });
                        let inward = || {
                            h.portals.iter().any(|p| {
                                let at = Terminal::Boundary(p.id);
                                p.group == g
                                    && visible(p.edge)
                                    && !scope.segments.iter().any(|s| s.source == at || s.target == at)
                                    && spacing::portal_face(h, repairs, cx.faces, p).sides().any(|s| s == Side::Top)
                            })
                        };
                        let axis = if side == Side::Top && (transit || inward()) {
                            PortAxis::top(child.size.width, child.title, 0.0, title_margin(clearance, Some(marker)))
                        } else {
                            PortAxis::new(child.size.width, None)
                        };
                        even.iter().map(|&f| axis.to_real(f)).collect()
                    }
                    Side::Left | Side::Right => {
                        let height = child.size.height;
                        let top = child.title.map_or(0.0, |t| (t.bottom() + clearance * 2.0).min(height));
                        even.iter().map(|&f| (top + f * (height - top)) / height).collect()
                    }
                }
            }
        } else {
            // Within the part of the side the outline spans, as docking.
            let (lo, hi) = match terms[v] {
                Terminal::Item(Endpoint::Node(n)) => graph.node(n).shape.extent(side),
                _ => (0.0, 1.0),
            };
            crate::docks::allocate(&specs, (hi - lo) * length, clearance)
                .into_iter()
                .map(|f| lo + f * (hi - lo))
                .collect()
        };
        // Where a fraction lies from the vertex's center along the layer: a
        // node's fractions run along its outline, inset by its margins.
        let along = |fraction: f64| match terms[v] {
            Terminal::Item(Endpoint::Node(n)) => {
                let m = graph.node(n).margins;
                let (start, end) = if matches!(side, Side::Top | Side::Bottom) {
                    (m.left, m.right)
                } else {
                    (m.top, m.bottom)
                };
                (fraction - 0.5) * length + (start - end) / 2.0
            }
            _ => (fraction - 0.5) * layered.nodes[VertexIx::new(v)].size.width,
        };
        for (peer, fraction) in peers.iter().zip(slots) {
            ports.insert((v, scope.segments[peer.1].edge, peer.2), fraction);
            if let Some((l, from_source)) = peer.3 {
                let offset = along(fraction);
                if from_source {
                    layered.links[l].source_offset = offset;
                } else {
                    layered.links[l].target_offset = offset;
                }
            }
        }
    }
    (ports, sides_order, ties)
}
