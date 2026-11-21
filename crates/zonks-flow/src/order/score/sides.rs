//! Open cluster borders and the links that must detour around them.
use super::*;

pub(super) struct ClusterSide {
    pub(super) cluster: ClusterIx,
    borders: [VertexIx; 4],
    pub(super) passing: Vec<usize>,
}
impl ClusterSide {
    pub(super) fn coordinates(&self, scorer: &Scorer, pos: &IxVec<VertexIx, usize>) -> [f64; 4] {
        self.borders.map(|v| scorer.coordinate(pos, v))
    }
}
pub(super) fn side_crossings((a, b): (f64, f64), [s0, s1, e0, e1]: [f64; 4]) -> usize {
    usize::from((a - s0) * (b - s1) < -EPSILON) + usize::from((a - e0) * (b - e1) < -EPSILON)
}
pub(super) fn cluster_sides(
    g: &Layered,
    adjacent: &[Vec<usize>],
    sides: &mut [Vec<ClusterSide>],
    entering: &mut std::collections::BTreeSet<(EdgeId, ClusterIx)>,
) -> Result<(), LayoutError> {
    // Each layer's clusters (by their start borders' order) with their
    // start and (first) end border.
    let mut boxes: IxVec<LayerIx, Vec<(ClusterIx, VertexIx, VertexIx)>> = IxVec::filled(g.layers.len(), Vec::new());
    let mut end_of = vec![NO_VERTEX; g.clusters.len()];
    // The last layer (plus one) holding each cluster's start border.
    let mut started = vec![0; g.clusters.len()];
    let unpaired = || {
        Err(LayoutError::Internal(Diagnostic::new(
            "cluster-border",
            "A layer holds one of an open group's borders without the other",
        )))
    };
    for (li, layer) in g.layers.iter_enumerated() {
        for &u in layer.iter().rev() {
            if let Some(c) = g.closes(u) {
                end_of[c.index()] = u;
            }
        }
        for &v in layer {
            if let Some(c) = g.opens(v) {
                if end_of[c.index()] == NO_VERTEX {
                    return unpaired();
                }
                started[c.index()] = li.index() + 1;
                boxes[li].push((c, v, end_of[c.index()]));
            }
        }
        for &u in layer {
            if let Some(c) = g.closes(u) {
                if started[c.index()] != li.index() + 1 {
                    return unpaired();
                }
                end_of[c.index()] = NO_VERTEX;
            }
        }
    }
    // An edge's ends are the vertices its links touch once: semantic
    // vertices, or the anchor of an end on an open group, which (as in
    // routing) lies inside the group's ancestors but not the group.
    let mut touches: Vec<(EdgeId, VertexIx)> = (g.links.iter())
        .flat_map(|link| [(link.edge, link.source), (link.edge, link.target)])
        .collect();
    touches.sort_unstable();
    let mut ends = Vec::<(EdgeId, Vec<VertexIx>)>::new();
    for run in touches.chunk_by(|a, b| a == b) {
        let (edge, v) = run[0];
        if run.len() == 1 && g.border[v].is_none() {
            match ends.last_mut() {
                Some((last, list)) if *last == edge => list.push(v),
                _ => ends.push((edge, vec![v])),
            }
        }
    }
    // The clusters an end lies inside: its own cluster's ancestors, and
    // that cluster too unless the end is an anchor.
    let mut inside = std::collections::BTreeMap::<ClusterIx, usize>::new();
    for (edge, list) in &ends {
        let edge = *edge;
        inside.clear();
        for &v in list {
            let mut current = g.cluster[v];
            if g.nodes[v].original.is_none() {
                current = current.and_then(|c| g.parent(c));
            }
            while let Some(c) = current {
                *inside.entry(c).or_default() += 1;
                current = g.parent(c);
            }
        }
        for (&c, &count) in &inside {
            if count == 1 {
                entering.insert((edge, c));
            }
        }
    }
    // Each cluster's box in the window's lower layer.
    let mut below = vec![None; g.clusters.len()];
    for (w, list) in sides.iter_mut().enumerate() {
        for &(c, s1, e1) in boxes[LayerIx::new(w + 1)].iter().rev() {
            below[c.index()] = Some((s1, e1));
        }
        for &(c, s0, e0) in &boxes[LayerIx::new(w)] {
            let Some((s1, e1)) = below[c.index()] else {
                continue;
            };
            let passing = (0..adjacent[w].len())
                .filter(|&k| !entering.contains(&(g.links[adjacent[w][k]].edge, c)))
                .collect();
            list.push(ClusterSide {
                cluster: c,
                borders: [s0, s1, e0, e1],
                passing,
            });
        }
        for &(c, ..) in &boxes[LayerIx::new(w + 1)] {
            below[c.index()] = None;
        }
    }
    Ok(())
}
