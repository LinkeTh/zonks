//! Ports of one item side: corners of slanted or small outlines, facing
//! alignment of parallel connectors, and fitting proposals into the side.
use super::*;

/// One item side's ends in port order with their slot fractions.
pub(super) struct SidePorts {
    pub(super) scope: ScopeId,
    pub(super) item: Endpoint,
    pub(super) side: Side,
    pub(super) ends: Vec<(EdgeId, bool, f64)>,
    /// The part of the side its ports use (fractions): its `extent` unless a
    /// corner is shared with the neighbouring side (`separate_corners`).
    pub(super) span: (f64, f64),
    /// The part of the side the outline spans (`Shape::extent`; on a side
    /// holding a requested end, `Shape::facing_extent`).
    pub(super) extent: (f64, f64),
    /// Where the diagonals toward the corners it shares cut the side.
    pub(super) cuts: (Option<f64>, Option<f64>),
    /// The outline reaches out toward the side only at a corner or along a
    /// slanted edge (`pointed`).
    pub(super) pointed: bool,
}

/// Whether a polygonal `shape` (a diamond, a measured polygon) reaches out
/// toward `side` only at a corner or along a slanted edge: a diamond's or a
/// hexagon's point, a parallelogram's or a trapezoid's slanted side. The
/// outline at both ends of the middle fifth of the side's extent lies more
/// than a hundredth of the box inside its outermost vertex; a measured arc
/// (a stadium's cap) bends less and is not pointed.
pub(super) fn pointed(shape: &Shape, r: Rect, side: Side) -> bool {
    let corners: &[Point] = match shape {
        Shape::Diamond => &[Point::new(0.5, 0.0), Point::new(1.0, 0.5), Point::new(0.5, 1.0), Point::new(0.0, 0.5)],
        Shape::Polygon(vertices) => vertices,
        _ => return false,
    };
    let across_x = matches!(side, Side::Left | Side::Right);
    let sign = if matches!(side, Side::Right | Side::Bottom) { 1.0 } else { -1.0 };
    // Outward along the side's normal, in fractions of the box.
    let outward = |p: Point| sign * if across_x { p.x } else { p.y };
    let outermost = corners.iter().map(|&p| outward(p)).fold(f64::NEG_INFINITY, f64::max);
    let (lo, hi) = shape.extent(side);
    let at = |t: f64| {
        let p = shape.attachment(r, side, lo + t * (hi - lo));
        outward(Point::new((p.x - r.x) / r.width.max(EPSILON), (p.y - r.y) / r.height.max(EPSILON)))
    };
    [0.4, 0.6].iter().all(|&t| at(t) < outermost - 0.01)
}

/// Keeps the ends of a node's adjacent sides apart at their common corner.
/// On a slanted or curved outline (a diamond, an ellipse, a parallelogram's
/// slanted edge) the ports of two adjacent sides can reach the same edge
/// and interleave, and on a small outline they can come close at the
/// corner: one side's stub then runs through the other side's arrowhead.
/// Where that happens, both sides keep to their own part of the outline,
/// split at the diagonal from the center toward the bounding box's corner:
/// each side's ports stay a clearance beyond the diagonal point along its
/// own axis, so the two sides' stubs pass each other's markers a clearance
/// apart (less where the side's ends would not fit, down to the diagonal),
/// and both sides are allocated again within what remains.
pub(super) fn separate_corners(graph: &MeasuredGraph, scene: &SceneIndex, facts: &EdgeFacts<'_>, sides: &mut [SidePorts], clearance: f64) {
    let mut items = BTreeMap::<(ScopeId, Endpoint), Vec<usize>>::new();
    for (k, s) in sides.iter().enumerate() {
        items.entry((s.scope, s.item)).or_default().push(k);
    }
    for ((_, item), list) in items {
        let Endpoint::Node(id) = item else {
            continue;
        };
        if list.len() < 2 {
            continue;
        }
        let outline = scene.items[&item].outline;
        let shape = &graph.node(id).shape;
        let dock = |sides: &[SidePorts], k: usize, end: usize| {
            let (edge, source, fraction) = sides[k].ends[end];
            let marker = facts.marker(edge, source);
            (item_dock(graph, scene, item, sides[k].side, fraction, marker, clearance), marker)
        };
        // Whether `b`'s stub enters `a`'s marker envelope.
        let enters = |a: (Dock, Marker), b: Dock| {
            crate::route::marker_bounds(a.0.point, a.0.stub, a.1).is_some_and(|m| {
                crate::route::marker_envelope(m, a.0.point, crate::route::delta(a.0.point, a.0.stub), clearance).intersects_segment(b.point, b.stub)
            })
        };
        let mut separated = Vec::new();
        for _ in 0..4 {
            let mut corners = Vec::new();
            for &i in &list {
                for &j in &list {
                    let (a, b) = (sides[i].side, sides[j].side);
                    if !matches!(a, Side::Top | Side::Bottom) || !matches!(b, Side::Left | Side::Right) || separated.contains(&(a, b)) {
                        continue;
                    }
                    let clash = (0..sides[i].ends.len()).any(|p| {
                        (0..sides[j].ends.len()).any(|q| {
                            let (x, y) = (dock(sides, i, p), dock(sides, j, q));
                            enters(x, y.0) || enters(y, x.0)
                        })
                    });
                    if clash {
                        corners.push((i, j));
                    }
                }
            }
            if corners.is_empty() {
                break;
            }
            let mut changed = Vec::new();
            for (i, j) in corners {
                let (vertical, horizontal) = (sides[i].side, sides[j].side);
                separated.push((vertical, horizontal));
                let (kx, ky) = diagonal(shape, outline, vertical, horizontal);
                let left = horizontal == Side::Left;
                let top = vertical == Side::Top;
                for (k, low, at) in [(i, left, kx), (j, top, ky)] {
                    let cuts = &mut sides[k].cuts;
                    if low {
                        cuts.0 = Some(cuts.0.map_or(at, |c| c.max(at)));
                    } else {
                        cuts.1 = Some(cuts.1.map_or(at, |c| c.min(at)));
                    }
                    changed.push(k);
                }
            }
            changed.sort_unstable();
            changed.dedup();
            for k in changed {
                let side = &mut sides[k];
                let length = if matches!(side.side, Side::Top | Side::Bottom) {
                    outline.width
                } else {
                    outline.height
                };
                let specs: Vec<_> = side
                    .ends
                    .iter()
                    .enumerate()
                    .map(|(i, &(edge, source, _))| PortSpec {
                        source,
                        marker: facts.marker(edge, source),
                        joined: side.ends.get(i + 1).is_some_and(|e| e.0 == edge),
                    })
                    .collect();
                // A clearance beyond each cut, or less where the side's
                // ends would not fit tightly packed (the diagonal itself at
                // least).
                let gap = clearance / length.max(EPSILON);
                let (low, high) = (side.cuts.0.unwrap_or(side.extent.0), side.cuts.1.unwrap_or(side.extent.1));
                let need = tight(&specs, clearance).iter().sum::<f64>() / (0.9 * length).max(EPSILON);
                let cuts = f64::from(u8::from(side.cuts.0.is_some()) + u8::from(side.cuts.1.is_some()));
                let t = ((high - low - need) / (gap * cuts)).clamp(0.0, 1.0);
                // Within the outline's extent, keeping a twentieth of it
                // beyond either cut.
                let (e0, e1) = side.extent;
                let (first, last) = (e0 + 0.05 * (e1 - e0), e0 + 0.95 * (e1 - e0));
                let span = (
                    side.cuts.0.map_or(e0, |c| (c + t * gap).min(last).max(e0)),
                    side.cuts.1.map_or(e1, |c| (c - t * gap).max(first).min(e1)),
                );
                side.span = if span.1 - span.0 > EPSILON { span } else { side.extent };
                let (lo, hi) = side.span;
                let slots = allocate(&specs, (hi - lo) * length, clearance);
                for (end, f) in side.ends.iter_mut().zip(slots) {
                    end.2 = lo + f * (hi - lo);
                }
            }
        }
    }
}

/// Where the diagonal from an outline's center toward its bounding box's
/// corner between `vertical` (top or bottom) and `horizontal` (left or
/// right) meets the outline, in fractions of the box: the vertical side's
/// fraction (x) and the horizontal side's (y).
pub(super) fn diagonal(shape: &Shape, r: Rect, vertical: Side, horizontal: Side) -> (f64, f64) {
    let (top, left) = (vertical == Side::Top, horizontal == Side::Left);
    let extent = shape.extent(vertical);
    let on = |f: f64| {
        let p = shape.attachment_within(r, vertical, f, || extent);
        ((p.x - r.x) / r.width.max(EPSILON), (p.y - r.y) / r.height.max(EPSILON))
    };
    // The outline's height above the diagonal along the side's half toward
    // the corner: decreasing toward the top-left and bottom-right corners,
    // increasing toward the others.
    let above = |f: f64| {
        let (x, y) = on(f);
        y - if top == left { x } else { 1.0 - x }
    };
    let decreasing = top == left;
    let (mut lo, mut hi) = if left { (0.0, 0.5) } else { (0.5, 1.0) };
    for _ in 0..48 {
        let middle = (lo + hi) / 2.0;
        let g = above(middle);
        if (decreasing && g > 0.0) || (!decreasing && g < 0.0) {
            lo = middle;
        } else {
            hi = middle;
        }
    }
    on((lo + hi) / 2.0)
}

/// `diagonal`s already searched, by outline box (its bits), corner and
/// shape: a layout asks the same few outlines many times (`spacing`'s side
/// room), and each search places 49 points on the outline. A hit returns
/// the bits the search gave.
#[derive(Default)]
pub(crate) struct Diagonals(std::cell::RefCell<DiagonalTable>);
type DiagonalTable = BTreeMap<([u64; 4], Side, Side), Vec<(Shape, (f64, f64))>>;
impl Diagonals {
    pub(crate) fn get(&self, shape: &Shape, r: Rect, vertical: Side, horizontal: Side) -> (f64, f64) {
        let key = ([r.x, r.y, r.width, r.height].map(f64::to_bits), vertical, horizontal);
        let hit = self
            .0
            .borrow()
            .get(&key)
            .and_then(|list| list.iter().find(|(s, _)| s == shape).map(|&(_, d)| d));
        hit.unwrap_or_else(|| {
            let d = diagonal(shape, r, vertical, horizontal);
            self.0.borrow_mut().entry(key).or_default().push((shape.clone(), d));
            d
        })
    }
}

/// Straightens connectors between facing sides of two items (a parallel
/// bundle, or a single connector): when the sides allocate their ports
/// independently, sides of different lengths or offsets give parallel
/// connectors different coordinates at each end, and each one jogs. A
/// bundle takes the other side's coordinates (the side with fewer ends
/// moves first) when every end on the moved side keeps its order, its
/// neighbours' spacing (what the allocation gave, or full marker room) and
/// the side's usable part (`usable`). Item ends facing placed portals (a
/// portal is shared with the adjacent scope and stays) take the portals'
/// coordinates on the same terms. Where the side does not take a whole
/// bundle or every portal (one lies beyond its usable part, or would crowd
/// a neighbour), each end a short step (under a clearance) off its line
/// still moves alone on those terms: the connector would take a small Z
/// step. Sides with shared ports are left alone.
pub(super) fn align_facing(h: &Hierarchy, scene: &SceneIndex, facts: &EdgeFacts<'_>, sides: &mut [SidePorts], clearance: f64) {
    // Each side's ends by connector end: their order never changes here
    // (only fractions do).
    let slot: Vec<rustc_hash::FxHashMap<(EdgeId, bool), usize>> = sides
        .iter()
        .map(|s| s.ends.iter().enumerate().map(|(k, &(e, src, _))| ((e, src), k)).collect())
        .collect();
    let position = |i: usize, edge: EdgeId, source: bool| slot[i].get(&(edge, source)).copied();
    // Each side's `fits` state, kept until the side moves.
    let mut states: Vec<Option<FitState>> = (0..sides.len()).map(|_| None).collect();
    let owner: BTreeMap<(ScopeId, EdgeId, bool), usize> = sides
        .iter()
        .enumerate()
        .flat_map(|(k, s)| s.ends.iter().map(move |&(e, src, _)| ((s.scope, e, src), k)))
        .collect();
    // (source side, target side) -> edges between them.
    let mut bundles = BTreeMap::<(usize, usize), Vec<EdgeId>>::new();
    // (item side, group, portal side) -> the item ends facing those portals
    // and the portals' positions across the side.
    let mut toward_portals = BTreeMap::<(usize, GroupId, Side), Vec<(usize, f64)>>::new();
    for scope in &h.scopes {
        for segment in &scope.segments {
            if !facts.visible(segment.edge) {
                continue;
            }
            let side_of = |source: bool| owner.get(&(scope.id, segment.edge, source)).copied();
            // An item end facing a placed portal: the portal is shared with
            // the adjacent scope and stays, the item end may move.
            for source in [true, false] {
                let (Terminal::Item(item), Terminal::Boundary(id)) = (segment.terminal(source), segment.terminal(!source)) else {
                    continue;
                };
                let (Some(i), Some(portal)) = (side_of(source), scene.portals.get(&id)) else {
                    continue;
                };
                let side = sides[i].side;
                let inward = scope.group == Some(portal.group);
                let toward = if inward { portal.side } else { portal.side.opposite() };
                let (r, at) = (scene.rect(item), portal.position);
                let beyond = match side {
                    Side::Right => r.right() < at.x,
                    Side::Left => at.x < r.x,
                    Side::Bottom => r.bottom() < at.y,
                    Side::Top => at.y < r.y,
                };
                if toward == side
                    && beyond
                    && let Some(p) = position(i, segment.edge, source)
                {
                    let across = if matches!(side, Side::Top | Side::Bottom) { at.x } else { at.y };
                    toward_portals.entry((i, portal.group, portal.side)).or_default().push((p, across));
                }
            }
            let (Terminal::Item(a), Terminal::Item(b)) = (segment.source, segment.target) else {
                continue;
            };
            if a == b {
                continue;
            }
            let (Some(i), Some(j)) = (side_of(true), side_of(false)) else {
                continue;
            };
            let (sa, sb) = (sides[i].side, sides[j].side);
            if sb != sa.opposite() {
                continue;
            }
            let (ra, rb) = (scene.rect(a), scene.rect(b));
            let facing = match sa {
                Side::Right => ra.right() < rb.x,
                Side::Left => rb.right() < ra.x,
                Side::Bottom => ra.bottom() < rb.y,
                Side::Top => rb.bottom() < ra.y,
            };
            if facing {
                bundles.entry((i, j)).or_default().push(segment.edge);
            }
        }
    }
    let mut order: Vec<_> = bundles.into_iter().collect();
    order.sort_by_key(|(key, edges)| (std::cmp::Reverse(edges.len()), *key));
    for ((i, j), edges) in order {
        let across_x = matches!(sides[i].side, Side::Top | Side::Bottom);
        let mut members: Vec<(usize, usize)> = Vec::new();
        for &edge in &edges {
            if let (Some(p), Some(q)) = (position(i, edge, true), position(j, edge, false)) {
                members.push((p, q));
            }
        }
        members.sort();
        // Both sides must list the bundle in the same order.
        if members.windows(2).any(|w| w[0].1 >= w[1].1) {
            continue;
        }
        let at_a: Vec<f64> = members
            .iter()
            .map(|&(p, _)| cross_of(scene, &sides[i], across_x)(sides[i].ends[p].2))
            .collect();
        let at_b: Vec<f64> = members
            .iter()
            .map(|&(_, q)| cross_of(scene, &sides[j], across_x)(sides[j].ends[q].2))
            .collect();
        if at_a.iter().zip(&at_b).all(|(a, b)| (a - b).abs() <= EPSILON) {
            continue;
        }
        let mut tries = [(i, true, at_b.clone()), (j, false, at_a.clone())];
        if sides[j].ends.len() < sides[i].ends.len() {
            tries.swap(0, 1);
        }
        // The moved ends with their proposed fractions (`fits` on the
        // whole side, without rebuilding it for every bundle).
        let proposals = tries.map(|(k, first, target)| {
            let moved: Vec<(usize, f64)> = members
                .iter()
                .zip(&target)
                .map(|(&(p, q), &at)| {
                    let slot = if first { p } else { q };
                    (slot, fraction_of(scene.items[&sides[k].item].outline, across_x, at))
                })
                .collect();
            (k, moved)
        });
        if proposals
            .iter()
            .any(|(k, moved)| follow(scene, facts, sides, &mut states, *k, moved, clearance))
            || members.len() == 1
        {
            continue;
        }
        // Where neither side takes the whole bundle, each connector a short
        // step off straight still straightens alone.
        for m in 0..members.len() {
            for (k, moved) in &proposals {
                if short_step(scene, sides, *k, moved[m], clearance) && follow(scene, facts, sides, &mut states, *k, &moved[m..=m], clearance) {
                    break;
                }
            }
        }
    }
    for ((i, ..), mut members) in toward_portals {
        members.sort_by_key(|&(p, _)| p);
        // The portals must keep the item ends' order.
        if members.windows(2).any(|w| w[0].1 >= w[1].1) {
            continue;
        }
        let across_x = matches!(sides[i].side, Side::Top | Side::Bottom);
        let o = scene.items[&sides[i].item].outline;
        let moved: Vec<(usize, f64)> = members.iter().map(|&(p, at)| (p, fraction_of(o, across_x, at))).collect();
        let aligned = {
            let cross = cross_of(scene, &sides[i], across_x);
            members.iter().all(|&(p, at)| (cross(sides[i].ends[p].2) - at).abs() <= EPSILON)
        };
        // Where the side does not take them all, each end a short step off
        // its portal's line still straightens alone.
        if !aligned && !follow(scene, facts, sides, &mut states, i, &moved, clearance) && moved.len() > 1 {
            for &end in &moved {
                if short_step(scene, sides, i, end, clearance) {
                    follow(scene, facts, sides, &mut states, i, &[end], clearance);
                }
            }
        }
    }
}

/// Moves side `k`'s ends `moved` (slot, proposed fraction) where the side
/// keeps its ports valid (`FitState::fits`); whether it did.
fn follow(
    scene: &SceneIndex,
    facts: &EdgeFacts<'_>,
    sides: &mut [SidePorts],
    states: &mut [Option<FitState>],
    k: usize,
    moved: &[(usize, f64)],
    clearance: f64,
) -> bool {
    let fits = {
        let across_x = matches!(sides[k].side, Side::Top | Side::Bottom);
        let cross = cross_of(scene, &sides[k], across_x);
        states[k]
            .get_or_insert_with(|| FitState::new(&sides[k], facts, clearance, &cross))
            .fits(moved, clearance, &cross)
    };
    if fits {
        for &(slot, f) in moved {
            sides[k].ends[slot].2 = f;
        }
        states[k] = None;
    }
    fits
}

/// Whether moving side `k`'s end (slot, proposed fraction) is a short step:
/// more than nothing, less than a clearance.
fn short_step(scene: &SceneIndex, sides: &[SidePorts], k: usize, (slot, f): (usize, f64), clearance: f64) -> bool {
    let across_x = matches!(sides[k].side, Side::Top | Side::Bottom);
    let cross = cross_of(scene, &sides[k], across_x);
    let step = (cross(f) - cross(sides[k].ends[slot].2)).abs();
    step > EPSILON && step < clearance
}

/// [`fits`] for one side, prepared once for many proposals that each move a
/// few of its ends: the side's positions and widths, its bounds and its
/// tightest spacing, and the neighbour pairs that fail without moving. A
/// proposal then checks only the pairs next to its moved ends, with the
/// same verdict as `fits` on the whole side.
pub(super) struct FitState {
    /// The current ends' positions across the side.
    old: Vec<f64>,
    widths: Vec<f64>,
    /// No two ports share a position (else nothing fits).
    distinct: bool,
    /// The lowest and highest fractions the side's ends have.
    range: (f64, f64),
    span: (f64, f64),
    /// The span's length across the side.
    length: f64,
    /// The tightest spacing the allocation gave.
    given: f64,
    /// The side is pointed (`SidePorts::pointed`).
    pointed: bool,
    /// The neighbour pairs (by their upper index) that fail unmoved.
    failing: Vec<usize>,
}
impl FitState {
    pub(super) fn new(side: &SidePorts, facts: &EdgeFacts<'_>, clearance: f64, cross: &impl Fn(f64) -> f64) -> Self {
        let fractions: Vec<f64> = side.ends.iter().map(|e| e.2).collect();
        let widths = side.ends.iter().map(|&(e, source, _)| facts.marker(e, source).width).collect();
        Self::of(fractions, widths, clearance, side.span, side.pointed, cross)
    }
    pub(super) fn of(
        fractions: Vec<f64>,
        widths: Vec<f64>,
        clearance: f64,
        (start, end): (f64, f64),
        pointed: bool,
        cross: &impl Fn(f64) -> f64,
    ) -> Self {
        let old: Vec<f64> = fractions.iter().map(|&f| cross(f)).collect();
        let distinct = !old.windows(2).any(|w| w[1] - w[0] <= EPSILON);
        let range = fractions
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &f| (lo.min(f), hi.max(f)));
        let length = (cross(end) - cross(start)).abs();
        let given = old.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
        let mut state = Self {
            old,
            widths,
            distinct,
            range,
            span: (start, end),
            length,
            given,
            pointed,
            failing: vec![],
        };
        state.failing = (1..state.old.len())
            .filter(|&k| !state.pair_fits(k, state.old[k - 1], state.old[k], false, clearance))
            .collect();
        state
    }
    /// `fits`' test of the pair `k - 1`, `k` at positions `a`, `b`
    /// (`both`: both ends moved).
    fn pair_fits(&self, k: usize, a: f64, b: f64, both: bool, clearance: f64) -> bool {
        let wider = self.widths[k - 1].max(self.widths[k]) / 2.0;
        let tight = wider.max(clearance / 2.0);
        let need = if both {
            tight
        } else if self.pointed {
            (self.given / 2.0).max((wider + clearance).min(self.given)).max(tight)
        } else {
            (wider + clearance).min(self.given).max(tight)
        };
        b - a >= need - EPSILON
    }
    /// Whether moving the ends `moved` (slot, proposed fraction) keeps the
    /// side's ports valid: `fits` with those fractions proposed.
    pub(super) fn fits(&self, moved: &[(usize, f64)], clearance: f64, cross: &impl Fn(f64) -> f64) -> bool {
        if !self.distinct {
            return false;
        }
        // Unmoved ends keep fractions within the bounds by construction.
        if moved.iter().any(|&(k, f)| {
            let (lowest, highest) = usable(self.range, self.widths[k], clearance, self.span, self.length);
            f < lowest - EPSILON || f > highest + EPSILON
        }) {
            return false;
        }
        let proposed: rustc_hash::FxHashMap<usize, f64> = moved.iter().copied().collect();
        let at = |k: usize| proposed.get(&k).map_or(self.old[k], |&f| cross(f));
        let is_moved = |k: usize| proposed.contains_key(&k);
        let n = self.old.len();
        // The pairs next to a moved end, checked with their new positions.
        let mut near: Vec<usize> = proposed.keys().flat_map(|&k| [k, k + 1]).filter(|&k| k >= 1 && k < n).collect();
        near.sort_unstable();
        near.dedup();
        // Every other pair keeps its positions: it fits as it did.
        if self.failing.iter().any(|k| near.binary_search(k).is_err()) {
            return false;
        }
        near.iter().all(|&k| {
            let both = is_moved(k - 1) && is_moved(k);
            self.pair_fits(k, at(k - 1), at(k), both, clearance)
        })
    }
}

/// The fractions an end of `width` may move to within a side's span
/// (`length` long): the central part ports spread over (`port_fraction`),
/// widened to where its arrowhead and half a clearance stay inside the span
/// (what neighbouring lines keep apart, `FitState::pair_fits`), but at
/// least a clearance from the span's ends (a rounded or sketched outline
/// leaves its box there), and never narrower than the side's ends already
/// are (`range`); each bound gives way by `SLACK`, but by half its
/// margin at most: on a side a few pixels long the slack would otherwise
/// take the whole margin, and an end could follow a line onto the side's
/// corner (past a slanted outline's flat part, fuzz lane seed 1885).
fn usable(range: (f64, f64), width: f64, clearance: f64, (start, end): (f64, f64), length: f64) -> (f64, f64) {
    let reach = ((width + clearance) / 2.0).max(clearance);
    let length = length.max(EPSILON);
    let base = (reach / length).min(0.15);
    let margin = (end - start) * (base - (SLACK * clearance / length).min(base / 2.0));
    (range.0.min(start + margin), range.1.max(end - margin))
}

/// How far, in clearances, an end may follow a facing line beyond the part
/// of the side `usable` gives it (a pixel at the default clearance). A
/// group side spaces its portals by its own rule (two clearances and the
/// widest marker, within [0.15, 0.85] of the side) and a node side spreads
/// its docks over its central part: a member's dock and the portal facing
/// it often miss each other by a fraction of a pixel there, and the
/// connector would take a sub-pixel Z step.
const SLACK: f64 = 0.125;

fn cross_of(scene: &SceneIndex, side: &SidePorts, across_x: bool) -> impl Fn(f64) -> f64 {
    let o = scene.items[&side.item].outline;
    let s = side.side;
    move |f| {
        let p = s.point(o, f);
        if across_x { p.x } else { p.y }
    }
}

fn fraction_of(o: Rect, across_x: bool, at: f64) -> f64 {
    if across_x { (at - o.x) / o.width } else { (at - o.y) / o.height }
}

/// Whether `proposed` fractions keep a side's ports valid. The side's
/// ports must be distinct and in order (no shared ports, also not between
/// interleaved roles); the proposal keeps that order within the usable
/// part of the side's span. Every neighbour pair keeps a line out of the wider arrowhead and
/// half the clearance between lines (`allocate`'s crowded minimum); a pair
/// with an end that stays put also keeps full marker room, or what the
/// allocation gave that side when it was tighter, since only the moved
/// ends copy spacing that was valid on the other side. On a `pointed` side
/// (a diamond's point, a parallelogram's slanted side) such a pair also
/// keeps half of what the allocation gave: ports spread over the slanted
/// outline there, and a port moved next to another one would leave it at
/// nearly the same point.
/// (The reference for [`FitState::fits`].)
#[cfg(test)]
#[expect(clippy::too_many_arguments)]
pub(super) fn fits(
    fractions: &[f64],
    proposed: &[f64],
    widths: &[f64],
    moved: &[usize],
    clearance: f64,
    (start, end): (f64, f64),
    pointed: bool,
    cross: &impl Fn(f64) -> f64,
) -> bool {
    let old: Vec<f64> = fractions.iter().map(|&f| cross(f)).collect();
    if old.windows(2).any(|w| w[1] - w[0] <= EPSILON) {
        return false;
    }
    let range = fractions
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &f| (lo.min(f), hi.max(f)));
    let length = (cross(end) - cross(start)).abs();
    if proposed.iter().enumerate().any(|(k, &f)| {
        let (lowest, highest) = usable(range, widths[k], clearance, (start, end), length);
        f < lowest - EPSILON || f > highest + EPSILON
    }) {
        return false;
    }
    let new: Vec<f64> = proposed.iter().map(|&f| cross(f)).collect();
    let given = old.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
    (1..new.len()).all(|k| {
        let wider = widths[k - 1].max(widths[k]) / 2.0;
        let tight = wider.max(clearance / 2.0);
        let need = if moved.contains(&(k - 1)) && moved.contains(&k) {
            tight
        } else if pointed {
            (given / 2.0).max((wider + clearance).min(given)).max(tight)
        } else {
            (wider + clearance).min(given).max(tight)
        };
        new[k] - new[k - 1] >= need - EPSILON
    })
}
