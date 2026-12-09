//! Node growth to port demand, before anything is ranked or placed.
//!
//! A node grows along a side until every connector end predicted there
//! gets a port of its own at the tight packing `docks::allocate` keeps
//! distinct ports in (the side's `docks::pitch` between neighbours over 0.9
//! of the side: a quarter clearance where every end's marker stacks or is
//! absent, else the widest marker's half, at least half a clearance), so a
//! crowded side neither merges ports nor spills ends for lack of room. Both
//! ends of a connector take its wider marker, stacking only where both of
//! its ends pack, so parallel connectors meet equally grown sides and stay
//! straight. A loop's
//! two ends take the full pitch (half the wider marker, at least half a
//! clearance) even where their markers stack, though docks pack them closer:
//! nested loops route in that room.
//! A side holding a requested end grows to the uncrowded spacing
//! instead (half the marker plus a clearance over 0.7 of the side): its ends
//! cannot move to another side, and packed tightly they block each other's
//! routes. A side also grows to its widest marker, so an arrowhead never
//! overhangs its side into the node gap beside it, which placement does
//! not keep. On a slanted or curved outline a side also adjacent to an
//! occupied side keeps to its part of the outline beyond the corner's
//! diagonal (`docks::sides::separate_corners`). A side grows only for a
//! shortfall of at least one pitch, a circle grows in both axes, a
//! point-like node (a junction, at most a clearance across) keeps its size
//! where a side's ends are all equal (one role and marker: they merge), and
//! one measured with `NodeMeasurement::fixed_size` keeps its size and merges
//! its ends.
//! Growing a grown graph again changes nothing.
//!
//! shortcut: sides are predicted before ranking (flow sides, feedback by a
//! depth-first walk in model order, loops on their documented side, flat
//! and requested sides as `spacing::end_sides` takes them), so a side the
//! ranking or a spill contradicts stays ungrown and may still merge;
//! architecture grids (`Placement::Grid`) keep the measured sizes. A better
//! prediction needs the ranks. Authored cells grow with every end on the
//! side it faces (`scope::grid::sided`, requested, so it cannot spill).
use crate::{geometry::EPSILON, geometry::Rect, hierarchy::*, model::*, spacing};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

/// The demand of one node side.
#[derive(Default)]
struct Demand {
    ends: usize,
    /// The widest marker of the side's ends.
    widest: f64,
    /// Whether some end on the side does not pack (`docks::packs`): the
    /// side then takes the full pitch (`docks::pitch`).
    unpacked: bool,
    /// The widest full pitch of a loop's end on the side (half its marker,
    /// at least half a clearance), whether or not it packs.
    looped: f64,
    /// The widest uncrowded pitch (`docks::ports::allocate`'s).
    loose: f64,
    /// Whether an end on the side is requested there.
    requested: bool,
    /// The role and marker of the side's first end, and whether another
    /// end differs (a loop's two ends always do): `docks::allocate` merges
    /// only equal ends into one port.
    first: Option<(bool, Marker)>,
    mixed: bool,
}

/// A copy of `graph` whose nodes grow to their predicted port demand, or
/// `None` where every node keeps its measured size. Only the outline grows;
/// the margins stay around it.
pub(crate) fn grown(graph: &MeasuredGraph, h: &Hierarchy, options: &LayoutOptions) -> Option<MeasuredGraph> {
    if options.placement == Placement::Grid {
        return None;
    }
    let c = options.edge_clearance;
    let demand = demand(graph, h, c);
    let occupied = |id: NodeId, side: Side| demand.get(&(id, side)).is_some_and(|d| d.ends > 0);
    // The outline length each node needs along its two axes (width, height).
    let mut need = BTreeMap::<NodeId, (f64, f64)>::new();
    let diagonals = crate::docks::Diagonals::default();
    for (&(id, side), d) in &demand {
        let node = graph.node(id);
        // A junction merges its equal ends by design, not for lack of room;
        // unequal ends get ports of their own there too (fuzz seed 2535).
        if d.ends == 0 || node.fixed_size || (!d.mixed && node.size.width <= c && node.size.height <= c) {
            continue;
        }
        let shape = &node.shape;
        let (mut lo, mut hi) = if d.requested { shape.facing_extent(side) } else { shape.extent(side) };
        // Where an adjacent side is occupied too, both keep to their own
        // part of a slanted or curved outline, split at the diagonal (the
        // diagonal's fractions do not change as the node grows).
        let horizontal = matches!(side, Side::Top | Side::Bottom);
        if *shape != Shape::Rectangle {
            let unit = Rect::new(0.0, 0.0, node.size.width, node.size.height);
            let [low, high] = if horizontal {
                [Side::Left, Side::Right]
            } else {
                [Side::Top, Side::Bottom]
            };
            let cut = |other: Side| {
                let (x, y) = if horizontal {
                    diagonals.get(shape, unit, side, other)
                } else {
                    diagonals.get(shape, unit, other, side)
                };
                if horizontal { x } else { y }
            };
            if occupied(id, low) {
                lo = lo.max(cut(low));
            }
            if occupied(id, high) {
                hi = hi.min(cut(high));
            }
        }
        let pitch = if d.unpacked {
            (d.widest / 2.0).max(c / 2.0)
        } else {
            crate::docks::packed_gap(c)
        }
        .max(d.looped);
        let (length, pitch) = if d.requested {
            ((d.ends - 1) as f64 * d.loose / 0.7, d.loose)
        } else {
            ((d.ends - 1) as f64 * pitch / 0.9, pitch)
        };
        // An arrowhead wider than its side overhangs into the node gap,
        // which placement does not keep (fuzz shared seed 3942).
        let length = length.max(d.widest) / (hi - lo).max(EPSILON);
        // A shortfall below one pitch stays: crowding there costs less than
        // moving the layout by a fraction of a port.
        if length - if horizontal { node.size.width } else { node.size.height } < pitch {
            continue;
        }
        let entry = need.entry(id).or_insert((0.0, 0.0));
        if horizontal {
            entry.0 = entry.0.max(length);
        } else {
            entry.1 = entry.1.max(length);
        }
    }
    if need.is_empty() {
        return None;
    }
    let mut out = graph.clone();
    for node in &mut out.nodes {
        let Some(&(width, height)) = need.get(&node.id) else {
            continue;
        };
        let (mut dw, mut dh) = ((width - node.size.width).max(0.0), (height - node.size.height).max(0.0));
        // A circle stays a circle.
        if node.shape == Shape::Ellipse && (node.size.width - node.size.height).abs() <= EPSILON {
            dw = dw.max(dh);
            dh = dw;
        }
        node.size.width += dw;
        node.size.height += dh;
    }
    Some(out)
}

/// The predicted ends on each node side, over every scope's visible
/// segments.
fn demand(graph: &MeasuredGraph, h: &Hierarchy, c: f64) -> BTreeMap<(NodeId, Side), Demand> {
    let same_rank = crate::flat::SameRank::new(&graph.semantic);
    let mut demand = BTreeMap::<(NodeId, Side), Demand>::new();
    // A loop's ends keep the full marker pitch even where their markers
    // stack: nested loops route in that room (fuzz lane seed 268).
    // `own`: the end's role (source) and its own marker, as docks compare ends.
    let mut add = |item: Endpoint, side: Side, marker: Marker, own: (bool, Marker), requested: bool, looped: bool| {
        if let Endpoint::Node(id) = item {
            let d = demand.entry((id, side)).or_default();
            d.ends += 1;
            d.mixed |= looped || d.first.is_some_and(|first| first != own);
            d.first.get_or_insert(own);
            d.widest = d.widest.max(marker.width);
            d.unpacked |= !crate::docks::packs(&marker);
            if looped {
                d.looped = d.looped.max((marker.width / 2.0).max(c / 2.0));
            }
            d.loose = d.loose.max(marker.width / 2.0 + c).max(c);
            d.requested |= requested;
        }
    };
    for scope in &h.scopes {
        let direction = scope.direction;
        let feedback = back_edges(graph, h, scope);
        for segment in &scope.segments {
            let Some(edge) = graph.semantic_edge(segment.edge).filter(|e| e.visible) else {
                continue;
            };
            let m = graph.edge(segment.edge);
            let a = h.project(scope.id, segment.source);
            let b = h.project(scope.id, segment.target);
            if let Some(item) = a.filter(|_| a == b) {
                let side = spacing::side(direction, false, true, true);
                add(item, side, m.source_marker, (true, m.source_marker), false, true);
                add(item, side, m.target_marker, (false, m.target_marker), false, true);
                continue;
            }
            let flat = a
                .zip(b)
                .and_then(|(x, y)| crate::flat::sides(&graph.semantic, &same_rank, direction, x, y));
            let reversed = feedback.contains(&segment.edge);
            // The wider marker, stacking only where both ends pack: a
            // hollow end's side takes its full pitch.
            let wide = Marker {
                stacks: crate::docks::packs(&m.source_marker) && crate::docks::packs(&m.target_marker),
                ..if m.source_marker.width >= m.target_marker.width {
                    m.source_marker
                } else {
                    m.target_marker
                }
            };
            for (end, source) in [(a, true), (b, false)] {
                let Some(item) = end else {
                    continue;
                };
                let own = (source, if source { m.source_marker } else { m.target_marker });
                // Requested only where the segment ends at the edge's own end
                // (not at a portal on the way).
                let requested = (item == if source { edge.source } else { edge.target })
                    .then(|| edge.requested_side(source))
                    .flatten();
                match requested {
                    Some(side) => add(item, side, wide, own, true, false),
                    None => {
                        let side = match flat {
                            Some((s, _)) if source => s,
                            Some((_, t)) => t,
                            None => spacing::side(direction, reversed, false, source),
                        };
                        add(item, side, wide, own, false, false);
                    }
                }
            }
        }
    }
    demand
}

/// The connectors of `scope` a depth-first walk in model order meets as back
/// edges (as ranking's feedback selection starts).
fn back_edges(graph: &MeasuredGraph, h: &Hierarchy, scope: &ScopePlan) -> BTreeSet<EdgeId> {
    let mut out = BTreeMap::<Endpoint, Vec<(EdgeId, Endpoint)>>::new();
    for segment in &scope.segments {
        if !graph.semantic_edge(segment.edge).is_some_and(|e| e.visible) {
            continue;
        }
        if let (Some(a), Some(b)) = (h.project(scope.id, segment.source), h.project(scope.id, segment.target))
            && a != b
        {
            out.entry(a).or_default().push((segment.edge, b));
        }
    }
    let mut back = BTreeSet::new();
    // Absent: unvisited; `false`: on the stack; `true`: done.
    let mut done = BTreeMap::<Endpoint, bool>::new();
    for &start in &scope.items {
        if done.contains_key(&start) {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        done.insert(start, false);
        while let Some((at, next)) = stack.last_mut() {
            let list = out.get(at).map_or(&[][..], Vec::as_slice);
            if let Some(&(edge, to)) = list.get(*next) {
                *next += 1;
                match done.get(&to) {
                    None => {
                        done.insert(to, false);
                        stack.push((to, 0));
                    }
                    Some(false) => {
                        back.insert(edge);
                    }
                    Some(true) => {}
                }
            } else {
                done.insert(*at, true);
                stack.pop();
            }
        }
    }
    back
}
