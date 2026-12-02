//! Same-rank classes ([`SameRankConstraint`]) and the flat edges between
//! their members.
use crate::model::*;
use std::collections::BTreeMap;

/// The root of `v`'s set in the union-find forest `parent`, halving the path.
pub(crate) fn root(parent: &mut [usize], mut v: usize) -> usize {
    while parent[v] != v {
        parent[v] = parent[parent[v]];
        v = parent[v];
    }
    v
}
/// Join the sets of `a` and `b`; the smaller root names the union, so a
/// set's root stays its first item.
pub(crate) fn join(parent: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(parent, a), root(parent, b));
    parent[a.max(b)] = a.min(b);
}

/// The classes of items that share a rank: the transitive closure of the
/// same-rank constraints.
#[derive(Default)]
pub(crate) struct SameRank {
    class: BTreeMap<Endpoint, usize>,
}
impl SameRank {
    pub fn new(sem: &SemanticGraph) -> Self {
        let mut items: Vec<Endpoint> = vec![];
        let mut index = BTreeMap::new();
        let mut parent: Vec<usize> = vec![];
        let mut id = |e: Endpoint, items: &mut Vec<Endpoint>, parent: &mut Vec<usize>| {
            *index.entry(e).or_insert_with(|| {
                items.push(e);
                parent.push(parent.len());
                parent.len() - 1
            })
        };
        for c in &sem.same_rank_constraints {
            let a = id(c.first, &mut items, &mut parent);
            let b = id(c.second, &mut items, &mut parent);
            // The earlier item names the class, so classes follow declaration.
            join(&mut parent, a, b);
        }
        let class = (0..items.len()).map(|v| (items[v], root(&mut parent, v))).collect();
        Self { class }
    }
    pub fn is_empty(&self) -> bool {
        self.class.is_empty()
    }
    /// The class of `item`, if a constraint names it.
    pub fn class(&self, item: Endpoint) -> Option<usize> {
        self.class.get(&item).copied()
    }
    /// Whether two distinct items share a class.
    pub fn same(&self, a: Endpoint, b: Endpoint) -> bool {
        a != b && self.class(a).is_some() && self.class(a) == self.class(b)
    }
}

/// The physical sides of a flat edge's source and target ends between the
/// items `source` and `target` in a scope flowing in `direction`: the
/// facing sides across the flow, the `before` end of their order
/// constraint on its far side (right, or bottom in horizontal flows).
/// `None` for an edge that is not flat or has no order constraint.
pub(crate) fn sides(sem: &SemanticGraph, same_rank: &SameRank, direction: Direction, source: Endpoint, target: Endpoint) -> Option<(Side, Side)> {
    if !same_rank.same(source, target) {
        return None;
    }
    let source_first = sem.order_constraints.iter().find_map(|c| {
        if (c.before, c.after) == (source, target) {
            Some(true)
        } else if (c.before, c.after) == (target, source) {
            Some(false)
        } else {
            None
        }
    })?;
    let far = if direction.horizontal() { Side::Bottom } else { Side::Right };
    Some(if source_first { (far, far.opposite()) } else { (far.opposite(), far) })
}
