//! Straighten a connector whose individually routed group crossings take it
//! past its destination and back. Trial both docking tracks with all of the
//! route's transit portals in their new positions.
use super::*;

impl Stairs {
    pub(crate) fn has_detour(p: &[Point]) -> bool {
        p.len() >= 6
            && same_direction(crate::route::delta(p[0], p[1]), crate::route::delta(p[p.len() - 2], p[p.len() - 1]))
            && p.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>() > p[0].distance(p[p.len() - 1]) + EPSILON
    }

    /// A shorter two-bend route on its first or last transverse track.
    /// The docking segments can only grow, retaining their marker stubs.
    pub(crate) fn shorten_detour(&mut self, scene: &LayoutScene, k: usize, edges: &[&Edge]) -> Option<(Vec<Point>, MovedPortals)> {
        let route = &scene.edges[k];
        let p = &route.points;
        let edge = edges[k];
        if !matches!((edge.source, edge.target), (Endpoint::Node(a), Endpoint::Node(b)) if a != b) {
            return None;
        }
        let (a, z) = (p[0], p[p.len() - 1]);
        let vertical = (a.x - p[1].x).abs() <= EPSILON;
        // All shared borders then have one axis. A verified crossing can move
        // between them without comparing the peer's entire portal chain.
        if self
            .portals
            .get(route.id)
            .any(|x| matches!(scene.portals[x].side, Side::Top | Side::Bottom) != vertical)
        {
            return None;
        }
        let corner = |dock: Point, track: Point| {
            if vertical {
                Point::new(dock.x, track.y)
            } else {
                Point::new(track.x, dock.y)
            }
        };
        'tracks: for track in [p[1], p[p.len() - 2]] {
            let points = [a, corner(a, track), corner(z, track), z];
            if points[1].distance(points[2]) <= EPSILON || !on_segment(p[1], a, points[1]) || !on_segment(p[p.len() - 2], z, points[2]) {
                continue;
            }
            // The open bands along the legs can miss a peer that turns away
            // exactly at the new elbow, which would look like a junction.
            let turn = if track == p[1] { points[2] } else { points[1] };
            let room = segment_bounds(turn, turn).inflate(self.clearance);
            if scene
                .edges
                .iter()
                .enumerate()
                .any(|(j, peer)| j != k && peer.points.windows(2).any(|w| room.intersects_segment(w[0], w[1])))
            {
                continue;
            }
            let mut moved = vec![];
            let mut exempt = [vec![], vec![], vec![]];
            for x in self.portals.get(route.id) {
                let portal = &scene.portals[x];
                let g = self.groups.get(portal.group).next()?;
                let hits = crate::border::hits(scene.groups[g].bounds, &points);
                let [(to, side)] = hits.as_slice() else { continue 'tracks };
                if *side != portal.side {
                    continue 'tracks;
                }
                let Some(run) = points.windows(2).position(|w| on_segment(*to, w[0], w[1])) else {
                    continue 'tracks;
                };
                exempt[run].push((g, *side));
                if to.distance(portal.position) > EPSILON {
                    moved.push((x, *to));
                }
            }
            if moved.is_empty() {
                continue;
            }
            let mut crossed = vec![];
            for (i, w) in points.windows(2).enumerate() {
                let terminal = [Some(edge.source), None, Some(edge.target)][i];
                if self.blocked(k, w[0], w[1], terminal, &exempt[i], &mut crossed, None) {
                    continue 'tracks;
                }
            }
            crossed.sort_unstable();
            crossed.dedup();
            let mut relocated = vec![];
            for j in crossed {
                let other = &scene.edges[j];
                let after = route_crossings(&points, &other.points);
                if after > route_crossings(p, &other.points) {
                    continue 'tracks;
                }
                // Independent connectors can move an existing crossing across a
                // border. Siblings retain their port order at shared endpoints.
                if after > 0
                    && [edge.source, edge.target]
                        .iter()
                        .all(|&end| end != edges[j].source && end != edges[j].target)
                {
                    relocated.push(other.id);
                }
            }
            relocated.sort_unstable();
            if moved.iter().all(|&(x, to)| {
                let g = self.groups.get(scene.portals[x].group).next().expect("indexed group");
                self.portal_fits(scene, x, g, to, |y, _| relocated.binary_search(&scene.portals[y].edge).is_ok())
            }) {
                self.added.extend(points.windows(2).map(|w| (k, w[0], w[1])));
                return Some((points.to_vec(), moved));
            }
        }
        None
    }
}
