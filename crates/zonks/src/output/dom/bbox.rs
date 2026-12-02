//! `getBBox()` over the d3 DOM model ([`Dom`]): leaf boxes recorded as
//! elements are drawn, group translations, and the union of the children in
//! document order (empty containers are skipped).
use super::{Dom, NodeId};
use crate::svg::{Bounds as Rect, path::union};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Boxes {
    leaf: HashMap<NodeId, Rect>,
    translate: HashMap<NodeId, (f64, f64)>,
}

impl Boxes {
    /// A drawn element's own box (in its user space).
    pub(crate) fn leaf(&mut self, node: NodeId, rect: Rect) {
        self.leaf.insert(node, rect);
    }

    /// `transform="translate(x, y)"` on `node`.
    pub(crate) fn translate(&mut self, node: NodeId, x: f64, y: f64) {
        self.translate.insert(node, (x, y));
    }

    /// [`Self::of`] as if `skip` were not drawn.
    pub(crate) fn without(&self, dom: &Dom, node: NodeId, skip: NodeId) -> Option<Rect> {
        self.of_skipping(dom, node, Some(skip))
    }

    /// `node.getBBox()`: its own box, or its children's boxes (each moved by
    /// its translation) unioned in document order; `None` when empty.
    pub(crate) fn of(&self, dom: &Dom, node: NodeId) -> Option<Rect> {
        self.of_skipping(dom, node, None)
    }

    /// The box of `node` without `skip`. Containers are walked on an
    /// explicit stack (each with its children's union so far), so depth is
    /// not bounded by the call stack; children are unioned in document
    /// order, each moved by its translation.
    fn of_skipping(&self, dom: &Dom, node: NodeId, skip: Option<NodeId>) -> Option<Rect> {
        if let Some(own) = self.own(dom, node, skip) {
            return own;
        }
        let mut stack = vec![Container::new(dom, node)];
        loop {
            let top = stack.last_mut().expect("an open container");
            let Some(&c) = top.children.get(top.next) else {
                let done = stack.pop().expect("an open container");
                let Some(parent) = stack.last_mut() else {
                    return done.union;
                };
                if let Some(b) = done.union {
                    parent.add(self.moved(done.node, b));
                }
                continue;
            };
            top.next += 1;
            match self.own(dom, c, skip) {
                Some(Some(b)) => top.add(self.moved(c, b)),
                Some(None) => {}
                None => stack.push(Container::new(dom, c)),
            }
        }
    }

    /// A box `node` has without looking at its children (`Some(None)`:
    /// none), or `None` when its children's union is its box.
    fn own(&self, dom: &Dom, node: NodeId, skip: Option<NodeId>) -> Option<Option<Rect>> {
        if Some(node) == skip {
            return Some(None);
        }
        if let Some(r) = self.leaf.get(&node) {
            return Some(Some(*r));
        }
        if matches!(dom.tag(node), Some("defs" | "marker" | "style" | "title" | "desc")) {
            return Some(None);
        }
        None
    }

    /// Child `node`'s box `b` moved by the child's translation.
    fn moved(&self, node: NodeId, b: Rect) -> Rect {
        match self.translate.get(&node) {
            Some(&(x, y)) => b.translated(x, y),
            None => b,
        }
    }
}

/// A container of [`Boxes::of_skipping`]'s walk: its children, the next one
/// and the union of the boxes so far.
struct Container<'d> {
    node: NodeId,
    children: &'d [NodeId],
    next: usize,
    union: Option<Rect>,
}

impl<'d> Container<'d> {
    fn new(dom: &'d Dom, node: NodeId) -> Self {
        Self {
            node,
            children: dom.children(node),
            next: 0,
            union: None,
        }
    }

    fn add(&mut self, b: Rect) {
        grow(&mut self.union, b);
    }
}

/// Grows the union `acc` (`None`: empty so far) by `b`.
pub(crate) fn grow(acc: &mut Option<Rect>, b: Rect) {
    *acc = Some(match *acc {
        None => b,
        Some(a) => union(a, b),
    });
}

/// The box of a point set: each side the `f64::min`/`f64::max` fold over
/// the points (an empty set folds to the infinities).
pub(crate) fn bounds_of_points(points: impl IntoIterator<Item = (f64, f64)>) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (x, y) in points {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

/// A box at `(x, y)` of extent `w` by `h`.
pub(crate) fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

/// The box of a line between two points (zero-sized sides allowed).
pub(crate) fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> Rect {
    let (x, y) = (x1.min(x2), y1.min(y2));
    Rect {
        x,
        y,
        w: x1.max(x2) - x,
        h: y1.max(y2) - y,
    }
}
