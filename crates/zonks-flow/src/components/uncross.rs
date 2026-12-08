//! Two connectors at the same node can exchange the lines from their common
//! end up to a crossing. Join the other tails at the corners of their two
//! runs' rectangle. The straight-through crossing must disappear without
//! leaving touching elbows, adding bends or introducing a shared track.
use super::*;
use crate::meter::{self, Stage};
use crate::routing::stairs::Stairs;

/// Bound work even for callers without a meter: two sweeps over sibling pairs,
/// and at most this many segment-pair visits across their trial routes.
const MAX_TESTS: usize = 1_000_000;

pub(super) fn finish(graph: &MeasuredGraph, options: &LayoutOptions, scene: &mut LayoutScene, m: &mut QualityMetrics) -> Result<(), LayoutError> {
    // The base exchanges only, where the drawing crosses.
    if m.crossings == 0 && (m.bends < 4 || !options.refinement) {
        return Ok(());
    }
    let changed = meter::optional(Stage::Improvement, || {
        // When the drawing has crossings, the original exchange gets the
        // budget first. Otherwise check for an eligible turn before building
        // the semantic and portal indexes.
        let fans = if m.crossings == 0 {
            let fans = merged_turns(scene)?;
            if fans.is_empty() {
                return Ok(None);
            }
            Some(fans)
        } else {
            None
        };
        let Some((trial, quality, exchanged)) = improved(graph, options, scene, m.crossings, fans)? else {
            return Ok::<_, LayoutError>(None);
        };
        // An exchange has to make the drawing better. A split of a common
        // turn moves one track by a clearance, which the selection order
        // does not see: it is kept unless the drawing gets worse.
        let cmp = crate::select::compare(&trial, &quality, scene, m)?;
        Ok((cmp.is_lt() || (!exchanged && cmp.is_eq())).then_some((trial, quality)))
    })?;
    if let Some(Ok(Some((new, quality)))) = changed {
        *scene = new;
        m.area = quality.area;
        m.crossings = quality.crossings;
        m.bends = quality.bends;
        m.route_length = quality.route_length;
    }
    Ok(())
}

struct Drawing<'a> {
    options: &'a LayoutOptions,
    measurements: BTreeMap<EdgeId, &'a EdgeMeasurement>,
    labels: BTreeMap<EdgeId, usize>,
    portals: BTreeMap<EdgeId, Vec<(usize, Rect)>>,
    edges: Vec<&'a Edge>,
    segments: usize,
    tests: usize,
}
impl Drawing<'_> {
    fn visits(&mut self, count: usize) -> Result<bool, LayoutError> {
        self.tests = self.tests.saturating_add(count);
        if self.tests > MAX_TESTS {
            return Ok(false);
        }
        meter::charge(count as u64 / meter::SEGMENT_TESTS_PER_UNIT + 1, Stage::Improvement)?;
        Ok(true)
    }
}

fn improved(
    graph: &MeasuredGraph,
    options: &LayoutOptions,
    scene: &LayoutScene,
    crossings: usize,
    fans: Option<Vec<(usize, usize, bool)>>,
) -> Result<Option<(LayoutScene, QualityMetrics, bool)>, LayoutError> {
    let setup = meter::count_units([
        graph.semantic.nodes.len(),
        graph.semantic.edges.len(),
        graph.edges.len(),
        scene.edges.len(),
        scene.groups.len(),
        scene.portals.len(),
        scene.labels.len(),
    ]);
    meter::charge(setup, Stage::Improvement)?;
    let by_id: BTreeMap<_, _> = graph.semantic.edges.iter().map(|e| (e.id, e)).collect();
    let groups: BTreeMap<_, _> = scene.groups.iter().map(|g| (g.id, g.bounds)).collect();
    let mut portals = BTreeMap::<EdgeId, Vec<(usize, Rect)>>::new();
    for (i, p) in scene.portals.iter().enumerate() {
        portals.entry(p.edge).or_default().push((i, groups[&p.group]));
    }
    let mut drawing = Drawing {
        options,
        measurements: graph.edges.iter().map(|e| (e.id, e)).collect(),
        labels: scene.labels.iter().enumerate().map(|(i, l)| (l.edge, i)).collect(),
        portals,
        edges: scene.edges.iter().map(|r| by_id[&r.id]).collect(),
        segments: scene.edges.iter().map(|r| r.points.len() - 1).sum(),
        tests: 0,
    };
    let scene_size = meter::count_units([
        scene.nodes.len(),
        scene.groups.len(),
        scene.edges.len(),
        scene.labels.len(),
        scene.terminal_labels.len(),
        scene.portals.len(),
        drawing.segments,
    ]);
    let mut result = None;
    if crossings > 0 {
        let mut siblings = BTreeMap::<(NodeId, bool), Vec<usize>>::new();
        for (i, e) in drawing.edges.iter().enumerate() {
            if e.source == e.target {
                continue;
            }
            for (node, source) in [(e.source, true), (e.target, false)] {
                if let Endpoint::Node(n) = node {
                    siblings.entry((n, source)).or_default().push(i);
                }
            }
        }
        // Two different sibling groups can compete for the same route. Use
        // declaration order to choose the first exchange, regardless of IDs.
        let mut ordered = Vec::new();
        for node in &graph.semantic.nodes {
            for source in [false, true] {
                if let Some(members) = siblings.remove(&(node.id, source))
                    && members.len() > 1
                {
                    ordered.push((source, members));
                }
            }
        }
        'sweeps: for _ in 0..2 {
            let mut changed = false;
            for &(source, ref members) in &ordered {
                for (index, &a) in members.iter().enumerate() {
                    for &b in &members[index + 1..] {
                        let current = result.as_ref().unwrap_or(scene);
                        let work = current.edges[a].points.len().saturating_mul(current.edges[b].points.len());
                        if !drawing.visits(work)? {
                            break 'sweeps;
                        }
                        if let Some(change) = drawing.exchange(current, [a, b], source)? {
                            if result.is_none() {
                                meter::charge(scene_size, Stage::Improvement)?;
                            }
                            change.apply(result.get_or_insert_with(|| scene.clone()), [a, b], source);
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }
    let exchanged = result.is_some();
    if !exchanged && options.refinement {
        let fans = match fans {
            Some(fans) => fans,
            None => merged_turns(scene)?,
        };
        for (a, b, source) in fans {
            if !drawing.visits(drawing.segments.saturating_add(scene.nodes.len()).saturating_mul(2))? {
                break;
            }
            if let Some(points) = drawing.peel(result.as_ref().unwrap_or(scene), a, b, source) {
                if result.is_none() {
                    meter::charge(scene_size, Stage::Improvement)?;
                }
                result.get_or_insert_with(|| scene.clone()).edges[a].points = points;
            }
        }
    }
    // Inspect the remaining detours on the finished drawing, after candidate
    // selection. A rejected trial leaves the selected geometry intact.
    if result.is_none() && options.refinement && crossings > 0 && options.placement == Placement::Layered && options.nested() {
        let mut stairs = None;
        for (k, route) in scene.edges.iter().enumerate() {
            let Some(portals) = drawing.portals.get(&route.id) else { continue };
            if drawing.labels.contains_key(&route.id) || !Stairs::has_detour(&route.points) {
                continue;
            }
            let crossing_tests = route.points.len().saturating_mul(drawing.segments);
            let border_tests = portals.len().saturating_mul(scene.portals.len());
            if !drawing.visits(crossing_tests.saturating_add(border_tests).saturating_mul(2))? {
                break;
            }
            if stairs.is_none() {
                meter::charge(scene_size, Stage::Improvement)?;
            }
            let stairs = stairs.get_or_insert_with(|| Stairs::new(graph, scene, options.edge_clearance));
            if let Some((points, portals)) = stairs.shorten_detour(result.as_ref().unwrap_or(scene), k, &drawing.edges) {
                if result.is_none() {
                    meter::charge(scene_size, Stage::Improvement)?;
                }
                let trial = result.get_or_insert_with(|| scene.clone());
                trial.edges[k].points = points;
                for (i, position) in portals {
                    trial.portals[i].position = position;
                }
            }
        }
    }
    let Some(result) = result else {
        return Ok(None);
    };
    // Only a validated batch replaces the assembled drawing. Losing an
    // optional batch, including to the meter, keeps every original route.
    // Full validation rebuilds the hierarchy and obstacle indexes and checks
    // routes, portals and boxes against one another. It has no work meter.
    let objects = scene_size.saturating_add(meter::count_units([
        graph.semantic.edges.len(),
        graph.semantic.rank_constraints.len(),
        graph.semantic.order_constraints.len(),
        graph.semantic.same_rank_constraints.len(),
    ]));
    meter::charge(
        objects.saturating_add(objects.saturating_mul(objects) / meter::SEGMENT_TESTS_PER_UNIT),
        Stage::Improvement,
    )?;
    if validate::scene(graph, options, &result).is_err() {
        return Ok(None);
    }
    let mut quality = QualityMetrics::default();
    engine::measure(&result, &mut quality)?;
    Ok(Some((result, quality, exchanged)))
}

/// Exchange the approaches to two elbows. Each keeps the line leading to
/// its far endpoint, and takes the other approach's perpendicular track.
fn join(first: &[Point], i: usize, last: &[Point], j: usize, horizontal: bool) -> Option<Vec<Point>> {
    let (from, to) = (first[i], last[j]);
    let (start, end) = (first[i - 1], last[j + 1]);
    let corner = if horizontal {
        Point::new(to.x, from.y)
    } else {
        Point::new(from.x, to.y)
    };
    // The two legs keep their axes and stay nonzero. A leg at the dock
    // must also keep its outward normal.
    if corner.distance(start) <= EPSILON
        || corner.distance(end) <= EPSILON
        || (i == 1 && !forward(start, from, start, corner))
        || (j + 2 == last.len() && !forward(to, end, corner, end))
    {
        return None;
    }
    Some(first[..i].iter().chain([&corner]).chain(&last[j + 1..]).copied().collect())
}
/// The same cardinal direction, with a nonzero run on the shared axis.
fn forward(a: Point, b: Point, c: Point, d: Point) -> bool {
    let (p, q) = (crate::route::delta(a, b), crate::route::delta(c, d));
    (p.x.abs() > EPSILON && q.x.abs() > EPSILON && p.x.signum() == q.x.signum())
        || (p.y.abs() > EPSILON && q.y.abs() > EPSILON && p.y.signum() == q.y.signum())
}
fn length(p: &[Point]) -> f64 {
    p.windows(2).map(|w| w[0].distance(w[1])).sum()
}

// A new contact between two centerlines can look like a junction even when
// it counts as zero proper crossings. Include perpendicular T and L contacts
// and any collinear touch in this check.
fn interactions(a: &[Point], b: &[Point]) -> (usize, bool) {
    let mut crossings = 0;
    let mut contact = false;
    for p in a.windows(2) {
        for q in b.windows(2) {
            let (a, b, c, d) = (p[0], p[1], q[0], q[1]);
            if a.x.min(b.x) > c.x.max(d.x) + EPSILON
                || c.x.min(d.x) > a.x.max(b.x) + EPSILON
                || a.y.min(b.y) > c.y.max(d.y) + EPSILON
                || c.y.min(d.y) > a.y.max(b.y) + EPSILON
            {
                continue;
            }
            if segments_cross(a, b, c, d) {
                crossings += 1;
            } else {
                contact = true;
            }
        }
    }
    (crossings, contact)
}

fn simple(points: &[Point]) -> bool {
    for (i, p) in points.windows(2).enumerate() {
        if points[i + 2..].windows(2).any(|q| interactions(p, q) != (0, false)) {
            return false;
        }
    }
    true
}

/// Siblings can share a dock and the first turn onto the same transverse
/// line. Index those exact turns so healthy scenes finish in one linear scan.
fn merged_turns(scene: &LayoutScene) -> Result<Vec<(usize, usize, bool)>, LayoutError> {
    meter::charge(meter::count_units([scene.edges.len()]), Stage::Improvement)?;
    let mut seen = rustc_hash::FxHashMap::default();
    let mut fans = Vec::new();
    for (i, edge) in scene.edges.iter().enumerate().filter(|(_, e)| e.points.len() >= 4) {
        for source in [true, false] {
            let [a, b, c] = first_turn(&edge.points, source);
            let key = ([a.x, a.y, b.x, b.y].map(f64::to_bits), source, c.x > b.x || c.y > b.y);
            let length = b.distance(c);
            if let Some(&(j, other)) = seen.get(&key) {
                if length > other {
                    fans.push((i, j, source));
                } else if length < other {
                    fans.push((j, i, source));
                }
            }
            seen.insert(key, (i, length));
        }
    }
    Ok(fans)
}

fn first_turn(points: &[Point], source: bool) -> [Point; 3] {
    let n = points.len();
    if source {
        [points[0], points[1], points[2]]
    } else {
        [points[n - 1], points[n - 2], points[n - 3]]
    }
}

impl Drawing<'_> {
    /// Move the longer, two-bend branch one clearance toward its dock. Its
    /// near normal shortens and its far normal grows by exactly that amount.
    fn peel(&self, scene: &LayoutScene, a: usize, b: usize, source: bool) -> Option<Vec<Point>> {
        let r = &scene.edges[a];
        let (e, sibling) = (self.edges[a], self.edges[b]);
        let end = |edge: &Edge| if source { edge.source } else { edge.target };
        let Endpoint::Node(node) = end(e) else {
            return None;
        };
        let m = self.measurements[&r.id];
        if end(e) != end(sibling)
            || e.source == e.target
            || self.labels.contains_key(&r.id)
            || self.portals.contains_key(&r.id)
            || m.source_label.is_some()
            || m.target_label.is_some()
        {
            return None;
        }
        let c = self.options.edge_clearance;
        let mut points: [Point; 4] = r.points.as_slice().try_into().ok()?;
        if !source {
            points.reverse();
        }
        let [p, t, u, z] = points;
        let [q, v, w] = first_turn(&scene.edges[b].points, source);
        if p != q || t != v || !forward(t, u, v, w) || t.distance(u) <= v.distance(w) || v.distance(w) < c || !forward(p, t, u, z) {
            return None;
        }
        let marker = if source { m.source_marker } else { m.target_marker };
        let bounds = scene.nodes.iter().find(|n| n.id == node)?.bounds;
        if p.x != t.x && p.y != t.y {
            return None;
        }
        let normal = p.distance(t);
        let shift = Point::new((p.x - t.x) / normal * c, (p.y - t.y) / normal * c);
        let (near, far) = (t.translated(shift), u.translated(shift));
        if !forward(p, t, p, near) || bounds.inflate(marker.length + 2.0 * c).interior(near) {
            return None;
        }
        // Only the previously shared dock-normal may meet the new track.
        // Nothing may enter the newly occupied part of the far normal.
        let track = crate::spatial::segment_bounds(near, far).inflate(c);
        let extension = crate::spatial::segment_bounds(far, u).inflate(c);
        for (k, other) in scene.edges.iter().enumerate().filter(|(k, _)| *k != a) {
            if [other.source_marker, other.target_marker].into_iter().flatten().any(|m| {
                let m = m.inflate(c);
                m.intersects_segment(near, far) || m.intersects_segment(far, u)
            }) {
                return None;
            }
            for (i, seg) in other.points.windows(2).enumerate() {
                let normal = end(self.edges[k]) == end(e)
                    && if source {
                        i == 0 && seg[0] == p && forward(p, t, seg[0], seg[1])
                    } else {
                        i + 2 == other.points.len() && seg[1] == p && forward(p, t, seg[1], seg[0])
                    };
                if (!normal && track.intersects_segment(seg[0], seg[1])) || extension.intersects_segment(seg[0], seg[1]) {
                    return None;
                }
            }
        }
        if source {
            Some(vec![p, near, far, z])
        } else {
            Some(vec![z, far, near, p])
        }
    }
}

impl Drawing<'_> {
    fn exchange(&mut self, scene: &LayoutScene, [a, b]: [usize; 2], source: bool) -> Result<Option<Exchange>, LayoutError> {
        let (pa, pb) = (&scene.edges[a], &scene.edges[b]);
        let (ea, eb) = (self.edges[a], self.edges[b]);
        if ea.requested_side(source) != eb.requested_side(source)
            || !pa
                .points
                .windows(2)
                .any(|p| pb.points.windows(2).any(|q| segments_cross(p[0], p[1], q[0], q[1])))
        {
            return Ok(None);
        }
        let (ma, mb) = (self.measurements[&pa.id], self.measurements[&pb.id]);
        let marker = |m: &EdgeMeasurement| {
            if source { m.source_marker } else { m.target_marker }
        };
        if marker(ma) != marker(mb) || [ma, mb].iter().any(|m| m.source_label.is_some() || m.target_label.is_some()) {
            return Ok(None);
        }
        let oriented = |r: &EdgeRoute| {
            let mut p = r.points.clone();
            simplify(&mut p);
            if !source {
                p.reverse();
            }
            p
        };
        let (p, q) = (oriented(pa), oriented(pb));
        if p[0].distance(q[0]) <= EPSILON || !forward(p[0], p[1], q[0], q[1]) {
            return Ok(None);
        }
        let labels = [pa, pb].map(|r| self.labels.get(&r.id).copied());
        let old = interactions(&p, &q).0;
        for (i, x) in p.windows(3).enumerate() {
            'elbows: for (j, y) in q.windows(3).enumerate() {
                let horizontal = (x[0].y - x[1].y).abs() <= EPSILON;
                if horizontal != ((y[0].y - y[1].y).abs() <= EPSILON)
                    || !(segments_cross(x[0], x[1], y[1], y[2]) || segments_cross(y[0], y[1], x[1], x[2]))
                {
                    continue;
                }
                let joined = p.len().saturating_add(q.len());
                if !self.visits(joined.saturating_mul(joined))? {
                    return Ok(None);
                }
                let (Some(mut one), Some(mut two)) = (join(&q, j + 1, &p, i + 1, horizontal), join(&p, i + 1, &q, j + 1, horizontal)) else {
                    continue;
                };
                if length(&one) + length(&two) > length(&p) + length(&q) + EPSILON || !simple(&one) || !simple(&two) {
                    continue;
                }
                let (paired, contact) = interactions(&one, &two);
                if contact || paired >= old {
                    continue;
                }
                if !source {
                    one.reverse();
                    two.reverse();
                }
                if !self.visits(joined.saturating_mul(scene.labels.len()))? {
                    return Ok(None);
                }
                let Some(swap) = label_swap(scene, [ea, eb], labels, [&one, &two], self.options.edge_clearance) else {
                    continue;
                };
                if !self.visits(2usize.saturating_mul(joined).saturating_mul(self.segments))? {
                    return Ok(None);
                }
                if !improves(scene, &self.edges, [a, b], [&one, &two], paired as i64 - old as i64) {
                    continue;
                }
                let switched = if let [Some(i), Some(j)] = labels
                    && swap
                {
                    Some([i, j])
                } else {
                    None
                };
                let mut portals = Vec::new();
                for (id, points) in [(pa.id, &one), (pb.id, &two)] {
                    if let Some(affected) = self.portals.get(&id) {
                        meter::charge((affected.len() as u64).saturating_mul(points.len() as u64), Stage::Improvement)?;
                        for &(index, bounds) in affected {
                            let hits = crate::border::hits(bounds, points);
                            let mut hits = hits.iter().filter(|h| h.1 == scene.portals[index].side);
                            let Some(&(point, _)) = hits.next() else {
                                continue 'elbows;
                            };
                            if hits.next().is_some() {
                                continue 'elbows;
                            }
                            portals.push((index, point));
                        }
                    }
                }
                return Ok(Some(Exchange {
                    points: [one, two],
                    labels: switched,
                    portals,
                }));
            }
        }
        Ok(None)
    }
}

fn label_swap(scene: &LayoutScene, edges: [&Edge; 2], labels: [Option<usize>; 2], [one, two]: [&[Point]; 2], clearance: f64) -> Option<bool> {
    let [a, b] = edges;
    let on = |r: Rect, points: &[Point]| points.windows(2).any(|s| r.intersects_segment(s[0], s[1]));
    let fits = |rect: Option<usize>, points: &[Point]| rect.is_none_or(|idx| on(scene.labels[idx].bounds, points));
    let swap_labels = !fits(labels[0], one) || !fits(labels[1], two);
    if swap_labels
        && !(matches!(labels, [Some(_), Some(_)])
            && scene.labels[labels[0]?].bounds.size() == scene.labels[labels[1]?].bounds.size()
            && a.label == b.label
            && fits(labels[1], one)
            && fits(labels[0], two))
    {
        return None;
    }
    // The validator also checks every label, portal, node, title,
    // dock and marker on the assembled trial. Reject a lost or
    // foreign carrier here so one poor elbow need not undo a batch.
    if scene.labels.iter().any(|l| {
        let id = if swap_labels && l.edge == a.id {
            b.id
        } else if swap_labels && l.edge == b.id {
            a.id
        } else {
            l.edge
        };
        let r = l.bounds.inflate(clearance);
        (a.id != id && on(r, one)) || (b.id != id && on(r, two))
    }) {
        return None;
    }
    Some(swap_labels)
}
fn improves(scene: &LayoutScene, edges: &[&Edge], [a, b]: [usize; 2], [one, two]: [&[Point]; 2], change: i64) -> bool {
    let (ea, eb) = (edges[a], edges[b]);
    // Total, common source or target node, and incoming versus outgoing at the same node.
    let mut delta = [change, change, 0];
    let same_node = |a, b| matches!((a,b), (Endpoint::Node(x), Endpoint::Node(y)) if x==y);
    for (k, other) in scene.edges.iter().enumerate().filter(|(k, _)| *k != a && *k != b) {
        for (e, orig, new) in [(ea, &scene.edges[a].points, one), (eb, &scene.edges[b].points, two)] {
            let (after, touch) = interactions(new, &other.points);
            if touch {
                return false;
            }
            // Exact crossings even when a route has a straight continuation vertex.
            let change = after as i64 - route_crossings(orig, &other.points) as i64;
            let o = edges[k];
            delta[0] += change;
            if same_node(e.source, o.source) || same_node(e.target, o.target) {
                delta[1] += change;
            }
            if same_node(e.source, o.target) || same_node(e.target, o.source) {
                delta[2] += change;
            }
        }
    }
    delta[0] < 0 && delta[1] < 0 && delta[2] <= 0
}
struct Exchange {
    points: [Vec<Point>; 2],
    labels: Option<[usize; 2]>,
    portals: Vec<(usize, Point)>,
}

impl Exchange {
    fn apply(self, scene: &mut LayoutScene, [a, b]: [usize; 2], source: bool) {
        let [one, two] = self.points;
        scene.edges[a].points = one;
        scene.edges[b].points = two;
        if source {
            (scene.edges[a].source_marker, scene.edges[b].source_marker) = (scene.edges[b].source_marker, scene.edges[a].source_marker);
        } else {
            (scene.edges[a].target_marker, scene.edges[b].target_marker) = (scene.edges[b].target_marker, scene.edges[a].target_marker);
        }
        if let Some([i, j]) = self.labels {
            (scene.labels[i].bounds, scene.labels[j].bounds) = (scene.labels[j].bounds, scene.labels[i].bounds);
        }
        for (i, at) in self.portals {
            scene.portals[i].position = at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crossed_fan() -> (MeasuredGraph, LayoutScene) {
        let mut graph = MeasuredGraph::default();
        let mut scene = LayoutScene {
            bounds: Rect::new(0.0, 0.0, 140.0, 150.0),
            ..Default::default()
        };
        for (id, bounds) in [
            (0, Rect::new(10.0, 10.0, 100.0, 20.0)),
            (1, Rect::new(70.0, 110.0, 20.0, 20.0)),
            (2, Rect::new(30.0, 110.0, 20.0, 20.0)),
        ] {
            graph.add_node(Node::new(id), NodeMeasurement::new(id, bounds.width, bounds.height));
            scene.nodes.push(NodePlacement {
                id: NodeId(id),
                bounds,
                outline: bounds,
                rank: i64::from(id > 0),
                order: usize::from(id == 1),
            });
        }
        for (id, path) in [
            (0, [(20., 30.), (20., 70.), (80., 70.), (80., 110.)]),
            (1, [(60., 30.), (60., 55.), (40., 55.), (40., 110.)]),
        ] {
            let mut edge = Edge::new(id, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(id + 1)));
            edge.source_side = Some(Side::Bottom);
            graph.add_edge(edge, EdgeMeasurement::new(id));
            scene.edges.push(EdgeRoute {
                id: EdgeId(id),
                points: path.map(|(x, y)| Point::new(x, y)).to_vec(),
                source_marker: None,
                target_marker: None,
            });
        }
        (graph, scene)
    }

    #[test]
    fn crossed_fan_keeps_endpoints_and_separates_elbows() {
        let (graph, scene) = crossed_fan();
        for nested_groups in [true, false] {
            let options = LayoutOptions {
                nested_groups,
                ..Default::default()
            };
            let mut trial = scene.clone();
            validate::scene(&graph, &options, &trial).unwrap();
            let mut m = QualityMetrics::default();
            engine::measure(&trial, &mut m).unwrap();
            assert_eq!(m.crossings, 1);
            finish(&graph, &options, &mut trial, &mut m).unwrap();
            assert_eq!(m.crossings, 0);
            assert_eq!(interactions(&trial.edges[0].points, &trial.edges[1].points), (0, false));
            for i in 0..2 {
                assert_eq!(trial.edges[i].points[0], scene.edges[1 - i].points[0]);
                assert_eq!(trial.edges[i].points.last(), scene.edges[i].points.last());
            }
            validate::scene(&graph, &options, &trial).unwrap();
        }
    }

    fn merged_fan() -> (MeasuredGraph, LayoutScene) {
        let (graph, mut scene) = crossed_fan();
        for (k, route) in scene.edges.iter_mut().enumerate() {
            route.points = vec![
                Point::new(20., 30.),
                Point::new(20., 70.),
                Point::new(if k == 0 { 80. } else { 40. }, 70.),
                route.points[3],
            ];
        }
        (graph, scene)
    }

    #[test]
    fn a_common_turn_splits_without_crossings_or_a_different_dock() {
        let (graph, scene) = merged_fan();
        let options = LayoutOptions::default();
        for departure in [true, false] {
            let mut graph = graph.clone();
            let mut scene = scene.clone();
            if !departure {
                for (edge, route) in graph.semantic.edges.iter_mut().zip(&mut scene.edges) {
                    std::mem::swap(&mut edge.source, &mut edge.target);
                    std::mem::swap(&mut edge.source_side, &mut edge.target_side);
                    route.points.reverse();
                }
            }
            validate::scene(&graph, &options, &scene).unwrap();
            let mut metrics = QualityMetrics::default();
            engine::measure(&scene, &mut metrics).unwrap();
            assert_eq!(metrics.crossings, 0);
            for limit in [1, 1_000_000] {
                let mut trial = scene.clone();
                let mut m = metrics.clone();
                let budget = std::sync::Arc::new(meter::Meter::new(Some(limit)));
                meter::scope(Some(budget.clone()), || finish(&graph, &options, &mut trial, &mut m)).unwrap();
                assert!(!budget.exceeded());
                if limit == 1 {
                    assert_eq!(trial, scene);
                    continue;
                }
                assert_eq!(
                    (m.crossings, m.bends, m.route_length, m.area),
                    (0, metrics.bends, metrics.route_length, metrics.area)
                );
                assert_eq!(trial.nodes, scene.nodes);
                assert_eq!(trial.edges[1], scene.edges[1]);
                let [start, near, far] = first_turn(&trial.edges[0].points, departure);
                assert_eq!(start, Point::new(20., 30.));
                assert_eq!(near, Point::new(20., 62.));
                assert_eq!(far, Point::new(80., 62.));
                validate::scene(&graph, &options, &trial).unwrap();
            }
        }
    }

    #[test]
    fn the_far_normal_cannot_grow_along_another_route() {
        let (mut graph, mut scene) = merged_fan();
        let mut parallel = scene.edges[0].clone();
        parallel.id = EdgeId(2);
        parallel.points = vec![Point::new(80., 30.), Point::new(80., 110.)];
        scene.edges.push(parallel);
        graph.add_edge(
            Edge::new(2, Endpoint::Node(NodeId(0)), Endpoint::Node(NodeId(1))),
            EdgeMeasurement::new(2),
        );
        let options = LayoutOptions::default();
        validate::scene(&graph, &options, &scene).unwrap();
        let mut trial = scene.clone();
        let mut m = QualityMetrics::default();
        engine::measure(&trial, &mut m).unwrap();
        finish(&graph, &options, &mut trial, &mut m).unwrap();
        assert_eq!(trial, scene);
    }

    #[test]
    fn parallel_edges_choose_the_declared_node_regardless_of_ids() {
        // These two crossed lines can be exchanged at either of their common nodes.
        let routes = |source: u32, target: u32| {
            let (mut graph, mut scene) = crossed_fan();
            graph.semantic.nodes.truncate(2);
            graph.nodes.truncate(2);
            scene.nodes.truncate(2);
            for (i, id) in [NodeId(source), NodeId(target)].into_iter().enumerate() {
                graph.semantic.nodes[i].id = id;
                graph.nodes[i].id = id;
                scene.nodes[i].id = id;
            }
            let bounds = Rect::new(10., 110., 100., 20.);
            graph.nodes[1].size = bounds.size();
            scene.nodes[1].bounds = bounds;
            scene.nodes[1].outline = bounds;
            for edge in &mut graph.semantic.edges {
                edge.source = Endpoint::Node(NodeId(source));
                edge.target = Endpoint::Node(NodeId(target));
            }
            let options = LayoutOptions::default();
            let mut quality = QualityMetrics::default();
            engine::measure(&scene, &mut quality).unwrap();
            finish(&graph, &options, &mut scene, &mut quality).unwrap();
            assert_eq!(quality.crossings, 0);
            scene.edges
        };
        assert_eq!(routes(2, 8), routes(8, 2));
    }

    #[test]
    fn an_exchange_pays_for_copying_and_validating_the_full_scene() {
        let (mut graph, mut scene) = crossed_fan();
        for i in 0..1_024 {
            let id = NodeId(3 + i);
            let bounds = Rect::new(160.0 + f64::from(i) * 30.0, 0.0, 20.0, 20.0);
            graph.add_node(Node::new(id.0), NodeMeasurement::new(id.0, bounds.width, bounds.height));
            scene.nodes.push(NodePlacement {
                id,
                bounds,
                outline: bounds,
                rank: 0,
                order: i as usize + 1,
            });
            scene.bounds = scene.bounds.union(bounds);
        }
        let options = LayoutOptions::default();
        let mut original = QualityMetrics::default();
        engine::measure(&scene, &mut original).unwrap();
        for limit in [64, 4_000, 1_000_000] {
            let mut trial = scene.clone();
            let mut quality = original.clone();
            let budget = std::sync::Arc::new(meter::Meter::new(Some(limit)));
            meter::scope(Some(budget.clone()), || finish(&graph, &options, &mut trial, &mut quality)).unwrap();
            if limit < 1_000_000 {
                assert_eq!(trial, scene);
                assert_eq!(quality, original);
                assert!(!budget.exceeded());
            } else {
                assert_eq!(quality.crossings, 0);
                assert!(budget.spent() > 4_000);
            }
        }
    }

    #[test]
    fn an_elbow_cannot_create_a_self_crossing_or_a_shared_track() {
        let points = |p: &[(f64, f64)]| p.iter().map(|&(x, y)| Point::new(x, y)).collect::<Vec<_>>();
        assert!(!simple(&points(&[(0., 0.), (0., 30.), (20., 30.), (20., 5.), (-5., 5.)])));
        assert!(!simple(&points(&[(0., 0.), (0., 30.), (20., 30.), (20., 15.), (0., 15.), (0., 25.)])));
        assert!(simple(&points(&[(0., 0.), (0., 30.), (20., 30.), (20., 15.)])));
    }
}
