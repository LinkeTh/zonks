//! One-dimensional compaction of the selected, routed drawing across the
//! flow. In a vertical flow each vertical route segment, measured box and
//! group side may translate horizontally; parts whose vertical spans meet
//! keep their left-to-right order, which preserves the embedding of the
//! horizontal segments between them. No group gets wider. A title floats in
//! its group's header band: it never holds the group's sides apart and
//! stands centred where it fits, otherwise as near the centre as it fits. A
//! horizontal flow is compacted transposed. The stair pass
//! (`routing::stairs`) runs again on the result: moved runs can free stairs.
use super::{measure, validate};
use crate::{diagnostics::*, geometry::*, model::*, select::Candidate};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

/// Largest constraint graph in arcs: the ties (both directions) and the
/// separations between neighbours.
const MAX_ARCS: usize = 400_000;
const SKIPPED: &str = "compaction-skipped";

#[derive(Clone, Copy)]
enum Part {
    Node(usize),
    GroupLeft(usize),
    GroupRight(usize),
    /// A floating title's header band: its columns, from its group's top
    /// border down to a clearance below it.
    Title(usize),
    /// A horizontal flow's title band, along the whole group.
    Band(usize),
    Label(usize),
    Terminal(usize),
    Marker(usize, EdgeEnd),
    /// Edge `.0`'s points `.1...2`, one vertical run.
    Segment(usize, usize, usize),
    Portal(usize),
}

#[derive(Clone, Copy)]
struct Feature {
    part: Part,
    bounds: Rect,
    /// Half the gap it keeps to its neighbours.
    margin: f64,
}

/// The features of a scene and the ties between them.
#[derive(Default)]
struct Features {
    parts: Vec<Feature>,
    /// Each group's (left side, right side) features.
    sides: Vec<(usize, usize)>,
    /// A floating title's (left side, right side, title) features.
    titles: Vec<(usize, usize, usize)>,
    /// Features that translate together.
    rigid: Vec<(usize, usize)>,
    /// A group member's and its group's left side: the side shifts no
    /// further than the member, so the box keeps hugging its content.
    hugs: Vec<(usize, usize)>,
}
impl Features {
    fn add(&mut self, part: Part, bounds: Rect, margin: f64) -> usize {
        self.parts.push(Feature { part, bounds, margin });
        self.parts.len() - 1
    }
}

/// A min-heap entry by available shift, then feature index.
#[derive(Clone, Copy)]
struct Entry(usize, f64);
impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Entry {
    fn cmp(&self, other: &Self) -> Ordering {
        other.1.total_cmp(&self.1).then_with(|| other.0.cmp(&self.0))
    }
}

enum Outcome {
    /// Nothing narrows (or nothing to do).
    Unchanged,
    /// The pass gave up; the scene stays as it was.
    Skipped(Diagnostic),
    /// The compacted scene and its metrics.
    Compacted(LayoutScene, Box<QualityMetrics>),
}

/// Compact `best`'s scene (its stairs slid again) when it narrows without a
/// wider group, stays valid and gets no more crossings, bends or route
/// length. A pass that gives up, also on the work budget
/// (`meter::optional`), keeps the scene and records why
/// (`compaction-skipped`).
pub(super) fn compact(graph: &MeasuredGraph, options: &LayoutOptions, best: &mut Candidate, reserve: u64) -> Result<(), LayoutError> {
    if options.lanes {
        return Ok(());
    }
    let result = crate::meter::optional(crate::meter::Stage::Improvement, reserve, || compacted(graph, options, &best.scene))?;
    let Some(result) = result else {
        best.diagnostics
            .push(Diagnostic::new(SKIPPED, "The compaction gave up: it ran out of work budget"));
        return Ok(());
    };
    let (trial, metrics) = match result? {
        Outcome::Unchanged => return Ok(()),
        Outcome::Skipped(d) => {
            best.diagnostics.push(d);
            return Ok(());
        }
        Outcome::Compacted(trial, metrics) => (trial, *metrics),
    };
    let m = &mut best.metrics;
    if metrics.crossings <= m.crossings && metrics.bends <= m.bends && metrics.route_length <= m.route_length + EPSILON {
        m.crossings = metrics.crossings;
        m.bends = metrics.bends;
        m.route_length = metrics.route_length;
        m.area = metrics.area;
        best.scene = trial;
    }
    Ok(())
}

fn compacted(graph: &MeasuredGraph, options: &LayoutOptions, scene: &LayoutScene) -> Result<Outcome, LayoutError> {
    let clearance = options.edge_clearance;
    // Across the flow is physical x in the frame.
    let transposed = options.direction.horizontal();
    let framed;
    let scene = if transposed {
        framed = transpose(scene);
        &framed
    } else {
        scene
    };
    let features = features(graph, options, scene, transposed);
    let Some(shift) = shifts(&features, clearance)? else {
        return Ok(Outcome::Skipped(Diagnostic::new(SKIPPED, "The compaction gave up: too many constraints")));
    };
    let trial = apply(scene, &features, &shift, clearance);
    // Compared like for like: the trial's bounds are refitted the same way.
    let width = crate::components::content_bounds(scene).inflate(clearance).width;
    let widths = || trial.groups.iter().zip(&scene.groups);
    let narrower = trial.bounds.width <= width + EPSILON
        && widths().all(|(new, old)| new.bounds.width <= old.bounds.width + EPSILON)
        && (trial.bounds.width + clearance <= width || widths().any(|(new, old)| new.bounds.width + clearance <= old.bounds.width));
    if !narrower {
        return Ok(Outcome::Unchanged);
    }
    let mut trial = if transposed { transpose(&trial) } else { trial };
    // Moved runs can free stairs the pass after routing could not slide.
    crate::routing::stairs::flatten(graph, clearance, &mut trial);
    match validate::built(graph, options, &trial) {
        Ok(()) => {
            let mut metrics = QualityMetrics::default();
            measure(&trial, &mut metrics)?;
            Ok(Outcome::Compacted(trial, Box::new(metrics)))
        }
        Err(error @ LayoutError::WorkLimit(_)) => Err(error),
        Err(error) => {
            debug_assert!(
                !matches!(error, LayoutError::Internal(_)),
                "compaction broke an engine invariant: {error}"
            );
            Ok(Outcome::Skipped(Diagnostic::new(
                SKIPPED,
                format!("The compacted scene is invalid: {error}"),
            )))
        }
    }
}

/// `scene` with x and y swapped (an involution; portal sides are kept).
fn transpose(scene: &LayoutScene) -> LayoutScene {
    let rect = |r: &mut Rect| *r = Rect::new(r.y, r.x, r.height, r.width);
    let mut t = scene.clone();
    rect(&mut t.bounds);
    for n in &mut t.nodes {
        rect(&mut n.bounds);
        rect(&mut n.outline);
    }
    for g in &mut t.groups {
        rect(&mut g.bounds);
        if let Some(title) = &mut g.title {
            rect(title);
        }
    }
    for e in &mut t.edges {
        for p in &mut e.points {
            *p = Point::new(p.y, p.x);
        }
        for marker in [&mut e.source_marker, &mut e.target_marker].into_iter().flatten() {
            rect(marker);
        }
    }
    for l in &mut t.labels {
        rect(&mut l.bounds);
    }
    for l in &mut t.terminal_labels {
        rect(&mut l.bounds);
    }
    for p in &mut t.portals {
        p.position = Point::new(p.position.y, p.position.x);
    }
    t
}

/// The features of `scene` in the compaction's frame (`transposed`: a
/// horizontal flow's scene with x and y swapped).
fn features(graph: &MeasuredGraph, options: &LayoutOptions, scene: &LayoutScene, transposed: bool) -> Features {
    let clearance = options.edge_clearance;
    let mut f = Features::default();
    let nodes: Vec<_> = (scene.nodes.iter().enumerate())
        .map(|(i, n)| f.add(Part::Node(i), n.bounds, options.node_spacing / 2.0))
        .collect();
    for (i, l) in scene.labels.iter().enumerate() {
        f.add(Part::Label(i), l.bounds, clearance);
    }
    let terminals: Vec<_> = (scene.terminal_labels.iter().enumerate())
        .map(|(i, l)| f.add(Part::Terminal(i), l.bounds, clearance))
        .collect();
    let mut lefts = BTreeMap::new();
    for (i, g) in scene.groups.iter().enumerate() {
        let b = g.bounds;
        let padding = graph.group(g.id).padding;
        let (before, after) = if transposed {
            (padding.top, padding.bottom)
        } else {
            (padding.left, padding.right)
        };
        let left = f.add(Part::GroupLeft(i), Rect::new(b.x, b.y, before, b.height), clearance);
        let right = f.add(Part::GroupRight(i), Rect::new(b.right() - after, b.y, after, b.height), clearance);
        f.sides.push((left, right));
        lefts.insert(g.id, left);
        if let Some(title) = g.title {
            if transposed {
                // A title sits below its group's top padding, in a band
                // the layout reserves along the whole flow: the band keeps
                // its place against that side (and the title stays centred
                // along it), and the content stays beyond it.
                let band = Rect::new(title.x, b.y, title.width, b.height);
                let t = f.add(Part::Band(i), band, clearance);
                f.rigid.push((left, t));
            } else {
                let band = Rect::new(title.x, b.y, title.width, title.bottom() + clearance - b.y);
                let t = f.add(Part::Title(i), band, clearance);
                f.titles.push((left, right, t));
            }
        }
    }
    let sem = &graph.semantic;
    let node_parents: BTreeMap<_, _> = sem.nodes.iter().map(|n| (n.id, n.parent)).collect();
    let group_parents: BTreeMap<_, _> = sem.groups.iter().map(|g| (g.id, g.parent)).collect();
    let members = (scene.nodes.iter().zip(&nodes))
        .map(|(n, &k)| (node_parents.get(&n.id).copied().flatten(), k))
        .chain(scene.groups.iter().map(|g| (group_parents.get(&g.id).copied().flatten(), lefts[&g.id])));
    for (parent, member) in members {
        if let Some(&left) = parent.and_then(|p| lefts.get(&p)) {
            f.hugs.push((member, left));
        }
    }
    let line = 0.75 * clearance;
    // Each edge's first and last vertical run.
    let mut ends = BTreeMap::new();
    for (i, e) in scene.edges.iter().enumerate() {
        for (end, marker) in [(EdgeEnd::Source, e.source_marker), (EdgeEnd::Target, e.target_marker)] {
            if let Some(r) = marker {
                f.add(Part::Marker(i, end), r, line);
            }
        }
        let mut k = 0;
        while k < e.points.len() {
            let a = e.points[k];
            let mut end = k + 1;
            let (mut top, mut bottom) = (a.y, a.y);
            while end < e.points.len() && (a.x - e.points[end].x).abs() <= EPSILON {
                top = top.min(e.points[end].y);
                bottom = bottom.max(e.points[end].y);
                end += 1;
            }
            let run = f.add(Part::Segment(i, k, end), Rect::new(a.x, top, 0.0, bottom - top), line);
            let (first, last) = ends.entry(e.id).or_insert((run, run));
            *first = (*first).min(run);
            *last = run;
            k = end;
        }
    }
    // A terminal label stays beside its end's route, which the validator
    // does not check.
    for (label, &t) in scene.terminal_labels.iter().zip(&terminals) {
        if let Some(&(first, last)) = ends.get(&label.edge) {
            let run = match label.end {
                EdgeEnd::Source => first,
                EdgeEnd::Target => last,
            };
            f.rigid.push((t, run));
        }
    }
    // Visible portals keep the two clearances their side's docks keep
    // apart (`attach`), wherever their lines come closer; an invisible
    // one, drawn nowhere, only keeps its order.
    let visible: BTreeSet<EdgeId> = (sem.edges.iter()).filter(|e| e.visible).map(|e| e.id).collect();
    for (i, p) in scene.portals.iter().enumerate() {
        let margin = if visible.contains(&p.edge) { clearance } else { 0.0 };
        f.add(Part::Portal(i), Rect::new(p.position.x, p.position.y, 0.0, 0.0), margin);
    }
    f
}

/// Each feature's largest leftward shift that keeps every pair whose
/// vertical spans meet (`reach`) in order and apart and no group wider,
/// with each floating title as near its group's centre as those constraints
/// allow; `None` when the pass gives up.
fn shifts(f: &Features, clearance: f64) -> Result<Option<Vec<f64>>, LayoutError> {
    match constraints(f, clearance)? {
        Some(arcs) => settle(f, &arcs).map(Some),
        None => Ok(None),
    }
}

/// The shifts under `arcs`. Titles free, they give every group side its
/// largest shift. A second solve holds each title at its group's centre, so
/// that the parts beside it keep the title's place free; where that costs a
/// group side shift, the titles of the groups that lose it go free again,
/// and when another solve still costs one (or no titled group lost it), all
/// go free. The titles then move as near their centres as they fit.
fn settle(f: &Features, arcs: &Arcs) -> Result<Vec<f64>, LayoutError> {
    let free = solve(f, arcs, &[])?;
    let mut held: Vec<_> = (f.titles.iter()).map(|&(l, r, t)| (t, centred(f, &free, l, r, t))).collect();
    let mut shift = free.clone();
    for _ in 0..2 {
        if held.is_empty() {
            break;
        }
        let trial = solve(f, arcs, &held)?;
        let costly = |l: usize, r: usize| trial[l] + EPSILON < free[l] || trial[r] + EPSILON < free[r];
        if !f.sides.iter().any(|&(l, r)| costly(l, r)) {
            shift = trial;
            break;
        }
        let released: Vec<_> = (f.titles.iter()).filter(|&&(l, r, _)| costly(l, r)).map(|&(_, _, t)| t).collect();
        if released.is_empty() {
            break;
        }
        held.retain(|(t, _)| !released.contains(t));
    }
    centre_titles(f, arcs, &mut shift);
    Ok(shift)
}

/// The shift that centres title `t` between its group's sides `l` and `r`
/// under `shift`.
fn centred(f: &Features, shift: &[f64], l: usize, r: usize, t: usize) -> f64 {
    let (left, right) = (f.parts[l].bounds, f.parts[r].bounds);
    let centre = (left.x - shift[l] + right.right() - shift[r]) / 2.0;
    f.parts[t].bounds.center().x - centre
}

/// Where a part's span starts: it meets the parts started before it that
/// reach this far (`reach`). It never starts beyond its own reach.
fn start(p: &Feature, clearance: f64) -> f64 {
    match p.part {
        Part::Title(_) => (p.bounds.y + 2.0 * clearance).min(reach(p, clearance)),
        _ => p.bounds.y,
    }
}

/// How far down a part meets the parts that start after it: two clearances
/// below it, which keeps the horizontal segments between parts in their
/// embedding. A floating title meets only what overlaps its band, so neither
/// a route ending above its group nor the content below ties it.
fn reach(p: &Feature, clearance: f64) -> f64 {
    match p.part {
        Part::Title(_) => p.bounds.bottom() - EPSILON,
        _ => p.bounds.bottom() + 2.0 * clearance,
    }
}

/// `arcs[j]` holds `(i, gap)` for `shift[i] <= shift[j] + gap`.
type Arcs = Vec<Vec<(usize, f64)>>;

/// The ties and the separations that keep every pair of parts whose
/// vertical spans meet (`reach`) in order and apart; `None` above
/// [`MAX_ARCS`].
///
/// A sweep down the frame keeps the parts whose spans meet the next one's
/// start. A part's padded extent reaches its margin (at least `EPSILON`)
/// beyond its bounds on either side. Parts whose padded extents meet get
/// their direct constraint: a tie, or a separation that holds parts already
/// closer than their margins where they are. Of the parts clear of each
/// other, only nearest neighbours get one: a part with a third part's
/// padded extent wholly between it and the next one is kept apart from it
/// through that third part, whose two separations sum to less than the
/// direct one by the third part's width and margins. Only a third part
/// with at least `EPSILON` of them hides another, so rounding never lets
/// the sum exceed the direct separation.
fn constraints(f: &Features, clearance: f64) -> Result<Option<Arcs>, LayoutError> {
    let parts = &f.parts;
    let n = parts.len();
    let mut arcs: Arcs = vec![Vec::new(); n];
    // A group's new width is its old width plus its left side's shift minus
    // its right side's: whitespace removed elsewhere must not widen it.
    for &(left, right) in &f.sides {
        arcs[right].push((left, 0.0));
    }
    for &(a, b) in &f.rigid {
        arcs[a].push((b, 0.0));
        arcs[b].push((a, 0.0));
    }
    for &(member, left) in &f.hugs {
        arcs[member].push((left, 0.0));
    }
    let pad = |p: &Feature| p.margin.max(EPSILON);
    let lo: Vec<_> = parts.iter().map(|p| p.bounds.x - pad(p)).collect();
    let hi: Vec<_> = parts.iter().map(|p| p.bounds.right() + pad(p)).collect();
    let hides = |p: &Feature| p.bounds.width + 2.0 * p.margin >= EPSILON;
    // The active parts by padded right end (holding their padded left
    // ends), and by padded left end (holding their padded right ends).
    let mut by_hi = Board::new(&hi);
    let mut by_lo = Board::new(&lo);
    let mut order: Vec<_> = (0..n).collect();
    let start = |j: usize| start(&parts[j], clearance);
    order.sort_by(|&a, &b| start(a).total_cmp(&start(b)));
    let reach = |j: usize| reach(&parts[j], clearance);
    let mut closing: Vec<_> = (0..n).collect();
    closing.sort_by(|&a, &b| reach(a).total_cmp(&reach(b)));
    let mut closed = 0;
    let mut count = f.sides.len() + 2 * f.rigid.len() + f.hugs.len();
    let mut capped = false;
    let mut found = Vec::new();
    for i in order {
        let a = parts[i];
        // A part reaching short of this start started before it.
        while closed < n && reach(closing[closed]) < start(i) {
            by_hi.clear(closing[closed]);
            by_lo.clear(closing[closed]);
            closed += 1;
        }
        found.clear();
        // To the left: the parts ending beyond every padded left end of the
        // hiding parts that end before this one starts.
        let shadow = by_hi.highest_shade(0, by_hi.at_most(lo[i]));
        let meet = by_hi.below(lo[i]);
        by_hi.report(by_hi.at_most(shadow), meet, f64::INFINITY, &mut found);
        // Meeting padded extents.
        by_hi.report(meet, n, hi[i], &mut found);
        // To the right: the parts starting short of every padded right end
        // of the hiding parts that start after this one ends.
        let shadow = by_lo.lowest_shade(by_lo.below(hi[i]), n);
        let start = by_lo.at_most(hi[i]);
        by_lo.report(start, by_lo.below(shadow), f64::INFINITY, &mut found);
        for &j in &found {
            let b = parts[j];
            let margin = a.margin + b.margin;
            if a.bounds.x > b.bounds.right() + EPSILON {
                arcs[j].push((i, (a.bounds.x - b.bounds.right() - margin).max(0.0)));
                count += 1;
            } else if b.bounds.x > a.bounds.right() + EPSILON {
                arcs[i].push((j, (b.bounds.x - a.bounds.right() - margin).max(0.0)));
                count += 1;
            } else {
                // Overlapping parts translate together (a dock and its node).
                arcs[i].push((j, 0.0));
                arcs[j].push((i, 0.0));
                count += 2;
            }
        }
        if count > MAX_ARCS {
            capped = true;
            break;
        }
        by_hi.set(i, lo[i], hides(&a));
        by_lo.set(i, hi[i], hides(&a));
    }
    count += steps(f, clearance, &mut arcs);
    // The searches are charged even when the pass gives up on them.
    crate::meter::charge((count + n) as u64 / crate::meter::CHECKS_PER_UNIT, crate::meter::Stage::Improvement)?;
    Ok((!capped).then_some(arcs))
}

/// Whether parts `k` and `k + 1` are the two runs of a Z step: consecutive
/// vertical runs of a route that continue in the same direction.
fn step(f: &Features, k: usize) -> bool {
    let (a, b) = (f.parts[k], f.parts[k + 1]);
    let (Part::Segment(e, _, end), Part::Segment(edge, start, _)) = (a.part, b.part) else {
        return false;
    };
    let (a, b) = (a.bounds, b.bounds);
    let z = (a.bottom() - b.y).abs() <= EPSILON || (a.y - b.bottom()).abs() <= EPSILON;
    e == edge && end == start && z && a.height > EPSILON && b.height > EPSILON
}

/// Keeps the two runs of each Z step at least two clearances apart, or as
/// far apart as they are when closer: a shorter step reads as a jog (the
/// balance may still align them, also a step of exactly two clearances). Returns the number of arcs added.
fn steps(f: &Features, clearance: f64, arcs: &mut Arcs) -> usize {
    let mut count = 0;
    for k in (0..f.parts.len().saturating_sub(1)).filter(|&k| step(f, k)) {
        let (a, b) = (f.parts[k].bounds.x, f.parts[k + 1].bounds.x);
        let (left, right) = if a < b { (k, k + 1) } else { (k + 1, k) };
        arcs[left].push((right, ((a - b).abs() - 2.0 * clearance).max(0.0)));
        count += 1;
    }
    count
}

/// Values held at positions ordered by a key (a segment tree): each active
/// part holds a value at its key's position, and a hiding part also holds
/// it as its shade.
struct Board {
    /// The keys in order.
    keys: Vec<f64>,
    /// Each part's position.
    position: Vec<usize>,
    /// The part at each position.
    part: Vec<usize>,
    /// Leaves from `size`; inner nodes hold the smallest value and the
    /// smallest and largest shade below them (infinite when none).
    value: Vec<f64>,
    low: Vec<f64>,
    high: Vec<f64>,
    size: usize,
    /// The nodes `report` has still to visit.
    stack: Vec<(usize, usize, usize)>,
}

impl Board {
    fn new(keys: &[f64]) -> Self {
        let mut part: Vec<_> = (0..keys.len()).collect();
        part.sort_by(|&a, &b| keys[a].total_cmp(&keys[b]));
        let mut position = vec![0; keys.len()];
        for (k, &p) in part.iter().enumerate() {
            position[p] = k;
        }
        let size = keys.len().next_power_of_two();
        Board {
            keys: part.iter().map(|&p| keys[p]).collect(),
            position,
            part,
            value: vec![f64::INFINITY; 2 * size],
            low: vec![f64::INFINITY; 2 * size],
            high: vec![f64::NEG_INFINITY; 2 * size],
            size,
            stack: Vec::new(),
        }
    }

    /// The number of keys below `key`.
    fn below(&self, key: f64) -> usize {
        self.keys.partition_point(|&k| k < key)
    }

    /// The number of keys at or below `key`.
    fn at_most(&self, key: f64) -> usize {
        self.keys.partition_point(|&k| k <= key)
    }

    fn set(&mut self, part: usize, value: f64, hides: bool) {
        let (low, high) = if hides { (value, value) } else { (f64::INFINITY, f64::NEG_INFINITY) };
        self.put(part, value, low, high);
    }

    fn clear(&mut self, part: usize) {
        self.put(part, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    }

    fn put(&mut self, part: usize, value: f64, low: f64, high: f64) {
        let mut k = self.size + self.position[part];
        (self.value[k], self.low[k], self.high[k]) = (value, low, high);
        while k > 1 {
            k /= 2;
            self.value[k] = self.value[2 * k].min(self.value[2 * k + 1]);
            self.low[k] = self.low[2 * k].min(self.low[2 * k + 1]);
            self.high[k] = self.high[2 * k].max(self.high[2 * k + 1]);
        }
    }

    /// The smallest shade at positions `from..to` (infinite if none).
    fn lowest_shade(&self, from: usize, to: usize) -> f64 {
        self.fold(&self.low, from, to, f64::INFINITY, f64::min)
    }

    /// The largest shade at positions `from..to` (negative infinite if
    /// none).
    fn highest_shade(&self, from: usize, to: usize) -> f64 {
        self.fold(&self.high, from, to, f64::NEG_INFINITY, f64::max)
    }

    fn fold(&self, tree: &[f64], from: usize, to: usize, v: f64, op: fn(f64, f64) -> f64) -> f64 {
        let (mut l, mut r, mut v) = (from + self.size, to + self.size, v);
        while l < r {
            if l % 2 == 1 {
                v = op(v, tree[l]);
                l += 1;
            }
            if r % 2 == 1 {
                r -= 1;
                v = op(v, tree[r]);
            }
            (l, r) = (l / 2, r / 2);
        }
        v
    }

    /// Appends the active parts at positions `from..to` whose value is at
    /// most `limit`, in position order.
    fn report(&mut self, from: usize, to: usize, limit: f64, out: &mut Vec<usize>) {
        // Nodes with the positions they cover, leftmost on top.
        self.stack.push((1, 0, self.size));
        while let Some((k, start, end)) = self.stack.pop() {
            let v = self.value[k];
            if end <= from || to <= start || v > limit || v == f64::INFINITY {
                continue;
            }
            if k >= self.size {
                out.push(self.part[start]);
                continue;
            }
            let mid = (start + end) / 2;
            self.stack.push((2 * k + 1, mid, end));
            self.stack.push((2 * k, start, mid));
        }
    }
}

/// The largest shifts `arcs` allow, with each `(part, shift)` of `held` at
/// most that shift.
fn solve(f: &Features, arcs: &[Vec<(usize, f64)>], held: &[(usize, f64)]) -> Result<Vec<f64>, LayoutError> {
    let parts = &f.parts;
    // Shortest paths from the outer left border give every part its largest
    // feasible shift.
    let origin = parts.iter().map(|p| p.bounds.x).fold(f64::INFINITY, f64::min);
    let mut shift: Vec<_> = parts.iter().map(|p| p.bounds.x - origin).collect();
    for &(i, d) in held {
        shift[i] = shift[i].min(d);
    }
    let mut queue: BinaryHeap<_> = shift.iter().enumerate().map(|(i, &d)| Entry(i, d)).collect();
    let mut work = 0;
    while let Some(Entry(i, d)) = queue.pop() {
        if d > shift[i] {
            continue;
        }
        work += arcs[i].len();
        for &(j, gap) in &arcs[i] {
            if d + gap < shift[j] {
                shift[j] = d + gap;
                queue.push(Entry(j, d + gap));
            }
        }
    }
    crate::meter::charge(work as u64 / crate::meter::CHECKS_PER_UNIT, crate::meter::Stage::Improvement)?;
    Ok(shift)
}

/// Moves each floating title, its group's sides and every other part kept
/// where `shift` puts them, to the shift nearest its group's centre that
/// its own constraints in `arcs` allow (the solved shift is the largest).
fn centre_titles(f: &Features, arcs: &[Vec<(usize, f64)>], shift: &mut [f64]) {
    if f.titles.is_empty() {
        return;
    }
    let parts = &f.parts;
    let origin = parts.iter().map(|p| p.bounds.x).fold(f64::INFINITY, f64::min);
    // The arcs into each title: `shift[t] <= shift[j] + gap`.
    let mut into: BTreeMap<usize, Vec<(usize, f64)>> = f.titles.iter().map(|&(_, _, t)| (t, Vec::new())).collect();
    for (j, out) in arcs.iter().enumerate() {
        for &(i, gap) in out {
            if let Some(list) = into.get_mut(&i) {
                list.push((j, gap));
            }
        }
    }
    for &(l, r, t) in &f.titles {
        let most = (into[&t].iter())
            .map(|&(j, gap)| shift[j] + gap)
            .fold(parts[t].bounds.x - origin, f64::min);
        let least = (arcs[t].iter()).map(|&(i, gap)| shift[i] - gap).fold(f64::NEG_INFINITY, f64::max);
        shift[t] = centred(f, shift, l, r, t).max(least).min(most);
    }
}

/// `scene` with every feature moved left by its shift, titles within
/// rounding of their group's centre placed on it, and the bounds refitted.
fn apply(scene: &LayoutScene, f: &Features, shift: &[f64], clearance: f64) -> LayoutScene {
    let mut trial = scene.clone();
    for (p, &d) in f.parts.iter().zip(shift) {
        match p.part {
            Part::Node(i) => {
                trial.nodes[i].bounds.x -= d;
                trial.nodes[i].outline.x -= d;
            }
            Part::GroupLeft(i) => {
                trial.groups[i].bounds.x -= d;
                trial.groups[i].bounds.width += d;
            }
            Part::GroupRight(i) => trial.groups[i].bounds.width -= d,
            Part::Title(i) | Part::Band(i) => {
                if let Some(title) = &mut trial.groups[i].title {
                    title.x -= d;
                }
            }
            Part::Label(i) => trial.labels[i].bounds.x -= d,
            Part::Terminal(i) => trial.terminal_labels[i].bounds.x -= d,
            Part::Marker(i, end) => {
                let e = &mut trial.edges[i];
                let marker = match end {
                    EdgeEnd::Source => &mut e.source_marker,
                    EdgeEnd::Target => &mut e.target_marker,
                };
                marker.as_mut().expect("a marker feature").x -= d;
            }
            Part::Segment(i, start, end) => {
                for p in &mut trial.edges[i].points[start..end] {
                    p.x -= d;
                }
            }
            Part::Portal(i) => trial.portals[i].position.x -= d,
        }
    }
    // The shifts centre titles within EPSILON; place them exactly.
    for &(l, _, _) in &f.titles {
        if let Part::GroupLeft(i) = f.parts[l].part {
            let group = &mut trial.groups[i];
            let centre = group.bounds.center().x;
            if let Some(title) = &mut group.title
                && (title.center().x - centre).abs() <= EPSILON
            {
                title.x = centre - title.width / 2.0;
            }
        }
    }
    trial.bounds = crate::components::content_bounds(&trial).inflate(clearance);
    trial
}

pub(super) mod balance;
#[cfg(test)]
mod tests;
