//! The architecture side-pair walk and its disconnected spatial maps.
use super::*;
use std::collections::VecDeque;

pub(super) type Cell = (i64, i64);

/// The displacement in SVG coordinates; a repeated side gives no placement.
fn step(a: Side, b: Side) -> Option<Cell> {
    if a == b {
        return None;
    }
    let unit = |s| -> Cell {
        match s {
            Side::Right => (1, 0),
            Side::Left => (-1, 0),
            Side::Bottom => (0, 1),
            Side::Top => (0, -1),
        }
    };
    let (ax, ay) = unit(a);
    let (bx, by) = unit(b);
    Some(((ax - bx).signum(), (ay - by).signum()))
}

struct Neighbor {
    sides: (Side, Side),
    target: usize,
    step: Cell,
}

/// Positions and spatial component IDs in leaf order. Sides are keyed as an
/// ordered pair: a later edge with the same pair replaces its neighbor,
/// retaining the pair's original place in the breadth-first traversal.
pub(super) fn positions(graph: &MeasuredGraph, items: &Items) -> Result<(Vec<Cell>, Vec<usize>), LayoutError> {
    let leaves = items.leaves.len();
    let mut neighbors: Vec<Vec<Neighbor>> = (0..leaves).map(|_| Vec::new()).collect();
    for e in &graph.semantic.edges {
        let (Some(sa), Some(sb)) = (e.source_side, e.target_side) else {
            continue;
        };
        let (Some(a), Some(b)) = (items.walk_anchor(e.source), items.walk_anchor(e.target)) else {
            continue;
        };
        if a == b {
            continue;
        }
        for (u, v, from, to) in [(a, b, sa, sb), (b, a, sb, sa)] {
            let Some(d) = step(from, to) else { continue };
            let list = &mut neighbors[u];
            if let Some(old) = list.iter_mut().find(|p| p.sides == (from, to)) {
                old.target = v;
            } else {
                list.push(Neighbor {
                    sides: (from, to),
                    target: v,
                    step: d,
                });
            }
        }
    }
    let mut cells = vec![(0, 0); leaves];
    let mut directions = vec![(1, 0); leaves];
    let mut visited = vec![false; leaves];
    let mut component = vec![usize::MAX; leaves];
    let mut parts = Vec::new();
    for root in 0..leaves {
        if visited[root] {
            continue;
        }
        let id = parts.len();
        let mut members = Vec::new();
        let mut queue = VecDeque::from([root]);
        let mut taken = BTreeSet::new();
        component[root] = id;
        while let Some(u) = queue.pop_front() {
            let (dx, dy) = directions[u];
            let (mut x, mut y) = cells[u];
            while !taken.insert((x, y)) {
                charge(1)?;
                x += dx;
                y += dy;
            }
            cells[u] = (x, y);
            visited[u] = true;
            members.push(u);
            for p in &neighbors[u] {
                if !visited[p.target] {
                    // Give an already queued neighbor its later relation.
                    cells[p.target] = (x + p.step.0, y + p.step.1);
                    directions[p.target] = p.step;
                    if component[p.target] != id {
                        component[p.target] = id;
                        queue.push_back(p.target);
                    }
                }
            }
        }
        let bounds = Bounds::of(members.iter().map(|&i| cells[i])).expect("component root");
        parts.push((members, bounds));
    }
    // Independent parts inside one containment component occupy shelves.
    // Translation leaves all of a part's rows, columns and neighbors intact.
    let area: i64 = parts
        .iter()
        .map(|(_, b)| b.width().saturating_mul(b.height()))
        .fold(0, i64::saturating_add);
    let width = area.isqrt().max(parts.iter().map(|(_, b)| b.width()).max().unwrap_or(0));
    let (mut x, mut y, mut shelf) = (0, 0, 0);
    for (members, b) in parts {
        if x > 0 && x + b.width() > width {
            x = 0;
            y += shelf;
            shelf = 0;
        }
        for i in members {
            cells[i].0 += x - b.low.0;
            cells[i].1 += y - b.low.1;
        }
        x += b.width();
        shelf = shelf.max(b.height());
    }
    Ok((cells, component))
}
