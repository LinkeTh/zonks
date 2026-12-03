//! Phases 4 and 5: coordinates across the flow and positions along it.
use super::*;
use crate::select::{CONNECTORS_PER_TRACK, ROOM_PER_TRACK, TrackFloor};

/// Phase 4: coordinates across the flow.
pub(super) fn coordinates(cx: &Scope<'_>, l: &mut Layering) -> Result<IxVec<VertexIx, f64>, LayoutError> {
    let Scope {
        h,
        id,
        graph,
        direction,
        clearance,
        gap,
        alignment,
        ..
    } = *cx;
    let Layering {
        clusters, layered, occupied, ..
    } = l;
    let compact = |layered: &Layered| {
        place::alignment(layered, gap, alignment).ok_or_else(|| {
            // A spent work budget ends the alignment early.
            if let Err(limit) = crate::meter::check(crate::meter::Stage::Placement) {
                return limit.into();
            }
            // Ordering keeps open groups contiguous and consistent.
            let mut d = Diagnostic::new("open-group-order", "Open groups take different orders in different layers");
            d.scope = Some(id);
            LayoutError::Internal(d)
        })
    };
    let (mut x, mut merges) = compact(layered)?;
    // A vertical flow's title must not stand over a connector entering the
    // group's first layer: it floats beside the entries (`floated_title`).
    // Where no place in the box clears them, the box widens until the title
    // fits beside them; a lane, whose title stays centred, widens on the
    // cheaper side until the centred title's band clears every entry.
    if !direction.horizontal() {
        for _ in 0..3 {
            let mut widened = false;
            for (c, &(first, last)) in clusters.spans.iter().enumerate() {
                let c = ClusterIx::new(c);
                let g = h.group_of(clusters.scopes[c.index()]);
                let Some(title) = graph.group(g).title else {
                    continue;
                };
                let down = direction == Direction::Down;
                let rank = if down { first } else { last };
                let layer = &layered.layers[LayerIx::new(occupied.partition_point(|&r| r < rank))];
                let border = |start: bool| *layer.iter().find(|&&v| layered.border[v] == Some(Border { cluster: c, start })).unwrap();
                let (s, e) = (border(true), border(false));
                let entering = title_entries(layered, layer, c, &x, down);
                let entries: Vec<f64> = entering.iter().map(|&(_, p)| p).collect();
                let center = (x[s] - layered.nodes[s].size.width / 2.0 + x[e] + layered.nodes[e].size.width / 2.0) / 2.0;
                let half = title.width / 2.0 + clearance;
                let clear = |shift: f64| {
                    entries
                        .iter()
                        .all(|&p| p <= center + shift - half + EPSILON || p >= center + shift + half - EPSILON)
                };
                let inner = (x[s] + layered.nodes[s].size.width / 2.0, x[e] - layered.nodes[e].size.width / 2.0);
                let lane = clusters.lanes[c.index()].is_some();
                if clear(0.0) || (!lane && floated_title(center, inner, title.width, clearance, &entries).is_some()) {
                    continue;
                }
                // How far the box widens before its start and after its end:
                // a lane until its centred title clears the entries, another
                // box until the title fits beside them, nearest the centre.
                let (before, after) = if lane {
                    let Some(shift) = entries
                        .iter()
                        .flat_map(|&p| [p + half - center, p - half - center])
                        .filter(|&shift| clear(shift))
                        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                    else {
                        continue;
                    };
                    // Widening right moves the title right; pushing the
                    // content right of the start border moves it left
                    // relative to them.
                    ((-2.0 * shift).max(0.0), (2.0 * shift).max(0.0))
                } else {
                    let w = title.width / 2.0;
                    let room = |p: f64| ((inner.0 - (p - w)).max(0.0), (p + w - inner.1).max(0.0));
                    let Some(p) = entries
                        .iter()
                        .flat_map(|&p| [p - half, p + half])
                        .filter(|&p| clear(p - center))
                        .min_by(|&a, &b| {
                            let (ra, rb) = (room(a), room(b));
                            (ra.0 + ra.1)
                                .total_cmp(&(rb.0 + rb.1))
                                .then((a - center).abs().total_cmp(&(b - center).abs()))
                        })
                    else {
                        continue;
                    };
                    room(p)
                };
                // A lane's centred title moves with its box's centre; another
                // box widens against the entering vertices themselves, which
                // keeps the room beside them however its other members move.
                let mut vertices: Vec<_> = entering.iter().map(|&(v, _)| v).collect();
                vertices.dedup();
                let (starts, ends) = if lane {
                    let next = layer[layer.iter().position(|&v| v == s).unwrap() + 1];
                    (vec![next], vec![s])
                } else {
                    (vertices.clone(), vertices)
                };
                if after > 0.0 {
                    for v in ends {
                        layered.separation.push(Separation {
                            before: v,
                            after: e,
                            distance: x[e] - x[v] + after,
                        });
                    }
                }
                if before > 0.0 {
                    for v in starts {
                        layered.separation.push(Separation {
                            before: s,
                            after: v,
                            distance: x[v] - x[s] + before,
                        });
                    }
                }
                widened = true;
            }
            if !widened {
                break;
            }
            // The added separations usually leave every merge decision as
            // it was: then only the compaction is repeated.
            x = match place::recompact(layered, gap, alignment, &merges) {
                Some(x) => x,
                None => {
                    let (x, again) = compact(layered)?;
                    merges = again;
                    x
                }
            };
        }
    }
    Ok(x)
}

/// Where connectors enter open cluster `c` through its top, with the
/// vertex each enters: its members' (and passing connectors') ports in
/// `layer`, its first layer from the physical top (`down`: a downward
/// flow's first, an upward flow's last), in layer order.
pub(super) fn title_entries(layered: &Layered, layer: &[VertexIx], c: ClusterIx, x: &IxVec<VertexIx, f64>, down: bool) -> Vec<(VertexIx, f64)> {
    let mut entries = Vec::new();
    for &v in layer {
        if layered.border[v].is_some() || !layered.within(v, c) {
            continue;
        }
        for link in &layered.links {
            if down && link.target == v {
                entries.push((v, x[v] + link.target_offset));
            } else if !down && link.source == v {
                entries.push((v, x[v] + link.source_offset));
            }
        }
    }
    entries
}

/// The centre across the flow nearest `centre` for a title `width` wide
/// within `inner` (its box less the padding) whose band, a `clearance`
/// either side, clears every entry; `None` when no place fits. Of places
/// equally near, the first wins: `centre`, then each entry's left and right
/// in the order of `entries` (the caller lists its ports by portal id).
pub(super) fn floated_title(centre: f64, inner: (f64, f64), width: f64, clearance: f64, entries: &[f64]) -> Option<f64> {
    let half = width / 2.0 + clearance;
    let (lo, hi) = (inner.0 + width / 2.0, inner.1 - width / 2.0);
    let clear = |p: f64| entries.iter().all(|&e| e <= p - half + EPSILON || e >= p + half - EPSILON);
    std::iter::once(centre)
        .chain(entries.iter().flat_map(|&e| [e - half, e + half]))
        .filter(|&p| p >= lo - EPSILON && p <= hi + EPSILON && clear(p))
        .min_by(|a, b| (a - centre).abs().total_cmp(&(b - centre).abs()))
}

/// Phase 5: positions along the flow.
pub(super) fn along(cx: &Scope<'_>, l: &Layering, x: &IxVec<VertexIx, f64>) -> Along {
    let Scope {
        h,
        id,
        graph,
        o,
        direction,
        clearance,
        repairs,
        track_floor,
        ..
    } = *cx;
    let Layering {
        terms,
        clusters,
        ranks,
        layered,
        anchors,
        occupied,
        reservations,
        ports,
        ..
    } = l;
    let title_band = |g: GroupId| cx.title_band(g);
    // The terms on each rank, in term order (as a scan over all would fold them).
    let mut at_rank: rustc_hash::FxHashMap<i64, Vec<usize>> = rustc_hash::FxHashMap::default();
    for (i, &rank) in ranks[..terms.len()].iter().enumerate() {
        at_rank.entry(rank).or_default().push(i);
    }
    let at = |rank: i64| at_rank.get(&rank).map_or(&[][..], Vec::as_slice);
    let crossings = Crossings::new(layered);
    // A border layer (`layering::border_ports`) lies on the group's border:
    // it is no layer of its own along the flow. The room between it and
    // the first (or last) layer is the group's padding, grown where the
    // ports' stubs, the inner ends' markers and the tracks of the
    // connectors between them need more (`border_room`).
    let is_port = |v: VertexIx| layered.ports.get(v).copied().unwrap_or(false);
    let border_layer: IxVec<LayerIx, bool> = layered.layers.iter().map(|layer| layer.first().is_some_and(|&v| is_port(v))).collect();
    let inner_layers: Vec<LayerIx> = (layered.layers.indices()).filter(|&k| !border_layer[k]).collect();
    let (first_inner, last_inner) = (inner_layers.first().copied(), inner_layers.last().copied());
    // Open groups reserve their padding (and a vertical flow's title band)
    // along the flow before their first and after their last layer; nested
    // groups starting or ending on one layer stack their reservations.
    let layer_of = |rank: i64| LayerIx::new(occupied.partition_point(|&r| r < rank));
    let spans: Vec<(LayerIx, LayerIx)> = clusters.spans.iter().map(|&(first, last)| (layer_of(first), layer_of(last))).collect();
    let group_of = |c: ClusterIx| h.group_of(clusters.scopes[c.index()]);
    let own: Vec<(f64, f64)> = (0..spans.len())
        .map(ClusterIx::new)
        .map(|c| {
            let g = group_of(c);
            let pad = graph.group(g).padding;
            let (start, end) = crate::clusters::along_pads(direction, pad, 0.0);
            // Members on the first and last layer dock their stubs inside
            // the box; a vertical flow's title band sits on the physical
            // top, and those stubs go below it.
            let stub = |rank: i64, side: Side| {
                at(rank)
                    .iter()
                    .filter(|&&i| clusters.chain(clusters.items[i]).contains(&c))
                    .map(|&i| spacing::get(reservations.terminals[i], side))
                    .fold(0.0, f64::max)
                    + clearance * 2.0
            };
            let (first, last) = clusters.spans[c.index()];
            let title = graph.group(g).title;
            let titled = title.is_some() && !direction.horizontal();
            // A horizontal flow's lane title stands at the physical left,
            // before its first layer (right) or after its last (left).
            let lane_title = title
                .filter(|_| clusters.lanes[c.index()].is_some() && direction.horizontal())
                .map_or(0.0, |t| t.width + clearance);
            let reserve = |pad: f64, stub: f64, band: f64| {
                if band > 0.0 { pad + band + stub } else { pad.max(stub + clearance) }
            };
            let band = |physical: bool, lane: bool| match (physical, lane) {
                (true, _) if titled => title_band(g),
                (_, true) => lane_title,
                _ => 0.0,
            };
            (
                reserve(
                    start,
                    stub(first, direction.incoming()),
                    band(direction == Direction::Down, direction == Direction::Right),
                ),
                reserve(
                    end,
                    stub(last, direction.outgoing()),
                    band(direction == Direction::Up, direction == Direction::Left),
                ),
            )
        })
        .collect();
    let mut extra = vec![0.0; spans.len()];
    let mut along = IxVec::filled(layered.nodes.len(), 0.0);
    let mut tops = IxVec::filled(layered.layers.len(), 0.0);
    let mut bottoms = IxVec::filled(layered.layers.len(), 0.0);
    let mut depth = vec![(0.0f64, 0.0f64); spans.len()];
    let mut cursor = 0.0;
    for _ in 0..=spans.len() {
        let mut nested = vec![(0.0f64, 0.0f64); spans.len()];
        let mut before = IxVec::filled(layered.layers.len(), 0.0f64);
        let mut after = IxVec::filled(layered.layers.len(), 0.0f64);
        for c in (0..spans.len()).rev() {
            depth[c] = (own[c].0 + extra[c] + nested[c].0, own[c].1 + extra[c] + nested[c].1);
            if let Some(p) = clusters.parent[c] {
                if spans[c].0 == spans[p.index()].0 {
                    nested[p.index()].0 = nested[p.index()].0.max(depth[c].0);
                }
                if spans[c].1 == spans[p.index()].1 {
                    nested[p.index()].1 = nested[p.index()].1.max(depth[c].1);
                }
            }
            before[spans[c].0] = before[spans[c].0].max(depth[c].0);
            after[spans[c].1] = after[spans[c].1].max(depth[c].1);
        }
        cursor = first_inner.map_or(0.0, |k| before[k]);
        if let Some(k) = first_inner.filter(|_| ports.iter().any(|p| p.start)) {
            cursor += border_room(cx, l, x, &crossings, k, true);
        }
        let mut last_rank = None;
        for (k, layer) in layered.layers.iter_enumerated() {
            if border_layer[k] {
                continue;
            }
            let rank = layered.nodes[layer[0]].rank;
            if let Some(last) = last_rank {
                // A gap needs as many tracks as bending connectors overlap
                // across the flow at any one point (disjoint spans share a
                // track), and at least its track floor (the channel planner's
                // and the search's working room). Straight connectors need no
                // track of their own.
                let demand = track_demand(layered, &crossings, x, (last, rank), clearance);
                let needed = demand.tracks;
                let tracks = needed.max(demand.floor(track_floor));
                // Markers of edges to an open group sit on its box, outside it.
                let anchored = |at: i64, top: bool| {
                    anchors
                        .iter()
                        .filter(|anchor| anchor.top == top && ranks[anchor.vertex.index()] == at)
                        .map(|anchor| anchor.marker)
                        .fold(0.0, f64::max)
                };
                let outgoing = at(last)
                    .iter()
                    .map(|&i| spacing::get(reservations.terminals[i], direction.outgoing()))
                    .fold(anchored(last, false), f64::max);
                let incoming = at(rank)
                    .iter()
                    .map(|&i| spacing::get(reservations.terminals[i], direction.incoming()))
                    .fold(anchored(rank, true), f64::max);
                // Ranks are doubled: a gap between neighbouring item ranks spans
                // two, and a label layer splits it into two half gaps (dagre
                // halves `ranksep` the same way around label ranks).
                // `rank_spacing` is the minimum distance between the layers'
                // boxes, as dagre's `ranksep`; the gap widens only when the
                // clearances of both layers, its tracks and the docking stubs
                // on both sides need more. Two layers meet in every gap, and a
                // track may turn in any gap, so neither the clearances nor the
                // track allowance shrink with a half gap. A group's box beside
                // the gap is one more obstacle for the tracks to keep clear of.
                let span = (rank - last) as f64 / 2.0;
                // The layer before this one (a gap follows a first layer;
                // border layers lie outside the inner ones).
                let previous = LayerIx::new(k.index() - 1);
                let boxes = if before[k] > 0.0 || after[previous] > 0.0 { 1.0 } else { 0.0 };
                let lanes = tracks as f64 * span.max(1.0) + boxes;
                // The docking stubs reach two clearances and their markers
                // into the gap (`docks::item_dock`); where connectors bend,
                // the band between the stubs must hold the tracks at the
                // channel planner's spacing, or it drops them all
                // (`channel::TRACK_SPACING`).
                let stubs = clearance * 4.0 + outgoing + incoming;
                let band = if needed > 0 {
                    (lanes + 1.0) * clearance * crate::channel::TRACK_SPACING
                } else {
                    0.0
                };
                let required = (clearance * 2.0 + lanes * clearance * 2.0 + outgoing + incoming).max(stubs + band);
                let channel = (o.rank_spacing * span).max(required) + repairs.gap(id, last.div_euclid(2));
                cursor += channel + after[previous] + before[k];
            }
            let height = layer.iter().map(|&v| layered.nodes[v].size.height).fold(0.0, f64::max);
            for &v in layer {
                along[v] = cursor + height / 2.0;
            }
            tops[k] = cursor;
            cursor += height;
            bottoms[k] = cursor;
            last_rank = Some(rank);
        }
        cursor += last_inner.map_or(0.0, |k| after[k]);
        if let Some(k) = last_inner.filter(|_| ports.iter().any(|p| !p.start)) {
            cursor += border_room(cx, l, x, &crossings, k, false);
        }
        // A horizontal flow's title runs along the flow: widen a group whose
        // layers are shorter than its title, evenly before and after.
        let mut short = false;
        if direction.horizontal() {
            for (c, &(first, last)) in spans.iter().enumerate() {
                let c = ClusterIx::new(c);
                let g = graph.group(group_of(c));
                let Some(title) = g.title.filter(|_| clusters.lanes[c.index()].is_none()) else {
                    continue;
                };
                let extent = bottoms[last] + depth[c.index()].1 - tops[first] + depth[c.index()].0;
                let need = title.width + g.padding.left + g.padding.right;
                if extent + EPSILON < need {
                    extra[c.index()] += (need - extent) / 2.0;
                    short = true;
                }
            }
        }
        if !short {
            break;
        }
    }
    // Border ports lie on the layers' first and last edge.
    for port in ports {
        along[port.vertex] = if port.start { 0.0 } else { cursor };
    }
    for k in layered.layers.indices().filter(|&k| border_layer[k]) {
        let at = if k.index() == 0 { 0.0 } else { cursor };
        (tops[k], bottoms[k]) = (at, at);
    }
    let pads = (0..spans.len()).map(|c| (own[c].0 + extra[c], own[c].1 + extra[c])).collect();
    Along {
        spans,
        depth,
        pads,
        along,
        tops,
        bottoms,
        extent: cursor,
    }
}

/// The room a border layer needs between the group's border and its first
/// (`start`) or last inner layer `k` beyond what the group already keeps
/// there: its padding and its base perimeter (`Reservations::perimeter`,
/// without a repair's increments, which stay additive) and, on a titled
/// top, the title band. Where no connector between them bends, the ports'
/// stubs (two clearances, as `docks` puts a portal's) and the inner ends'
/// stubs and markers on that layer; else also the tracks they need
/// (`track_demand`), as a gap between two layers sizes them without the
/// rank spacing. Horizontal tracks cannot cross a title (`routing::space`):
/// on a titled top they lie in the band below it, which the portals'
/// stubs, beside the floated title (`finish`), need not cross.
fn border_room(cx: &Scope<'_>, l: &Layering, x: &IxVec<VertexIx, f64>, crossings: &Crossings, k: LayerIx, start: bool) -> f64 {
    let Scope {
        graph,
        scope,
        direction,
        clearance,
        track_floor,
        ..
    } = *cx;
    let Layering {
        terms,
        ranks,
        layered,
        reservations,
        ..
    } = l;
    let Some(g) = scope.group.map(|g| graph.group(g)) else {
        return 0.0;
    };
    let inner = layered.nodes[layered.layers[k][0]].rank;
    let border = if start { inner - 1 } else { inner + 1 };
    let demand = if start {
        track_demand(layered, crossings, x, (border, inner), clearance)
    } else {
        track_demand(layered, crossings, x, (inner, border), clearance)
    };
    let side = if start { direction.incoming() } else { direction.outgoing() };
    let stub = (0..terms.len())
        .filter(|&i| ranks[i] == inner)
        .map(|i| spacing::get(reservations.terminals[i], side))
        .fold(0.0, f64::max);
    let base = spacing::get(g.padding, side) + spacing::get(reservations.perimeter, side);
    let title = g.title.filter(|_| side == Side::Top).map(|t| t.height + clearance);
    if demand.tracks == 0 {
        let kept = base + title.unwrap_or(0.0);
        return (clearance * 2.0 + stub - kept).max(0.0);
    }
    let lanes = demand.tracks.max(demand.floor(track_floor)) as f64;
    let band = (lanes + 1.0) * clearance * crate::channel::TRACK_SPACING;
    let tracks = (lanes * clearance * 2.0 + stub).max(clearance * 2.0 + stub + band);
    // Below a title only its trailing clearance and the perimeter are
    // room for tracks; elsewhere the ports' stubs come first.
    let (required, kept) = match title {
        Some(_) => (tracks, spacing::get(reservations.perimeter, side) + clearance),
        None => (clearance * 2.0 + tracks, base),
    };
    (required - kept).max(0.0)
}

/// What the connectors crossing a gap between two layers need of it
/// (`track_demand`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TrackDemand {
    /// The tracks they are predicted to need.
    tracks: usize,
    /// The connectors crossing the gap.
    spanning: usize,
    /// Those of them whose ends do not line up.
    bending: usize,
}
impl TrackDemand {
    /// The least tracks `floor` reserves for these connectors: one per
    /// [`CONNECTORS_PER_TRACK`] of them. The bending floor's working room
    /// grows with the tracks they are predicted to need, not with their
    /// count: at most [`ROOM_PER_TRACK`] tracks per predicted one, plus one (a
    /// bound, not a minimum). Connectors whose spans do not overlap share
    /// tracks, so a gap many of them cross can need few (a node row above its
    /// edges' label row); the spanning floor stays the conservative reserve.
    fn floor(self, floor: TrackFloor) -> usize {
        // A bending connector's span is one overlap of its own.
        debug_assert!(self.bending == 0 || self.tracks > 0);
        match floor {
            TrackFloor::Spanning => self.spanning.div_ceil(CONNECTORS_PER_TRACK),
            TrackFloor::Bending => self.bending.div_ceil(CONNECTORS_PER_TRACK).min(ROOM_PER_TRACK * self.tracks + 1),
        }
    }
}

/// The links by their source's rank, to find those crossing a gap.
struct Crossings {
    /// `(source rank, target rank, link)`, ascending.
    by_source: Vec<(i64, i64, usize)>,
    /// The largest `target rank - source rank`.
    longest: i64,
}
impl Crossings {
    fn new(layered: &Layered) -> Self {
        let mut by_source: Vec<_> = (layered.links.iter().enumerate())
            .map(|(i, link)| (layered.nodes[link.source].rank, layered.nodes[link.target].rank, i))
            .collect();
        by_source.sort_unstable();
        let longest = by_source.iter().map(|l| l.1.saturating_sub(l.0)).max().unwrap_or(0);
        Self { by_source, longest }
    }
    /// Ascending, the links whose source ranks at most `upper` and whose
    /// target at least `lower` (a source before `lower - longest` cannot reach).
    fn between(&self, upper: i64, lower: i64) -> Vec<usize> {
        let from = self.by_source.partition_point(|l| l.0 < lower.saturating_sub(self.longest));
        let mut found: Vec<usize> = (self.by_source[from..].iter())
            .take_while(|l| l.0 <= upper)
            .filter(|l| l.1 >= lower)
            .map(|l| l.2)
            .collect();
        found.sort_unstable();
        found
    }
}

/// The tracks a gap between two layers needs: the channel planner's levels
/// for the connectors crossing it (`channel::demand`), and at least the most
/// that bend and overlap one another across the flow (the clique number of
/// their spans). A connector whose ends line up runs straight and needs none.
fn track_demand(layered: &Layered, crossings: &Crossings, x: &IxVec<VertexIx, f64>, (upper, lower): (i64, i64), clearance: f64) -> TrackDemand {
    let ports: Vec<(f64, f64)> = crossings
        .between(upper, lower)
        .into_iter()
        .map(|i| &layered.links[i])
        .map(|link| (x[link.source] + link.source_offset, x[link.target] + link.target_offset))
        .collect();
    let bends = |&&(s, t): &&(f64, f64)| (s - t).abs() > EPSILON;
    let mut events: Vec<(f64, i32)> = ports
        .iter()
        .filter(bends)
        .flat_map(|&(s, t)| [(s.min(t) - clearance / 2.0, 1), (s.max(t) + clearance / 2.0, -1)])
        .collect();
    // Ends before starts at one coordinate: touching spans do not overlap.
    events.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let (mut open, mut most) = (0i32, 0i32);
    for (_, delta) in events {
        open += delta;
        most = most.max(open);
    }
    TrackDemand {
        tracks: (most as usize).max(crate::channel::demand(&ports, clearance)),
        spanning: ports.len(),
        bending: ports.iter().filter(bends).count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_floors_count_their_connectors() {
        // Five connectors cross the gap, three of them bend.
        let demand = TrackDemand {
            tracks: 1,
            spanning: 5,
            bending: 3,
        };
        assert_eq!(demand.floor(TrackFloor::Spanning), 3);
        assert_eq!(demand.floor(TrackFloor::Bending), 2);
        let straight = TrackDemand { bending: 0, ..demand };
        assert_eq!(straight.floor(TrackFloor::Bending), 0);
        // Many connectors predicted to need few tracks reserve working room
        // for those tracks, not for every connector: at most two per
        // predicted track, plus one (here 7), from 13 bending connectors on.
        let sparse = |tracks, bending| TrackDemand {
            tracks,
            spanning: 40,
            bending,
        };
        assert_eq!(sparse(3, 12).floor(TrackFloor::Bending), 6);
        for bending in [13, 14, 15, 30] {
            assert_eq!(sparse(3, bending).floor(TrackFloor::Bending), 7);
        }
        // The spanning floor keeps one track per two connectors.
        assert_eq!(sparse(3, 30).floor(TrackFloor::Spanning), 20);
        // The "plus one" bounds the reserve; it is no minimum.
        assert_eq!(sparse(1, 1).floor(TrackFloor::Bending), 1);
        assert_eq!(sparse(1, 2).floor(TrackFloor::Bending), 1);
        assert_eq!(sparse(1, 9).floor(TrackFloor::Bending), 3);
        assert_eq!(sparse(0, 0).floor(TrackFloor::Bending), 0);
    }
}
