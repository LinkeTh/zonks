//! Logical rows and columns shared by the entire containment component.
//! Declared alignments precede inferred relations. Sibling group rectangles
//! occupy disjoint tracks, so sizing tracks never has to translate a nested
//! group off an alignment with a service outside it.
use crate::hierarchy::Hierarchy;
use crate::{Diagnostic, Endpoint, LayoutError, MeasuredGraph, Side, meter};
use std::collections::{BTreeMap, BTreeSet};
mod axis;
mod fences;
mod relations;
mod walk;
use axis::Axis;
use walk::Cell;

fn charge(count: usize) -> Result<(), LayoutError> {
    Ok(meter::charge(count as u64, meter::Stage::Placement)?)
}
fn conflict() -> LayoutError {
    LayoutError::ConstraintConflict(Diagnostic::new(
        "grid-align",
        "Declared grid alignments and containment cannot occupy distinct cells",
    ))
}
#[derive(Clone, Copy)]
struct Bounds {
    low: Cell,
    high: Cell,
}
impl Bounds {
    fn point(p: Cell) -> Self {
        Self { low: p, high: p }
    }
    fn union(self, b: Self) -> Self {
        Self {
            low: (self.low.0.min(b.low.0), self.low.1.min(b.low.1)),
            high: (self.high.0.max(b.high.0), self.high.1.max(b.high.1)),
        }
    }
    fn of(points: impl Iterator<Item = Cell>) -> Option<Self> {
        points.map(Self::point).reduce(Self::union)
    }
    fn width(self) -> i64 {
        self.high.0 - self.low.0 + 1
    }
    fn height(self) -> i64 {
        self.high.1 - self.low.1 + 1
    }
    fn extent(self, axis: usize) -> (i64, i64) {
        if axis == 0 {
            (self.low.0, self.high.0)
        } else {
            (self.low.1, self.high.1)
        }
    }
    fn intersects(self, b: Self) -> bool {
        self.low.0 <= b.high.0 && b.low.0 <= self.high.0 && self.low.1 <= b.high.1 && b.low.1 <= self.high.1
    }
}
#[derive(Clone, Copy)]
struct Slot {
    anchor: usize,
    // Nodes first, then groups, each in semantic declaration order.
    order: usize,
    single_leaf: bool,
    lo: usize,
    hi: usize,
}
struct Items {
    leaves: Vec<Endpoint>,
    slots: BTreeMap<Endpoint, Slot>,
    /// Direct children with their parent, innermost groups first.
    groups: Vec<(Endpoint, Vec<Endpoint>)>,
    variables: usize,
}
impl Items {
    fn new(g: &MeasuredGraph, h: &Hierarchy) -> Self {
        let mut leaves: Vec<_> = g.semantic.nodes.iter().map(|n| Endpoint::Node(n.id)).collect();
        leaves.extend(
            g.semantic
                .groups
                .iter()
                .filter(|g| h[h.scope(Some(g.id))].children.is_empty())
                .map(|g| Endpoint::Group(g.id)),
        );
        let mut slots: BTreeMap<_, _> = leaves
            .iter()
            .enumerate()
            .map(|(i, &e)| {
                (
                    e,
                    Slot {
                        anchor: i,
                        order: i,
                        single_leaf: true,
                        lo: i,
                        hi: i,
                    },
                )
            })
            .collect();
        let mut variables = leaves.len();
        let mut groups = Vec::new();
        for id in h.postorder() {
            let scope = &h[id];
            let Some(group) = scope.group else { continue };
            let e = Endpoint::Group(group);
            // Scope ids follow group declaration order (root is zero).
            let order = g.semantic.nodes.len() + id.0 as usize - 1;
            if let Some(first) = scope.children.first() {
                slots.insert(
                    e,
                    Slot {
                        anchor: slots[first].anchor,
                        order,
                        single_leaf: scope.children.len() == 1 && slots[first].single_leaf,
                        lo: variables,
                        hi: variables + 1,
                    },
                );
                variables += 2;
                groups.push((e, scope.children.clone()));
            } else {
                slots.get_mut(&e).expect("empty group has a leaf slot").order = order;
            }
        }
        Self {
            leaves,
            slots,
            groups,
            variables,
        }
    }
    // A border containing several leaves has no individual service port.
    // Using its first leaf here would overwrite an unrelated side-pair edge.
    fn walk_anchor(&self, e: Endpoint) -> Option<usize> {
        let s = self.slots[&e];
        s.single_leaf.then_some(s.anchor)
    }
    fn bounds(&self, points: &[Cell]) -> BTreeMap<Endpoint, Bounds> {
        let mut bounds: BTreeMap<_, _> = self.leaves.iter().copied().zip(points.iter().copied().map(Bounds::point)).collect();
        for (g, children) in &self.groups {
            let rect = children.iter().map(|e| bounds[e]).reduce(Bounds::union).expect("nonempty group");
            bounds.insert(*g, rect);
        }
        bounds
    }
}
/// One cell per node or empty group. A nonempty group's representative is
/// its first child's anchor; its frame spans all of its descendants.
pub(super) fn derive(graph: &MeasuredGraph, h: &Hierarchy, search_limit: usize) -> Result<BTreeMap<Endpoint, Cell>, LayoutError> {
    let items = Items::new(graph, h);
    let anchors: BTreeMap<_, _> = items.slots.iter().map(|(&e, s)| (e, s.anchor)).collect();
    charge(items.variables + graph.semantic.edges.len() + graph.semantic.align_constraints.len())?;
    let (raw, parts) = walk::positions(graph, &items)?;
    let fans = relations::fans(graph, &items);
    if fans.is_empty() && graph.semantic.groups.is_empty() && graph.semantic.align_constraints.is_empty() {
        return Ok(items.leaves.into_iter().zip(raw).collect());
    }
    let hard = || -> Result<_, LayoutError> {
        let mut base: [Axis; 2] = std::array::from_fn(|axis| {
            let mut initial = vec![0; items.variables];
            for (i, &(x, y)) in raw.iter().enumerate() {
                initial[i] = if axis == 0 { x } else { y };
            }
            Axis::new(initial)
        });
        // Containment bounds are track variables. A single inequality between
        // sibling frames separates every descendant without expanding all pairs.
        for (g, children) in &items.groups {
            let parent = items.slots[g];
            for child in children {
                let child = items.slots[child];
                for axis in &mut base {
                    axis.add(parent.lo, child.lo, 0)?;
                    axis.add(child.hi, parent.hi, 0)?;
                }
            }
        }
        for hint in &graph.semantic.align_constraints {
            if hint.first == hint.second {
                continue;
            }
            let (a, b) = (anchors[&hint.first], anchors[&hint.second]);
            let axis = usize::from(hint.row);
            if !base[axis].equal(a, b)? || !base[1 - axis].add(a, b, 1)? {
                return Err(conflict());
            }
        }
        Ok(base)
    };
    let soft = relations::inferred(graph, &items, &raw, &parts)?;
    let plan = Packing {
        h,
        items: &items,
        wanted: items.bounds(&raw),
        fans: &fans,
        soft: &soft,
    };
    let mut base = hard()?;
    relations::face_groups(graph, h, &items, &mut base)?;
    let points = if let Some(points) = plan.pack(base, None)? {
        points
    } else {
        // An arbitrary direction chosen for an overlap may later exclude
        // every axis for a different pair. Retry from the declared relations;
        // preferred frame directions must also be retractable.
        let mut base = hard()?;
        fences::declared(graph, h, &items, &mut base)?;
        let mut choices = fences::Choices::new(search_limit);
        loop {
            choices.charge(items.variables + soft.len())?;
            if let Some(points) = plan.pack(base.clone(), Some(&mut choices))? {
                break points;
            }
            if !choices.next_branch() {
                return Err(conflict());
            }
        }
    };
    Ok(anchors.into_iter().map(|(e, i)| (e, points[i])).collect())
}
struct Packing<'a> {
    h: &'a Hierarchy,
    items: &'a Items,
    wanted: BTreeMap<Endpoint, Bounds>,
    fans: &'a [relations::Fan],
    soft: &'a [(usize, usize, usize, bool)],
}
impl Packing<'_> {
    fn pack(&self, mut base: [Axis; 2], mut choices: Option<&mut fences::Choices>) -> Result<Option<Vec<Cell>>, LayoutError> {
        let (items, h) = (self.items, self.h);
        loop {
            let mut axes = base.clone();
            for fan in self.fans {
                fan.center(&mut axes)?;
            }
            for &(axis, a, b, equal) in self.soft {
                if equal {
                    axes[axis].equal(a, b)?;
                } else {
                    axes[axis].add(a, b, 1)?;
                }
            }
            let points: Vec<_> = (0..items.leaves.len()).map(|i| (axes[0].position[i], axes[1].position[i])).collect();
            let bounds = items.bounds(&points);
            let mut separated = false;
            for scope in &h.scopes {
                let children = &scope.children;
                let Some(area) = children.iter().map(|e| bounds[e]).reduce(Bounds::union) else {
                    continue;
                };
                // Sweep the longer dimension so disjoint siblings normally need
                // only the next comparison.
                let axis = usize::from(area.height() > area.width());
                let mut sorted = children.clone();
                sorted.sort_by_key(|e| bounds[e].extent(axis).0);
                for (i, &a) in sorted.iter().enumerate() {
                    let ba = bounds[&a];
                    for &b in &sorted[i + 1..] {
                        let bb = bounds[&b];
                        if bb.extent(axis).0 > ba.extent(axis).1 {
                            break;
                        }
                        charge(1)?;
                        if ba.intersects(bb) {
                            if !fences::separate(
                                &mut base,
                                items.slots[&a],
                                items.slots[&b],
                                self.wanted[&a],
                                self.wanted[&b],
                                choices.as_deref_mut(),
                            )? {
                                return Ok(None);
                            }
                            separated = true;
                        }
                    }
                }
            }
            if !separated {
                return Ok(Some(points));
            }
            // Each accepted fence permanently separates one additional pair.
            // Reconsider the inferred relations with these fences in place.
            charge(items.variables + self.soft.len())?;
        }
    }
}
#[cfg(test)]
mod tests;
