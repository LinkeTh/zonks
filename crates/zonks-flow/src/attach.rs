//! Attachments around routing: boundary portals of closed groups, label
//! carriers aligned with their docks, marker envelopes, and the portals of
//! open groups, recorded where the routes cross their boxes.
use crate::{
    diagnostics::*,
    docks::{Docks, EdgeFacts, PortAxis, SceneIndex},
    geometry::*,
    hierarchy::*,
    labels::LabelReservation,
    model::*,
    repair::Repairs,
    route,
    spacing::{PortalFace, portal_end, portal_face, title_margin},
};
use std::collections::BTreeMap;

/// Where the alignment keeps a closed group side's docks, as fractions of
/// the side (`alignment::ports`).
const ALIGNED: (f64, f64) = (0.15, 0.85);

/// What attaching connector ends reads besides the placement: the request,
/// the hierarchy, the edges' routing facts and the round's repairs.
#[derive(Clone, Copy)]
pub(crate) struct Attach<'a> {
    pub(crate) request: &'a LayoutRequest<'a>,
    pub(crate) h: &'a Hierarchy,
    pub(crate) facts: &'a EdgeFacts<'a>,
    pub(crate) repairs: &'a Repairs,
    /// The sides portals face by their layout scope's ranks
    /// (`scope::portal_faces`).
    pub(crate) faces: &'a BTreeMap<PortalId, Side>,
}

/// A candidate's placement, assembled from its layout scopes' geometries:
/// the scene so far, each scope's region, the label reservations, the long
/// connectors' corridors, where edges to open groups dock and each item
/// side's port order (`docks::PortOrders`).
pub(crate) struct Placement<'a> {
    pub(crate) geometries: &'a BTreeMap<ScopeId, crate::scope::ScopeGeometry>,
    pub(crate) scene: LayoutScene,
    pub(crate) regions: BTreeMap<ScopeId, Rect>,
    pub(crate) reservations: BTreeMap<EdgeId, LabelReservation>,
    pub(crate) corridors: BTreeMap<(ScopeId, EdgeId), Vec<Point>>,
    pub(crate) endpoints: BTreeMap<PortalId, (Side, Point)>,
    pub(crate) orders: crate::docks::PortOrders,
}

fn item_rank(scene: &LayoutScene, item: Endpoint) -> i64 {
    match item {
        Endpoint::Node(id) => scene.nodes.iter().find(|n| n.id == id).unwrap().rank,
        Endpoint::Group(id) => scene.groups.iter().find(|n| n.id == id).unwrap().rank,
    }
}
fn item_rect(scene: &LayoutScene, item: Endpoint) -> Rect {
    match item {
        Endpoint::Node(id) => scene.nodes.iter().find(|n| n.id == id).unwrap().bounds,
        Endpoint::Group(id) => scene.groups.iter().find(|n| n.id == id).unwrap().bounds,
    }
}
/// Returns the interior scene index and docks when no portal was placed:
/// the scene is then the one they were built from, and routing reuses them.
pub(crate) fn assign_portals(attach: &Attach<'_>, placement: &mut Placement, align: bool) -> Option<(SceneIndex, Docks)> {
    let Attach {
        request,
        h,
        facts,
        repairs,
        faces,
    } = *attach;
    let Placement {
        geometries,
        scene,
        corridors,
        orders,
        endpoints,
        ..
    } = placement;
    // An edge to an open group itself docks where its layout scope put it.
    for portal in h.portals.iter().filter(|p| h.is_open(p.group)) {
        if let Some(&(side, position)) = endpoints.get(&portal.id) {
            scene.portals.push(PortalPlacement {
                id: portal.id,
                edge: portal.edge,
                group: portal.group,
                side,
                position,
            });
        }
    }
    // Interior docks are known before any portal is placed; anchors use them.
    let index = align.then(|| SceneIndex::new(scene));
    let interior = (index.as_ref()).map(|index| Docks::build(attach, index, corridors, orders));
    if let Some(interior) = &interior {
        face_open_endpoints(attach, scene, interior);
    }
    let mut assignments = Vec::new();
    // Open groups' transit portals are recorded from the routes after routing.
    for portal in h.portals.iter().filter(|p| !h.is_open(p.group)) {
        let group = scene.groups.iter().find(|g| g.id == portal.group).unwrap();
        let parent = h.outer(portal.group);
        // Every other rank gave the portal a face before placement
        // (`scope::portal_faces`), as the placed ranks give it.
        if request.options.placement.is_grid() {
            debug_assert!(
                portal.kind == PortalKind::Transit || {
                    let plan = h.edge_plan(portal.edge).unwrap();
                    let edge = request.graph.semantic_edge(portal.edge).unwrap();
                    crate::scope::grid::requested_face(edge, portal, plan).is_none_or(|side| faces.get(&portal.id) == Some(&side))
                },
                "grid portal {:?} faces away from its requested side",
                portal.id
            );
        } else if let (Some(&face), Some((_, Some(other)))) = (faces.get(&portal.id), portal_end(h, portal)) {
            debug_assert_eq!(
                Some(face),
                match item_rank(scene, other).cmp(&group.rank) {
                    std::cmp::Ordering::Greater => Some(h[parent].direction.outgoing()),
                    std::cmp::Ordering::Less => Some(h[parent].direction.incoming()),
                    std::cmp::Ordering::Equal => None,
                },
                "portal {:?}: the side before placement against the placed ranks",
                portal.id
            );
        }
        // The one portal rule (`spacing::portal_face`); beside the group,
        // the side the parent's port order took (`ScopeGeometry::portal_sides`),
        // which the placed geometry keeps.
        let chosen = geometries.get(&parent).and_then(|g| g.portal_sides.get(&portal.id)).copied();
        let side = match portal_face(h, repairs, faces, portal) {
            PortalFace::Side(side) => side,
            PortalFace::Beside { sides: [low, high], other } => {
                debug_assert_eq!(
                    item_rank(scene, other),
                    group.rank,
                    "portal {:?}: beside its group, its other end shares the group's rank",
                    portal.id
                );
                let (center, own) = (item_rect(scene, other).center(), group.bounds.center());
                let lower = if h[parent].direction.horizontal() {
                    center.y < own.y
                } else {
                    center.x < own.x
                };
                let placed = if lower { low } else { high };
                debug_assert!(
                    chosen.is_none_or(|c| c == placed),
                    "portal {:?}: beside its group on {chosen:?}, placed toward {placed:?}",
                    portal.id
                );
                chosen.unwrap_or(placed)
            }
        };
        // The parent's port order filed the portal where it docks.
        debug_assert!(
            chosen.is_none_or(|c| c == side),
            "portal {:?}: ordered on {chosen:?}, docked on {side:?}",
            portal.id
        );
        assignments.push((portal, side));
    }
    // One authoritative physical point is shared by adjacent scopes. The
    // portals of one side are placed together: their peers, their order and
    // their places are the same for each of them.
    let mut sides = BTreeMap::<(GroupId, Side, bool), Vec<usize>>::new();
    for (i, (portal, side)) in assignments.iter().enumerate() {
        // Invisible edges draw nothing and take no room from the
        // visible ports (the border counts only these, `scope::finish`):
        // they spread among themselves.
        sides.entry((portal.group, *side, facts.visible(portal.edge))).or_default().push(i);
    }
    let mut positions = vec![Point::default(); assignments.len()];
    let mut placed = vec![false; assignments.len()];
    let slot_of: BTreeMap<PortalId, usize> = (assignments.iter().enumerate()).map(|(j, (p, _))| (p.id, j)).collect();
    // Sides whose border ports kept their places, with their peers'
    // assignments and their evenly spread places.
    let mut spreads = Vec::<(GroupId, Side, f64, Vec<(usize, Point)>)>::new();
    for (&(id, side, _), members) in &sides {
        let group = scene.groups.iter().find(|g| g.id == id).unwrap();
        // Parent geometry determines boundary order. The child reroutes against
        // this requested interface; no routed endpoint is moved after the fact.
        let key = |p: &Portal| {
            let scope = h.scope(Some(p.group));
            let parent = h.outer(p.group);
            let external = h[parent]
                .segments
                .iter()
                .find(|s| s.source == Terminal::Boundary(p.id) || s.target == Terminal::Boundary(p.id));
            let (owner, segment) = external.map(|s| (parent, s)).unwrap_or_else(|| {
                (
                    scope,
                    h[scope]
                        .segments
                        .iter()
                        .find(|s| s.source == Terminal::Boundary(p.id) || s.target == Terminal::Boundary(p.id))
                        .unwrap(),
                )
            });
            let other = if segment.source == Terminal::Boundary(p.id) {
                segment.target
            } else {
                segment.source
            };
            let center = h
                .project(owner, other)
                .map(|item| item_rect(scene, item).center())
                .unwrap_or(group.bounds.center());
            let other = if matches!(side, Side::Top | Side::Bottom) {
                (center.x - group.bounds.x) / group.bounds.width
            } else {
                (center.y - group.bounds.y) / group.bounds.height
            };
            crate::scope::portal_side_key(
                &geometries[&scope],
                Some(p.id),
                side,
                other,
                geometries[&owner].box_links.contains(&p.edge),
            )
        };
        // Each key once; the sort is stable, so equal keys keep the
        // assignments' order.
        let mut keyed: Vec<_> = (members.iter()).map(|&i| (key(assignments[i].0), i)).collect();
        keyed.sort_by(|(a, _), (b, _)| a.cmp(b));
        // The parent's own order of the side (`ordering::port_offsets`, the
        // same key with each other end's adjacent vertex, which the
        // ordering counted): an edge to the group itself then docks where
        // the layer order put its connector, not by its other item's centre.
        let parent_order = orders.get(&(h.outer(id), Endpoint::Group(id), side));
        let slots: Option<Vec<usize>> = keyed
            .iter()
            .map(|&(_, i)| parent_order?.iter().position(|e| e.0 == assignments[i].0.edge))
            .collect();
        if let Some(slots) = slots {
            let mut at: Vec<(usize, usize)> = slots.into_iter().zip(0..).collect();
            at.sort();
            keyed = at.into_iter().map(|(_, k)| keyed[k]).collect();
        }
        let peers: Vec<&Portal> = keyed.iter().map(|&(_, i)| assignments[i].0).collect();
        // A border port's place (`ScopeGeometry::border_ports`): the inner
        // corridor runs there.
        let border_port = |p: &Portal| {
            let child = geometries.get(&h.scope(Some(p.group)))?;
            let at = child.border_ports.get(&p.id)?;
            let b = group.bounds;
            Some(Point::new(b.x + at.x * b.width, b.y + at.y * b.height))
        };
        let c = request.options.edge_clearance;
        let horizontal = matches!(side, Side::Top | Side::Bottom);
        let marker_width = peers
            .iter()
            .map(|p| {
                let m = facts.measured(p.edge);
                m.source_marker.width.max(m.target_marker.width)
            })
            .fold(0.0, f64::max);
        // An edge from outside to the group itself ends on the border, above
        // the title band: only a side a connector crosses (a transit, or an
        // edge from the group to a member) keeps the title's hole
        // (`ordering::port_offsets` places it alike).
        let crosses = |p: &&Portal| {
            let at = Terminal::Boundary(p.id);
            p.kind == PortalKind::Transit || !h[h.outer(p.group)].segments.iter().any(|s| s.source == at || s.target == at)
        };
        let title = group.title.filter(|_| side != Side::Top || peers.iter().any(crosses));
        let (usable, axis) = PortAxis::group_side(side, group.bounds, title, c, marker_width);
        let virtual_length = axis.virtual_length();
        let to_virtual = |fraction: f64| axis.to_virtual(fraction);
        let to_real = |fraction: f64| axis.to_real(fraction);
        let separation = c * 2.0 / virtual_length;
        let aligned = if align {
            // Each peer's wanted place on the side (the real fraction, where
            // an anchor gives one) and on the axis beside a top title.
            let fraction = |point: Point| {
                if horizontal {
                    (point.x - usable.x) / usable.width
                } else {
                    (point.y - usable.y) / usable.height
                }
            };
            let places: Vec<(Option<f64>, f64)> = peers
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    // A border port's place: the inner corridor runs there.
                    let real = border_port(p)
                        .or_else(|| portal_anchor(request, h, scene, p, interior.as_ref()))
                        .map(fraction);
                    let wanted = real.map_or(crate::docks::port_fraction(i, peers.len()), to_virtual);
                    (real, wanted)
                })
                .collect();
            // Where each border port's inner end docks, a node on the layer
            // next to the border: beyond it the inner piece would pass the
            // layers' other connectors. A port stays where the dock lies
            // more than a separation away from its outer end's side: the
            // piece outside would run back past its peers' pieces.
            // The group's scope's first and last rank (`inner_dock`), for
            // a side with a border port only.
            let ranks = (index.as_ref())
                .filter(|_| peers.iter().any(|p| border_port(p).is_some()))
                .and_then(|index| {
                    let ranks = h[h.scope(Some(id))].items.iter().map(|i| index.items[i].rank);
                    Some((ranks.clone().min()?, ranks.max()?))
                });
            let docks: Vec<Option<f64>> = (peers.iter())
                .map(|p| {
                    let place = fraction(border_port(p)?);
                    let dock = inner_dock(h, ranks?, index.as_ref(), p, side, interior.as_ref()).map(fraction)?;
                    let away = outer_end(h, index.as_ref(), p)
                        .map(fraction)
                        .is_some_and(|outer| (outer - place) * (dock - place) < 0.0);
                    (!away || (dock - place).abs() <= separation).then_some(dock)
                })
                .collect();
            let docked = onto_docks(&places, &docks, separation, virtual_length, to_virtual, to_real);
            let wanted: Vec<f64> = places.iter().map(|&(_, w)| w).collect();
            let spacing = separation + marker_width / virtual_length;
            // Border ports keep their places (on their inner docks' lines
            // where those fit, else as placed) where those fit the side as
            // they are (on it, beside a top title, their lines apart); the
            // peers without a place (an edge to the group itself has no
            // inner end) take free slots between or beside them. Where they
            // do not fit, every peer moves the least to fit (an even spread
            // would take each inner corridor off its portal).
            let kept = peers
                .iter()
                .any(|p| border_port(p).is_some())
                .then(|| {
                    let scale = if horizontal { usable.width } else { usable.height } / virtual_length;
                    // A grid places each border port alone (`scope::grid`'s
                    // `portal_point`): kept places there also clear the
                    // markers of edges ending on the group itself (fuzz
                    // derived-grid seed 737, authored cells 5889).
                    let border_marker = (peers.iter())
                        .filter(|p| request.options.placement != crate::model::Placement::Layered && p.kind == PortalKind::GroupEndpoint)
                        .map(|p| {
                            let (e, m) = (request.graph.semantic_edge(p.edge).expect("validated edge"), facts.measured(p.edge));
                            let at = Endpoint::Group(p.group);
                            let source = if e.source == at { m.source_marker.width } else { 0.0 };
                            let target = if e.target == at { m.target_marker.width } else { 0.0 };
                            source.max(target)
                        })
                        .fold(0.0, f64::max);
                    let kept_apart = separation + border_marker / virtual_length;
                    let keep = |places: &[(Option<f64>, f64)]| keep_border_places(places, kept_apart, spacing, scale, to_real);
                    keep(&docked)
                        .or_else(|| keep(&places))
                        .or_else(|| nearest_border_places(&docked, spacing))
                })
                .flatten();
            if kept.is_some() {
                let even = (keyed.iter().enumerate())
                    .map(|(slot, &(_, i))| {
                        let f = to_real(crate::docks::port_fraction(slot, peers.len()));
                        (i, side.point(usable, f))
                    })
                    .collect();
                spreads.push((id, side, marker_width, even));
            }
            kept.or_else(|| crate::alignment::ports(&wanted, ALIGNED.0, ALIGNED.1, spacing))
        } else {
            None
        };
        let mut fractions: Vec<f64> = (0..peers.len())
            .map(|slot| aligned.as_ref().map_or(crate::docks::port_fraction(slot, peers.len()), |f| f[slot]))
            .collect();
        if align {
            // An edge to the group itself from a sibling box on the next
            // layer (no corridor, no label between them) docks on the line
            // of its other portal where that one is placed already and the
            // line keeps the side's order and spacing: placement aligned
            // the two boxes by predicted slots, which their places rarely
            // match, and the connector would jog. The line may lie as near
            // a corner as docking puts a free peer (`ALIGNED`,
            // `nearest_border_places`), as the other portal may: on a short
            // side `spacing` reaches further in than that.
            let spacing = separation + marker_width / virtual_length;
            for slot in 0..peers.len() {
                let p = peers[slot];
                let parent = h.outer(p.group);
                // Only an end on the group itself: a transit's inner piece runs to its place.
                if p.kind != PortalKind::GroupEndpoint || boundary_segment(h, h.scope(Some(p.group)), p.id).is_some() {
                    continue;
                }
                let Some(segment) = boundary_segment(h, parent, p.id) else {
                    continue;
                };
                let other = if segment.source == Terminal::Boundary(p.id) {
                    segment.target
                } else {
                    segment.source
                };
                let Terminal::Boundary(q) = other else {
                    continue;
                };
                let Some(&j) = slot_of.get(&q) else {
                    continue;
                };
                if !placed[j]
                    || assignments[j].1 != side.opposite()
                    || facts.measured(p.edge).label.is_some()
                    || corridors.get(&(parent, p.edge)).is_some_and(|c| !c.is_empty())
                {
                    continue;
                }
                let at = if horizontal { positions[j].x } else { positions[j].y };
                let real = if horizontal {
                    (at - usable.x) / usable.width
                } else {
                    (at - usable.y) / usable.height
                };
                if !(0.0..=1.0).contains(&real) {
                    continue;
                }
                let f = to_virtual(real);
                let low = if slot == 0 {
                    spacing.min(ALIGNED.0)
                } else {
                    fractions[slot - 1] + spacing
                };
                let high = fractions.get(slot + 1).map_or((1.0 - spacing).max(ALIGNED.1), |&next| next - spacing);
                if (low - EPSILON..=high + EPSILON).contains(&f) && (to_real(f) - real).abs() <= EPSILON {
                    fractions[slot] = f;
                }
            }
        }
        for (slot, &(_, i)) in keyed.iter().enumerate() {
            positions[i] = side.point(usable, to_real(fractions[slot]));
            placed[i] = true;
        }
    }
    // The parent sized the gap beyond a side for the places its ordering
    // predicted (`ordering::port_offsets`), an even spread where it predicts
    // no border-port place (the ports' places as the child left them,
    // `position::track_demand`, which a kept place can leave onto a dock's
    // line): where the kept places need more tracks than that gap
    // holds, and the even spread needs fewer, take the spread.
    // Only connectors to the next layer's items cross that one gap.
    for (id, side, marker, even) in spreads {
        let c = request.options.edge_clearance;
        let horizontal = matches!(side, Side::Top | Side::Bottom);
        let cross = |p: Point| if horizontal { p.x } else { p.y };
        let along = |p: Point| if horizontal { p.y } else { p.x };
        let Some(index) = index.as_ref() else {
            continue;
        };
        let ends: Option<Vec<(Point, bool, Endpoint)>> = (even.iter())
            .map(|&(i, _)| outer_dock(h, interior.as_ref(), &slot_of, &positions, assignments[i].0))
            .collect();
        let Some(ends) = ends else {
            continue;
        };
        let own = index.items[&Endpoint::Group(id)].rank;
        let rank = |e: &Endpoint| index.items.get(e).map(|item| item.rank);
        let next = rank(&ends[0].2);
        // A side beside the group (other ends on its own rank) crosses no
        // channel gap: the planner takes only connectors between two layers.
        let adjacent = next.is_some_and(|next| {
            next != own
                && ends.iter().all(|(_, _, e)| rank(e) == Some(next))
                && !(h[h.outer(id)].items.iter())
                    .filter_map(rank)
                    .any(|r| (own.min(next) + 1..own.max(next)).contains(&r))
        });
        if !adjacent {
            continue;
        }
        let others: Vec<Point> = ends.iter().map(|&(p, _, _)| p).collect();
        // A node's dock follows a lone port placed toward it (`docks`): its
        // place is only an estimate, trusted where several tracks are at stake.
        let estimated = ends.iter().any(|&(_, node, _)| node);
        let outward = |p: Point, o: Point| (along(o) - along(p)) * sign(side) > 0.0;
        if !(even.iter().zip(&others)).all(|(&(i, _), &o)| outward(positions[i], o)) {
            continue;
        }
        let band = (even.iter().zip(&others))
            .map(|(&(i, _), &o)| (along(o) - along(positions[i])).abs())
            .fold(f64::INFINITY, f64::min)
            - 4.0 * c
            - marker;
        let demand = |places: Vec<Point>| {
            let pairs: Vec<(f64, f64)> = (places.iter().zip(&others)).map(|(&p, &o)| (cross(p), cross(o))).collect();
            crate::channel::demand(&pairs, c)
        };
        let kept = demand(even.iter().map(|&(i, _)| positions[i]).collect());
        let spread = demand(even.iter().map(|&(_, p)| p).collect());
        let fits = |tracks: usize| tracks == 0 || (tracks + 1) as f64 * c * crate::channel::TRACK_SPACING <= band + EPSILON;
        if !fits(kept) && spread < kept && (!estimated || kept > 1) {
            for (i, p) in even {
                positions[i] = p;
            }
        }
    }
    for (&(portal, side), position) in assignments.iter().zip(positions) {
        scene.portals.push(PortalPlacement {
            id: portal.id,
            edge: portal.edge,
            group: portal.group,
            side,
            position,
        });
    }
    index.zip(interior).filter(|_| scene.portals.is_empty())
}

/// The places of a closed group side's peers (virtual fractions, in their
/// docking order) where its border ports keep theirs, or `None`. `places`
/// holds each peer's real place where it has one and its wanted virtual
/// place. The peers with a place must fit as they are: on the side
/// (`to_real` maps back from the virtual axis, beside a top title),
/// `separation` apart. The peers without one share each free run of the
/// axis (between two kept places, or between one and the side's end)
/// evenly, `spacing` apart from each other and from the kept places; where
/// a run is too short, `None`. The end runs reach the side's ends, so a
/// free slot can lie as little as `spacing` from a corner, where the
/// alignment (`alignment::ports`) keeps its docks within [0.15, 0.85]:
/// deterministic all the same, on the side and clear of a top title. Kept
/// places are `separation` apart on the side itself: `scale` (the side's
/// length over the virtual axis's) turns their real gap into virtual units,
/// so two ports either side of a top title are as far apart as the title
/// holds them, not as close as its hole collapses them.
pub(crate) fn keep_border_places(
    places: &[(Option<f64>, f64)],
    separation: f64,
    spacing: f64,
    scale: f64,
    to_real: impl Fn(f64) -> f64,
) -> Option<Vec<f64>> {
    let fixed = (places.iter()).filter(|&&(real, _)| real.is_some()).map(|&(_, wanted)| wanted);
    let fits = places
        .iter()
        .all(|&(real, wanted)| real.is_none_or(|r| (0.0..=1.0).contains(&r) && (to_real(wanted) - r).abs() <= EPSILON))
        && (fixed.clone().zip(fixed.skip(1))).all(|(a, b)| (to_real(b) - to_real(a)) * scale >= separation - EPSILON);
    if !fits {
        return None;
    }
    let mut out: Vec<f64> = places.iter().map(|&(_, wanted)| wanted).collect();
    let mut run_start = 0;
    let mut low = 0.0;
    for i in 0..=places.len() {
        let high = match places.get(i) {
            Some(&(None, _)) => continue,
            Some(&(Some(_), wanted)) => wanted,
            None => 1.0,
        };
        let count = i - run_start;
        if count > 0 {
            let step = (high - low) / (count + 1) as f64;
            if step < spacing - EPSILON {
                return None;
            }
            for (k, slot) in out[run_start..i].iter_mut().enumerate() {
                *slot = low + step * (k + 1) as f64;
            }
        }
        low = high;
        run_start = i + 1;
    }
    Some(out)
}

/// The places of a closed group side's peers where `keep_border_places`
/// finds no room for them as they are: the peers without a place share
/// their free runs evenly, then every peer moves the least
/// (`alignment::ports`) to lie `spacing` apart on the axis. A crowded run
/// shifts its neighbours a little; the other border ports stay on their
/// inner corridors instead of the whole side spreading anew. The docks keep
/// within the alignment's [0.15, 0.85] (`ALIGNED`), widened only to the
/// border places themselves: a peer without a place does not move into a
/// corner.
pub(crate) fn nearest_border_places(places: &[(Option<f64>, f64)], spacing: f64) -> Option<Vec<f64>> {
    let fixed = places.iter().filter(|p| p.0.is_some()).map(|&(_, wanted)| wanted);
    let lowest = fixed.clone().fold(ALIGNED.0, f64::min);
    let highest = fixed.fold(ALIGNED.1, f64::max);
    let mut preferred: Vec<f64> = places.iter().map(|&(_, wanted)| wanted).collect();
    let mut run_start = 0;
    let mut low = lowest;
    for i in 0..=places.len() {
        let high = match places.get(i) {
            Some(&(None, _)) => continue,
            Some(&(Some(_), wanted)) => wanted,
            None => highest,
        };
        let step = (high - low) / (i - run_start + 1) as f64;
        for (k, slot) in preferred[run_start..i].iter_mut().enumerate() {
            *slot = low + step * (k + 1) as f64;
        }
        low = high;
        run_start = i + 1;
    }
    crate::alignment::ports(&preferred, lowest, highest, spacing)
}

/// Moves each edge to an open group itself along the group's border to
/// where its other end, a node outside, docks facing it: placement puts the
/// endpoint beside the group's members, which can leave a straight
/// connector a jog short of it. The endpoint keeps its marker and a
/// clearance inside the border (below a side title band, beside a top
/// title), and its marker's and a neighbouring endpoint's (either role's,
/// the wider) a clearance each apart from the group's other endpoints on
/// that side.
fn face_open_endpoints(attach: &Attach<'_>, scene: &mut LayoutScene, interior: &Docks) {
    let Attach { request, h, facts, .. } = *attach;
    let c = request.options.edge_clearance;
    let across = |side: Side, p: Point| {
        if matches!(side, Side::Top | Side::Bottom) { p.x } else { p.y }
    };
    for k in 0..scene.portals.len() {
        let portal = scene.portals[k].clone();
        let at = Terminal::Boundary(portal.id);
        let Some(segment) = h
            .scopes
            .iter()
            .flat_map(|scope| &scope.segments)
            .find(|s| s.source == at || s.target == at)
        else {
            continue;
        };
        // The other end's role.
        let source = segment.target == at;
        if !matches!(segment.terminal(source), Terminal::Item(Endpoint::Node(_))) {
            continue;
        }
        let Some(end) = interior.get(segment, source) else {
            continue;
        };
        let Some(group) = scene.groups.iter().find(|g| g.id == portal.group) else {
            continue;
        };
        let (g, p) = (group.bounds, end.dock.point);
        let beyond = match portal.side {
            Side::Left => p.x < g.x,
            Side::Right => p.x > g.right(),
            Side::Top => p.y < g.y,
            Side::Bottom => p.y > g.bottom(),
        };
        if end.side != portal.side.opposite() || !beyond {
            continue;
        }
        let width = facts.marker(portal.edge, !source).width;
        let margin = width / 2.0 + c;
        let to = across(portal.side, p);
        let (low, high) = match portal.side {
            Side::Top | Side::Bottom => (g.x, g.right()),
            Side::Left | Side::Right => (group.title.map_or(g.y, |t| t.bottom() + 2.0 * c), g.bottom()),
        };
        let beside_title = portal.side != Side::Top
            || group.title.is_none_or(|t| {
                let m = title_margin(c, Some(width));
                to < t.x - m || to > t.right() + m
            });
        let apart = scene.portals.iter().all(|q| {
            let other = facts.marker(q.edge, true).width.max(facts.marker(q.edge, false).width);
            q.id == portal.id
                || q.group != portal.group
                || q.side != portal.side
                || (across(q.side, q.position) - to).abs() >= margin + other / 2.0 + c
        });
        if to >= low + margin && to <= high - margin && beside_title && apart {
            let position = &mut scene.portals[k].position;
            match portal.side {
                Side::Top | Side::Bottom => position.x = to,
                Side::Left | Side::Right => position.y = to,
            }
        }
    }
}

/// The places of a side's peers (as in [`keep_border_places`]) with each
/// border port whose inner end docks off it (`docks`, real fractions) moved
/// onto that dock's line, in their order, where that keeps it `separation`
/// from its placed neighbours, or within a pixel of that line (`length`, the
/// virtual axis's): the dock follows that far (`docks::align_facing`). The
/// inner piece then runs straight to the border; the piece outside bends
/// where the port's place would have made it bend too, or straightens.
pub(crate) fn onto_docks(
    places: &[(Option<f64>, f64)],
    docks: &[Option<f64>],
    separation: f64,
    length: f64,
    to_virtual: impl Fn(f64) -> f64,
    to_real: impl Fn(f64) -> f64,
) -> Vec<(Option<f64>, f64)> {
    let mut out = places.to_vec();
    for k in 0..out.len() {
        let (Some(real), Some(dock)) = (out[k].0, docks[k]) else {
            continue;
        };
        let wanted = to_virtual(dock);
        let (place, after) = (to_virtual(real), out[k + 1..].iter().find(|p| p.0.is_some()));
        let low = out[..k]
            .iter()
            .rev()
            .find(|p| p.0.is_some())
            .map_or(f64::NEG_INFINITY, |p| p.1 + separation);
        let high = after.map_or(f64::INFINITY, |p| p.1 - separation);
        // A dock under a top title's band has no line beside it.
        if low > high || !(0.0..=1.0).contains(&dock) || (to_real(wanted) - dock).abs() > EPSILON {
            continue;
        }
        let target = wanted.clamp(low, high);
        let real = to_real(target);
        // Toward the dock only, onto the side beside a top title.
        if (target - wanted).abs() * length > 1.0 || (target - place) * (wanted - place) <= 0.0 || (to_virtual(real) - target).abs() > EPSILON {
            continue;
        }
        out[k] = (Some(real), target);
    }
    out
}

/// Where a closed group's portal's inner end docks: a node in the group's
/// own scope on its first rank (the portal on the incoming `side`) or its
/// last (the outgoing side), or `None`.
fn inner_dock(
    h: &Hierarchy,
    (first, last): (i64, i64),
    index: Option<&SceneIndex>,
    portal: &Portal,
    side: Side,
    interior: Option<&Docks>,
) -> Option<Point> {
    let scope = h.scope(Some(portal.group));
    let at = Terminal::Boundary(portal.id);
    let segment = boundary_segment(h, scope, portal.id)?;
    let source = segment.target == at;
    let Terminal::Item(inner @ Endpoint::Node(_)) = segment.terminal(source) else {
        return None;
    };
    let edge = if side == h[scope].direction.incoming() { first } else { last };
    (edge == index?.items[&inner].rank)
        .then(|| interior?.get(segment, source).map(|end| end.dock.point))
        .flatten()
}

/// +1 where a side's outward normal points down the axis along it, else -1.
fn sign(side: Side) -> f64 {
    if matches!(side, Side::Bottom | Side::Right) { 1.0 } else { -1.0 }
}

/// Where `portal`'s connector in its group's parent ends at its other end
/// (a closed group's portal as placed so far, or a node's dock), whether
/// that is a node's, and the item.
fn outer_dock(
    h: &Hierarchy,
    interior: Option<&Docks>,
    slot_of: &BTreeMap<PortalId, usize>,
    positions: &[Point],
    portal: &Portal,
) -> Option<(Point, bool, Endpoint)> {
    let parent = h.outer(portal.group);
    let at = Terminal::Boundary(portal.id);
    let segment = boundary_segment(h, parent, portal.id)?;
    let source = segment.target == at;
    let term = segment.terminal(source);
    let item = h.project(parent, term)?;
    let point = match term {
        Terminal::Boundary(q) => slot_of.get(&q).map(|&j| positions[j]),
        Terminal::Item(Endpoint::Node(_)) => interior?.get(segment, source).map(|e| e.dock.point),
        Terminal::Item(_) => None,
    }?;
    Some((point, matches!(term, Terminal::Item(_)), item))
}

/// The segment of `scope` that ends at `portal`.
fn boundary_segment(h: &Hierarchy, scope: ScopeId, portal: PortalId) -> Option<&ScopeSegment> {
    let at = Terminal::Boundary(portal);
    h[scope].segments.iter().find(|s| s.source == at || s.target == at)
}
/// The center of the item a closed group's portal's outer end is in its
/// parent's scope, or `None`.
fn outer_end(h: &Hierarchy, index: Option<&SceneIndex>, portal: &Portal) -> Option<Point> {
    let parent = h.outer(portal.group);
    let at = Terminal::Boundary(portal.id);
    let segment = boundary_segment(h, parent, portal.id)?;
    let other = if segment.source == at { segment.target } else { segment.source };
    let item = h.project(parent, other)?;
    Some(index?.rect(item).center())
}
/// Prefer the interior endpoint's departure/arrival lane over the group's center.
fn portal_anchor(request: &LayoutRequest<'_>, h: &Hierarchy, scene: &LayoutScene, portal: &Portal, interior: Option<&Docks>) -> Option<Point> {
    if !request.graph.semantic_edge(portal.edge)?.visible {
        return None;
    }
    let scope = h.scope(Some(portal.group));
    let segment = boundary_segment(h, scope, portal.id)?;
    let source = segment.target == Terminal::Boundary(portal.id);
    let edge = h.edge_plan(portal.edge)?;
    let endpoint = if source { edge.segments.first()? } else { edge.segments.last()? };
    let term = if source { endpoint.source } else { endpoint.target };
    if matches!(term, Terminal::Item(Endpoint::Node(_))) {
        interior?.get(endpoint, source).map(|end| end.dock.stub)
    } else {
        let other = if source { segment.source } else { segment.target };
        h.project(scope, other).map(|item| item_rect(scene, item).center())
    }
}
pub(crate) fn align_labels(attach: &Attach<'_>, placement: &mut Placement, docks: &Docks, index: &SceneIndex, markers: &[(EdgeId, Rect)]) {
    let Attach { request, h, facts, .. } = *attach;
    let Placement {
        scene,
        regions,
        reservations,
        corridors,
        ..
    } = placement;
    let c = request.options.edge_clearance;
    // Declaration order keeps conflicts between nearby labels deterministic.
    let order: Vec<_> = scene.labels.iter().map(|l| l.edge).collect();
    // Each label scope's connector stubs in its frame (`forced_in_front`),
    // built once: the docks do not move here.
    let mut stubs: BTreeMap<ScopeId, Vec<Stubs>> = BTreeMap::new();
    // And its connectors' sketches (`sketch`), each kept up to date as its
    // label moves.
    let mut sketches: BTreeMap<ScopeId, Sketches> = BTreeMap::new();
    // And its items' boxes, in item order: the items do not move here.
    let mut item_rects: BTreeMap<ScopeId, Vec<(Endpoint, Rect)>> = BTreeMap::new();
    // The markers' boxes, indexed: they do not move here.
    let marker_index = crate::spatial::Index::new(markers.iter().map(|&(_, r)| r).collect());
    // Every label's envelope grown by a clearance, in `reservations`'
    // order, kept up to date as labels move.
    let mut envelopes: Vec<(EdgeId, Rect)> = reservations.values().map(|r| (r.edge, r.envelope.inflate(c))).collect();
    for edge in order {
        // An invisible edge's label keeps its label vertex: it has no docks.
        if !facts.visible(edge) {
            continue;
        }
        let label = reservations[&edge].clone();
        let Some(segment) = h.edge_plan(edge).and_then(|e| e.segments.iter().find(|s| s.scope == label.scope)) else {
            continue;
        };
        // A loop's label stays beside its node rather than on a dock line.
        if h.project(segment.scope, segment.source) == h.project(segment.scope, segment.target) {
            continue;
        }
        let a = docks.dock(segment, true);
        let b = docks.dock(segment, false);
        let horizontal = (label.carrier_start.y - label.carrier_end.y).abs() < EPSILON;
        let mut best = (label.clone(), vec![], None);
        let stubs = stubs.entry(label.scope).or_insert_with(|| scope_stubs(h, docks, label.scope));
        let blocked = |l: &LabelReservation| forced_in_front(h, stubs, segment, l, c);
        let items = &*item_rects
            .entry(label.scope)
            .or_insert_with(|| h[label.scope].items.iter().map(|&item| (item, index.rect(item))).collect());
        let sketches = sketches.entry(label.scope).or_insert_with(|| {
            let mut all = Sketches::new(h[label.scope].direction, c);
            for s in h[label.scope].segments.iter().filter(|s| s.source != s.target) {
                let carrier = reservations.get(&s.edge).filter(|r| r.scope == label.scope);
                let corridor = corridors.get(&(label.scope, s.edge));
                if let Some(points) = sketch(docks, s, corridor, carrier) {
                    all.add(s.edge, &points);
                }
            }
            all.sort();
            all
        });
        let crossings = |own: &[Point]| sketches.crossings(own, edge);
        let corridor = corridors.get(&(segment.scope, edge));
        // The crossings where the label stands are counted once a move
        // is weighed against them.
        let mut score = (None, blocked(&label), crate::alignment::label_cost(&label, a, b, c));
        let conflicts = |own: Option<&[Point]>| own.map_or(0, |own| sketches.bend_conflicts(own, edge));
        let conflicting = conflicts(sketch(docks, segment, corridor, Some(&label)).as_deref());
        // The label stays in its owner's box and out of other boxes.
        let owner = h.edge_plan(edge).unwrap().owner;
        let hosts = crate::border::LabelHosts::new(h, owner);
        for point in [a.stub, b.stub] {
            let delta = if horizontal {
                Point::new(0.0, point.y - label.envelope.center().y)
            } else {
                Point::new(point.x - label.envelope.center().x, 0.0)
            };
            let proposal = label.translated(delta);
            let rect = proposal.envelope.inflate(c);
            if !regions[&owner].contains_rect(rect)
                || scene
                    .groups
                    .iter()
                    .any(|g| hosts.excludes(g.id, g.bounds, proposal.envelope, c))
                // Closed child groups are boxes too: `excludes` above.
                || items
                    .iter()
                    .filter(|(item, _)| matches!(item, Endpoint::Node(_)))
                    .any(|(_, r)| r.inflate(c).overlaps(rect))
                || scene
                    .groups
                    .iter()
                    .any(|g| g.title_band(c).is_some_and(|t| t.overlaps(rect)))
                || envelopes.iter().any(|&(other, r)| other != edge && r.overlaps(rect))
                || marker_index.query(rect, |i| markers[i].1.overlaps(rect))
                // Labels share their item rank with the dummies passing
                // them: nor onto another connector's dummy, which its lane
                // would have to leave.
                || corridors
                    .range((label.scope, EdgeId(0))..)
                    .take_while(|((s, _), _)| *s == label.scope)
                    .any(|(&(_, e), points)| e != edge && points.iter().any(|&p| rect.contains(p)))
            {
                continue;
            }
            // The corridor between the dock and the label moves with it.
            let follow = corridor_follows(h, scene, items, reservations, corridors, markers, (segment.scope, edge), &label, delta, c);
            // A label whose corridor cannot follow stays: moved without
            // it, its connector would be planned as a chain through the
            // carrier or searched through it, which costs crossings and
            // most of a dense layout's route search.
            let Some(follow) = follow else {
                continue;
            };
            let mut moved = corridor.cloned();
            if let Some(points) = moved.as_mut() {
                for &i in &follow {
                    points[i] = points[i].translated(delta);
                }
            }
            let own = sketch(docks, segment, moved.as_ref(), Some(&proposal));
            // Fewer crossings with the scope's other connectors first (a
            // label moved across their lines turns its connector across
            // them twice), then fewer neighbours forced in front of the
            // label, then the shorter connector.
            let cost = (
                own.as_deref().map_or(0, crossings),
                blocked(&proposal),
                crate::alignment::label_cost(&proposal, a, b, c),
            );
            let standing = *score
                .0
                .get_or_insert_with(|| sketch(docks, segment, corridor, Some(&label)).map_or(0, |own| crossings(&own)));
            // A bend moved into a gap where other connectors bend across the
            // same span needs a track the gap's size did not count.
            if conflicts(own.as_deref()) > conflicting {
                continue;
            }
            if cost.0 > standing || cost.0 == standing && (cost.1 > score.1 || cost.1 == score.1 && cost.2 + EPSILON >= score.2) {
                continue;
            }
            best = (proposal, follow, own);
            score = (Some(cost.0), cost.1, cost.2);
        }
        let (best, follow, own) = best;
        if let Some(own) = own {
            sketches.0.retain(|piece| piece.edge != edge);
            sketches.3.retain(|bend| bend.1 != edge);
            sketches.add(edge, &own);
            sketches.sort();
        }
        if let Some(points) = corridors.get_mut(&(segment.scope, edge)) {
            for i in follow {
                points[i] = points[i].translated(Point::new(best.envelope.x - label.envelope.x, best.envelope.y - label.envelope.y));
            }
        }
        scene.labels.iter_mut().find(|l| l.edge == edge).unwrap().bounds = best.envelope;
        for entry in envelopes.iter_mut().filter(|e| e.0 == edge) {
            entry.1 = best.envelope.inflate(c);
        }
        reservations.insert(edge, best);
    }
}
/// A connector of a label's scope as straight lines through its stubs and,
/// between them, its corridor or else its label's carrier: an estimate of
/// its course through the layers (a label moved across the flow takes its
/// connector with it), or `None` when an end is not docked.
fn sketch(docks: &Docks, s: &ScopeSegment, corridor: Option<&Vec<Point>>, label: Option<&LabelReservation>) -> Option<Vec<Point>> {
    let (a, b) = (docks.get(s, true)?.dock.stub, docks.get(s, false)?.dock.stub);
    let mut points = vec![a];
    match (corridor, label) {
        // A reversed connector meets its corridor's and its carrier's far
        // end first: both run along the layers.
        (Some(corridor), _) if !corridor.is_empty() => {
            let (first, last) = (corridor[0], corridor[corridor.len() - 1]);
            if a.distance(first) + b.distance(last) <= a.distance(last) + b.distance(first) {
                points.extend(corridor);
            } else {
                points.extend(corridor.iter().rev());
            }
        }
        (_, Some(l)) => {
            let (near, far) = if a.distance(l.carrier_start) <= a.distance(l.carrier_end) {
                (l.carrier_start, l.carrier_end)
            } else {
                (l.carrier_end, l.carrier_start)
            };
            points.extend([near, far]);
        }
        _ => {}
    }
    points.push(b);
    Some(points)
}

/// The segments of a scope's sketches, by their left end, with the
/// scope's direction and the clearance, and the bending ones' spans by
/// their start across the flow (`bend_conflicts`).
struct Sketches(Vec<Piece>, Direction, f64, Vec<(Spans, EdgeId)>);

struct Piece {
    edge: EdgeId,
    from: Point,
    to: Point,
    /// Left, top, right and bottom.
    bounds: [f64; 4],
}

/// A piece's span across the flow and its span along it, in the scope's frame.
type Spans = ((f64, f64), (f64, f64));

fn bounds(p: Point, q: Point) -> [f64; 4] {
    [p.x.min(q.x), p.y.min(q.y), p.x.max(q.x), p.y.max(q.y)]
}

impl Sketches {
    fn new(d: Direction, c: f64) -> Self {
        Self(vec![], d, c, vec![])
    }
    fn add(&mut self, edge: EdgeId, points: &[Point]) {
        let (d, c) = (self.1, self.2);
        for w in points.windows(2) {
            self.0.push(Piece {
                edge,
                from: w[0],
                to: w[1],
                bounds: bounds(w[0], w[1]),
            });
            if let Some(spans) = Self::bending(d, c, w[0], w[1]) {
                self.3.push((spans, edge));
            }
        }
    }
    /// The spans of the piece `p`-`q` across and along the flow when it
    /// runs more than a clearance across it.
    fn bending(d: Direction, c: f64, p: Point, q: Point) -> Option<Spans> {
        let (a, b) = (crate::channel::to_frame(d, p), crate::channel::to_frame(d, q));
        let (x, along) = ((a.0.min(b.0), a.0.max(b.0)), (a.1.min(b.1), a.1.max(b.1)));
        (x.1 - x.0 > c).then_some((x, along))
    }
    fn sort(&mut self) {
        self.0.sort_by(|a, b| a.bounds[0].total_cmp(&b.bounds[0]));
        self.3.sort_by(|a, b| a.0.0.0.total_cmp(&b.0.0.0));
    }
    /// Crossings of `own` with the other connectors' sketches.
    fn crossings(&self, own: &[Point], edge: EdgeId) -> usize {
        let mut count = 0;
        for w in own.windows(2) {
            let a = bounds(w[0], w[1]);
            let end = self.0.partition_point(|piece| piece.bounds[0] <= a[2]);
            for piece in &self.0[..end] {
                let b = piece.bounds;
                if piece.edge != edge && b[2] >= a[0] && a[1] <= b[3] && b[1] <= a[3] {
                    count += usize::from(crate::geometry::segments_cross(w[0], w[1], piece.from, piece.to));
                }
            }
        }
        count
    }
    /// The other connectors' pieces that bend in the same rank gap as a
    /// bending piece of `own` and overlap it across the flow: each pair
    /// needs a track of its own there, which the gap was sized without
    /// when a moved label shifts the bend into it.
    fn bend_conflicts(&self, own: &[Point], edge: EdgeId) -> usize {
        let mut count = 0;
        for w in own.windows(2) {
            let Some((x, along)) = Self::bending(self.1, self.2, w[0], w[1]) else {
                continue;
            };
            // An overlap across the flow starts before `x` ends.
            let end = self.3.partition_point(|bend| bend.0.0.0 < x.1);
            for &((y, other), _) in self.3[..end].iter().filter(|bend| bend.1 != edge) {
                let overlap = |a: (f64, f64), b: (f64, f64)| a.0.max(b.0) < a.1.min(b.1);
                count += usize::from(overlap(x, y) && overlap(along, other));
            }
        }
        count
    }
}

/// The other connectors of the label's scope that pass it along the flow
/// and are forced in front of it across their own connector's line: an
/// end of theirs lies across the label (within a clearance, as the channel
/// planner sees it), so the track must turn before the label (or after it)
/// on that end's side, and their span reaches past the carrier's line, so
/// that track crosses the labeled connector there.
fn forced_in_front(h: &Hierarchy, stubs: &[Stubs], own: &ScopeSegment, label: &LabelReservation, c: f64) -> usize {
    let d = h[label.scope].direction;
    let frame = |p: Point| crate::channel::to_frame(d, p);
    let env = label.envelope.inflate(c);
    let (p, q) = (frame(Point::new(env.x, env.y)), frame(Point::new(env.right(), env.bottom())));
    let (lo, hi) = (p.0.min(q.0), p.0.max(q.0));
    let (first, last) = (p.1.min(q.1), p.1.max(q.1));
    let line = frame(label.carrier_start).0;
    (stubs.iter())
        .filter(|(edge, _, _)| *edge != own.edge)
        .map(|&(_, u, v)| (u, v))
        .filter(|(u, v)| u.1.min(v.1) <= first && u.1.max(v.1) >= last)
        .filter(|(u, v)| u.0.min(v.0) < line - EPSILON && u.0.max(v.0) > line + EPSILON)
        .filter(|(u, v)| [u.0, v.0].iter().any(|&x| x > lo + EPSILON && x < hi - EPSILON))
        .count()
}

/// A connector of a label's scope with the stubs of its source and target
/// ends in the scope's frame (`channel::to_frame`).
type Stubs = (EdgeId, (f64, f64), (f64, f64));

/// The connectors of `scope` that are no loops and are docked at both
/// ends, with their stubs (`forced_in_front`), in segment order.
fn scope_stubs(h: &Hierarchy, docks: &Docks, scope: ScopeId) -> Vec<Stubs> {
    let d = h[scope].direction;
    let frame = |p: Point| crate::channel::to_frame(d, p);
    (h[scope].segments.iter())
        .filter(|s| s.source != s.target)
        .filter_map(|s| Some((s.edge, frame(docks.get(s, true)?.dock.stub), frame(docks.get(s, false)?.dock.stub))))
        .collect()
}

/// The corridor points of `key` that move with `label` shifted by `delta`
/// across the flow towards a dock, or `None` when the corridor cannot
/// follow. The label vertex always moves. The other points must share one
/// column: they stay
/// when it is the new one; when it is the label's old one they move,
/// provided nothing lies between the two columns along their way (items,
/// other labels and corridors, title bands, markers, an open group's
/// border), so the connector keeps its order. Moved to a dock's line
/// without its corridor, a long connector's lane would no longer run
/// through its carrier and routing would search it freely.
#[expect(clippy::too_many_arguments)]
fn corridor_follows(
    h: &Hierarchy,
    scene: &LayoutScene,
    items: &[(Endpoint, Rect)],
    reservations: &BTreeMap<EdgeId, LabelReservation>,
    corridors: &BTreeMap<(ScopeId, EdgeId), Vec<Point>>,
    markers: &[(EdgeId, Rect)],
    key: (ScopeId, EdgeId),
    label: &LabelReservation,
    delta: Point,
    c: f64,
) -> Option<Vec<usize>> {
    let Some(corridor) = corridors.get(&key) else {
        return Some(vec![]);
    };
    let scope = &h[key.0];
    let d = scope.direction;
    let frame = |p: Point| crate::channel::to_frame(d, p);
    let (x_old, p0) = frame(label.carrier_start);
    let p1 = frame(label.carrier_end).1;
    let x_new = frame(label.carrier_start.translated(delta)).0;
    let (lo, hi) = (p0.min(p1), p0.max(p1));
    let mut follow = vec![];
    let mut section = vec![];
    for (i, &p) in corridor.iter().enumerate() {
        let (x, along) = frame(p);
        if along >= lo - EPSILON && along <= hi + EPSILON {
            follow.push(i);
        } else {
            section.push((i, x, along));
        }
    }
    let Some(&(_, column, _)) = section.first() else {
        return Some(follow);
    };
    if section.iter().any(|s| (s.1 - column).abs() > EPSILON) {
        return None;
    }
    if (column - x_new).abs() <= EPSILON {
        return Some(follow);
    }
    if (column - x_old).abs() > EPSILON {
        return None;
    }
    let first = section.iter().map(|s| s.2).fold(lo, f64::min);
    let last = section.iter().map(|s| s.2).fold(hi, f64::max);
    let (left, right) = (x_old.min(x_new) - c, x_old.max(x_new) + c);
    let crosses = |r: Rect| {
        let (p, q) = (frame(Point::new(r.x, r.y)), frame(Point::new(r.right(), r.bottom())));
        p.0.max(q.0) > left && p.0.min(q.0) < right && p.1.max(q.1) > first && p.1.min(q.1) < last
    };
    let within = |r: Rect| {
        let (p, q) = (frame(Point::new(r.x, r.y)), frame(Point::new(r.right(), r.bottom())));
        p.0.min(q.0) <= left && p.0.max(q.0) >= right && p.1.min(q.1) <= first && p.1.max(q.1) >= last
    };
    let segment = |a: Point, b: Point| Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
    let blocked = items.iter().any(|&(_, r)| crosses(r))
        || reservations
            .values()
            .any(|r| r.edge != label.edge && r.scope == key.0 && crosses(r.envelope))
        || corridors
            .iter()
            .filter(|((s, e), _)| *s == key.0 && *e != key.1)
            .any(|(_, points)| points.iter().any(|&p| crosses(segment(p, p))) || points.windows(2).any(|w| crosses(segment(w[0], w[1]))))
        || scene
            .groups
            .iter()
            .any(|g| g.title_band(c).is_some_and(crosses) || h.is_open(g.id) && crosses(g.bounds) && !within(g.bounds))
        || markers.iter().any(|&(_, r)| crosses(r));
    if blocked {
        return None;
    }
    follow.extend(section.iter().map(|s| s.0));
    follow.sort_unstable();
    Some(follow)
}
/// Every semantic endpoint's marker envelope, keyed by its edge.
pub(crate) fn marker_envelopes(h: &Hierarchy, docks: &Docks, facts: &EdgeFacts<'_>, clearance: f64) -> Vec<(EdgeId, Rect)> {
    // Every visible end with its dock, side and item: a marker crowded by
    // another dock on its side keeps no clearance margin.
    let mut ends = Vec::new();
    for edge in &h.edges {
        if !facts.visible(edge.edge) {
            continue;
        }
        for (segment, source) in [(&edge.segments[0], true), (edge.segments.last().unwrap(), false)] {
            if let Some(end) = docks.get(segment, source) {
                ends.push((edge.edge, source, end));
            }
        }
    }
    // The ends on each item's side, in their order above.
    let mut sides = BTreeMap::<(Endpoint, Side), Vec<usize>>::new();
    for (i, (_, _, end)) in ends.iter().enumerate() {
        if let Some(item) = end.item {
            sides.entry((item, end.side)).or_default().push(i);
        }
    }
    let mut markers = Vec::new();
    for (i, &(edge, source, end)) in ends.iter().enumerate() {
        let marker = facts.marker(edge, source);
        let Some(bounds) = route::marker_bounds(end.dock.point, end.dock.stub, marker) else {
            continue;
        };
        let peers = end.item.and_then(|item| sides.get(&(item, end.side)));
        let others: Vec<Point> = (peers.into_iter().flatten())
            .filter(|&&j| j != i && (ends[j].0, ends[j].1) != (edge, source))
            .map(|&j| ends[j].2.dock.point)
            .collect();
        let across_x = matches!(end.side, Side::Top | Side::Bottom);
        let crowded = crate::docks::crowded(end.dock.point, marker.width, &others, clearance, across_x);
        let margin = if crowded { 0.0 } else { clearance };
        let mut envelope = route::marker_envelope(bounds, end.dock.point, route::delta(end.dock.point, end.dock.stub), margin);
        // Only a stacking marker lets packed neighbours into its arrowhead.
        if crowded && marker.stacks {
            let along = |p: &Point| if across_x { p.x } else { p.y };
            envelope = crate::docks::packed_envelope(envelope, end.dock.point, others.iter().map(along), across_x);
        }
        markers.push((edge, envelope));
    }
    markers
}
/// Whether `end` lies inside `group` (a group encloses itself).
fn encloses(graph: &MeasuredGraph, group: GroupId, end: Endpoint) -> bool {
    let mut current = match end {
        Endpoint::Node(id) => graph.semantic.nodes.iter().find(|n| n.id == id).unwrap().parent,
        Endpoint::Group(id) => Some(id),
    };
    while let Some(g) = current {
        if g == group {
            return true;
        }
        current = graph.semantic.groups.iter().find(|x| x.id == g).unwrap().parent;
    }
    false
}
/// An open group's portals are where the routes actually cross its box. A
/// route must cross each open group holding exactly one of its ends once.
pub(crate) fn record_open_portals(
    request: &LayoutRequest<'_>,
    h: &Hierarchy,
    scene: &mut LayoutScene,
    index: &SceneIndex,
) -> Result<(), LayoutError> {
    for portal in &h.portals {
        let scope = &h[h.scope(Some(portal.group))];
        if !scope.open || portal.kind != PortalKind::Transit {
            continue;
        }
        let r = index.rect(Endpoint::Group(portal.group));
        let placement = match scene.edges.iter().find(|e| e.id == portal.edge) {
            Some(route) => {
                let mut hits = crate::border::hits(r, &route.points);
                // Two segments meeting on the border hit it at one point.
                hits.dedup_by(|a, b| a.0.distance(b.0) <= EPSILON);
                let [(position, side)] = hits[..] else {
                    let mut d = Diagnostic::new(
                        "open-group-crossing",
                        format!("A route crosses an open group's border {} times instead of once", hits.len()),
                    );
                    d.edge = Some(portal.edge);
                    d.scope = Some(scope.layout);
                    return Err(LayoutError::SearchExhausted(d));
                };
                (side, position)
            }
            // An invisible edge has no route: its portal faces along the flow.
            None => {
                let semantic = request.graph.semantic_edge(portal.edge).unwrap();
                let leaving = encloses(request.graph, portal.group, semantic.source);
                let direction = h[scope.layout].direction;
                let side = if leaving { direction.outgoing() } else { direction.incoming() };
                (side, side.point(r, 0.5))
            }
        };
        scene.portals.push(PortalPlacement {
            id: portal.id,
            edge: portal.edge,
            group: portal.group,
            side: placement.0,
            position: placement.1,
        });
    }
    Ok(())
}
