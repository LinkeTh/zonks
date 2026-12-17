//! Port fractions along a side: even spreads, title holes, and the allocation
//! of crowded sides by marker need.
use super::*;

#[derive(Clone)]
pub(super) struct Peer {
    pub(super) key: f64,
    pub(super) order: usize,
    pub(super) source: bool,
    pub(super) edge: EdgeId,
}

/// Evenly spread ordered ports over the central part of a side.
pub(crate) fn port_fraction(slot: usize, count: usize) -> f64 {
    if count <= 1 {
        0.5
    } else {
        0.15 + 0.7 * slot as f64 / (count - 1) as f64
    }
}
pub(crate) fn fractions(count: usize) -> Vec<f64> {
    (0..count).map(|slot| port_fraction(slot, count)).collect()
}

/// A side's port axis, optionally without an excluded interval (the title's
/// band on a group's top border). Fractions on the virtual axis skip the hole.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PortAxis {
    length: f64,
    hole: Option<(f64, f64)>,
}
impl PortAxis {
    /// `hole` is an offset interval from the side's start, clamped to the side.
    pub fn new(length: f64, hole: Option<(f64, f64)>) -> Self {
        let hole = hole.map(|(a, b)| (a.clamp(0.0, length), b.clamp(0.0, length))).filter(|(a, b)| b > a);
        Self { length, hole }
    }
    /// The top border of a titled group: ports stay beside the title. A
    /// port exactly a margin from it (where `floated_title` may float it)
    /// lies beside the hole, not in it, and maps back to its place.
    pub fn top(length: f64, title: Option<Rect>, start: f64, margin: f64) -> Self {
        Self::new(
            length,
            title.map(|t| (t.x - margin - start + EPSILON, t.right() + margin - start - EPSILON)),
        )
    }
    /// The usable part of a closed group side: beside its title on top, below
    /// its title on the two vertical sides. Both placement and docking need it.
    pub fn group_side(side: Side, mut bounds: Rect, title: Option<Rect>, clearance: f64, marker_width: f64) -> (Rect, Self) {
        let axis = match side {
            Side::Top => Self::top(bounds.width, title, bounds.x, spacing::title_margin(clearance, Some(marker_width))),
            Side::Bottom => Self::new(bounds.width, None),
            Side::Left | Side::Right => {
                let inset = title.map_or(0.0, |t| t.bottom() - bounds.y + 2.0 * clearance);
                bounds.y += inset;
                bounds.height -= inset;
                Self::new(bounds.height, None)
            }
        };
        (bounds, axis)
    }
    pub fn virtual_length(&self) -> f64 {
        (self.length - self.hole.map_or(0.0, |(a, b)| b - a)).max(EPSILON)
    }
    pub fn to_virtual(self, fraction: f64) -> f64 {
        let u = fraction * self.length;
        let v = match self.hole {
            Some((a, b)) if u > a => (u - (b - a)).max(a),
            _ => u,
        };
        v / self.virtual_length()
    }
    pub fn to_real(self, fraction: f64) -> f64 {
        let v = fraction * self.virtual_length();
        // A place on the hole's near edge stays there, however it rounds
        // (a uniformly scaled side keeps it on the same side of the title);
        // the far edge lies `EPSILON` past it (`top`), far beyond rounding.
        let rounding = 64.0 * f64::EPSILON * self.length.max(1.0);
        let u = match self.hole {
            Some((a, b)) if v > a + rounding => v + (b - a),
            _ => v,
        };
        u / self.length
    }
}

/// One end in a side's port order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PortSpec {
    pub source: bool,
    pub marker: Marker,
    /// This end and the next are one loop's departure and arrival: a route
    /// never clears its own arrowheads, so a crowded side packs them only
    /// half a clearance apart.
    pub joined: bool,
}

/// Slot fraction per ordered end. Ends are spread evenly over a side's
/// central part while every neighbour pair gets the widest marker's room;
/// a crowded side spaces each pair by what its own markers need (an end
/// without a marker needs only clearance) over the same central part, which
/// keeps parallel connectors between equal sides aligned. Beyond that capacity, consecutive ends with the
/// same role and marker share a port (a merged arrival or departure) instead
/// of packing closer than `packed_gap` or spilling onto other sides; on a side too short
/// even for that, every run of compatible neighbours, and then every role
/// and marker, shares one port, the shared ports packed tightly. Shorter
/// still, the ends keep distinct ports only half the wider marker apart
/// (lines out of arrowheads), if that fits. Equal fractions denote a shared
/// port.
pub(crate) fn allocate(peers: &[PortSpec], length: f64, clearance: f64) -> Vec<f64> {
    let count = peers.len();
    if count <= 1 {
        return vec![0.5; count];
    }
    let pitch = peers.iter().map(|p| p.marker.width / 2.0 + clearance).fold(clearance, f64::max);
    let capacity = ((0.7 * length / pitch).floor() as usize).saturating_add(1);
    if count <= capacity {
        return fractions(count);
    }
    // A marker's envelope reaches half its width plus clearance from its
    // line; the neighbour's line must stay outside it.
    let need = |a: &PortSpec, b: &PortSpec| a.marker.width.max(b.marker.width) / 2.0 + clearance;
    let needs: Vec<f64> = peers.windows(2).map(|w| need(&w[0], &w[1])).collect();
    let total: f64 = needs.iter().sum();
    // The same central part as `port_fraction`, gaps in proportion to need.
    // A side with departures and arrivals may use most of its length: its
    // ends cannot share ports across roles, and merging within a role
    // makes connectors that leave and arrive side by side run together.
    let mixed = peers.iter().any(|p| p.source) && peers.iter().any(|p| !p.source);
    let spread = |needs: &[f64], total: f64, span: f64| {
        let start = 0.5 - span / 2.0;
        let mut at = 0.0;
        let mut slots = vec![start];
        for need in needs {
            at += need;
            slots.push(start + span * at / total);
        }
        slots
    };
    for span in if mixed { &[0.7, 0.9][..] } else { &[0.7][..] } {
        if total <= span * length + EPSILON {
            return spread(&needs, total, *span);
        }
    }
    // Crowded: every end keeps its own port (as ELK draws them) rather than
    // sharing a trunk, packed `packed_gap` apart (arrowheads may overlap);
    // such ports are crowded (`crowded`), their markers lose their clearance
    // margin and narrow to their neighbours (`packed_envelope`). Only beyond
    // that do ports merge.
    // Distinct ports packed that tightly over 0.9 of the side, if they fit.
    let packed = |ports: &[PortSpec]| {
        let tight = tight(ports, clearance);
        let total: f64 = tight.iter().sum();
        (total <= 0.9 * length + EPSILON).then(|| {
            if ports.len() <= 1 {
                vec![0.5; ports.len()]
            } else {
                spread(&tight, total, 0.9)
            }
        })
    };
    if let Some(slots) = packed(peers) {
        return slots;
    }
    for size in count.div_ceil(capacity)..=count {
        let mut groups = Vec::with_capacity(count);
        let mut group = 0;
        let mut members = 0;
        for (i, peer) in peers.iter().enumerate() {
            if i > 0 && (members == size || peers[i - 1] != *peer) {
                group += 1;
                members = 0;
            }
            groups.push(group);
            members += 1;
        }
        if group < capacity {
            let slots = fractions(group + 1);
            return groups.into_iter().map(|g| slots[g]).collect();
        }
    }
    // Every run of compatible neighbours shares one port, the shared ports
    // packed tightly.
    let mut runs: Vec<PortSpec> = Vec::new();
    let mut run = Vec::with_capacity(count);
    for (i, peer) in peers.iter().enumerate() {
        if i == 0 || peers[i - 1] != *peer {
            runs.push(*peer);
        }
        run.push(runs.len() - 1);
    }
    if let Some(slots) = packed(&runs) {
        return run.into_iter().map(|r| slots[r]).collect();
    }
    // Interleaved roles: share one port per role and marker, in the order
    // their ends first appear, rather than crowding arrowheads (packed
    // tightly when even spacing does not fit).
    let mut classes: Vec<PortSpec> = Vec::new();
    for peer in peers {
        if !classes.contains(peer) {
            classes.push(*peer);
        }
    }
    let class = |p: &PortSpec| classes.iter().position(|c| c == p).unwrap();
    if classes.len() <= capacity {
        let slots = fractions(classes.len());
        return peers.iter().map(|p| slots[class(p)]).collect();
    }
    if let Some(slots) = packed(&classes) {
        return peers.iter().map(|p| slots[class(p)]).collect();
    }
    // Shorter still: even slots, unless they bring a line into an
    // arrowhead on the side (closer than half the wider marker; a loop's
    // own two ends never clear each other's). Then the ends are packed
    // as near the previous ones as they all allow (`least`), two lines
    // half a clearance apart where that fits (as `tight`), and otherwise
    // only out of the arrowheads, over `SPANS` of the side, the room left
    // shared evenly between the gaps.
    let even = fractions(count);
    let fits = |slots: &[f64]| (0..count).all(|j| (0..j).all(|i| (slots[j] - slots[i]) * length >= apart(peers, i, j, 0.0) - EPSILON));
    if fits(&even) {
        return even;
    }
    for floor in [clearance / 2.0, 0.0] {
        let at = least(peers, floor);
        let total = at[count - 1];
        for span in SPANS {
            // Strictly short of the span: every gap keeps some room.
            if total < span * length - EPSILON {
                let extra = (span * length - total) / (count - 1) as f64;
                let start = (1.0 - span) / 2.0;
                return at
                    .iter()
                    .enumerate()
                    .map(|(i, a)| start + (a + i as f64 * extra) / length.max(EPSILON))
                    .collect();
            }
        }
    }
    // No packing keeps every line out of the arrowheads: the side cannot
    // hold its ends. The routes' validation reports it explicitly
    // (`InvalidGeometry` `route-marker`; the fuzz tracks such inputs in
    // `TRACKED_ROUTE_MARKER`).
    even
}

/// The parts of a side `allocate`'s last packing tries, centered: never
/// its ends (a corner shared with the adjacent side, or a tangent point of
/// a curved outline).
const SPANS: [f64; 2] = [0.9, 0.95];

/// How far apart ends `i < j` of a side must dock: a line out of the
/// other's arrowhead (half the wider marker; a loop's own two ends never
/// clear each other's), at least `floor`.
fn apart(peers: &[PortSpec], i: usize, j: usize, floor: f64) -> f64 {
    let joined = j == i + 1 && peers[i].joined;
    let marker = if joined {
        0.0
    } else {
        peers[i].marker.width.max(peers[j].marker.width) / 2.0
    };
    marker.max(floor)
}

/// The least offsets of a side's ends along it: each as near the previous
/// ones as `apart` allows.
fn least(peers: &[PortSpec], floor: f64) -> Vec<f64> {
    let mut at = vec![0.0f64; peers.len()];
    for j in 1..peers.len() {
        at[j] = (0..j).map(|i| at[i] + apart(peers, i, j, floor)).fold(at[j - 1], f64::max);
    }
    at
}

/// The gaps of a crowded side: neighbours that both `pack` sit
/// `packed_gap` apart; any other pair keeps a line out of the neighbouring
/// marker and two lines half a clearance apart (`pitch` of the pair: half
/// the wider of its two markers, whichever stacks, at least half a
/// clearance), a loop's own two ends only half a clearance.
pub(super) fn tight(ports: &[PortSpec], clearance: f64) -> Vec<f64> {
    ports
        .windows(2)
        .map(|w| {
            if !(packs(&w[0].marker) && packs(&w[1].marker)) && w[0].joined {
                clearance / 2.0
            } else {
                pitch([&w[0].marker, &w[1].marker], clearance)
            }
        })
        .collect()
}

/// The gap between neighbouring ports of a crowded side that both `pack`: a
/// quarter clearance (2 px at the default clearance, a flowchart
/// connector's stroke). Lines nearly touch and arrowheads overlap, as ELK
/// draws them, rather than growing a node by half an arrowhead per
/// connector; such neighbours narrow each other's marker envelope
/// (`packed_envelope`).
pub(crate) fn packed_gap(clearance: f64) -> f64 {
    clearance / 4.0
}

/// Whether an end may dock `packed_gap` from its neighbours: it draws no
/// marker, or one that stacks (`Marker::stacks`).
pub(crate) fn packs(marker: &Marker) -> bool {
    marker.stacks || marker.width <= EPSILON
}

/// The tight pitch between neighbours on a crowded side carrying `markers`
/// (a pair, or a whole side as a conservative bound): `packed_gap` where
/// every one `packs`, else half the widest of them (a stacking head beside
/// a hollow marker included), at least half a clearance.
pub(crate) fn pitch<'a>(markers: impl IntoIterator<Item = &'a Marker>, clearance: f64) -> f64 {
    let (mut all, mut widest) = (true, 0.0f64);
    for m in markers {
        all &= packs(m);
        widest = widest.max(m.width);
    }
    if all {
        packed_gap(clearance)
    } else {
        (widest / 2.0).max(clearance / 2.0)
    }
}

/// A stacking marker's clearance envelope where neighbouring docks lie
/// within its arrowhead: across the side, each half reaches only half the
/// distance to the nearest other dock on that half, and keeps its whole
/// reach where none lies within it (an outermost marker's free half).
/// `across`: the other docks' positions along the side; `across_x`: a top
/// or bottom side. Routing and validation share this rule.
pub(crate) fn packed_envelope(envelope: Rect, point: Point, across: impl IntoIterator<Item = f64>, across_x: bool) -> Rect {
    let at = if across_x { point.x } else { point.y };
    let (mut below, mut above) = (f64::INFINITY, f64::INFINITY);
    for o in across {
        if o < at - EPSILON {
            below = below.min(at - o);
        } else if o > at + EPSILON {
            above = above.min(o - at);
        }
    }
    let (lo, hi) = if across_x {
        (envelope.x, envelope.right())
    } else {
        (envelope.y, envelope.bottom())
    };
    let lo = if below + EPSILON < at - lo { lo.max(at - below / 2.0) } else { lo };
    let hi = if above + EPSILON < hi - at { hi.min(at + above / 2.0) } else { hi };
    let mut r = envelope;
    if across_x {
        r.x = lo;
        r.width = (hi - lo).max(0.0);
    } else {
        r.y = lo;
        r.height = (hi - lo).max(0.0);
    }
    r
}

/// Whether a marker at `point` is crowded by another dock on the same side
/// within half its width plus clearance: its envelope then loses the
/// clearance margin (neighbouring lines pass it, never enter it). Routing
/// and validation share this rule.
/// Distances run along the side's port axis (`across_x`: a top or bottom
/// side), not straight: on a sloped outline (a diamond, an ellipse)
/// neighbouring docks also differ along the flow.
pub(crate) fn crowded(point: Point, width: f64, others: &[Point], clearance: f64, across_x: bool) -> bool {
    others.iter().any(|o| {
        let d = if across_x { (point.x - o.x).abs() } else { (point.y - o.y).abs() };
        d > EPSILON && d < width / 2.0 + clearance - EPSILON
    })
}

/// Loops on one side around a labeled one nest: in each run of `list` (a
/// side's ends in port order) whose sort keys tie and whose loops include
/// exactly one labeled loop, that loop's ends enclose the other loops'
/// (its departure first, its arrival last); the other loops keep their
/// order between. A labeled loop's route leaves through its label beyond
/// the side and comes back around the label's end on its arrival's side:
/// side by side, that return drops between the legs of a loop under the
/// label. With several labeled loops on the side, all but one label go to
/// the shelf, and loops nested around a far label wall the inner ones in:
/// they keep their order. `end` names an entry's edge and whether it is
/// the departure; an entry of an edge with only one end in the run is no
/// loop and keeps its place.
pub(crate) fn nest_loops<T: Clone>(list: &mut [T], key: impl Fn(&T) -> f64, end: impl Fn(&T) -> (EdgeId, bool), labeled: impl Fn(EdgeId) -> bool) {
    let mut start = 0;
    while start < list.len() {
        let stop = (start + 1..list.len())
            .find(|&i| !key(&list[i]).total_cmp(&key(&list[start])).is_eq())
            .unwrap_or(list.len());
        let run = &mut list[start..stop];
        start = stop;
        let ends: Vec<(EdgeId, bool)> = run.iter().map(&end).collect();
        let slots: Vec<usize> = (0..run.len())
            .filter(|&i| ends.iter().filter(|e| e.0 == ends[i].0).count() == 2)
            .collect();
        let mut loops: Vec<EdgeId> = vec![];
        for &i in &slots {
            if !loops.contains(&ends[i].0) {
                loops.push(ends[i].0);
            }
        }
        let (outer, inner): (Vec<EdgeId>, Vec<EdgeId>) = loops.iter().partition(|&&e| labeled(e));
        let ([outer], false) = (outer.as_slice(), inner.is_empty()) else {
            continue;
        };
        let order = [(*outer, true)]
            .into_iter()
            .chain(inner.iter().flat_map(|&e| [(e, true), (e, false)]))
            .chain([(*outer, false)]);
        let nested: Vec<T> = order
            .map(|e| run[ends.iter().position(|x| *x == e).expect("a loop has both ends in its run")].clone())
            .collect();
        for (&i, entry) in slots.iter().zip(nested) {
            run[i] = entry;
        }
    }
}
