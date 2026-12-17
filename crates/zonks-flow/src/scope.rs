//! Placement of one layout scope: its items, the open groups it lays out
//! inline, label vertices and long-edge corridors, in phases that hand typed
//! results to each other:
//!
//! 1. [`ranked`]: arcs from segments and constraints, feedback selection, ranks.
//! 2. [`layer`]: the layered working graph (anchors for edges to open groups,
//!    label vertices, sparse long-edge links, open-group border vertices).
//! 3. [`order`]: crossing reduction and port offsets.
//! 4. [`coordinates`]: compaction across the flow, widened under group titles.
//! 5. [`along`]: positions along the flow, with gaps and group reservations.
//! 6. [`content`], [`labels`] and [`finish`]: the scope's geometry.
//!
//! Closed groups and their borders: a layout scope is
//! ranked before its closed children are placed, which fixes the side each
//! of their portals faces ([`portal_faces`]). A child's portal whose edge
//! runs against the child's flow docks its inner end like a feedback end
//! (`spacing::inward`). Once a child is placed, its portals' inner ends give
//! their places along its border ([`ScopeGeometry::ports`]): the parent's
//! ordering counts crossings there with nested groups
//! (`order::Link::source_port`; shared layers keep a group's centre, see
//! `layering::layer`), its docks
//! order their ends by them (`ordering::port_offsets`), and portal
//! assignment keeps that order (`attach::assign_portals`). Ports a child
//! cannot tell apart (one inner end) follow the parent's order of their
//! other ends.
//!
//! Border ports (nested groups): a closed group's own transit
//! portal on a side along its flow is a zero-size vertex in a layer of its
//! own before the first rank or after the last, with the usual long-edge
//! links to its inner end (`layering::border_ports`). The sweeps order the
//! ports with everything else and the order trace carries them (they are
//! working vertices like any other); placement spaces them by their lines
//! (`Layered::ports`); along the flow the border layer lies on the border
//! and takes only the room its stubs need beyond the padding
//! (`position::along`); across it the content spans the ports, so a side of
//! border ports reserves no further room where docking keeps their places
//! (`finish`); its places are the portals' (`port_points`,
//! `attach::assign_portals`), and routing plans the corridor from the
//! portal like any long connector's (`routing::plan::border_end`). A linked
//! child orders its ports in one sweep with its parent's order of their
//! other ends (`scope::hierarchy_traces`).
use crate::recorder::{Recorded, Stamp};
use crate::{
    diagnostics::*,
    docks::{PortAxis, PortSpec},
    geometry::*,
    hierarchy::*,
    ix::{IxVec, LayerIx, VertexIx},
    labels::LabelReservation,
    model::*,
    order::{Border, ClusterIx, Layered, Link, Separation, WorkNode},
    place, rank,
    repair::Repairs,
    select::CandidateSpec,
    spacing::{self, title_margin},
};
use std::collections::{BTreeMap, BTreeSet};

mod content;
mod finish;
pub(crate) mod grid;
mod hierarchy;
pub(crate) use hierarchy::{hierarchy_sweep, hierarchy_traces};
mod layering;
mod ordering;
mod orders;
mod position;
mod ranking;

use content::content;
use finish::{finish, labels};
use layering::{layer, owns_label};
use ordering::{order, ports};
use orders::OrderInput;
pub(crate) use orders::Orders;
use position::{along, coordinates};
use ranking::{ranked, ranks_ahead};

/// A child (node or closed group) a layout scope placed: its box, rank and
/// position in its layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlacedChild {
    pub(crate) item: Endpoint,
    pub(crate) bounds: Rect,
    pub(crate) rank: i64,
    pub(crate) order: usize,
}

/// Where an edge to an open group itself docks on the group's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PortalEnd {
    pub(crate) portal: PortalId,
    pub(crate) side: Side,
    pub(crate) point: Point,
}

/// The anchor vertex of an edge end on an open group's box.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    vertex: VertexIx,
    cluster: ClusterIx,
    /// Whether it docks on the box's top (start) side.
    top: bool,
    portal: PortalId,
    marker: f64,
}

/// A border port (`layering::border_ports`): the vertex of one of a closed
/// group's own transit portals, in the layer before its first rank
/// (`start`, the incoming side) or after its last.
#[derive(Clone, Copy, Debug)]
struct BorderPort {
    vertex: VertexIx,
    portal: PortalId,
    start: bool,
    /// Held only because its inner end is a closed child, whose port
    /// placement estimates (`Layered::held_ports`).
    estimated: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScopeGeometry {
    pub(crate) size: Size,
    pub(crate) children: Vec<PlacedChild>,
    pub(crate) labels: Vec<LabelReservation>,
    pub(crate) title: Option<Rect>,
    pub(crate) corridors: BTreeMap<EdgeId, Vec<Point>>,
    /// Open groups placed by this layout scope: box, title, rank and order.
    pub(crate) groups: Vec<OpenGroup>,
    /// Where edges to an open group itself dock on its box.
    pub(crate) endpoints: Vec<PortalEnd>,
    /// Each item side's ports in the order coordinate assignment aligned
    /// them, for the sides whose opposite ends placement knows (`ports`):
    /// docking keeps it (`docks::PortOrders`).
    pub(crate) port_order: PortOrder,
    /// The side the port order filed each closed child's portal on
    /// (`ordering::port_offsets`, by `spacing::portal_face`): beside a
    /// child, the side toward its other end in the layer order, which
    /// docking takes (`attach::assign_portals`).
    pub(crate) portal_sides: PortalSides,
    /// The order of a closed child's side by its ends' other ends alone
    /// (`OuterOrder`, nested groups only): the order the child's border
    /// ports take from the hierarchy sweep.
    pub(crate) outer_order: OuterOrder,
    /// Sibling box links assigned to the outer slot in this alignment.
    pub(crate) box_links: BTreeSet<EdgeId>,
    /// Where this group's transit portals leave it, as known once its
    /// content is placed: each portal's inner end (its item's centre, or
    /// the port of a closed child it continues through), as a fraction of
    /// the group's box on each axis. The
    /// parent counts crossings at these places (`order::Link::source_port`)
    /// and docks the portals in their order (`attach::assign_portals`).
    pub(crate) ports: BTreeMap<PortalId, Point>,
    /// The portals whose place a border port fixed
    /// (`layering::border_ports`), at that place as a fraction of the box
    /// (in `ports` too: a linked group has its parent's direction, so a
    /// border port faces the parent's incoming or outgoing side): the inner
    /// layout runs a corridor to it, so portal assignment puts the portal
    /// there where it can (`attach::assign_portals`).
    pub(crate) border_ports: BTreeMap<PortalId, Point>,
    /// The crossings of the scope's layer orders as the ordering counts
    /// them (`order::scored`, long links interpolated, cluster-side
    /// detours left out): what a solve is screened by before it is routed
    /// (`engine::solve::solve_unchecked`).
    pub(crate) order_crossings: usize,
    /// The root of the hierarchy whose sweep ordered the scope
    /// (`hierarchy_traces`), if one did: a repair round reuses the scope only
    /// while no member of that hierarchy is dirty (`engine::solve::place`).
    pub(crate) swept_root: Option<ScopeId>,
    /// What placing the scope recorded (feature `attribution`).
    pub(crate) record: Recorded<crate::attribution::ScopeRecord>,
}

/// The initial order of a closed group's portals on one side. Placement
/// (`ordering::port_offsets`) refines a mixed nested side once its outside
/// approaches are known. Docking (`attach::assign_portals`) takes the
/// parent's exact order where available and otherwise uses this key.
/// First comes the portal's inner place along the side
/// ([`ScopeGeometry::ports`]: its border port's place where it has one,
/// else its inner end's), then `other`: its other end's place along the
/// side, a fraction of the group's box like the inner place. A portal
/// without an inner place (an edge to the group itself, or a portal facing
/// a side along the parent's flow) takes `other` for both. In a rightward
/// alignment a parallel box link follows the member ports at both ends.
pub(crate) fn portal_side_key(group: &ScopeGeometry, portal: Option<PortalId>, side: Side, other: f64, between_groups: bool) -> PortalSideKey {
    let inner = portal
        .and_then(|p| group.ports.get(&p))
        .map(|at| if matches!(side, Side::Top | Side::Bottom) { at.x } else { at.y });
    PortalSideKey {
        between_groups,
        inner: inner.unwrap_or(other),
        other,
    }
}

/// [`portal_side_key`]'s key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PortalSideKey {
    between_groups: bool,
    inner: f64,
    other: f64,
}

impl PortalSideKey {
    /// Keep the outer slot last, then order peers by inner place and other end.
    pub(crate) fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.between_groups
            .cmp(&other.between_groups)
            .then(self.inner.total_cmp(&other.inner))
            .then(self.other.total_cmp(&other.other))
    }
}

/// Each working vertex's port fractions, by edge and end.
type PortFractions = BTreeMap<(usize, EdgeId, bool), f64>;
/// An item side's ports in order: (edge, whether its source end).
pub(crate) type PortOrder = BTreeMap<(Endpoint, Side), Vec<(EdgeId, bool)>>;
/// The side each closed child's portal was filed on (`ScopeGeometry::portal_sides`).
type PortalSides = BTreeMap<PortalId, Side>;
/// Each item side's port order and whether it is exact: a side with an end
/// whose other end is no item of the scope is not (`port_offsets`).
type SideOrders = BTreeMap<(Endpoint, Side), (Vec<(EdgeId, bool)>, bool)>;
/// Each closed child's side's ends ordered by their other ends' keys alone
/// (`ordering::port_offsets`; the port order puts the child's own inner
/// places first, `portal_side_key`).
pub(crate) type OuterOrder = BTreeMap<(Endpoint, Side), Vec<OuterEnd>>;
/// One end at a closed child's side (`OuterOrder`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OuterEnd {
    pub(crate) edge: EdgeId,
    /// Its key ties with the next end's: only declaration order puts the
    /// two so.
    pub(crate) tied: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OpenGroup {
    pub(crate) id: GroupId,
    pub(crate) bounds: Rect,
    pub(crate) title: Option<Rect>,
    pub(crate) rank: i64,
    pub(crate) order: usize,
}
impl OpenGroup {
    pub(crate) fn translated(&self, p: Point) -> Self {
        Self {
            bounds: self.bounds.translated(p),
            title: self.title.map(|t| t.translated(p)),
            ..self.clone()
        }
    }
}

/// What every phase reads.
#[derive(Clone, Copy)]
struct Scope<'a> {
    request: &'a LayoutRequest<'a>,
    /// Orders reduced so far in this layout.
    orders: &'a Orders,
    h: &'a Hierarchy,
    id: ScopeId,
    scope: &'a ScopePlan,
    graph: &'a MeasuredGraph,
    o: &'a LayoutOptions,
    direction: Direction,
    clearance: f64,
    /// Cross-axis distance between neighbours in a layer.
    gap: f64,
    completed: &'a BTreeMap<ScopeId, ScopeGeometry>,
    repairs: &'a Repairs,
    /// The sides closed groups' portals face by their layout scopes' ranks
    /// (`portal_faces`, every scope's): the scope reserves its children's
    /// ends by them, as docking places them (`spacing::portal_face`).
    /// Empty where only ranks count (`portal_faces`).
    faces: &'a BTreeMap<PortalId, Side>,
    /// The Brandes–Köpf alignment of coordinate assignment (0..4).
    alignment: usize,
    variant: Variant,
    /// Layer orders to take instead of reducing crossings.
    replay: Option<&'a crate::order::OrderTrace>,
    /// Whether docking aligns the portals to their inner ends instead of spreading them.
    align_attachments: bool,
    /// `CandidateSpec::track_floor`.
    track_floor: crate::select::TrackFloor,
    /// Whether placement aligns a closed child's side of border ports with
    /// several outer ends, or none on an inner line, at the ports' own
    /// places rather than at even slots (`ordering::ports` tries both).
    real_places: bool,
}
impl Scope<'_> {
    /// The along-flow band a group's title takes, with its clearance.
    fn title_band(&self, g: GroupId) -> f64 {
        self.graph.group(g).title.map_or(0.0, |t| t.height + self.clearance)
    }
    /// A child's size as drawn: a node with its margins, a closed group as
    /// its own scope laid it out.
    fn item_size(&self, term: Terminal) -> Size {
        match term {
            Terminal::Item(Endpoint::Node(id)) => {
                let n = self.graph.node(id);
                Size::new(
                    n.size.width + n.margins.left + n.margins.right,
                    n.size.height + n.margins.top + n.margins.bottom,
                )
            }
            // Unplaced (the hierarchy sweep layers before placing): ordering
            // reads no size.
            Terminal::Item(Endpoint::Group(g)) => (self.completed.get(&self.h.scope(Some(g)))).map_or(Size::default(), |c| c.size),
            Terminal::Boundary(_) => unreachable!("only children are laid out"),
        }
    }
}

/// Phase 1's result: the scope's items and their ranks (items first, then a
/// top and a bottom per open group).
#[derive(Clone)]
struct Ranked {
    terms: Vec<Terminal>,
    clusters: crate::clusters::Clusters,
    arcs: Vec<rank::Arc>,
    segment_arc: Vec<Option<usize>>,
    ranks: Vec<i64>,
}

/// Phase 2's result: the layered working graph and what refers into it.
#[derive(Clone)]
struct Layering {
    terms: Vec<Terminal>,
    clusters: crate::clusters::Clusters,
    arcs: Vec<rank::Arc>,
    segment_arc: Vec<Option<usize>>,
    /// Ranks of the items, then of anchors.
    ranks: Vec<i64>,
    sizes: Vec<Size>,
    layered: Layered,
    /// Per edge end on an open group's box.
    anchors: Vec<Anchor>,
    label_vertex: Vec<Option<VertexIx>>,
    hidden_labels: BTreeMap<EdgeId, VertexIx>,
    occupied: Vec<i64>,
    reservations: spacing::Reservations,
    arc_links: Vec<Option<(usize, usize)>>,
    /// The border ports, in vertex order.
    ports: Vec<BorderPort>,
    /// Whether the last port offsets put a closed child's side at even
    /// slots where its border ports' own places would have done
    /// (`ordering::certain_places`, `Scope::real_places`).
    uncertain_places: bool,
}

/// Phase 5's result.
struct Along {
    /// Each open group's first and last layer.
    spans: Vec<(LayerIx, LayerIx)>,
    /// Each open group's reservations before its first and after its last
    /// layer.
    depth: Vec<(f64, f64)>,
    /// Each open group's own reservations (its padding, title band and
    /// stubs, without nested groups').
    pads: Vec<(f64, f64)>,
    along: IxVec<VertexIx, f64>,
    tops: IxVec<LayerIx, f64>,
    bottoms: IxVec<LayerIx, f64>,
    /// The scope's extent along the flow.
    extent: f64,
}

/// Phase 6's working geometry, relative to the scope's origin.
struct Content {
    pad: Insets,
    title: Option<Size>,
    lanes: Insets,
    origin: Point,
    children: Vec<PlacedChild>,
    groups: Vec<OpenGroup>,
    endpoints: Vec<PortalEnd>,
    corridors: BTreeMap<EdgeId, Vec<Point>>,
    /// Each border port's place on the scope's border, and its side.
    ports: BTreeMap<PortalId, (Point, Side)>,
    labels: Vec<LabelReservation>,
    width: f64,
    height: f64,
}
impl Content {
    fn translate(&mut self, p: Point) {
        for child in &mut self.children {
            child.bounds = child.bounds.translated(p);
        }
        for group in &mut self.groups {
            *group = group.translated(p);
        }
        for endpoint in &mut self.endpoints {
            endpoint.point = endpoint.point.translated(p);
        }
        for label in &mut self.labels {
            *label = label.translated(p);
        }
        for points in self.corridors.values_mut() {
            for p2 in points {
                *p2 = p2.translated(p);
            }
        }
        for (port, _) in self.ports.values_mut() {
            *port = port.translated(p);
        }
    }
}

/// What sets a candidate's ordering apart beyond its alignment
/// (`select::CandidateSpec`): its layering.
/// The default is the default ordering's: one-rank labels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Variant {
    /// A labeled connector spans at least two ranks (as ELK gives its label
    /// dummies a layer of their own); its label takes the item rank after the
    /// label layer after the source's rank (`Clusters::label_rank`).
    pub label_ranks: bool,
}

impl<'a> Scope<'a> {
    // Every input of a scope's phases, as `place` takes them.
    #[expect(clippy::too_many_arguments)]
    fn new(
        request: &'a LayoutRequest<'a>,
        orders: &'a Orders,
        h: &'a Hierarchy,
        id: ScopeId,
        completed: &'a BTreeMap<ScopeId, ScopeGeometry>,
        repairs: &'a Repairs,
        faces: &'a BTreeMap<PortalId, Side>,
        spec: &CandidateSpec,
        replay: Option<&'a crate::order::OrderTrace>,
    ) -> Self {
        let o = request.options;
        let scope = &h[id];
        Scope {
            request,
            orders,
            h,
            id,
            scope,
            graph: request.graph,
            o,
            direction: scope.direction,
            clearance: o.edge_clearance,
            gap: o.node_spacing + o.edge_clearance * 2.0 + repairs.extra(id),
            completed,
            repairs,
            faces,
            alignment: spec.alignment,
            variant: spec.variant,
            replay,
            align_attachments: spec.align_attachments,
            track_floor: spec.track_floor,
            real_places: false,
        }
    }
}

/// [`ScopeGeometry::ports`] of a placed closed group's scope: each transit
/// portal on its own border at its border port (`border`, placed, as
/// fractions of its box) or else at its inner end, as fractions of its box.
/// Only portals that face the parent's incoming or outgoing side get one,
/// as every border port does (a linked group has its parent's direction):
/// the parent reads a port across its own flow (`order::Link::source_port`,
/// `ordering::port_offsets`), the axis along those two sides only (a repair
/// can rotate a portal onto a side along the flow).
fn port_points(cx: &Scope<'_>, g: &ScopeGeometry, border: &BTreeMap<PortalId, Point>) -> BTreeMap<PortalId, Point> {
    let Scope {
        h,
        id,
        scope,
        repairs,
        faces,
        ..
    } = *cx;
    let mut ports = BTreeMap::new();
    let Some(group) = scope.group else {
        return ports;
    };
    if g.size.width <= 0.0 || g.size.height <= 0.0 {
        return ports;
    }
    let parent = h[h.outer(group)].direction;
    let across_parent = |portal: PortalId| {
        let face = spacing::portal_face(h, repairs, faces, &h.portals[portal.0 as usize]);
        matches!(face, spacing::PortalFace::Side(f)
            if f == parent.incoming() || f == parent.outgoing())
    };
    ports.extend(border);
    let child = |item: Endpoint| g.children.iter().find(|c| c.item == item);
    for segment in &scope.segments {
        for (end, inner) in [(segment.source, segment.target), (segment.target, segment.source)] {
            let Terminal::Boundary(portal) = end else {
                continue;
            };
            if h.project(id, end).is_some() || !across_parent(portal) || ports.contains_key(&portal) {
                continue;
            }
            let point = match (inner, h.project(id, inner)) {
                // Through a closed child's own port, where it is known.
                (Terminal::Boundary(q), Some(item @ Endpoint::Group(c))) => child(item).map(|placed| {
                    let at = cx.completed[&h.scope(Some(c))].ports.get(&q).copied().unwrap_or(Point::new(0.5, 0.5));
                    let b = placed.bounds;
                    Point::new(b.x + at.x * b.width, b.y + at.y * b.height)
                }),
                (_, Some(item)) => child(item).map(|placed| placed.bounds.center()),
                (_, None) => None,
            };
            if let Some(p) = point {
                ports.insert(portal, Point::new(p.x / g.size.width, p.y / g.size.height));
            }
        }
    }
    ports
}

/// The sides the portals on `id`'s closed children face, from `id`'s ranks
/// alone: ranks do not depend on the children's
/// sizes, so a layout scope is ranked before its children are placed
/// (`ranking::ranks_ahead`, charging nothing; the placements that follow
/// charge that work again). A portal faces its edge's other end along the
/// flow, whichever way the edge points (a feedback edge is a reversed
/// connector): the scope's outgoing side when that end ranks later, its
/// incoming side when it ranks earlier. An end on `id`'s own border (a
/// transit through several borders) ranks before or after everything as
/// `id`'s own portal faces (`spacing::portal_face`), so the caller visits
/// parents first. A portal whose other end shares the child's rank (or is
/// the child itself, a loop, or an end this layering does not rank) gets
/// no entry: the rest of the portal rule decides it
/// (`spacing::portal_face`). Repairs that move a portal's side apply on
/// top (`Repairs::portal_side`). No entries
/// when `id` has no closed child with a portal, or its ranking fails or
/// runs out of its meter (the placement reports that).
pub(crate) fn portal_faces(
    request: &LayoutRequest<'_>,
    orders: &Orders,
    h: &Hierarchy,
    id: ScopeId,
    repairs: &Repairs,
    spec: &CandidateSpec,
    faces: &mut BTreeMap<PortalId, Side>,
) {
    // The segments that end on a closed child's portal, with that end.
    let mut ends = vec![];
    for segment in &h[id].segments {
        for (end, other) in [(segment.source, segment.target), (segment.target, segment.source)] {
            let Terminal::Boundary(portal) = end else {
                continue;
            };
            let Some(Endpoint::Group(g)) = h.project(id, end) else {
                continue;
            };
            let projected = h.project(id, other);
            if h.is_open(g) || projected == Some(Endpoint::Group(g)) {
                continue;
            }
            // An end on the scope's own border (a transit through several
            // borders) is its own portal, which its parent placed before
            // (scopes are visited parents first): before every rank on the
            // incoming side, after every rank on the outgoing side.
            let other = match (projected, other) {
                (Some(item), _) => Some(FaceEnd::Item(item)),
                (None, Terminal::Boundary(q)) => {
                    let own = &h.portals[q.0 as usize];
                    match spacing::portal_face(h, repairs, faces, own) {
                        spacing::PortalFace::Side(f) if f == h[id].direction.incoming() => Some(FaceEnd::Before),
                        spacing::PortalFace::Side(f) if f == h[id].direction.outgoing() => Some(FaceEnd::After),
                        _ => None,
                    }
                }
                (None, Terminal::Item(_)) => None,
            };
            ends.extend(other.map(|other| (portal, g, other)));
        }
    }
    if ends.is_empty() {
        return;
    }
    // Ranking reads no portal faces: they are what it decides.
    let (completed, none) = (BTreeMap::new(), BTreeMap::new());
    let cx = Scope::new(request, orders, h, id, &completed, repairs, &none, spec, None);
    ranks_ahead(&cx, |ranked| {
        // The items' ranks, and an open group's first rank (its members
        // rank here; `spacing::plan` orders an end on the group by it).
        let mut rank: BTreeMap<Endpoint, i64> = (ranked.terms.iter().zip(&ranked.ranks))
            .filter_map(|(t, &r)| match *t {
                Terminal::Item(item) => Some((item, r)),
                Terminal::Boundary(_) => None,
            })
            .collect();
        let open = ranked.clusters.scopes.iter().zip(&ranked.clusters.spans);
        rank.extend(open.map(|(&s, span)| (Endpoint::Group(h.group_of(s)), span.0)));
        for (portal, g, other) in ends {
            let other = match other {
                FaceEnd::Item(item) => rank.get(&item).copied(),
                FaceEnd::Before => Some(i64::MIN),
                FaceEnd::After => Some(i64::MAX),
            };
            let (Some(own), Some(other)) = (rank.get(&Endpoint::Group(g)), other) else {
                continue;
            };
            let side = match other.cmp(own) {
                std::cmp::Ordering::Greater => cx.direction.outgoing(),
                std::cmp::Ordering::Less => cx.direction.incoming(),
                std::cmp::Ordering::Equal => continue,
            };
            faces.insert(portal, side);
        }
    });
}

/// A portal's other end as [`portal_faces`] ranks it.
enum FaceEnd {
    /// An item of the scope, at its rank.
    Item(Endpoint),
    /// The scope's own portal on its incoming side: before every rank.
    Before,
    /// The scope's own portal on its outgoing side: after every rank.
    After,
}

#[expect(clippy::too_many_arguments)]
pub(crate) fn place(
    request: &LayoutRequest<'_>,
    orders: &Orders,
    h: &Hierarchy,
    id: ScopeId,
    completed: &BTreeMap<ScopeId, ScopeGeometry>,
    repairs: &Repairs,
    faces: &BTreeMap<PortalId, Side>,
    spec: &CandidateSpec,
    replay: Option<&crate::order::OrderTrace>,
    trace: &mut Option<crate::order::OrderTrace>,
    metrics: &mut QualityMetrics,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<ScopeGeometry, LayoutError> {
    let cx = Scope::new(request, orders, h, id, completed, repairs, faces, spec, replay);
    use crate::attribution::add_time;
    let mut record = Recorded::<crate::attribution::ScopeRecord>::default();
    let start = Stamp::now();
    let ranked = ranked(&cx, metrics, diagnostics)?;
    record.with(|r| add_time(&mut r.timings, "rank", start));
    let start = Stamp::now();
    let mut l = layer(&cx, ranked)?;
    record.with(|r| add_time(&mut r.timings, "layer", start));
    let start = Stamp::now();
    let scored = match order(&cx, &mut l)? {
        Some(scored) => scored,
        None => crate::order::scored(&l.layered)?,
    };
    let scored = ordering::sibling_labels(&cx, &mut l, scored)?;
    record.with(|r| {
        add_time(&mut r.timings, "order", start);
        let arcs: Vec<_> = l.arcs.iter().map(|a| (a.edge, a.source, a.target)).collect();
        r.rank_hash = crate::attribution::hash((&l.ranks, &arcs));
        // Hashed as plain positions, as the records are (a slice
        // of index types hashes item by item, one of `usize` in one write).
        let layers: Vec<Vec<usize>> = (l.layered.layers.iter()).map(|layer| layer.iter().map(|v| v.index()).collect()).collect();
        r.order_hash = crate::attribution::hash(&layers);
    });
    *trace = Some(l.layered.trace());
    let start = Stamp::now();
    let box_links = ordering::parallel_box_links(&cx);
    let (ports, port_order, portal_sides, outer_order, x) = ports(&cx, &mut l, &box_links)?;
    let scored = ordering::score_placed_ports(&cx, &mut l, &ports, &port_order, &portal_sides, scored)?;
    record.with(|r| {
        add_time(&mut r.timings, "coordinates", start);
        crate::attribution::record_order(&l.layered, id, r);
        r.label_ranks = l
            .arcs
            .iter()
            .zip(&l.label_vertex)
            .filter_map(|(arc, &vertex)| Some((arc.edge?, l.layered.nodes[vertex?].rank)))
            .collect();
        r.scorer = scored;
    });
    let start = Stamp::now();
    metrics.working_nodes += l.layered.nodes.len();
    metrics.declaration_displacement += l.layered.declaration_displacement();
    let a = along(&cx, &l, &x);
    let mut content = content(&cx, &l, &x, &a)?;
    labels(&cx, &l, &x, &a, &ports, &mut content);
    // Each layer's along-flow position, moved like the content by `finish`.
    let mut layers = Recorded::new(|| {
        let layers: Vec<(i64, Point)> = l
            .layered
            .layers
            .iter()
            .filter(|layer| !layer.is_empty())
            .map(|layer| {
                let mut alongs: Vec<f64> = layer.iter().map(|&v| a.along[v]).collect();
                alongs.sort_by(f64::total_cmp);
                let p = place::physical(0.0, alongs[alongs.len() / 2], Size::default(), cx.direction, a.extent)
                    .center()
                    .translated(content.origin);
                (l.layered.nodes[layer[0]].rank, p)
            })
            .collect();
        (layers, content.children.first().map(|c| c.bounds))
    });
    finish(&cx, content).map(|(mut g, border)| {
        g.box_links = box_links;
        g.port_order = port_order;
        g.outer_order = outer_order;
        g.portal_sides = portal_sides;
        // Defensive: the content spans its border ports (`content`).
        let fraction = |p: Point| {
            debug_assert!(
                (-EPSILON..=g.size.width + EPSILON).contains(&p.x) && (-EPSILON..=g.size.height + EPSILON).contains(&p.y),
                "a border port off its box: {p:?} in {:?}",
                g.size
            );
            Point::new((p.x / g.size.width).clamp(0.0, 1.0), (p.y / g.size.height).clamp(0.0, 1.0))
        };
        g.border_ports = (border.into_iter()).map(|(portal, p)| (portal, fraction(p))).collect();
        g.ports = port_points(&cx, &g, &g.border_ports);
        g.order_crossings = scored.0;
        record.with(|r| {
            add_time(&mut r.timings, "along_content", start);
            layers.with(|(layers, reference)| {
                let shift = match (*reference, g.children.first()) {
                    (Some(r), Some(c)) => Point::new(c.bounds.x - r.x, c.bounds.y - r.y),
                    _ => Point::default(),
                };
                r.layers = layers
                    .drain(..)
                    .map(|(rank, p)| (rank, crate::channel::to_frame(cx.direction, p.translated(shift)).1))
                    .collect();
            });
        });
        g.record = record;
        g
    })
}

#[cfg(test)]
mod tests;
