//! Resolving overlapping sibling frames along one of the two axes.
use super::*;

/// A cross-scope row already forces its enclosing siblings apart on x:
/// their y extents both contain that row. Columns likewise require a y fence.
pub(super) fn declared(graph: &MeasuredGraph, h: &Hierarchy, items: &Items, axes: &mut [Axis; 2]) -> Result<(), LayoutError> {
    let parents: BTreeMap<_, _> = h.scopes.iter().flat_map(|s| s.children.iter().map(move |&e| (e, s.id))).collect();
    let tree = crate::ancestry::Tree::new(|s: crate::ScopeId| h[s].parent);
    for hint in &graph.semantic.align_constraints {
        if hint.first == hint.second {
            continue;
        }
        let (a, b) = (parents[&hint.first], parents[&hint.second]);
        if a == b {
            continue;
        }
        let owner = tree.common_ancestor(a, b);
        let sibling = |e, from| tree.below(from, owner).last().map_or(e, |id| Endpoint::Group(h.group_of(id)));
        let a = items.slots[&sibling(hint.first, a)];
        let b = items.slots[&sibling(hint.second, b)];
        if !axes[usize::from(!hint.row)].add(a.hi, b.lo, 1)? {
            return Err(conflict());
        }
    }
    Ok(())
}

/// Replay a branch from the hard constraints, keeping one byte per fence.
/// Starting at the last unfinished choice avoids keeping a whole axis graph
/// for every alternative. The caller's grid search budget bounds replays.
pub(super) struct Choices {
    path: Vec<u8>,
    depth: usize,
    remaining: usize,
}
impl Choices {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            path: Vec::new(),
            depth: 0,
            remaining: limit,
        }
    }
    pub(super) fn charge(&mut self, n: usize) -> Result<(), LayoutError> {
        self.remaining = self.remaining.checked_sub(n).ok_or_else(|| {
            LayoutError::BudgetExhausted(Diagnostic::new("grid-fence-budget", "Sibling grid placement exhausted its search budget"))
        })?;
        charge(n)
    }
    fn start(&self) -> u8 {
        self.path.get(self.depth).copied().unwrap_or(0)
    }
    fn record(&mut self, choice: u8) {
        if let Some(slot) = self.path.get_mut(self.depth) {
            *slot = choice;
        } else {
            self.path.push(choice);
        }
        self.depth += 1;
    }
    fn failed(&mut self) {
        self.path.truncate(self.depth);
    }
    pub(super) fn next_branch(&mut self) -> bool {
        self.depth = 0;
        while let Some(choice) = self.path.last_mut() {
            if *choice < 3 {
                *choice += 1;
                return true;
            }
            self.path.pop();
        }
        false
    }
}

pub(super) fn separate(
    base: &mut [Axis; 2],
    a: Slot,
    b: Slot,
    ba: Bounds,
    bb: Bounds,
    mut choices: Option<&mut Choices>,
) -> Result<bool, LayoutError> {
    let preference = |axis| {
        let ((a0, a1), (b0, b1)) = (ba.extent(axis), bb.extent(axis));
        ((b0 - a1).max(a0 - b1), b0 + b1 >= a0 + a1)
    };
    let axis = usize::from(preference(1).0 > preference(0).0);
    let skip = choices.as_deref().map_or(0, Choices::start);
    let mut i = 0;
    for reverse in [false, true] {
        for axis in [axis, 1 - axis] {
            let option = i;
            i += 1;
            if option < skip {
                continue;
            }
            if let Some(c) = choices.as_deref_mut() {
                c.charge(1)?;
            }
            let (first, last) = if preference(axis).1 != reverse { (a, b) } else { (b, a) };
            if base[axis].add(first.hi, last.lo, 1)? {
                if let Some(c) = choices {
                    c.record(option);
                }
                return Ok(true);
            }
        }
    }
    if let Some(c) = choices {
        c.failed();
    }
    Ok(false)
}
