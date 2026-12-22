//! Track assignment for ordinary connectors between adjacent layers.
//!
//! A connector leaves its source port along the flow, runs along one track
//! across the channel and enters its target port along the flow. For two
//! connectors whose spans overlap, the one placed nearer the source layer
//! crosses the other exactly when the other's source port lies inside its
//! span, plus when its own target port lies inside the other's span (twice
//! where both hold). Each overlapping pair of hyper-segments is therefore
//! oriented by fewer crossings between their member connectors, cycles
//! among those with a preference are broken with the ranking feedback
//! heuristic, ties follow the order that gives, and levels follow from the
//! longest path. Connectors sharing a port form one hyper-segment on
//! one track, so a merged arrival or departure shares a common trunk only.
use crate::{diagnostics::LayoutError, geometry::*, meter, model::*, rank};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Connector<K> {
    pub key: K,
    pub start: Point,
    pub end: Point,
}

/// The least average spacing, in clearances, that the planner accepts between
/// a gap's tracks and the band's edges; a narrower band plans no track. Moved
/// tracks keep a clearance apart, or this spacing where a narrow range cannot
/// hold their levels otherwise.
pub(crate) const TRACK_SPACING: f64 = 0.5;

/// What an order weighs, in crossings, that disjoint ranges force where they
/// close a cycle, or, in the first orders, two verticals on one line at a
/// carrier or on lines closer than the routes' separation (`levels`): at
/// least this, and more than all crossing preferences together where those
/// add up to it.
const FORCED: usize = 1000;

/// Map physical points into (cross, along) coordinates of a flow direction.
pub(crate) fn to_frame(direction: Direction, p: Point) -> (f64, f64) {
    match direction {
        Direction::Down => (p.x, p.y),
        Direction::Up => (p.x, -p.y),
        Direction::Right => (p.y, p.x),
        Direction::Left => (p.y, -p.x),
    }
}
pub(crate) fn from_frame(direction: Direction, cross: f64, along: f64) -> Point {
    match direction {
        Direction::Down => Point::new(cross, along),
        Direction::Up => Point::new(cross, -along),
        Direction::Right => Point::new(along, cross),
        Direction::Left => Point::new(-along, cross),
    }
}

/// A connector in (cross, along) frame coordinates: its upper end's cross
/// and along coordinates, then its lower end's.
type Frame = (f64, f64, f64, f64);

struct Hyper {
    members: Vec<usize>,
    low: f64,
    high: f64,
    /// The members' upper and lower ends.
    ends: (Ends, Ends),
}
/// Ends of a hyper's members: their cross coordinate and, for an end inside
/// the band (a piece's end at a carrier), their along coordinate; an end
/// without one is a port on the band's edge.
type Ends = Vec<(f64, Option<f64>)>;

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= EPSILON
}

/// Whether the planner takes a connector: it spans the band from stub to
/// stub or has one end inside it (a piece at a carrier).
fn in_band(&(_, a0, _, a1): &Frame, band: (f64, f64)) -> bool {
    !(a0 > band.0 + EPSILON && a1 < band.1 - EPSILON || a0.max(band.0) >= a1.min(band.1) - EPSILON)
}

fn frame<K>(direction: Direction, connectors: &[Connector<K>]) -> Vec<Frame> {
    connectors
        .iter()
        .map(|c| {
            let (s, a0) = to_frame(direction, c.start);
            let (t, a1) = to_frame(direction, c.end);
            (s, a0, t, a1)
        })
        .collect()
}

/// Plan stub-to-stub paths. `band` is the free along-flow interval between the
/// two layers' stubs; `labels` are the (inflated) label envelopes in it:
/// tracks avoid their along intervals, and a track moves to the side of a
/// label that its connectors' verticals would otherwise run through.
/// Connectors that cannot be planned are left to the general router. When
/// some are, the channel is planned again with the loose orders, which
/// replace the plan if they plan more connectors, then with the exact ones
/// (`Orders`), which replace it if they plan more without crossing more.
/// A plan whose tie leans need one more level is planned again with it, and
/// that plan is kept if it plans as many connectors without crossing more.
pub(crate) fn plan<K: Copy + Ord>(
    direction: Direction,
    connectors: &[Connector<K>],
    band: (f64, f64),
    labels: &[Rect],
    clearance: f64,
) -> BTreeMap<K, Vec<Point>> {
    plan_preferring(direction, connectors, band, labels, clearance, &BTreeSet::new())
}

type TrackOrders = BTreeSet<(usize, usize)>;

/// Replan a band when a track passes to the wrong side of a fixed label
/// between its two arms. The track and the labeled connector start and
/// finish in the same cross-axis order. Passing to the other side at the
/// carrier means the pair must cross twice to regain that order. The
/// replan's exact orders win when they plan more pieces, crossing at most
/// one more per extra piece: a labeled arm left to a general search may run
/// along the stubs' line, through the stub of the track it must cross,
/// where the later reroute of a pair crossed twice cannot part them.
pub(crate) fn coordinate_labels<K: Copy + Ord>(
    direction: Direction,
    connectors: &[Connector<K>],
    band: (f64, f64),
    labels: &[Rect],
    clearance: f64,
    carriers: &[(usize, usize)],
    paths: &mut BTreeMap<K, Vec<Point>>,
) -> Result<(), LayoutError> {
    if carriers.is_empty() {
        return Ok(());
    }
    let trial = meter::optional(meter::Stage::Routing, || -> Result<_, meter::WorkLimit> {
        let comparisons = (carriers.len() as u64).saturating_mul(connectors.len() as u64);
        meter::charge(1 + comparisons / meter::PAIRS_PER_UNIT, meter::Stage::Routing)?;
        let orders = label_orders(direction, connectors, carriers, paths);
        if orders.is_empty() {
            return Ok(None);
        }
        meter::charge(meter::pair_units(connectors.len()), meter::Stage::Routing)?;
        let trial = plan_preferring(direction, connectors, band, labels, clearance, &orders);
        // Extra pieces replace general searches. With the same pieces,
        // compare their crossings in the two plans directly.
        Ok((paths.keys().all(|key| trial.contains_key(key)) && (trial.len() > paths.len() || crossings(&trial) < crossings(paths))).then_some(trial))
    })?;
    if let Some(trial) = trial.transpose()?.flatten() {
        *paths = trial;
    }
    Ok(())
}

/// Track orders that remove a detour across a label's fixed carrier.
fn label_orders<K: Ord>(
    direction: Direction,
    connectors: &[Connector<K>],
    carriers: &[(usize, usize)],
    paths: &BTreeMap<K, Vec<Point>>,
) -> TrackOrders {
    let frame = frame(direction, connectors);
    let track = |i: usize| {
        paths.get(&connectors[i].key)?.windows(2).find_map(|p| {
            let (x, a) = to_frame(direction, p[0]);
            let (y, _) = to_frame(direction, p[1]);
            (!same(x, y)).then_some(a)
        })
    };
    let mut orders = TrackOrders::new();
    for &(entry, exit) in carriers {
        let (start, upper, label, near) = frame[entry];
        let (far_label, far, end, lower) = frame[exit];
        if !same(label, far_label) || near >= far {
            continue;
        }
        // For an unplanned arm, the carrier end is the closest its
        // across-flow run could be. A track on the wrong side even then
        // cannot avoid the repeat by moving that arm alone.
        let entry_track = track(entry).unwrap_or(near);
        let exit_track = track(exit).unwrap_or(far);
        for (i, &(x, a, y, b)) in frame.iter().enumerate() {
            if a > upper + EPSILON || b < lower - EPSILON || label <= x.min(y) + EPSILON || label >= x.max(y) - EPSILON {
                continue;
            }
            let left = x < start - EPSILON && y < end - EPSILON;
            let right = x > start + EPSILON && y > end + EPSILON;
            if !left && !right {
                continue;
            }
            let Some(peer) = track(i) else { continue };
            if (x < label) == left {
                if peer < exit_track - EPSILON {
                    orders.extend([(entry, i), (exit, i)]);
                }
            } else if peer > entry_track + EPSILON {
                orders.extend([(i, entry), (i, exit)]);
            }
        }
    }
    orders
}

fn plan_preferring<K: Copy + Ord>(
    direction: Direction,
    connectors: &[Connector<K>],
    band: (f64, f64),
    labels: &[Rect],
    clearance: f64,
    track_orders: &TrackOrders,
) -> BTreeMap<K, Vec<Point>> {
    let wanted = frame(direction, connectors).iter().filter(|f| in_band(f, band)).count();
    let plan = |orders| plan_with(direction, connectors, band, labels, clearance, orders, track_orders, false);
    let mut best = plan(Orders::Weighed);
    if best.len() == wanted {
        return best;
    }
    // The loose orders differ in one weight only: the plan with more
    // connectors wins.
    let loose = plan(Orders::Loose);
    if loose.len() > best.len() {
        best = loose;
    }
    if best.len() == wanted {
        return best;
    }
    let exact = plan(Orders::Exact);
    // Under label orders (`coordinate_labels`) the pieces the other plan
    // leaves to the general router are mostly labeled arms whose peer track
    // lies on the wrong side, each crossing it there at least once,
    // uncounted here: the exact plan wins crossing at most one more per
    // extra piece.
    let extra = exact.len().saturating_sub(best.len());
    let labeled = !track_orders.is_empty() && extra > 0 && crossings(&exact) <= crossings(&best) + extra;
    if labeled || improves(&exact, &best) { exact } else { best }
}

/// How `levels` treats a piece's end at a carrier on another hyper's line
/// (the other's vertical would run along its own unless its track runs
/// first): `Weighed` counts that order's reverse as `FORCED` crossings,
/// `Loose` ignores it, `Exact` forces it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Orders {
    Weighed,
    Loose,
    Exact,
}

/// Whether a second plan replaces the first: it plans more connectors (not
/// hyper-segments) and its paths cross no more.
fn improves<K>(second: &BTreeMap<K, Vec<Point>>, first: &BTreeMap<K, Vec<Point>>) -> bool {
    second.len() > first.len() && crossings(second) <= crossings(first)
}

/// Proper crossings between the planned paths.
fn crossings<K>(paths: &BTreeMap<K, Vec<Point>>) -> usize {
    let all: Vec<_> = paths.values().collect();
    let mut total = 0;
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            for p in a.windows(2) {
                for q in b.windows(2) {
                    total += usize::from(crate::route::proper_crossing(p[0], p[1], q[0], q[1]));
                }
            }
        }
    }
    total
}

// The planner's inputs plus the deeper retry's flag; a struct would only
// rename them.
#[expect(clippy::too_many_arguments)]
fn plan_with<K: Copy + Ord>(
    direction: Direction,
    connectors: &[Connector<K>],
    band: (f64, f64),
    labels: &[Rect],
    clearance: f64,
    orders: Orders,
    track_orders: &TrackOrders,
    deeper: bool,
) -> BTreeMap<K, Vec<Point>> {
    let boxes = label_boxes(direction, labels, band);
    let blocked: Vec<(f64, f64)> = boxes.iter().map(|&(_, _, lo, hi)| (lo, hi)).collect();
    let blocked = &blocked[..];
    let mut result = BTreeMap::new();
    let frame = frame(direction, connectors);
    // A connector spans the band from stub to stub, or ends inside it (a
    // piece that reaches a label's carrier); its track then stays between
    // its own ends.
    let mut bending = Vec::new();
    for (i, f) in frame.iter().enumerate() {
        if !in_band(f, band) {
            continue;
        }
        if same(f.0, f.2) {
            result.insert(connectors[i].key, vec![connectors[i].start, connectors[i].end]);
        } else {
            bending.push(i);
        }
    }
    let hypers = group(&frame, band, &bending);
    // The range a hyper's track may take: between its own ends, above every
    // label an upper vertical would reach and below every label a lower
    // vertical would reach (a vertical runs between its end and the track,
    // so a label beyond that end is not in its way). A track at its default
    // position strictly inside that range (`allowed`) stays there; a moved
    // track snaps into `ranges`, which keep a clearance from the band's
    // edges (the layer's other stubs end there), from the labels and from a
    // piece's end at a carrier. Where that leaves nothing (a carrier off its
    // link's line, close to the next layer's stubs), the carrier's end bounds
    // the range without that clearance: the end already lies a clearance
    // beyond its label (`LabelReservation`), and other tracks keep clear of
    // the label band.
    let bounds = track_bounds(&hypers, &frame, &boxes, band);
    let allowed: Vec<(f64, f64)> = bounds
        .iter()
        .map(|&[kept, carrier]| (kept.0.max(carrier.0), kept.1.min(carrier.1)))
        .collect();
    let ranges: Vec<(f64, f64)> = bounds
        .iter()
        .map(|&[kept, carrier]| {
            let range = |margin: f64| ((kept.0 + clearance).max(carrier.0 + margin), (kept.1 - clearance).min(carrier.1 - margin));
            let roomy = range(clearance);
            if roomy.0 <= roomy.1 + EPSILON { roomy } else { range(0.0) }
        })
        .collect();
    let Some((levels, dropped, deep)) = levels_with(&hypers, &ranges, clearance, orders, track_orders, deeper) else {
        return result;
    };
    let count = levels.iter().copied().max().map_or(0, |m| m + 1) as usize;
    let free = free_intervals(band, blocked);
    let total: f64 = free.iter().map(|(a, b)| b - a).sum();
    let spacing = total / (count + 1) as f64;
    if count == 0 || spacing + EPSILON < clearance * TRACK_SPACING {
        return result;
    }
    // Levels spaced evenly, margins included; where that leaves them closer
    // than a clearance, the chain spreads up to a clearance apart, centred
    // (two overlapping verticals a third of a tight band apart read as one),
    // keeping the edge margins of the even spread's minimum against the stubs.
    let step = if spacing < clearance && count > 1 {
        clearance.min((total - 2.0 * clearance * TRACK_SPACING) / (count - 1) as f64)
    } else {
        spacing
    };
    let margin = (total - (count - 1) as f64 * step) / 2.0;
    let position = |level: usize| {
        let mut u = margin + level as f64 * step;
        for &(a, b) in &free {
            if u <= b - a {
                return a + u;
            }
            u -= b - a;
        }
        free.last().map_or(band.1, |f| f.1)
    };
    // Where each level's tracks run by default.
    let default: Vec<f64> = (0..count).map(position).collect();
    let overlaps = |a: &Hyper, b: &Hyper| a.low < b.high + clearance && b.low < a.high + clearance;
    // A track whose default position its verticals do not allow moves into
    // its allowed range (nearest free point). Then, in level order, a moved
    // track pushes the overlapping tracks of later levels forward and, in
    // reverse, pulls those of earlier levels back, keeping clearance; a track
    // that still violates its range, a label band or another track is left
    // to the general router.
    let mut tracks: Vec<Option<(f64, bool)>> = vec![None; hypers.len()];
    let snap = |x: f64, low: f64, high: f64| {
        free.iter()
            .map(|&(a, b)| (a.max(low), b.min(high)))
            .filter(|(a, b)| b >= a)
            .map(|(a, b)| x.clamp(a, b))
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
    };
    for index in 0..hypers.len() {
        if dropped[index] {
            continue;
        }
        let allowed = allowed[index];
        let track = default[levels[index] as usize];
        if track > allowed.0 + EPSILON && track < allowed.1 - EPSILON {
            tracks[index] = Some((track, false));
            continue;
        }
        if let Some(moved) = snap(track, ranges[index].0, ranges[index].1) {
            tracks[index] = Some((moved, true));
        }
    }
    let mut sequence: Vec<usize> = (0..hypers.len()).filter(|&i| tracks[i].is_some()).collect();
    sequence.sort_by_key(|&i| (levels[i], i));
    // Moved tracks keep `apart` from each other and from the overlapping
    // tracks of other levels (tracks at their defaults are already ordered).
    let settle = |apart: f64, mut tracks: Vec<Option<(f64, bool)>>| {
        let gap = |a: (f64, bool), b: (f64, bool)| if a.1 || b.1 { apart } else { 0.0 };
        for &index in &sequence {
            let mine = tracks[index].unwrap();
            let floor = sequence
                .iter()
                .filter(|&&j| levels[j] < levels[index] && overlaps(&hypers[index], &hypers[j]))
                .map(|&j| tracks[j].unwrap())
                .map(|t| t.0 + gap(t, mine))
                .fold(f64::NEG_INFINITY, f64::max);
            if mine.0 < floor - EPSILON
                && let Some(moved) = snap(floor, floor, f64::INFINITY)
            {
                tracks[index] = Some((moved, true));
            }
        }
        for &index in sequence.iter().rev() {
            let mine = tracks[index].unwrap();
            let ceiling = sequence
                .iter()
                .filter(|&&j| levels[j] > levels[index] && overlaps(&hypers[index], &hypers[j]))
                .map(|&j| tracks[j].unwrap())
                .map(|t| t.0 - gap(t, mine))
                .fold(if mine.1 { ranges[index].1 } else { f64::INFINITY }, f64::min);
            if mine.0 > ceiling + EPSILON
                && let Some(moved) = snap(ceiling, f64::NEG_INFINITY, ceiling)
            {
                tracks[index] = Some((moved, true));
            }
        }
        for &index in &sequence {
            let Some((track, true)) = tracks[index] else {
                continue;
            };
            let (low, high) = ranges[index];
            let free_here = free.iter().any(|&(a, b)| track >= a - EPSILON && track <= b + EPSILON);
            let collides = (0..hypers.len()).any(|other| {
                let Some((t, _)) = tracks[other] else {
                    return false;
                };
                let distance = match levels[index].cmp(&levels[other]) {
                    std::cmp::Ordering::Less => t - track,
                    std::cmp::Ordering::Greater => track - t,
                    std::cmp::Ordering::Equal => (t - track).abs(),
                };
                other != index && overlaps(&hypers[index], &hypers[other]) && distance < apart - EPSILON
            });
            if collides || !free_here || track < low - EPSILON || track > high + EPSILON {
                tracks[index] = None;
            }
        }
        tracks
    };
    // Verticals of different hypers must not run along one line: ports on
    // the band's edges are ordered above, but a piece's end inside the band
    // may share a line with another hyper's port (or the other carrier end).
    let finish = |mut tracks: Vec<Option<(f64, bool)>>| {
        let mut runs: Vec<(f64, f64, f64)> = vec![];
        for &index in &sequence {
            let Some((track, _)) = tracks[index] else {
                continue;
            };
            let mine: Vec<(f64, f64, f64)> = hypers[index]
                .members
                .iter()
                .flat_map(|&i| {
                    let (s, a0, t, a1) = frame[i];
                    [(s, a0.min(track), a0.max(track)), (t, a1.min(track), a1.max(track))]
                })
                .collect();
            let along = |a: &(f64, f64, f64), b: &(f64, f64, f64)| same(a.0, b.0) && a.1.max(b.1) < a.2.min(b.2) - EPSILON;
            if mine.iter().any(|a| runs.iter().any(|b| along(a, b))) {
                tracks[index] = None;
            } else {
                runs.extend(mine);
            }
        }
        let mut paths = result.clone();
        for (index, h) in hypers.iter().enumerate() {
            let Some((track, _)) = tracks[index] else {
                continue;
            };
            for &i in &h.members {
                let (s, _, t, _) = frame[i];
                let mut path = vec![
                    connectors[i].start,
                    from_frame(direction, s, track),
                    from_frame(direction, t, track),
                    connectors[i].end,
                ];
                simplify(&mut path);
                paths.insert(connectors[i].key, path);
            }
        }
        paths
    };
    // A narrow range may not hold its chain of levels a clearance apart;
    // there the tracks keep the planner's least spacing instead, if that
    // plans more connectors without crossing more.
    let roomy = settle(clearance, tracks.clone());
    let mut planned = finish(roomy.clone());
    if sequence.iter().any(|&i| roomy[i].is_none()) {
        let tight = finish(settle(clearance * TRACK_SPACING, tracks));
        if improves(&tight, &planned) {
            planned = tight;
        }
    }
    // A tie leaning off a grazed corner at the cost of a level: taken where
    // the band still plans as many connectors, crossing no more.
    if deep {
        let leant = plan_with(direction, connectors, band, labels, clearance, orders, track_orders, true);
        if leant.len() >= planned.len() && crossings(&leant) <= crossings(&planned) {
            return leant;
        }
    }
    planned
}

/// Label boxes in (cross, along) frame coordinates, those reaching into
/// `band` only.
fn label_boxes(direction: Direction, labels: &[Rect], band: (f64, f64)) -> Vec<(f64, f64, f64, f64)> {
    labels
        .iter()
        .map(|r| {
            let (a, b) = (
                to_frame(direction, Point::new(r.x, r.y)),
                to_frame(direction, Point::new(r.right(), r.bottom())),
            );
            (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1))
        })
        .filter(|&(_, _, lo, hi)| hi > band.0 && lo < band.1)
        .collect()
}

/// Each hyper's track bounds along the band: kept at a clearance from the
/// labels its verticals would reach, and at its pieces' carrier ends.
fn track_bounds(hypers: &[Hyper], frame: &[Frame], boxes: &[(f64, f64, f64, f64)], band: (f64, f64)) -> Vec<[(f64, f64); 2]> {
    let across = |x: f64, b: &(f64, f64, f64, f64)| x > b.0 + EPSILON && x < b.1 - EPSILON;
    hypers
        .iter()
        .map(|h| {
            // Bounds kept at a clearance, and bounds at a carrier's end.
            let (mut kept, mut carrier) = (band, (f64::NEG_INFINITY, f64::INFINITY));
            for &i in &h.members {
                let (s, a0, t, a1) = frame[i];
                if a0 > band.0 + EPSILON {
                    carrier.0 = carrier.0.max(a0);
                }
                if a1 < band.1 - EPSILON {
                    carrier.1 = carrier.1.min(a1);
                }
                // A label only lies in a vertical's way between the
                // piece's own ends.
                for b in boxes.iter().filter(|b| b.3 > a0 + EPSILON && b.2 < a1 - EPSILON) {
                    if across(s, b) {
                        kept.1 = kept.1.min(b.2);
                    }
                    if across(t, b) {
                        kept.0 = kept.0.max(b.3);
                    }
                }
            }
            [kept, carrier]
        })
        .collect()
}

/// Free along intervals, in order, with label bands removed.
fn free_intervals(band: (f64, f64), blocked: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut free = vec![band];
    for &(lo, hi) in blocked {
        free = free
            .into_iter()
            .flat_map(|(a, b)| {
                if hi <= a || lo >= b {
                    vec![(a, b)]
                } else {
                    [(a, lo.min(b)), (hi.max(a), b)].into_iter().filter(|(x, y)| y - x > EPSILON).collect()
                }
            })
            .collect();
    }
    free
}

/// The levels the planner orders connectors into, from their ports' cross
/// coordinates `(upper, lower)` across a band without labels (gap sizing).
/// Pairwise orders chain: it is at least the clique number of their spans,
/// and more where a staircase of overlapping connectors orders each after
/// the last.
pub(crate) fn demand(ports: &[(f64, f64)], clearance: f64) -> usize {
    let band = (0.0, 1.0);
    let frame: Vec<Frame> = ports.iter().map(|&(s, t)| (s, 0.0, t, 1.0)).collect();
    let bending: Vec<usize> = (0..frame.len()).filter(|&i| !same(frame[i].0, frame[i].2)).collect();
    let hypers = group(&frame, band, &bending);
    let ranges = vec![band; hypers.len()];
    levels(&hypers, &ranges, clearance, Orders::Loose, &TrackOrders::new())
        .map_or(0, |(levels, _)| levels.iter().copied().max().map_or(0, |m| m as usize + 1))
}

/// Hyper-segments: connectors sharing a target port (merged arrival) or a
/// source port (merged departure). A connector in both kinds is routed alone
/// by the general router, so trunks stay a common prefix or suffix.
fn group(frame: &[Frame], band: (f64, f64), bending: &[usize]) -> Vec<Hyper> {
    // Two connectors share a port when their ends coincide: on the band's
    // edge the cross coordinate decides; an end inside the band (a carrier)
    // is only shared by an end at the same point.
    let port = |i: usize, upper: bool| {
        let (s, a0, t, a1) = frame[i];
        if upper {
            (s, (a0 > band.0 + EPSILON).then_some(a0))
        } else {
            (t, (a1 < band.1 - EPSILON).then_some(a1))
        }
    };
    let same_port = |i: usize, j: usize, upper: bool| {
        let ((x, p), (y, q)) = (port(i, upper), port(j, upper));
        same(x, y)
            && match (p, q) {
                (None, None) => true,
                (Some(p), Some(q)) => same(p, q),
                _ => false,
            }
    };
    let shared = |i: usize, upper: bool| bending.iter().filter(|&&j| j != i && same_port(i, j, upper)).count();
    let bending: Vec<_> = bending
        .iter()
        .copied()
        .filter(|&i| shared(i, true) == 0 || shared(i, false) == 0)
        .collect();
    let mut hypers: Vec<Hyper> = Vec::new();
    let mut owner = BTreeMap::new();
    for &i in &bending {
        let (s, _, t, _) = frame[i];
        let joined = bending.iter().find_map(|&j| {
            (j != i && (same_port(i, j, true) || same_port(i, j, false)))
                .then(|| owner.get(&j).copied())
                .flatten()
        });
        let index = joined.unwrap_or_else(|| {
            hypers.push(Hyper {
                members: vec![],
                low: f64::INFINITY,
                high: f64::NEG_INFINITY,
                ends: (vec![], vec![]),
            });
            hypers.len() - 1
        });
        owner.insert(i, index);
        let h = &mut hypers[index];
        h.members.push(i);
        h.low = h.low.min(s.min(t));
        h.high = h.high.max(s.max(t));
        h.ends.0.push(port(i, true));
        h.ends.1.push(port(i, false));
    }
    hypers
}

/// Each hyper's level and whether it is dropped, or `None` when the hard
/// orders conflict. A lower port of one hyper at an upper port of another
/// forces their order (otherwise their verticals would overlap); both are
/// dropped when each forces the other. A piece's end at a carrier, against
/// an end of the other kind on its line beyond it, orders them as `orders`
/// says. Disjoint ranges force an order (`ranges`), in the exact orders
/// also between hypers apart, and so do ranges that hold a piece leaving a
/// carrier only after the other; other overlapping pairs are oriented by
/// fewer crossings. Cycles are broken among the orders with a
/// preference only; ties (pairs that cross equally often either way) then
/// follow the levels those give, so a cycle through ties never reverses a
/// preference (unless breaking the cycles together with the ties gives up
/// fewer crossings); a tie takes the order that leaves no end just short of
/// the other's corner instead, where that closes no cycle and adds no level.
fn levels(hypers: &[Hyper], ranges: &[(f64, f64)], clearance: f64, orders: Orders, track_orders: &TrackOrders) -> Option<(Vec<i64>, Vec<bool>)> {
    levels_with(hypers, ranges, clearance, orders, track_orders, false).map(|(levels, dropped, _)| (levels, dropped))
}
/// `levels`, and whether a leaning tie was left out only for the level it
/// adds; with `deeper` it is taken anyway.
fn levels_with(
    hypers: &[Hyper],
    ranges: &[(f64, f64)],
    clearance: f64,
    orders: Orders,
    track_orders: &TrackOrders,
    deeper: bool,
) -> Option<(Vec<i64>, Vec<bool>, bool)> {
    let exact = orders == Orders::Exact;
    // Whether `top`'s track must run before `bottom`'s: an upper end of
    // `top` and a lower end of `bottom` share a line, the lower end beyond
    // the upper one (ports on the band's edges always are; with `carriers`
    // also a piece's end at a carrier).
    let shares_line = |carriers: bool, top: &Hyper, bottom: &Hyper| {
        bottom.ends.1.iter().any(|&(x, below)| {
            top.ends.0.iter().any(|&(u, above)| {
                same(u, x)
                    && match (above, below) {
                        (None, None) => true,
                        _ if !carriers => false,
                        _ => below.unwrap_or(f64::INFINITY) > above.unwrap_or(f64::NEG_INFINITY) + EPSILON,
                    }
            })
        })
    };
    let over = |top: &Hyper, bottom: &Hyper| shares_line(exact, top, bottom);
    // Like `shares_line` with carriers, for lines closer than the routes'
    // separation (`route::SEPARATION`) but not one: in the other order the
    // two verticals would run a hair beside each other.
    let apart = clearance * crate::route::SEPARATION;
    let near_line = |top: &Hyper, bottom: &Hyper| {
        bottom.ends.1.iter().any(|&(x, below)| {
            top.ends.0.iter().any(|&(u, above)| {
                let gap = (u - x).abs();
                gap > EPSILON && gap < apart - EPSILON && below.unwrap_or(f64::INFINITY) > above.unwrap_or(f64::NEG_INFINITY) + EPSILON
            })
        })
    };
    // Strictly inside a member's span between its upper and lower end.
    let within = |x: f64, (u, l): (f64, f64)| x > u.min(l) + EPSILON && x < u.max(l) - EPSILON;
    let mut arcs = Vec::new();
    // Pairs that cross equally often either way (weight 1: no crossing saved).
    let mut ties = Vec::new();
    // Ties that one order leaves an end grazing the other's corner (ELK's
    // conflicts), oriented (top, bottom) by the order that does so less.
    let mut leaning = BTreeSet::new();
    // Orders that disjoint ranges force (one track must lie before the
    // other's label layer); kept hard unless they close a cycle.
    let mut ranged = Vec::new();
    let mut dropped = vec![false; hypers.len()];
    // The preferences' weights summed (ties included), and the preferences
    // that also weigh a forced order.
    let mut crossing_weights = 0;
    let mut forced_arcs = Vec::new();
    // Whether `second`, a piece leaving a carrier with room for its track
    // (more than a clearance), can only run after `first`: their ranges
    // hold that order a least spacing apart and not the other. The
    // crossings below count a carrier end as a port on the band's edge and
    // can prefer the other order, which no track takes: one of the pair
    // would be left to the general router (captured labels in two rows).
    let tight = clearance * TRACK_SPACING;
    let follows = |first: usize, second: usize| {
        let (r, s) = (ranges[first], ranges[second]);
        hypers[second].ends.0.iter().any(|e| e.1.is_some()) && s.1 - s.0 > clearance && r.0 <= s.1 - tight + EPSILON && s.0 > r.1 - tight + EPSILON
    };
    for a in 0..hypers.len() {
        for b in a + 1..hypers.len() {
            let (ha, hb) = (&hypers[a], &hypers[b]);
            let hard = |source: usize, target: usize, span: i64| rank::Arc {
                edge: None,
                source,
                target,
                span,
                weight: 0,
                reversed: false,
            };
            if ha.low >= hb.high + clearance || hb.low >= ha.high + clearance {
                // Apart, their tracks may share a level; in the exact orders
                // disjoint ranges still order them, since tracks between
                // them that overlap both chain them.
                if exact && ranges[a].0 > ranges[b].1 + EPSILON {
                    ranged.push(hard(b, a, 0));
                } else if exact && ranges[b].0 > ranges[a].1 + EPSILON {
                    ranged.push(hard(a, b, 0));
                }
                continue;
            }
            let (a_over_b, b_over_a) = (over(ha, hb), over(hb, ha));
            match (a_over_b, b_over_a) {
                (true, true) => {
                    dropped[a] = true;
                    dropped[b] = true;
                }
                (true, false) => arcs.push(hard(a, b, 1)),
                (false, true) => arcs.push(hard(b, a, 1)),
                (false, false) if ranges[a].0 > ranges[b].1 + EPSILON => {
                    ranged.push(hard(b, a, 1));
                }
                (false, false) if ranges[b].0 > ranges[a].1 + EPSILON => {
                    ranged.push(hard(a, b, 1));
                }
                (false, false) if follows(b, a) => ranged.push(hard(b, a, 1)),
                (false, false) if follows(a, b) => ranged.push(hard(a, b, 1)),
                (false, false) => {
                    // The member routes' crossings with `top`'s track
                    // first: a member of `bottom` crosses a member of `top`
                    // where its upper end lies inside the other's span, and
                    // again where the other's lower end lies inside its own.
                    // An end at a label carrier inside the band counts as one
                    // on the band's edge (it overcounts where the carrier lies
                    // beyond the other track): no track has its place yet.
                    let cost = |top: &Hyper, bottom: &Hyper| {
                        let mut n = 0;
                        for (tu, tl) in top.ends.0.iter().zip(&top.ends.1) {
                            for (bu, bl) in bottom.ends.0.iter().zip(&bottom.ends.1) {
                                n += usize::from(within(bu.0, (tu.0, tl.0))) + usize::from(within(tl.0, (bu.0, bl.0)));
                            }
                        }
                        // Reversing the joined order costs two crossings with
                        // the same labeled connector.
                        if !track_orders.is_empty() {
                            for &first in &bottom.members {
                                n += 2 * top.members.iter().filter(|&&second| track_orders.contains(&(first, second))).count();
                            }
                        }
                        n
                    };
                    // Verticals on one line at a carrier: the first orders
                    // leave them soft, but a plan that runs them along each
                    // other loses the hyper to the general router. Verticals
                    // on lines closer than the separation weigh alike: the
                    // other order runs them a hair beside each other.
                    let beside =
                        |top: &Hyper, bottom: &Hyper| orders == Orders::Weighed && (shares_line(true, bottom, top) || near_line(bottom, top));
                    let (ab, ba) = (cost(ha, hb), cost(hb, ha));
                    let weight = ab.abs_diff(ba);
                    crossing_weights += weight + 1;
                    // The order that runs verticals beside each other loses
                    // to the other whatever the crossings (the forced weight
                    // outweighs them all); the arc weighs the crossings it
                    // saves, the forced weight added below.
                    let (source, target, weight, forced) = match (beside(ha, hb), beside(hb, ha)) {
                        (true, false) => (b, a, ab as i64 - ba as i64, true),
                        (false, true) => (a, b, ba as i64 - ab as i64, true),
                        _ if ab <= ba => (a, b, weight as i64, false),
                        _ => (b, a, weight as i64, false),
                    };
                    let tie = weight == 0 && !forced;
                    if tie {
                        // An end just outside the other's span, nearer than
                        // a clearance: its stub would pass the other's corner.
                        let near = |x: f64, (u, l): (f64, f64)| {
                            let gap = (u.min(l) - x).max(x - u.max(l));
                            gap > EPSILON && gap < clearance - EPSILON
                        };
                        let grazes = |top: &Hyper, bottom: &Hyper| {
                            let mut n = 0;
                            for (tu, tl) in top.ends.0.iter().zip(&top.ends.1) {
                                for (bu, bl) in bottom.ends.0.iter().zip(&bottom.ends.1) {
                                    n += usize::from(near(bu.0, (tu.0, tl.0))) + usize::from(near(tl.0, (bu.0, bl.0)));
                                }
                            }
                            n
                        };
                        match grazes(ha, hb).cmp(&grazes(hb, ha)) {
                            std::cmp::Ordering::Less => leaning.insert((a, b)),
                            std::cmp::Ordering::Greater => leaning.insert((b, a)),
                            std::cmp::Ordering::Equal => false,
                        };
                    }
                    if forced {
                        forced_arcs.push(arcs.len());
                    }
                    (if tie { &mut ties } else { &mut arcs }).push(rank::Arc {
                        edge: Some(EdgeId(0)),
                        source,
                        target,
                        span: 1,
                        weight: weight + 1,
                        reversed: false,
                    });
                }
            }
        }
    }
    // A forced order outweighs all crossings together, so no number of
    // preferences reverses one: at least `FORCED`, more where the crossing
    // weights add up to that (jdi #549).
    let forced_weight = FORCED.max(crossing_weights + 1) as i64;
    for &k in &forced_arcs {
        arcs[k].weight += forced_weight;
    }
    let mut hard: Vec<_> = arcs.iter().filter(|a| a.edge.is_none()).cloned().collect();
    if rank::longest_path(hypers.len(), &hard).is_err() {
        return None;
    }
    hard.extend(ranged.iter().cloned());
    let soft = rank::longest_path(hypers.len(), &hard).is_err();
    arcs.extend(ranged.into_iter().map(|mut arc| {
        if soft {
            arc.edge = Some(EdgeId(0));
            arc.weight = forced_weight;
        }
        arc
    }));
    // Where the preferences themselves form cycles, breaking them together
    // with the ties can cost less; the orientation that gives up fewer
    // crossings wins (a reversed arc gives up its weight less one).
    // Acyclic preferences give up nothing, which breaking the cycles together
    // with the ties cannot undercut, so neither selection needs to run (the
    // selections and levels do not depend on the arcs' order).
    let together = if rank::longest_path(hypers.len(), &arcs).is_err() {
        let order: Vec<usize> = (0..hypers.len()).collect();
        let mut together = [&arcs[..], &ties[..]].concat();
        rank::acyclic(hypers.len(), &mut together, &order);
        rank::acyclic(hypers.len(), &mut arcs, &order);
        Some(together)
    } else {
        None
    };
    // Every preferred order a level apart, so that none (not even one of
    // span 0) runs against the ties' order.
    let lifted: Vec<_> = (arcs.iter())
        .map(|a| rank::Arc {
            span: a.span.max(1),
            ..a.clone()
        })
        .collect();
    let preferred = rank::longest_path(hypers.len(), &lifted).ok()?;
    // Ties lean away from a grazed corner, against the preferred levels
    // too, where that closes no cycle and needs no more levels.
    let oriented = |lean: bool| -> Vec<rank::Arc> {
        let mut all = arcs.clone();
        all.extend(ties.iter().cloned().map(|mut tie| {
            let (s, t) = (tie.source, tie.target);
            let swap = if lean && leaning.contains(&(t, s)) {
                true
            } else if lean && leaning.contains(&(s, t)) {
                false
            } else {
                (preferred[s], s) > (preferred[t], t)
            };
            if swap {
                std::mem::swap(&mut tie.source, &mut tie.target);
            }
            tie
        }));
        all
    };
    let depth = |arcs: &[rank::Arc]| rank::longest_path(hypers.len(), arcs).ok().map(|l| l.into_iter().max());
    let mut arcs = oriented(false);
    let mut deep = false;
    if !leaning.is_empty() {
        let leant = oriented(true);
        if let (Some(lean), Some(plain)) = (depth(&leant), depth(&arcs)) {
            // One level more at most, and only on the deeper retry.
            let more = plain.map(|p| p + 1);
            deep = !deeper && lean == more;
            if lean <= plain || (deeper && lean == more) {
                arcs = leant;
            }
        }
    }
    let lost = |arcs: &[rank::Arc]| -> i64 { (arcs.iter().filter(|a| a.reversed)).map(|a| a.weight - 1).sum() };
    if let Some(together) = together
        && lost(&together) < lost(&arcs)
    {
        arcs = together;
    }
    let levels = rank::longest_path(hypers.len(), &arcs).ok()?;
    Some((levels, dropped, deep))
}

#[cfg(test)]
mod tests;
