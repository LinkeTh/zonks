//! Deterministic bounding-volume index for obstacle and track queries.
use crate::geometry::*;
#[derive(Clone)]
struct Branch {
    bounds: Rect,
    range: std::ops::Range<usize>,
    children: Option<(usize, usize)>,
}
pub(crate) struct Index {
    rectangles: Vec<Rect>,
    order: Vec<usize>,
    branches: Vec<Branch>,
}
impl Index {
    pub fn new(rectangles: Vec<Rect>) -> Self {
        let count = rectangles.len();
        let mut result = Self {
            rectangles,
            order: (0..count).collect(),
            branches: vec![],
        };
        if count > 0 {
            result.build(0..count);
        }
        result
    }
    fn build(&mut self, range: std::ops::Range<usize>) -> usize {
        let bounds = self.order[range.clone()]
            .iter()
            .map(|&i| self.rectangles[i])
            .reduce(|a, b| a.union(b))
            .unwrap();
        let id = self.branches.len();
        self.branches.push(Branch {
            bounds,
            range: range.clone(),
            children: None,
        });
        if range.len() > 8 {
            let horizontal = bounds.width >= bounds.height;
            self.order[range.clone()].sort_by(|&a, &b| {
                let a = self.rectangles[a].center();
                let b = self.rectangles[b].center();
                if horizontal { a.x.total_cmp(&b.x) } else { a.y.total_cmp(&b.y) }
            });
            let middle = range.start + range.len() / 2;
            let a = self.build(range.start..middle);
            let b = self.build(middle..range.end);
            self.branches[id].children = Some((a, b));
        }
        id
    }
    pub fn query(&self, bounds: Rect, mut visit: impl FnMut(usize) -> bool) -> bool {
        // The tree splits at medians, so its depth (and this stack) stays
        // logarithmic: no allocation per query.
        let mut stack = [0usize; 64];
        let mut len = 1;
        while len > 0 {
            len -= 1;
            let id = stack[len];
            let Some(branch) = self.branches.get(id) else {
                continue;
            };
            if !touches(branch.bounds, bounds) {
                continue;
            }
            if let Some((a, b)) = branch.children {
                stack[len] = b;
                stack[len + 1] = a;
                len += 2;
            } else {
                for &i in &self.order[branch.range.clone()] {
                    if touches(self.rectangles[i], bounds) && visit(i) {
                        return true;
                    }
                }
            }
        }
        false
    }
    /// Like `query`, and passes each visited rectangle's `Envelope`: the
    /// tightest of its own and its branches' tested edges, so
    /// `envelope.touches(b)` holds exactly when `query(b, ..)` would reach
    /// and visit it.
    pub fn query_envelopes(&self, bounds: Rect, mut visit: impl FnMut(usize, Envelope)) {
        let mut stack = [(0usize, Envelope::ALL); 64];
        let mut len = 1;
        while len > 0 {
            len -= 1;
            let (id, outer) = stack[len];
            let Some(branch) = self.branches.get(id) else {
                continue;
            };
            if !touches(branch.bounds, bounds) {
                continue;
            }
            let envelope = outer.within(branch.bounds);
            if let Some((a, b)) = branch.children {
                stack[len] = (b, envelope);
                stack[len + 1] = (a, envelope);
                len += 2;
            } else {
                for &i in &self.order[branch.range.clone()] {
                    if touches(self.rectangles[i], bounds) {
                        visit(i, envelope.within(self.rectangles[i]));
                    }
                }
            }
        }
    }
    pub fn rect(&self, i: usize) -> Rect {
        self.rectangles[i]
    }
    #[cfg(test)]
    pub fn blocked(&self, a: Point, b: Point, tests: &mut usize) -> bool {
        self.query(segment_bounds(a, b), |i| {
            *tests += 1;
            self.rectangles[i].intersects_segment(a, b)
        })
    }
}
/// The edges `touches` tests, combined over nested boxes: a box set touches
/// `b` exactly when every one of them does.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Envelope {
    x: f64,
    y: f64,
    right: f64,
    bottom: f64,
}
impl Envelope {
    const ALL: Self = Self {
        x: f64::NEG_INFINITY,
        y: f64::NEG_INFINITY,
        right: f64::INFINITY,
        bottom: f64::INFINITY,
    };
    fn within(self, r: Rect) -> Self {
        Self {
            x: self.x.max(r.x),
            y: self.y.max(r.y),
            right: self.right.min(r.right()),
            bottom: self.bottom.min(r.bottom()),
        }
    }
    pub fn touches(self, b: Rect) -> bool {
        self.x <= b.right() + EPSILON && self.right + EPSILON >= b.x && self.y <= b.bottom() + EPSILON && self.bottom + EPSILON >= b.y
    }
    /// The extent across a line: x for columns, y for rows.
    pub fn across(self, vertical: bool) -> (f64, f64) {
        if vertical { (self.x, self.right) } else { (self.y, self.bottom) }
    }
}
pub(crate) fn segment_bounds(a: Point, b: Point) -> Rect {
    Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
}
pub(crate) fn touches(a: Rect, b: Rect) -> bool {
    a.x <= b.right() + EPSILON && a.right() + EPSILON >= b.x && a.y <= b.bottom() + EPSILON && a.bottom() + EPSILON >= b.y
}
#[cfg(test)]
mod tests;
