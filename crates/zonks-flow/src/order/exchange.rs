//! Chain exchange: two long connectors that swap places twice in the layer
//! order (they cross, run on, and cross back) exchange their transit
//! vertices (and border ports) on the layers between the two crossings,
//! across closed scopes; an exchange stays where the summed score of the
//! scopes it touches drops. Interior windows keep the same segments, so
//! only the two boundary windows (and a parent's links at moved ports)
//! change. It is the ordering's last step, after the greedy switching and
//! the sifting, which would otherwise cross such pairs twice again; a
//! hierarchy's border ports are released for it and held again after.
//!
//! A pair that crosses once and then meets at one end vertex exchanges the
//! run between the crossing and that end alike, where the run is border
//! ports only: the hierarchy sweep enters a child's border-port layer in
//! its parent's order of the outer ends, so two ports whose outer ends tie
//! (two border ports of a sibling leading to one node) keep each other's
//! order on both sides of the parent's window, crossing inside the child
//! (vllm-project__semantic-router__1: a round trip around the shared end).
use super::hierarchy::Nest;
use super::*;

/// A scope's scorer and working state for the exchange.
struct Scope {
    scorer: Scorer,
    pos: IxVec<VertexIx, usize>,
    cache: ScoreCache,
    layer_of: IxVec<VertexIx, usize>,
}

/// One place of a connector's path: its scope, its vertex, and whether that
/// vertex is a closed child the path continues inside.
type Slot = (usize, VertexIx, bool);

/// Exchanges the chains of the connector pairs that cross twice among the
/// `members` (nests of one hierarchy, or a single flat nest), as long as a
/// pass keeps one; each kept where the summed score drops.
pub(super) fn exchange(nests: &mut [Nest], members: &[usize], budget: WorkBudget) -> Result<(), LayoutError> {
    let mut scopes: Vec<Option<Scope>> = (0..nests.len()).map(|_| None).collect();
    for &i in members {
        let g = &nests[i].g;
        let scorer = Scorer::new(g)?;
        let mut layer_of = IxVec::filled(g.nodes.len(), usize::MAX);
        for (li, layer) in g.layers.iter_enumerated() {
            for &v in layer {
                layer_of[v] = li.index();
            }
        }
        scopes[i] = Some(Scope {
            cache: ScoreCache::new(&scorer, g),
            pos: g.positions(),
            scorer,
            layer_of,
        });
    }
    let paths = paths(nests, &scopes, members);
    let vertices: usize = members.iter().map(|&i| nests[i].g.nodes.len()).sum();
    for _ in 0..super::reduce::sweep_limit(budget, vertices).max(1) {
        crate::meter::charge(
            crate::meter::count_units((members.iter()).flat_map(|&i| [nests[i].g.nodes.len(), nests[i].g.links.len()])),
            crate::meter::Stage::Ordering,
        )?;
        let mut changed = false;
        for (a, b) in crossing_pairs(nests, &scopes, members, &paths) {
            let (Some(pa), Some(pb)) = (paths.get(&a), paths.get(&b)) else {
                continue;
            };
            for run in runs(nests, &scopes, pa, pb) {
                changed |= try_run(nests, &mut scopes, &run)?;
            }
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

/// Every connector's path through the members, top to bottom: its vertices
/// in the outermost scope it has links in, a closed child's vertex replaced
/// by the connector's path inside that child. Connectors with two vertices
/// on one layer of a scope are left out.
fn paths(nests: &[Nest], scopes: &[Option<Scope>], members: &[usize]) -> std::collections::HashMap<EdgeId, Vec<Slot>> {
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    // Each connector's vertices per scope.
    let mut parts: BTreeMap<EdgeId, BTreeMap<usize, BTreeSet<VertexIx>>> = BTreeMap::new();
    for &i in members {
        for l in &nests[i].g.links {
            let set = parts.entry(l.edge).or_default().entry(i).or_default();
            set.insert(l.source);
            set.insert(l.target);
        }
    }
    let mut out = HashMap::new();
    'edges: for (edge, by_scope) in parts {
        let mut sorted: BTreeMap<usize, Vec<VertexIx>> = BTreeMap::new();
        for (&i, set) in &by_scope {
            let s = scopes[i].as_ref().expect("a member's scope");
            let mut list: Vec<VertexIx> = set.iter().copied().collect();
            list.sort_by_key(|&v| s.layer_of[v]);
            if list.windows(2).any(|w| s.layer_of[w[0]] == s.layer_of[w[1]]) {
                continue 'edges;
            }
            sorted.insert(i, list);
        }
        let tops: Vec<usize> = (sorted.keys().copied())
            .filter(|&i| nests[i].parent.is_none_or(|p| !sorted.contains_key(&p)))
            .collect();
        let [top] = tops[..] else {
            continue;
        };
        // An explicit stack of (scope, next index) frames.
        let mut path = Vec::new();
        let mut stack = vec![(top, 0usize)];
        while let Some((i, k)) = stack.pop() {
            let Some(&v) = sorted[&i].get(k) else {
                continue;
            };
            stack.push((i, k + 1));
            let child = (nests[i].children.iter())
                .find(|c| c.1 == v)
                .map(|c| c.0)
                .filter(|c| sorted.contains_key(c));
            match child {
                Some(c) => {
                    path.push((i, v, true));
                    stack.push((c, 0));
                }
                None => path.push((i, v, false)),
            }
        }
        out.insert(edge, path);
    }
    out
}

/// The connector pairs whose single-window links cross in two or more
/// windows of the members, each once, in order.
fn crossing_pairs(
    nests: &[Nest],
    scopes: &[Option<Scope>],
    members: &[usize],
    paths: &std::collections::HashMap<EdgeId, Vec<Slot>>,
) -> Vec<(EdgeId, EdgeId)> {
    let mut pairs = Vec::new();
    for &i in members {
        let g = &nests[i].g;
        let s = scopes[i].as_ref().expect("a member's scope");
        let mut windows: Vec<Vec<(f64, f64, EdgeId)>> = vec![Vec::new(); g.layers.len().saturating_sub(1)];
        for (l, link) in g.links.iter().enumerate() {
            let a = s.layer_of[link.source];
            // A connector of one link crosses another once at most: left
            // out, its crossings would only grow the list.
            if s.layer_of[link.target] != a + 1 || paths.get(&link.edge).is_none_or(|p| p.len() < 3) {
                continue;
            }
            windows[a].push((
                s.scorer.end_coordinate(g, &s.pos, l, true),
                s.scorer.end_coordinate(g, &s.pos, l, false),
                link.edge,
            ));
        }
        for mut w in windows {
            w.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.total_cmp(&y.1)));
            // Insertion sort by the lower end: each exchange is one
            // crossing (output-sensitive).
            for k in 1..w.len() {
                let mut j = k;
                while j > 0 && w[j - 1].1 > w[j].1 && w[j - 1].0 < w[j].0 {
                    let (x, y) = (w[j - 1].2, w[j].2);
                    if x != y {
                        pairs.push((x.min(y), x.max(y)));
                    }
                    w.swap(j - 1, j);
                    j -= 1;
                }
            }
        }
    }
    pairs.sort_unstable();
    // Only a pair that crosses twice or more, or once and then shares an
    // end, has a run to exchange.
    (pairs.chunk_by(|x, y| x == y))
        .filter(|run| run.len() >= 2 || shares_end(nests, paths, run[0]))
        .map(|run| run[0])
        .collect()
}

/// Whether connectors `a` and `b` start or end at one vertex (not a
/// closed child they pass), and both pass a border port.
fn shares_end(nests: &[Nest], paths: &std::collections::HashMap<EdgeId, Vec<Slot>>, (a, b): (EdgeId, EdgeId)) -> bool {
    let (Some(pa), Some(pb)) = (paths.get(&a), paths.get(&b)) else {
        return false;
    };
    let same = |x: Option<&Slot>, y: Option<&Slot>| x.zip(y).is_some_and(|(x, y)| x == y && !x.2);
    let ported = |p: &[Slot]| p.iter().any(|&(i, v, _)| is_port(nests, i, v));
    (same(pa.first(), pb.first()) || same(pa.last(), pb.last())) && ported(pa) && ported(pb)
}

/// Whether vertex `v` of nest `i` is a border port.
fn is_port(nests: &[Nest], i: usize, v: VertexIx) -> bool {
    nests[i].g.ports.get(v).copied().unwrap_or(false)
}

/// The runs of shared slots, `(a's vertex, b's vertex)` per slot, where
/// `a` and `b` lie in the other order than on both sides of the run: the
/// exchanges that remove a crossing at each end. Only transits, label
/// vertices and border ports are exchanged.
fn runs(nests: &[Nest], scopes: &[Option<Scope>], a: &[Slot], b: &[Slot]) -> Vec<Vec<(usize, VertexIx, VertexIx)>> {
    let scope = |i: usize| scopes[i].as_ref().expect("a member's scope");
    let key = |&(i, v, _): &Slot| (i, scope(i).layer_of[v]);
    let at: std::collections::HashMap<(usize, usize), usize> = a.iter().enumerate().map(|(k, s)| (key(s), k)).collect();
    // Shared slots in b's order: (scope, a's vertex, b's vertex, sign).
    let shared: Vec<(usize, VertexIx, VertexIx, i8)> = (b.iter())
        .filter_map(|sb| {
            let &ka = at.get(&key(sb))?;
            let (i, va, vb) = (sb.0, a[ka].1, sb.1);
            // A closed child both pass: their places inside it count.
            if va == vb && sb.2 {
                return None;
            }
            let pos = &scope(i).pos;
            let sign = match pos[va].cmp(&pos[vb]) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Greater => 1,
                std::cmp::Ordering::Equal => 0,
            };
            Some((i, va, vb, sign))
        })
        .collect();
    let movable = |i: usize, v: VertexIx| {
        let g = &nests[i].g;
        // A label vertex: no item of its own and the label's size (an open
        // group's anchor has none).
        let node = &g.nodes[v];
        let label = node.original.is_none() && node.size.width > 0.0 && node.size.height > 0.0;
        g.border[v].is_none() && (g.transits.get(v).copied().unwrap_or(false) || g.ports.get(v).copied().unwrap_or(false) || label)
    };
    let groups: Vec<&[(usize, VertexIx, VertexIx, i8)]> = shared.chunk_by(|x, y| x.3 == y.3).collect();
    // The shared end vertex, as the first or the last group: the two
    // connectors meet there in no order, so a run between it and a
    // crossing exchanges that crossing away (the sweeps keep such a run
    // where border ports tie on both sides of a parent's window).
    let end = |k: usize| (k == 0 || k + 1 == groups.len()) && groups[k].len() == 1 && groups[k][0].3 == 0 && groups[k][0].1 == groups[k][0].2;
    let mut out = Vec::new();
    for k in 1..groups.len().saturating_sub(1) {
        let (before, run, after) = (groups[k - 1], groups[k], groups[k + 1]);
        let sign = run[0].3;
        let bounds = |g: &[(usize, VertexIx, VertexIx, i8)], at: usize| g[0].3 == -sign || end(at);
        if sign == 0 || !bounds(before, k - 1) || !bounds(after, k + 1) || (end(k - 1) && end(k + 1)) {
            continue;
        }
        // Up to a shared end, only a run of border ports, which the sweeps
        // order only from their outer ends: other vertices they settle.
        if (end(k - 1) || end(k + 1)) && !run.iter().all(|s| is_port(nests, s.0, s.1) && is_port(nests, s.0, s.2)) {
            continue;
        }
        if run.iter().all(|s| movable(s.0, s.1) && movable(s.0, s.2)) {
            out.push(run.iter().map(|s| (s.0, s.1, s.2)).collect());
        }
    }
    out
}

/// Exchanges `run`'s vertex pairs, kept where the summed score of the
/// scopes it touches (and their parents, at moved ports) drops.
fn try_run(nests: &mut [Nest], scopes: &mut [Option<Scope>], run: &[(usize, VertexIx, VertexIx)]) -> Result<bool, LayoutError> {
    let mut touched: Vec<usize> = run.iter().map(|s| s.0).collect();
    touched.sort_unstable();
    touched.dedup();
    // Parents whose links at a moved port change their places.
    let parents: Vec<usize> = (touched.iter())
        .filter(|&&i| run.iter().any(|s| s.0 == i && nests[i].g.ports.get(s.1).copied().unwrap_or(false)))
        .filter_map(|&i| nests[i].parent)
        .filter(|p| scopes[*p].is_some())
        .collect();
    let mut all = touched.clone();
    all.extend(&parents);
    all.sort_unstable();
    all.dedup();
    let total = |nests: &[Nest], scopes: &mut [Option<Scope>]| -> f64 {
        (all.iter())
            .map(|&i| {
                let s = scopes[i].as_mut().expect("a member's scope");
                s.cache.total(&s.scorer, &nests[i].g, &s.pos)
            })
            .sum()
    };
    let before = total(nests, scopes);
    apply(nests, scopes, run, &touched);
    let after = total(nests, scopes);
    if after < before {
        return Ok(true);
    }
    apply(nests, scopes, run, &touched);
    Ok(false)
}

/// Swaps `run`'s vertex pairs in their layers and moves the parents' links
/// at the `touched` scopes' ports with them (an involution).
fn apply(nests: &mut [Nest], scopes: &mut [Option<Scope>], run: &[(usize, VertexIx, VertexIx)], touched: &[usize]) {
    for &(i, va, vb) in run {
        let s = scopes[i].as_mut().expect("a member's scope");
        let li = LayerIx::new(s.layer_of[va]);
        let layer = &mut nests[i].g.layers[li];
        layer.swap(s.pos[va], s.pos[vb]);
        s.pos.swap(va, vb);
        s.cache.invalidate(&s.scorer, li);
    }
    for &c in touched {
        let Some(p) = nests[c].parent else {
            continue;
        };
        let Some(sc) = scopes[c].as_ref() else {
            continue;
        };
        let (mut moved, mut links) = (Vec::new(), Vec::new());
        for &(v, link, at_source) in &nests[c].outer {
            let width = nests[c].g.layers[LayerIx::new(sc.layer_of[v])].len();
            let at = Some(super::hierarchy::port_fraction(sc.pos[v], width));
            let l = &mut nests[p].g.links[link];
            let port = if at_source { &mut l.source_port } else { &mut l.target_port };
            if *port != at {
                *port = at;
                moved.push(if at_source { l.source } else { l.target });
                links.push(link);
            }
        }
        if moved.is_empty() {
            continue;
        }
        let Some(sp) = scopes[p].as_mut() else {
            continue;
        };
        sp.scorer.reshift_links(&nests[p].g, &links);
        for v in moved {
            sp.cache.invalidate(&sp.scorer, LayerIx::new(sp.layer_of[v]));
        }
    }
}
