//! Identity lookups and the spatial indexes the scene checks share.
use super::*;

/// The distinct items an edge's owning segment joins in its layout scope,
/// that scope's direction and the segment's minimum span; `None` for a flat
/// edge (`same_rank`), whose span is not applied.
pub(crate) fn span_ends(
    hierarchy: &crate::hierarchy::Hierarchy,
    edge: &crate::hierarchy::EdgePlan,
    same_rank: &crate::flat::SameRank,
) -> Option<(Endpoint, Endpoint, Direction, u32)> {
    let owner = hierarchy.layout_owner(edge);
    let segment = edge.segments.iter().find(|s| s.scope == owner).unwrap();
    let a = hierarchy.project(owner, segment.source)?;
    let b = hierarchy.project(owner, segment.target)?;
    (a != b && !same_rank.same(a, b)).then_some((a, b, hierarchy[owner].direction, segment.min_span))
}

/// Identity lookups (first match wins, as a scan would find it).
pub(crate) fn first<K: std::hash::Hash + Eq, V>(items: impl Iterator<Item = (K, V)>) -> rustc_hash::FxHashMap<K, V> {
    let mut map = rustc_hash::FxHashMap::default();
    for (k, v) in items {
        map.entry(k).or_insert(v);
    }
    map
}

/// The scene places every semantic node and group once, and routes every
/// visible edge once.
pub(crate) fn covers(graph: &MeasuredGraph, scene: &LayoutScene) -> bool {
    places(graph, scene)
        && scene.edges.iter().map(|e| e.id).collect::<BTreeSet<_>>() == graph.semantic.edges.iter().filter(|e| e.visible).map(|e| e.id).collect()
        && scene.edges.iter().map(|e| e.id).collect::<BTreeSet<_>>().len() == scene.edges.len()
}
/// The scene places every semantic node and group once.
pub(crate) fn places(graph: &MeasuredGraph, scene: &LayoutScene) -> bool {
    let nodes: BTreeSet<_> = scene.nodes.iter().map(|n| n.id).collect();
    let groups: BTreeSet<_> = scene.groups.iter().map(|g| g.id).collect();
    nodes == graph.semantic.nodes.iter().map(|n| n.id).collect()
        && nodes.len() == scene.nodes.len()
        && groups == graph.semantic.groups.iter().map(|g| g.id).collect()
        && groups.len() == scene.groups.len()
}

/// Rectangles found by area. `find` returns, in ascending order, the
/// rectangles a predicate keeps, provided it keeps only rectangles that
/// touch the query within `EPSILON` (as every overlap, segment and border
/// test here does, whatever the rectangles' signs). The index prunes with a
/// slack beyond the rounding of its branch bounds and of the query; infinite
/// coordinates, which bounds cannot hold, fall back to a scan.
pub(crate) struct Area {
    index: Option<crate::spatial::Index>,
    len: usize,
    slack: f64,
}
fn magnitude(r: crate::geometry::Rect) -> f64 {
    r.x.abs().max(r.y.abs()) + r.width.abs() + r.height.abs()
}
impl Area {
    pub(crate) fn new(rects: Vec<crate::geometry::Rect>) -> Self {
        use crate::geometry::EPSILON;
        let len = rects.len();
        let scale = rects.iter().map(|&r| magnitude(r)).fold(0.0, f64::max);
        // Each union along a branch's reduction rounds once more.
        let slack = 4.0 * EPSILON + scale * 1e-12 * (len as f64 + 1.0);
        let bounded = rects.iter().all(|r| [r.x, r.y, r.right(), r.bottom()].iter().all(|v| !v.is_infinite()));
        let index = (len > 8 && bounded && slack.is_finite()).then(|| crate::spatial::Index::new(rects));
        Self { index, len, slack }
    }
    pub(crate) fn find(&self, query: crate::geometry::Rect, mut keep: impl FnMut(usize) -> bool) -> Vec<usize> {
        if let Some(index) = &self.index {
            let q = query.inflate(self.slack + magnitude(query) * 1e-12);
            if [q.x, q.y, q.right(), q.bottom()].iter().all(|v| v.is_finite()) {
                let mut found = vec![];
                index.query(q, |i| {
                    if keep(i) {
                        found.push(i);
                    }
                    false
                });
                found.sort_unstable();
                return found;
            }
        }
        (0..self.len).filter(|&i| keep(i)).collect()
    }
}

/// Segments by the line they run on: vertical ones by x, horizontal ones
/// by y (a tree over long segments' bounds would overlap everywhere), each
/// line's segments by the start of their span along it.
pub(crate) struct Lines {
    vertical: Vec<Line>,
    horizontal: Vec<Line>,
    /// Segments with non-finite points, near every segment.
    unbounded: Vec<usize>,
    len: usize,
}
/// The segments on one exact coordinate: `(low, high, index)` ascending by
/// `low`, and the longest span among them.
struct Line {
    at: f64,
    spans: Vec<(f64, f64, usize)>,
    longest: f64,
    scale: f64,
}
fn lines(mut entries: Vec<(f64, f64, f64, usize)>) -> Vec<Line> {
    entries.sort_by(|p, q| p.0.total_cmp(&q.0).then(p.1.total_cmp(&q.1)));
    entries
        .chunk_by(|p, q| p.0.total_cmp(&q.0).is_eq())
        .map(|run| Line {
            at: run[0].0,
            spans: run.iter().map(|e| (e.1, e.2, e.3)).collect(),
            longest: run.iter().map(|e| e.2 - e.1).fold(0.0, f64::max),
            scale: run.iter().map(|e| e.1.abs().max(e.2.abs())).fold(0.0, f64::max),
        })
        .collect()
}
impl Lines {
    pub(crate) fn new(segments: impl Iterator<Item = (crate::geometry::Point, crate::geometry::Point)>) -> Self {
        use crate::geometry::EPSILON;
        let (mut vertical, mut horizontal, mut unbounded, mut len) = (vec![], vec![], vec![], 0);
        for (i, (a, b)) in segments.enumerate() {
            len = i + 1;
            if !a.finite() || !b.finite() {
                unbounded.push(i);
                continue;
            }
            if (a.x - b.x).abs() < EPSILON {
                vertical.push((a.x, a.y.min(b.y), a.y.max(b.y), i));
            }
            if (a.y - b.y).abs() < EPSILON {
                horizontal.push((a.y, a.x.min(b.x), a.x.max(b.x), i));
            }
        }
        Self {
            vertical: lines(vertical),
            horizontal: lines(horizontal),
            unbounded,
            len,
        }
    }
    /// Ascending, every segment `c -> d` with `shared_length(a, b, c, d) > 0`
    /// (it runs on the line of `a -> b` within `EPSILON` and overlaps its
    /// span) and possibly more.
    pub(crate) fn near(&self, a: crate::geometry::Point, b: crate::geometry::Point) -> Vec<usize> {
        use crate::geometry::EPSILON;
        if !a.finite() || !b.finite() {
            return (0..self.len).collect();
        }
        let mut found = self.unbounded.clone();
        let mut scan = |lines: &[Line], at: f64, low: f64, high: f64| {
            let reach = 2.0 * EPSILON + at.abs() * 1e-12;
            let from = lines.partition_point(|l| l.at < at - reach);
            for line in lines[from..].iter().take_while(|l| l.at <= at + reach) {
                // A positive overlap needs `low' < high` and `high' > low`,
                // so `low' > low - longest`; the slack covers rounding.
                let slack = 4.0 * EPSILON + (line.scale + line.longest + low.abs().max(high.abs())) * 1e-12;
                let first = line.spans.partition_point(|s| s.0 < low - line.longest - slack);
                found.extend(
                    line.spans[first..]
                        .iter()
                        .take_while(|s| s.0 <= high + slack)
                        .filter(|s| s.1 >= low - slack)
                        .map(|s| s.2),
                );
            }
        };
        if (a.x - b.x).abs() < EPSILON {
            scan(&self.vertical, a.x, a.y.min(b.y), a.y.max(b.y));
        }
        if (a.y - b.y).abs() < EPSILON {
            scan(&self.horizontal, a.y, a.x.min(b.x), a.x.max(b.x));
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// Two coordinates agree within `EPSILON`, relative beyond magnitude 1 (a
/// NaN agrees with nothing).
pub(crate) fn same_coordinate(a: f64, b: f64) -> bool {
    (a - b).abs() <= crate::geometry::EPSILON * a.abs().max(b.abs()).max(1.0)
}

/// An interval of a flow frame's axis.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Extent {
    low: f64,
    high: f64,
}
impl Extent {
    /// The interval between two coordinates (a NaN fails every test).
    pub(super) fn new(a: f64, b: f64) -> Self {
        if a <= b { Self { low: a, high: b } } else { Self { low: b, high: a } }
    }
    /// Its center lies before `other`'s.
    pub(super) fn centered_before(self, other: Self) -> bool {
        (self.low + self.high) / 2.0 < (other.low + other.high) / 2.0
    }
    /// Its center.
    pub(super) fn center(self) -> f64 {
        (self.low + self.high) / 2.0
    }
    /// Ends before `other` begins (within `EPSILON`).
    pub(super) fn precedes(self, other: Self) -> bool {
        self.high <= other.low + crate::geometry::EPSILON
    }
}

/// Edge labels, found by area.
pub(crate) struct Labels<'a> {
    pub(super) list: Vec<&'a LabelPlacement>,
    pub(super) bounds: Area,
    pub(super) clearance: Area,
}
impl<'a> Labels<'a> {
    pub(crate) fn new(list: Vec<&'a LabelPlacement>, clearance: f64) -> Self {
        Self {
            bounds: Area::new(list.iter().map(|l| l.bounds).collect()),
            clearance: Area::new(list.iter().map(|l| l.bounds.inflate(clearance)).collect()),
            list,
        }
    }
}
