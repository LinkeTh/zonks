//! Public semantic identities, frozen measurements, and renderer-ready geometry.
use crate::{diagnostics::*, geometry::*};
use serde::{Deserialize, Serialize};

mod shape;

pub(crate) use shape::Outline;
pub use shape::Shape;

macro_rules! id {
    ($($name:ident),*) => {$ (
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub struct $name(pub u32);
    )*};
}
id!(NodeId, EdgeId, GroupId, ScopeId, PortalId);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Direction {
    #[default]
    Down,
    Up,
    Right,
    Left,
}
impl Direction {
    pub fn opposite(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }
    pub fn horizontal(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }
    pub fn outgoing(self) -> Side {
        match self {
            Self::Down => Side::Bottom,
            Self::Up => Side::Top,
            Self::Right => Side::Right,
            Self::Left => Side::Left,
        }
    }
    pub fn incoming(self) -> Side {
        self.outgoing().opposite()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}
impl Side {
    pub fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Right => Self::Left,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
        }
    }
    pub fn normal(self) -> Point {
        match self {
            Self::Top => Point::new(0.0, -1.0),
            Self::Right => Point::new(1.0, 0.0),
            Self::Bottom => Point::new(0.0, 1.0),
            Self::Left => Point::new(-1.0, 0.0),
        }
    }
    pub fn point(self, r: Rect, fraction: f64) -> Point {
        match self {
            Self::Top => Point::new(r.x + r.width * fraction, r.y),
            Self::Right => Point::new(r.right(), r.y + r.height * fraction),
            Self::Bottom => Point::new(r.x + r.width * fraction, r.bottom()),
            Self::Left => Point::new(r.x, r.y + r.height * fraction),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Endpoint {
    Node(NodeId),
    Group(GroupId),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSpan {
    pub start: usize,
    pub end: usize,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub parent: Option<GroupId>,
    pub label: String,
    pub source: Option<SourceSpan>,
}
impl Node {
    pub fn new(id: u32) -> Self {
        Self {
            id: NodeId(id),
            parent: None,
            label: String::new(),
            source: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: GroupId,
    pub parent: Option<GroupId>,
    pub label: String,
    pub direction: Option<Direction>,
    pub source: Option<SourceSpan>,
}
impl Group {
    pub fn new(id: u32) -> Self {
        Self {
            id: GroupId(id),
            parent: None,
            label: String::new(),
            direction: None,
            source: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub id: EdgeId,
    pub source: Endpoint,
    pub target: Endpoint,
    /// Extra Mermaid link dashes become a minimum span, once in the owning
    /// layered scope. Grid placement uses one step per side pair.
    pub min_span: u32,
    pub weight: u32,
    pub visible: bool,
    pub label: Option<String>,
    pub source_span: Option<SourceSpan>,
    /// Physical dock side (`None` uses the engine's side rule). Layered placement
    /// accepts node ends; grid placement also accepts group ends and uses both
    /// sides to place the endpoints. Self-loops have their own docking rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_side: Option<Side>,
    /// The physical dock side at the target, as for `source_side`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_side: Option<Side>,
}
impl Edge {
    pub fn new(id: u32, source: Endpoint, target: Endpoint) -> Self {
        Self {
            id: EdgeId(id),
            source,
            target,
            min_span: 1,
            weight: 1,
            visible: true,
            label: None,
            source_span: None,
            source_side: None,
            target_side: None,
        }
    }
    /// The requested side of the source (`source`) or target end.
    pub fn requested_side(&self, source: bool) -> Option<Side> {
        if source { self.source_side } else { self.target_side }
    }
}
/// A hard minimum rank difference between immediate children of the same scope.
/// These constraints are never reversed by cycle handling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RankConstraint {
    pub source: Endpoint,
    pub target: Endpoint,
    pub min_span: u32,
    pub provenance: Option<SourceSpan>,
}
/// Hard precedence when both objects occupy the same rank.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrderConstraint {
    pub before: Endpoint,
    pub after: Endpoint,
    pub provenance: Option<SourceSpan>,
}
/// Hard rank equality between immediate children of the same scope. An edge
/// between two items of one same-rank class is *flat*: it needs an
/// [`OrderConstraint`] between its ends, which docks it on their facing
/// sides across the flow, and no label; its minimum span is not applied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SameRankConstraint {
    pub first: Endpoint,
    pub second: Endpoint,
    pub provenance: Option<SourceSpan>,
}
/// Vector order is declaration order. IDs are identities, never sort keys for layout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SemanticGraph {
    pub nodes: Vec<Node>,
    pub groups: Vec<Group>,
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub rank_constraints: Vec<RankConstraint>,
    #[serde(default)]
    pub order_constraints: Vec<OrderConstraint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub same_rank_constraints: Vec<SameRankConstraint>,
    /// Declared row or column alignments for [`Placement::Grid`], in declaration order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub align_constraints: Vec<AlignConstraint>,
    /// Every node's and group's cell for [`Placement::Cells`], in source
    /// order (the order automatic placement fills cells in).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<CellPlacement>,
}
/// An item's cell in its parent's authored grid ([`Placement::Cells`],
/// Mermaid's `layout: grid`). Rows and columns are ordered tracks local to
/// the parent group (sparse, any sign); an omitted coordinate is placed
/// automatically. Siblings with the same explicit cell stack vertically.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellPlacement {
    pub item: Endpoint,
    pub row: Option<i64>,
    pub column: Option<i64>,
    /// The item's alignment across its column.
    #[serde(default)]
    pub horizontal: CellAlign,
    /// The alignment of the item's stack along its row; a stack's items
    /// must agree.
    #[serde(default)]
    pub vertical: CellAlign,
}
impl CellPlacement {
    /// `item` placed automatically, centred.
    pub fn new(item: Endpoint) -> Self {
        Self {
            item,
            row: None,
            column: None,
            horizontal: CellAlign::Center,
            vertical: CellAlign::Center,
        }
    }
}
/// Left or top, centre, right or bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellAlign {
    Start,
    #[default]
    Center,
    End,
}
/// The spacing of [`Placement::Cells`] (Mermaid's `grid.*` settings).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellSpacing {
    /// The column count of automatic placement; 0 takes the ceiling of the
    /// square root of the item count.
    pub columns: u32,
    pub row_gap: f64,
    pub column_gap: f64,
    /// Between the items stacked in one cell.
    pub cell_gap: f64,
    /// The least padding inside a group.
    pub container_padding: f64,
    /// Between a group's title and its grid.
    pub title_gap: f64,
}
impl Default for CellSpacing {
    fn default() -> Self {
        Self {
            columns: 0,
            row_gap: 50.0,
            column_gap: 50.0,
            cell_gap: 20.0,
            container_padding: 20.0,
            title_gap: 8.0,
        }
    }
}
/// The two items share a row when `row` is true, otherwise a column.
/// Grid alignments may span group boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlignConstraint {
    /// First node in this ordered pair (a service or junction in an architecture diagram).
    pub first: Endpoint,
    /// Next node, possibly inside another group.
    pub second: Endpoint,
    pub row: bool,
}
impl SemanticGraph {
    /// Resolve a repeated declaration without changing its first declaration order.
    pub fn upsert_node(&mut self, node: Node) {
        if let Some(old) = self.nodes.iter_mut().find(|n| n.id == node.id) {
            *old = node;
        } else {
            self.nodes.push(node);
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NodeMeasurement {
    pub id: NodeId,
    /// The outline's size. In layered placement a node too small for its
    /// connector ends may be laid out larger (never smaller).
    pub size: Size,
    pub shape: Shape,
    pub margins: Insets,
    /// The layout keeps `size` (a shape that cannot be drawn larger, or a
    /// small symbol whose ends should share ports).
    #[serde(default)]
    pub fixed_size: bool,
}
impl NodeMeasurement {
    pub fn new(id: u32, width: f64, height: f64) -> Self {
        Self {
            id: NodeId(id),
            size: Size::new(width, height),
            shape: Shape::Rectangle,
            margins: Insets::default(),
            fixed_size: false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupMeasurement {
    pub id: GroupId,
    pub title: Option<Size>,
    pub padding: Insets,
}
impl GroupMeasurement {
    pub fn new(id: u32) -> Self {
        Self {
            id: GroupId(id),
            title: None,
            padding: Insets::uniform(20.0),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub length: f64,
    pub width: f64,
    /// Overlapping copies still read as this marker (a filled arrowhead): a
    /// crowded side packs such ends a quarter clearance apart, their
    /// markers overlapping as ELK draws them. Other markers (hollow or
    /// composite shapes whose outline carries their meaning) keep a line
    /// out of their neighbour's marker.
    #[serde(default)]
    pub stacks: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeMeasurement {
    pub id: EdgeId,
    pub label: Option<Size>,
    pub source_marker: Marker,
    pub target_marker: Marker,
    /// The label beside the source end's dock (a class relation's
    /// cardinality), placed beside the route's first stretch
    /// ([`TerminalLabelPlacement`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_label: Option<Size>,
    /// The label beside the target end's dock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_label: Option<Size>,
}
impl EdgeMeasurement {
    pub fn new(id: u32) -> Self {
        Self {
            id: EdgeId(id),
            label: None,
            source_marker: Marker::default(),
            target_marker: Marker::default(),
            source_label: None,
            target_label: None,
        }
    }
    /// The terminal label of the `end`.
    pub fn terminal_label(&self, end: EdgeEnd) -> Option<Size> {
        match end {
            EdgeEnd::Source => self.source_label,
            EdgeEnd::Target => self.target_label,
        }
    }
}
/// One end of an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EdgeEnd {
    Source,
    Target,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MeasuredGraph {
    pub semantic: SemanticGraph,
    pub nodes: Vec<NodeMeasurement>,
    pub groups: Vec<GroupMeasurement>,
    pub edges: Vec<EdgeMeasurement>,
}
impl MeasuredGraph {
    pub fn add_node(&mut self, node: Node, measurement: NodeMeasurement) {
        self.semantic.upsert_node(node);
        if let Some(m) = self.nodes.iter_mut().find(|m| m.id == measurement.id) {
            *m = measurement;
        } else {
            self.nodes.push(measurement);
        }
    }
    pub fn add_group(&mut self, group: Group, measurement: GroupMeasurement) {
        self.semantic.groups.push(group);
        self.groups.push(measurement);
    }
    pub fn add_edge(&mut self, edge: Edge, measurement: EdgeMeasurement) {
        self.semantic.edges.push(edge);
        self.edges.push(measurement);
    }
    // Identities are unique (`validate::input`) and usually dense: the entry
    // at the identity's index is checked before a scan.
    pub fn node(&self, id: NodeId) -> &NodeMeasurement {
        match self.nodes.get(id.0 as usize) {
            Some(n) if n.id == id => n,
            _ => self.nodes.iter().find(|n| n.id == id).expect("validated measurement"),
        }
    }
    pub fn group(&self, id: GroupId) -> &GroupMeasurement {
        match self.groups.get(id.0 as usize) {
            Some(g) if g.id == id => g,
            _ => self.groups.iter().find(|g| g.id == id).expect("validated measurement"),
        }
    }
    /// The semantic edge `id`, as a scan would find it.
    pub(crate) fn semantic_edge(&self, id: EdgeId) -> Option<&Edge> {
        match self.semantic.edges.get(id.0 as usize) {
            Some(e) if e.id == id => Some(e),
            _ => self.semantic.edges.iter().find(|e| e.id == id),
        }
    }
    pub fn edge(&self, id: EdgeId) -> &EdgeMeasurement {
        match self.edges.get(id.0 as usize) {
            Some(e) if e.id == id => e,
            _ => self.edges.iter().find(|e| e.id == id).expect("validated measurement"),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutOptions {
    pub direction: Direction,
    pub node_spacing: f64,
    /// The minimum distance between consecutive layers' boxes along the
    /// flow, as dagre's `ranksep` (and Mermaid's `rankSpacing`): an edge
    /// spanning several ranks gets a multiple of it, a label rank halves it on
    /// both sides, and a gap widens only when its clearances, tracks and
    /// arrowheads need more.
    pub rank_spacing: f64,
    pub edge_clearance: f64,
    /// The gap between disconnected components (their content with its
    /// edge clearance) side by side across the flow; one after the other
    /// along the flow they are `component_spacing + rank_spacing` apart, so
    /// a following component does not read as the next rank.
    pub component_spacing: f64,
    /// Lane mode (swimlanes): every top-level group is a lane, a band
    /// across the flow that spans the whole layout along it. Lanes stand
    /// side by side in declaration order and share their borders; their
    /// members are ranked and ordered together, each inside its lane, and
    /// connectors cross lane borders freely. A lane's title stands at its
    /// physical top in vertical flows and at its physical left in
    /// horizontal ones (measured as drawn, so a rotated title's size is
    /// its rotated box). Every top-level item must be a lane; no edge or
    /// constraint may name a lane itself.
    ///
    /// Groups linked to the outside are closed and nested outside lane mode:
    /// each is laid out in a scope of its own (its box the size of its
    /// content), in its parent's direction (as in Mermaid, a linked group
    /// ignores its own `direction`), and edges cross its border through
    /// portals. Lanes need shared ranks, so in lane mode the layers are
    /// shared instead: lanes and the groups in them linked to the outside
    /// are open (their members join the layering outside them) and ignore
    /// their direction, as in Mermaid's dagre layout.
    #[serde(default)]
    pub lanes: bool,
    /// Isolated items of a group that declares its direction, or lies in
    /// one, with no group from it up to that one linked to the outside, are
    /// placed in rows as drawn instead of sharing one rank: Mermaid's ELK
    /// lays such a flowchart subgraph out on its own (`SEPARATE_CHILDREN`)
    /// and places its disconnected parts in rows.
    #[serde(default)]
    pub wrap_isolated: bool,
    /// How a scope places its children.
    #[serde(default, skip_serializing_if = "Placement::is_layered")]
    pub placement: Placement,
    /// The spacing of [`Placement::Cells`].
    #[serde(default, skip_serializing_if = "CellSpacing::is_default")]
    pub cells: CellSpacing,
    /// The quality passes on top of the layered base layout (the default).
    /// Off, a component is ordered in one layering, placed in its first
    /// Brandes–Köpf alignment and routed once: no dense layering where the
    /// label-ranked one cannot be placed, no choice
    /// among the alignments, no stair slides or swaps, no split of a turn
    /// at a shared node and no shortened detour; another alignment is routed
    /// only where the first gives no valid solve. Routes that cross twice
    /// are searched again, and crossing routes at a shared node exchange
    /// their approaches, in both.
    #[serde(default = "default_refinement", skip_serializing_if = "is_true")]
    pub refinement: bool,
}
fn default_refinement() -> bool {
    true
}
fn is_true(value: &bool) -> bool {
    *value
}
impl CellSpacing {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
/// How a scope places its children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placement {
    /// Ranks and orders of the layered pipeline.
    #[default]
    Layered,
    /// A grid from the requested sides (architecture diagrams): an edge's
    /// sides put its ends side by side, one above the other or diagonal;
    /// declared [`AlignConstraint`]s take precedence. A grid's column numbers
    /// always increase to the right and row numbers increase downward.
    Grid,
    /// Authored cells (Mermaid's `layout: grid`): every item in the cell of
    /// its [`CellPlacement`] in its parent's grid, tracks sized by their
    /// items, groups by their grids; the whole graph is one grid.
    Cells,
}
impl Placement {
    fn is_layered(&self) -> bool {
        *self == Self::Layered
    }
    /// Either grid: no ranks, every group closed.
    pub(crate) fn is_grid(self) -> bool {
        self != Self::Layered
    }
}
impl LayoutOptions {
    /// Whether linked groups are nested: always but in layered lane mode,
    /// which keeps shared layers ([`LayoutOptions::lanes`]).
    pub(crate) fn nested(&self) -> bool {
        self.placement.is_grid() || !self.lanes
    }
}
impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            direction: Direction::Down,
            node_spacing: 10.0,
            rank_spacing: 10.0,
            edge_clearance: 8.0,
            component_spacing: 15.0,
            lanes: false,
            wrap_isolated: false,
            placement: Placement::Layered,
            cells: CellSpacing::default(),
            refinement: true,
        }
    }
}
/// Deterministic limits; no clocks, threads, random seeds, or hidden process state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkBudget {
    /// Barycenter sweeps (and greedy-switch passes) per ordering start,
    /// scope and solve, as many again for every doubling of a layering's
    /// vertices from 256 on (the sweeps end earlier once a pair of them
    /// improves nothing).
    pub ordering_sweeps: u32,
    /// Network simplex pivots per ranking, scope and solve.
    pub rank_pivots: u32,
    /// Route search expansions per component of the rounds' candidates,
    /// shared equally by a round's candidates (what earlier rounds left).
    /// A hard limit only with `retry_relaxed` off: the relaxed retry of an
    /// exhausted layout searches again with a larger budget, and the
    /// reported `QualityMetrics::search_expansions` counts both attempts.
    pub search_expansions: usize,
    /// Route search expansions per visible connector: a layout may use the
    /// larger of `search_expansions` and this times its visible connectors,
    /// so large diagrams take longer instead of failing.
    #[serde(default = "default_expansions_per_edge")]
    pub search_expansions_per_edge: usize,
    pub grid_vertices: usize,
    /// Repair rounds after a round without a winner (each applies one space
    /// or topology repair and attempts the layout again).
    pub refinement_rounds: u32,
    /// Candidates per round: one places and routes the initial ordering in
    /// one alignment (nothing else is tried; a lone node gets one); more
    /// run the whole attempt, which routes its chosen order in the first
    /// alignment and, where that one routes more crossings than the order
    /// predicted, in the second (at most `candidates` alignments). Zero is
    /// rejected.
    pub candidates: u32,
    /// Obstacle checks per terminal label and solve: every candidate box
    /// costs one per node, group, edge label, terminal label placed before
    /// and route (each segment and marker) it is tested against. Spent, the
    /// candidate fails with `terminal-label-budget`.
    #[serde(default = "default_terminal_label_checks")]
    pub terminal_label_checks: usize,
    /// Whether a component that fails within this budget (an exhausted
    /// search or budget, or a scene its validator rejects) is laid out once
    /// more with `relaxed()` (diagnostic `budget-relaxed`); false makes the
    /// budget a hard limit.
    #[serde(default = "default_retry_relaxed")]
    pub retry_relaxed: bool,
}
fn default_retry_relaxed() -> bool {
    true
}
fn default_expansions_per_edge() -> usize {
    20_000
}
fn default_terminal_label_checks() -> usize {
    16_000_000
}
impl WorkBudget {
    /// The route search expansions a graph may use (see
    /// `search_expansions_per_edge`).
    pub fn expansions_for(&self, graph: &MeasuredGraph) -> usize {
        let visible = graph.semantic.edges.iter().filter(|e| e.visible).count();
        self.search_expansions.max(self.search_expansions_per_edge.saturating_mul(visible))
    }
    /// The budget of the retry after a failed component (`retry_relaxed`):
    /// every limit at least the default's, the search limits and repair
    /// rounds four times that, and no further retry.
    pub fn relaxed(&self) -> Self {
        const FACTOR: usize = 4;
        let d = Self::default();
        let more = |own: usize, default: usize| own.max(default).saturating_mul(FACTOR);
        Self {
            ordering_sweeps: self.ordering_sweeps.max(d.ordering_sweeps),
            rank_pivots: self.rank_pivots.max(d.rank_pivots),
            search_expansions: more(self.search_expansions, d.search_expansions),
            search_expansions_per_edge: more(self.search_expansions_per_edge, d.search_expansions_per_edge),
            grid_vertices: more(self.grid_vertices, d.grid_vertices),
            refinement_rounds: self.refinement_rounds.max(d.refinement_rounds).saturating_mul(FACTOR as u32),
            candidates: self.candidates.max(d.candidates),
            terminal_label_checks: more(self.terminal_label_checks, d.terminal_label_checks),
            retry_relaxed: false,
        }
    }
}
impl Default for WorkBudget {
    fn default() -> Self {
        Self {
            ordering_sweeps: 8,
            rank_pivots: 256,
            search_expansions: 2_000_000,
            search_expansions_per_edge: default_expansions_per_edge(),
            grid_vertices: 500_000,
            refinement_rounds: 4,
            candidates: 4,
            terminal_label_checks: default_terminal_label_checks(),
            retry_relaxed: default_retry_relaxed(),
        }
    }
}
pub struct LayoutRequest<'a> {
    pub graph: &'a MeasuredGraph,
    pub options: &'a LayoutOptions,
    pub budget: WorkBudget,
    /// The work meter the layout charges ([`crate::meter`]); `None`
    /// counts nothing. It changes a layout only by skipping an optional pass
    /// or stopping it (see [`crate::meter`] for the one exception).
    pub meter: Option<std::sync::Arc<crate::meter::Meter>>,
}
impl<'a> LayoutRequest<'a> {
    pub fn new(graph: &'a MeasuredGraph, options: &'a LayoutOptions) -> Self {
        Self {
            graph,
            options,
            budget: WorkBudget::default(),
            meter: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NodePlacement {
    pub id: NodeId,
    pub bounds: Rect,
    pub outline: Rect,
    pub rank: i64,
    pub order: usize,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupPlacement {
    pub id: GroupId,
    pub bounds: Rect,
    pub title: Option<Rect>,
    pub rank: i64,
    pub order: usize,
}
impl GroupPlacement {
    /// The reserved title area: the title's columns (plus clearance) from the
    /// group's top border down to below the title. Connectors may enter the
    /// top border beside it.
    pub fn title_band(&self, clearance: f64) -> Option<Rect> {
        self.title.map(|title| title_band(self.bounds, title, clearance))
    }
}
pub(crate) fn title_band(bounds: Rect, title: Rect, clearance: f64) -> Rect {
    let left = (title.x - clearance).max(bounds.x);
    let right = (title.right() + clearance).min(bounds.right());
    Rect::new(left, bounds.y, (right - left).max(0.0), title.bottom() - bounds.y + clearance)
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LabelPlacement {
    pub edge: EdgeId,
    pub scope: ScopeId,
    pub bounds: Rect,
}
/// A terminal label (`EdgeMeasurement::source_label`/`target_label`) beside
/// its end's route, clear of nodes, groups' borders and titles, other labels,
/// markers and routes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerminalLabelPlacement {
    pub edge: EdgeId,
    pub end: EdgeEnd,
    pub bounds: Rect,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeRoute {
    pub id: EdgeId,
    pub points: Vec<Point>,
    pub source_marker: Option<Rect>,
    pub target_marker: Option<Rect>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PortalPlacement {
    pub id: PortalId,
    pub edge: EdgeId,
    pub group: GroupId,
    pub side: Side,
    pub position: Point,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutScene {
    pub nodes: Vec<NodePlacement>,
    pub groups: Vec<GroupPlacement>,
    pub edges: Vec<EdgeRoute>,
    pub labels: Vec<LabelPlacement>,
    pub portals: Vec<PortalPlacement>,
    pub bounds: Rect,
    /// Terminal labels in edge declaration order, the source end first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terminal_labels: Vec<TerminalLabelPlacement>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutResult {
    pub scene: LayoutScene,
    pub metrics: QualityMetrics,
    pub diagnostics: Vec<Diagnostic>,
    pub feedback: Vec<LayoutFeedback>,
    /// Every judged candidate's crossing attribution (feature `attribution`).
    #[cfg(feature = "attribution")]
    #[serde(default)]
    pub attribution: Vec<crate::attribution::CandidateRecord>,
}
impl LayoutResult {
    /// A result with the attribution's candidate records (feature
    /// `attribution`; without it there are none).
    #[cfg_attr(not(feature = "attribution"), expect(unused_variables))]
    pub(crate) fn new(
        scene: LayoutScene,
        metrics: QualityMetrics,
        diagnostics: Vec<Diagnostic>,
        feedback: Vec<LayoutFeedback>,
        records: crate::recorder::Recorded<Vec<crate::attribution::CandidateRecord>>,
    ) -> Self {
        Self {
            scene,
            metrics,
            diagnostics,
            feedback,
            #[cfg(feature = "attribution")]
            attribution: records.into_inner(),
        }
    }

    /// The attribution's candidate records.
    #[cfg(feature = "attribution")]
    pub(crate) fn records(&self) -> crate::recorder::Recorded<&[crate::attribution::CandidateRecord]> {
        crate::recorder::Recorded::new(|| self.attribution.as_slice())
    }
    /// The attribution's candidate records: none without the feature.
    #[cfg(not(feature = "attribution"))]
    pub(crate) fn records(&self) -> crate::recorder::Recorded<&[crate::attribution::CandidateRecord]> {
        crate::recorder::Recorded::default()
    }
}

/// `graph` with its top-level nodes and groups in one more top-level group,
/// `lane`, appended last: in lane mode its linked groups are open (lane mode
/// keeps shared layers).
#[cfg(test)]
pub(crate) fn in_lane(graph: &MeasuredGraph, lane: u32) -> MeasuredGraph {
    let mut g = graph.clone();
    for n in g.semantic.nodes.iter_mut().filter(|n| n.parent.is_none()) {
        n.parent = Some(GroupId(lane));
    }
    for x in g.semantic.groups.iter_mut().filter(|x| x.parent.is_none()) {
        x.parent = Some(GroupId(lane));
    }
    g.add_group(Group::new(lane), GroupMeasurement::new(lane));
    g
}
