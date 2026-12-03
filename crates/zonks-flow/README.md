# zonks-flow

A synchronous, deterministic layout engine for measured graphs. It provides layered placement
and [grid placement](#grid-placement). Callers supply graph structure and measured geometry. Its runtime dependencies are Serde, rustc-hash and libm;
the core does not read files, shape text, or use clocks. It spawns no threads: each candidate gets a fixed share of the search budget and candidates
are judged in order. The `attribution` feature (measurement only; it reads clocks) records every judged candidate in `LayoutResult::attribution`: its
identity, phase timings and crossing events per stage (ordering, placement, planned channels, routes), keyed by connector pair and layer gap. The
recording code goes through `recorder::Recorded`, a value that holds nothing without the feature and whose methods are then empty, so the code is
type-checked in both builds, compiled away without the feature, reads no clock and has no `cfg` at its call sites.

```rust
use zonks_flow::*;

let mut graph = MeasuredGraph::default();
let mut start = Node::new(10);
start.label = "Start".into();
graph.add_node(start, NodeMeasurement::new(10, 80.0, 40.0));
graph.add_node(Node::new(20), NodeMeasurement::new(20, 120.0, 60.0));

let mut edge = Edge::new(7, Endpoint::Node(NodeId(10)), Endpoint::Node(NodeId(20)));
edge.label = Some("Continue".into());
let mut measurement = EdgeMeasurement::new(7);
measurement.label = Some(Size::new(90.0, 24.0));
measurement.target_marker = Marker { length: 10.0, width: 8.0, stacks: false };
graph.add_edge(edge, measurement);

let options = LayoutOptions::default();
let result = layout(LayoutRequest::new(&graph, &options))?;
assert_eq!(result.scene.edges.len(), 1);
validate::scene(&graph, &options, &result.scene)?;
# Ok::<(), LayoutError>(())
```

## Grid placement

`LayoutOptions::placement` defaults to `Placement::Layered`. For an architecture diagram, select `Placement::Grid` and set the edge ends’ physical
sides. In each connected component the grid walks these side pairs in declaration order. `SemanticGraph::align_constraints` describes ordered rows
(left to right) and columns (top to bottom). They can connect nodes across nested groups. A service with a caption docks horizontal connections on the
icon and bottom connections below its caption. Grid scene ranks are column numbers and orders are row numbers. Each disconnected component has its own
grid. Lane and layered rank constraints require layered placement.

`Placement::Cells` is Mermaid's `layout: grid`: `SemanticGraph::cells` gives every node and group, in source order, a `CellPlacement` (row and
column, either left out for automatic placement, and its alignments) in its parent's grid; `LayoutOptions::cells` holds the gaps, the group padding
floor, the title gap and the automatic column count. Each group places its direct children in a grid of its own, children first, as Mermaid 12.4's
grid does: explicit cells first (siblings in one cell stack vertically and must share their vertical alignment, else
`ConstraintConflict` `grid-cell-alignment-conflict`), then a row alone takes its first free column, a column alone its first free row, and the rest
fill rows from (1, 1); tracks take their largest item, a group its grid, title band, padding and a 24-unit routing gutter. Where a connector between
neighbouring tracks or stacked items needs more room than the gap (both docking stubs, the markers, a label's carrier), the gap widens to it. The
whole graph is one grid, connected or not. An edge end without a requested side faces the other end's placed box (one bend between diagonal cells).
The placed boxes then go to the grid's docking, routing and validation like the architecture grid's.

## Input and output contracts

The caller resolves Mermaid syntax and freezes measurements before calling `layout`. Declaration order is vector order; numeric IDs are identities,
not layout priorities. Repeated node declarations can be resolved with `upsert_node` or `add_node`, which preserve the first declaration's position.
Duplicate unresolved IDs, missing measurements, unknown endpoints, containment cycles, nonfinite dimensions, and invalid spacing are rejected, as are
inputs whose conservative extent (all sizes, insets, labels, markers, spacing and minimum spans added up) exceeds `validate::MAX_EXTENT` = 10^7 units
and edge clearances below `validate::MIN_CLEARANCE`: geometry is compared with an absolute tolerance.

`SemanticGraph` owns nodes, groups, edges, optional source locations, and hard constraints. `MeasuredGraph` supplies shape sizes, physical margins,
group titles and padding, edge label sizes, terminal label sizes (`EdgeMeasurement::source_label`/`target_label`, one per end, visible edges only),
and marker envelopes. Styling remains with the caller, indexed by semantic identity. Node measurements include their already measured labels.
In layered placement a node too small for its connector ends grows (its outline; the margins stay), unless it is measured with
`NodeMeasurement::fixed_size`, and the caller paints the shape at the placed outline (see the ports below).
Attachment outlines support rectangles, diamonds, ellipses, normalized polygons, and elliptic cylinders; unrelated routes avoid conservative
rectangular layout bounds.

| Input meaning                         | Representation                                                                                                                                                                                                         |
|---------------------------------------|------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| Extra link dashes                     | `Edge::min_span`, applied once in the edge's owning scope                                                                                                                                                              |
| Invisible layout link                 | `Edge::visible = false`; participates in ranking, produces no painted route or label                                                                                                                                   |
| Bidirectional connector               | One `Edge`, with both source and target marker measurements                                                                                                                                                            |
| Connection to a subgraph              | `Endpoint::Group`, including ancestor/descendant links and self-loops                                                                                                                                                  |
| Local direction                       | `Group::direction`, inherited when absent; ignored by a group linked to the outside, which takes its parent's (as in Mermaid, in both modes); with `LayoutOptions::wrap_isolated`, its isolated members wrap into rows |
| Hard rank requirement                 | `RankConstraint`, between immediate children of one scope                                                                                                                                                              |
| Hard within-rank precedence           | `OrderConstraint`, between immediate children of one scope                                                                                                                                                             |
| Hard rank equality                    | `SameRankConstraint`, between sibling nodes                                                                                                                                                                            |
| Edge between same-rank nodes (*flat*) | An `OrderConstraint` between its ends fixes their facing sides across the flow; no centre or terminal labels; its minimum span is not applied                                                                          |
| Requested port side                   | `Edge::source_side` / `Edge::target_side`, on a node end (or a group end in grid placement) of an edge that is no loop                                                                                                 |
| Swimlanes                             | `LayoutOptions::lanes`: the top-level groups are lanes                                                                                                                                                                 |

Same-rank classes (the transitive closure of the same-rank constraints) rank as one vertex; after ranking each edge gets its own ends back, so
ordering and placement see the member it really connects. A rank constraint between two members of one class is a contradiction (`hard-rank-cycle`).
The validator holds same-rank items to one rank and one centre along the flow. A flat edge needs an order constraint between its own ends (a
transitive order is not enough) and docks on their facing sides (the order constraint's `before` end on its right, or bottom in horizontal flows); it
is routed like the other non-channel connectors. Its ends spill off a side too short for them like connector ends: the validator accepts an end off
its facing side only while another route end docks on that side (`flat-docking`). Cycles affect temporary ranking orientations only; ties in feedback
selection follow model order (the first declared edge touching each child, source before target), so a request written before its response stays
forward. A feedback edge is drawn as the reversed connector: it leaves its source on the incoming side and enters its target on the outgoing side,
through the same channels as forward edges. Returned paths always run from the original semantic source to the original target. A self-loop leaves and
returns on one side across the flow (right in vertical flows, top in horizontal ones), or on the next side when that one is full (the other side
across the flow, then the flow side with fewer ends; a side is full when its ends, packed as tightly as a crowded side allows, do not fit its part of
the node's outline; a loop alone on a side always fits), through separate departure and arrival attachments; its positive minimum rank span is
deliberately not applied to itself.

A requested side overrides the side rule for that end (flow sides, flat edges, spilling) and is never rotated by repairs; layered ranking and ordering
use the caller’s constraints, and grid placement reads the side pair directly. The end docks on the side among its other ports; the stub, its marker
and a turning clearance are reserved there like a spilled end's. The validator checks that the route leaves (or enters) the node on that side along
its normal. A point-like node (1x1) merges the ports of a side, so its edges meet at its center (architecture junctions).

`LayoutScene` contains only original semantic node/group/edge identities, label placements, terminal label placements (`terminal_labels`),
authoritative boundary portals, marker rectangles, and complete bounds. Groups and text remain upright in all four flow directions. Group titles stay
at the physical top, centered unless a connector entering the box stands in their band (then they float beside it, below); the title band (the title's
columns plus clearance, from the top border to below the title) is reserved, so routes pass beside the title. `PortalKind::GroupEndpoint` and
`PortalKind::Transit` remain distinct in the hierarchy plan; only semantic endpoints receive markers.

Groups have two modes. By default (`LayoutOptions::nested_groups`; not in lane mode) no group is open: every linked group is closed and connects
through portals; as in Mermaid it ignores its own direction and takes its parent's. In both modes, an edge ending on a group inside another, its other
end not strictly inside the group's parent, drops the group's own direction too (as Mermaid 12.2.0 draws it). With shared layers (`nested_groups:
false`, and always in lane mode), groups are laid out as in Mermaid's dagre: a group with a link to the outside (an edge with exactly one end strictly
inside it; an edge ending on the group itself does not count) is *open*: it has no layout of its own and ignores its own direction. Its members are
ranked and ordered with the rest of the nearest closed ancestor (or the root), kept contiguous between a start and an end border vertex on every layer
the group spans, and its box is the rectangle around those borders, extended along the flow by its padding, its members' docking stubs and, in
vertical flows, its title band. Feedback selection is decided group by group: arcs between a group and its siblings are oriented with the group as one
unit, then the arcs inside it. Long-edge dummies stay inside the groups of their ends while those groups span their rank (dagre's parent dummy
chains); labels stay in their edge's owning group. A vertical flow's title stands centred at the top of its box unless a connector entering the box's
first layer stands in its band: then it floats to the clear place nearest the centre, and only where none fits does the box widen, as far as the title
needs beside the entries (a lane's title stays centred: the lane widens on one side until it clears them). Routes cross an open box exactly once for
each end inside it (the box blocks edges without an end inside it, and confines edges with both), and its portals are recorded where they cross. An
edge to an open group itself ranks against the group's first or last rank, whichever faces its other end once feedback selection has oriented it, and
docks on the box border there, beside an anchor that orders it among the group's members; quality candidates move that dock along the border to face
the other end's dock where a node outside faces it and the border has room. A *closed* group keeps a separate layout with its own direction and
assigned portals, and connectors attach to it on its flow side like any other child: a group without a link to the outside, and a linked group that is
empty, named by a rank or order constraint, or the endpoint of an edge to itself or into its own interior (a linked group still ignores its own
direction). A closed group's own boundary does not occupy a rank inside it, and content narrower or shorter than its title or interface is centered.

In lane mode (`LayoutOptions::lanes`) every top-level group is a lane: an open group that spans the whole layout along the flow, side by side with the
other lanes across it in declaration order, sharing its borders with its neighbours (their border blocks are one block in placement, with no gap).
Lanes are no units: their members rank and order together (feedback selection and the stacking of top-level groups see a lane's children as top-level
units), every working vertex stays in a lane (long-edge dummies in their source's lane, labels of edges between lanes in the lane their dummy takes
there), ordering keeps the lanes in their order in every layer, and connectors cross lane borders freely (an edge with one end in a lane crosses its
border once). A lane's title stands on its border at the flow's physical top in vertical flows and at its physical left in horizontal ones, measured
as drawn (a rotated title's rotated box); placement reserves its extent and a member's loop label beside it (a lane cannot grow across). Every
top-level item must be a lane and no edge or constraint may name a lane (`InvalidInput`); the lanes form one component. Every arrangement the ordering
makes keeps the declared lane order, so no order it scores breaks it. Lanes without members still get one layer. A label lies wholly in one lane; a
label beside a member that reaches a horizontal flow's lane title moves all lanes' start along the flow (lanes never grow across: their neighbours
share the border). The validator checks that the lanes are contiguous bands in order with one extent along the flow (`lane-band`) and that each label
lies in one lane (`label-lane`).

Success requires independent structural and geometric validation. This checks identity coverage, measured sizes (each outline equals its measurement,
or the size the layout grows the node to: `node-bounds`), containment, sibling overlap, docking
direction (along the outline's outward normal at the dock; at a corner, outward from both edges or within the cone of their normals), requested sides,
minimum spans and hard constraints (against the reported ranks and orders and against the placed boxes), route continuity (no route doubles back along
its own line), node/label/title/marker clearance, label carriers, distinct tracks, and authorized container crossings. Failed searches return a
structured error, never a partially routed scene. Crossings between distinct edges are permitted.

## Pipeline

Grid placement runs one candidate per round. Layered placement can try a second alignment if the first fails validation, fails to route,
exceeds the layer order's crossing count, or needs a reroute. A round with no valid candidate can request more space or different attachments.

Ranking breaks cycles by weighted feedback selection over the strongly connected components, then runs longest-path initialization and feasible-tree
network simplex; ordering follows ELK's layer sweep crossing minimizer (the algorithm only): stable barycenter sweeps from the model order and seeded
restarts, the start of fewest inversion-counted crossings kept, then two-sided greedy switching, declaration order breaking ties (with nested groups,
one sweep over each hierarchy of closed groups: a linked child is entered where its parent's sweep passes it, its border ports take the parent's order
of their outer ends and give the parent their places, as in ELK's hierarchical layer sweep; every scope then ends its reduction with its border ports
held and is placed once, replaying the orders); compound layouts give each edge its lowest common ancestor scope and allocate group endpoints and
portals in the parent's order; routing reserves rank channels, label envelopes and markers and runs a heading-aware A* on windowed Hanan grids.

Coordinate assignment builds four Brandes–Köpf-style alignment candidates with size and port offsets. Compaction solves the full block separation
constraints together rather than reproducing the original sink/class-shift machinery. This accounts for both classes of failure described in the 2020
erratum; it favors straightforward constraint checking over the paper's linear-time bound. Block separation constraints are solved as a longest path
in topological order, with a Bellman-Ford check only when blocks wrap around each other. Network simplex computes cut values with Gansner's postorder
rule over low/lim subtree intervals, so a pivot costs O(V + E), and returns its best feasible ranking when the pivot budget is reached. Crossing
reduction caches its window counts per sweep and recounts only the windows a reordered layer affects.

Long visible edges get a working vertex at every occupied rank they cross (dense links); long invisible ones get at most two (entry and exit) and an
interval link whose positions the sweeps interpolate. The ordering scorer stores one interval per multi-gap link and interpolates its intersections
with occupied layers on demand. Ordering and compaction do not claim a linear running-time bound.

Ranks are doubled internally (and halved again in the scene): a labeled connector owned by a scope gets a label vertex on the odd rank nearest its
middle. Crossing reduction orders label vertices with all other vertices, coordinate assignment puts each on its own connector's line, and the label
layer's extent is the largest label; gaps between neighbouring item ranks keep their spacing. A loop's label, or that of a segment ending at its own
scope's boundary, sits just beyond its child's dock with the carrier along the dock normal; a reserved shelf in the owning scope is only the last
resort. A label is hosted once even when its edge crosses several boundaries. Its own edge can pass beneath its background only through the explicit
carrier; all other edges avoid the label envelope.

Terminal labels (a class relation's cardinalities) are placed after routing (`terminals.rs`), beside their end's route rather than on it: first beside
the route's first stretch from the dock, just past the node, on the right of the direction leaving the node and clear of the end's marker, then on the
left, then further along the route up to its middle, and otherwise at the nearest free spot around that first choice on a grid (steps of the clearance
or half the label's smaller side, whichever is larger). A spot keeps the edge clearance from nodes, group borders and title bands, other labels,
markers and other routes (half of it from its own route), stays inside the edge's owning group and out of every group its end is not in. The gap at a
dock with a terminal label reserves the label's extent along the side's normal (`spacing::plan`), so the first choice usually fits; a label without
room fails its candidate (`terminal-label-room`, a space repair). Candidates are generated lazily; each costs one check per obstacle it is tested
against, at most `WorkBudget::terminal_label_checks` (default 16,000,000) per label and solve, beyond which the candidate fails with
`terminal-label-budget`. Terminal label sizes count toward the input's conservative extent. The validator checks coverage, sizes, containment (in the
scene's bounds and the groups), title bands and that no route enters a terminal label.

Ordinary connectors between adjacent layers are routed first, as a channel: each gets a vertical drop from its port, one horizontal track and a
vertical entry, with overlapping pairs ordered by fewer crossings and label bands avoided. Before ranking, a node (layered placement, not a
point-like junction at most a clearance across, nor `fixed_size`) grows along a side where the ends predicted there lack a pitch or more of the
room the tight packing of distinct ports needs (a side with a requested end: the uncrowded spacing), within its part beyond a corner's diagonal
where the adjacent side is occupied too, and the layout runs on the grown sizes; a circle grows in both axes. Sides the prediction misses stay as
measured. Ports on a side are ordered by their opposite end; where
the ports of two adjacent sides would meet at their common corner (on a slanted or curved outline, or a small one), both sides keep to their own part
of the outline, split at the diagonal toward the bounding box's corner; a side that cannot separate all ports with marker clearance merges consecutive
compatible ends into shared ports, whose connectors share only a common trunk. After placement and routing, two branches that still turn together can
split earlier: the longer two-bend branch moves one clearance toward their dock if its required stub fits, both new runs are clear and the finished
scene validates. A successful crossing exchange at another node takes precedence. A node side too short even for one port per role and marker (packed
as tightly as a crowded side allows, within its part of the outline) moves its widest-marker ends that an adjacent side has room for there (an open
group's box keeps their stubs inside), decided once per scope before loops and placement: away from the node's loops' documented side, then the side
with more room left, then the left or top one; ends hosting a label beside the dock stay, and no end moves to a labeled loop's documented side or, in
a horizontal flow, to the top side of a member of a titled open group (the title band lies above it). Everything else (feedback edges, loops, labeled
connectors, and long edges, which take a clear crossing-free straight or L-shaped route when one exists and otherwise follow their ordered corridor)
is routed afterwards. It first tries unobstructed Manhattan paths, then A* on the implicit Hanan grid of a window around its endpoints, widened twice
and finally to the whole scope. States carry the travel heading, so bends cost and no route turns back along its own line; legs joined at stubs,
waypoints and label carriers respect each other's directions. Each scope's obstacles are indexed once per candidate and committed tracks lazily.
Obstacles, title bands, marker envelopes, and label envelopes are hard constraints. Collinear tracks already committed are excluded, except another
connector's run into or out of the routed segment's own (merged) port, its trunk, which the grid search may share as one run with it: straight on from
the source stub, or joined towards the port and followed to the target stub (a crowded port's approaches would otherwise seal it off); perpendicular
crossings have a cost. After routing, the stair pass (`routing/stairs.rs`) slides a route's run that lies between two runs of its own direction onto
the line of the run two before or after it (two bends fewer, the length kept), and slides a bump's middle run (the runs beside it opposite) the same
way, shortening the run after it, which keeps its direction or vanishes (four bends fewer); it moves the portals on that run along their sides, where
the new runs keep the clearance from nodes, labels, title bands, markers, group borders, other routes (a segment straight across a new run, at least
the clearance from its ends, is allowed where the routes so crossed together cross the new runs no more often than the removed ones) and the rooms
other routes' terminal labels are first tried in, and each moved portal keeps a clearance from its peers (it may pass one whose route crosses the
removed runs, unless that route ends at the peer's group or the two routes' order at another group side they both cross would then disagree) and
`2 * clearance` from its side's ends and title; the route's label on the slid run moves with it where its new place keeps the clearance, its group and
the scene's bounds and stays clear of the route's own markers (one on a vanishing run keeps the route as it is); endpoints never move and no portal
leaves its route. A second sweep retries the routes with a stair near the boxes the first sweep's slides swept (a later route's slide can free an
earlier one). The compaction and the balance run the pass again on their trials (with the placed terminal labels as obstacles). Search failure refers
to the current geometry and routing choices, not a proof that the semantic graph is infeasible.

On the finished nested drawing, an unlabeled connector that detours across group borders can use its first or last transverse track for a
two-bend route. The trial moves its transit portals together along their original sides and preserves the docks and obstacle clearances.
Independent connectors may move an existing crossing across a border when neither connector gains a crossing with the other.

The refinement loop applies targeted channel, boundary, and attachment repairs within a deterministic budget. It retains complete valid candidates and
never trades geometric validity for an aesthetic score.

A one-dimensional compaction (`engine/compact.rs`) moves nodes, group sides, titles, labels and vertical route runs across the flow (horizontal flows
on the transposed scene) for every component outside lane mode; no group widens, the stair pass runs again on the result, and it is kept only when it
validates and has no more crossings, bends or route length. The two runs of a Z step (consecutive runs of a route that continue in the same direction)
stay two clearances apart, or as far apart as they are when closer: a shorter step reads as a jog. A title floats in its group's header band (it meets
only what overlaps that band): it never holds the group's sides apart, keeps its centred place where that costs no side any shift, and otherwise
stands as near the centre as it fits (the renderer paints it there). Above 400,000 constraint arcs (ties, group sides and separations; parts whose
padded extents meet keep their pair separation, others only their nearest neighbours'), with an invalid result or out of the work budget left for it,
it is skipped with a `compaction-skipped` diagnostic. A balance (`engine/compact/balance.rs`) follows on the same constraints: the sets of parts that
translate together (a node with its docked runs, markers and labels; a route's run; a group with its title and outermost members) move toward the
median offset of the runs their routes continue in, in either direction, pushing the sets in their way, within the drawing's extent and with every
group's width kept; a Z step then goes flat (two bends fewer) where one run's set can move onto the other run's line alone, keeping every other
constraint and lengthening its routes by at most the step, when that leaves, for a step of at most two clearances, fewer such steps, and for a wider
one fewer bends and no new such step; after the stair pass runs again on it, it is kept only when it validates, has no more crossings or bends and
shortens the routes (or keeps their length with fewer bends), is tried again without its flattened steps when they keep it from being kept, and is
otherwise skipped with a `balance-skipped` diagnostic.

## Budgets

A component is laid out in one attempt (`engine.rs`): the ordering stage (`engine/ordering.rs`) places every ordering option (dense links and, with
labeled connectors, dense links with label ranks; each reduced in full) as the finish routes its first alignment (bending track floor, aligned
attachments; the spanning floor where a scope reads its children's placed sizes or ports: a wrapping scope with a child group, shared layers or lanes
(`LayoutOptions::nested_groups` off or `lanes` on: no hierarchy sweep), where a closed child group has a portal, and a hierarchy a repair-turned
transit takes out of the sweep) and chooses the one of fewest order crossings or a smaller-area trade, judged on that placed area; the finish
(`engine/finish.rs`) routes the chosen placement as placed in its first alignment (replaying the order where it was placed with the spanning floor),
replays the order in the second only where the first has no valid solve or more routed crossings than its layer orders, and in the others of the first
`candidates` (at most four) only where neither is valid; `quality` picks the round's winner and the trade rule lets another of the round's candidates
replace it. An order that fails in every alignment hands the round to the other order. There are no runner-up orders of a winner and no routed
refinement.

A component uses the large layout structure when its visible connector count reaches `LayoutOptions::large_layout_connectors` (default 100;
`usize::MAX` disables it). At the default threshold, a single layout scope reaching that count in visible connector segments plus measured centre
labels also selects the large structure. In the large layout structure, a long visible connector gets a transit vertex at every layer it crosses, as
in ELK and dagre, so ordering and placement reserve its way and routing plans each layer gap instead of searching across several ranks (a connector
whose transits change column is a chain: straight runs through the layers, joined in each gap by a piece that gap's channel plans with everything else
crossing it); transits are spaced for lines (two clearances, at least 40 % of the node gap between transits and 60 % next to a node) rather than for
nodes. Smaller components order with dense links too; a long connector with a vertex at every interior layer routes as a chain wherever its column
changes, in either structure. Every component uses the same router: it keeps clear channel plans, tests direct alternatives, and searches a windowed
grid with lanes along committed tracks for the remaining segments. A corridor without a complete channel plan can use the improvement-probe budget to
search for a better route. A failed probe keeps the feasible route.

`QualityMetrics` reports crossings, bends, route length, area, declaration displacement, feedback decisions, working vertices, simplex pivots, search
expansions, peak implicit search-grid size, attempts, repair rounds, and cache reuse. Counters describe the selected solve except for search
expansions, peak grid size, and candidate attempts, which include attempted candidates. Runtime belongs to the calling host and is measured by the
corpus example.

Determinism covers the engine version, measured input, options and budget on a given target. There is no randomized map iteration or hidden layout
history. Cross-target bitwise floating-point identity is not promised. The crate is checked for `wasm32-unknown-unknown`; callers own execution and
rendering on that target.

## Verification and visual review

From the workspace root:

```sh
cargo test -p zonks-flow --locked
cargo clippy -p zonks-flow --all-targets --locked -- -D warnings
cargo fmt -p zonks-flow -- --check
cargo check -p zonks-flow --target wasm32-unknown-unknown --locked
```

The graph simulator is exercised by `cargo test -p zonks-flow --test fuzz`. Use `cargo run -p zonks-flow --example layout_json -- graph.json` to
inspect a measured numerical graph.

Algorithm
references: [Gansner et al., directed graph layout and network simplex](https://graphviz.org/documentation/TSE93.pdf), [Rüegg et al., size- and port-aware coordinate assignment](https://rtsys.informatik.uni-kiel.de/~biblio/downloads/papers/gd15.pdf),
and [Brandes, Walter, and Zink, coordinate-assignment erratum](https://arxiv.org/abs/2008.01252).

Candidate scores use dimensionless length and area, normalized by the measured node sizes. Declaration displacement compares semantic objects within
the same rank, excluding boundary terminals and long-edge dummies.

Spacing reservations are local: marker lengths belong to their terminal side, label extents to one selected rank gap, and container capacity to
individual boundary sides. Multiple labels in one channel receive separate cross-flow slots. Asymmetric marker reservations shift the label carrier
into the usable part of its gap.

Routing failures carry edge, scope, and a `SpaceTarget` (rank gap, boundary side, or scope fallback). Each retry applies one concrete demand. If an
alignment finished routing and failed scene validation, its first failed check guides the repair ahead of an unfinished alignment’s routing failure.
Attachment revisions rotate only the failed edge's terminals/portals; scope geometry caches invalidate the affected scope and ancestors.
`reused_repair_scopes` counts unaffected scope placements reused during repair. The search budget is shared across retries.

zonks's renderer lays out every graph family with zonks-flow: flowcharts, agentflow, ER, requirement, use-case, class, state, architecture and
swimlane diagrams (class cardinalities are terminal labels; Mermaid's layout names are aliases. Architecture has its
own adapter in `diagrams/architecture/flow.rs`. The layered adapter reads the renderer's family-neutral layout input (`diagrams/graph/layout.rs`) and
uses the renderer's Mermaid parsers, font and label measurements, style handling, and SVG painter. It preserves declaration identities, invisible rank
constraints, loops, group endpoints, mixed group directions, and each family's markers (envelopes from the family's marker definitions,
`layout/markers.rs`). A state's notes lie beside it: the adapter dissolves their untitled note group (its box is drawn around the notes on the first
note's side afterwards) and asks for same-rank and order constraints, so each note edge is a flat edge; concurrency regions are untitled groups side
by side. As in Mermaid, a subgraph's own `direction` applies only when no link crosses its border (the engine's rule for linked groups). Numerical
outlines include normalized polygons and vertical/horizontal cylinders in addition to rectangles, diamonds, and ellipses. Edges paint as validated
orthogonal polylines (an invisible link, which the engine does not route, as Mermaid's unstroked path between its ends' centers); renderer-side curve
interpolation and line hops are not applied. Explicit backend errors propagate; there is no other layout to fall back to.

Naming it explicitly in the `.mmd` file's front matter (the same as no `layout`):

```text
---
config:
  layout: zonks-flow
---
flowchart LR
    A[Parse] --> B[Measure] --> C[Layout] --> D[Render]
```

Render a Mermaid file with `cargo run -p zonks-cli -- render diagram.mmd -o diagram.svg`.
