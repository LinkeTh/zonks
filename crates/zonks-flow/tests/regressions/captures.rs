//! Captured suite cases (`FLOW_CAPTURE`, `regressions/flowchart/<name>.mmd`)
//! under `tests/fixtures/captures/`, each pinning what one change bought.
use super::*;

/// `name`'s layout (the base layout without `refinement`): its crossings,
/// bends and route pairs crossing more than once.
fn metrics(name: &str, refinement: bool) -> (usize, usize, usize) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/captures");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/{name}.{ext}.json")).unwrap();
    let g: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let mut options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    options.refinement = refinement;
    let r = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&g, &options, &r.scene).unwrap();
    let e = &r.scene.edges;
    let doubles = (0..e.len())
        .flat_map(|i| (i + 1..e.len()).map(move |j| (i, j)))
        .filter(|&(i, j)| geometry::route_crossings(&e[i].points, &e[j].points) > 1)
        .count();
    (r.metrics.crossings, r.metrics.bends, doubles)
}

/// A gap beside a closed child is sized for its border ports at their own
/// places, where portal assignment keeps them, not at the alignment's even
/// slots: with the slots, staircase pieces miss the narrower band and two
/// routes cross twice (crossings 12, a double).
#[test]
fn a_gap_counts_border_ports_at_their_places() {
    assert_eq!(metrics("fuzz-elk-random-308", false), (10, 98, 0));
}

/// Border ports whose inner ends are a closed child's ports follow those
/// ports' places where every peer of the child's side has one and leads
/// to a border port: held where compaction packed them, the connectors
/// through three nested boxes zigzagged at each border (138 bends; 82
/// before the scopes also tried their boxes' ports at their own places,
/// `scope::ordering::ports`).
#[test]
fn border_ports_follow_a_closed_childs_ports() {
    assert_eq!(metrics("fuzz-elk-random-221", false), (1, 60, 0));
}

/// A side whose free peers do not fit between its border ports moves those
/// ports the least, not the whole side to an even spread: there the inner
/// corridors leave their portals and loop back across the routes beside
/// them (crossings 212, 14 pairs crossing twice).
#[test]
fn a_crowded_side_keeps_its_border_ports_near_their_places() {
    assert_eq!(metrics("fuzz-elk-random-561", false), (176, 344, 0));
}

/// A label does not move onto another connector's dummy on its item rank:
/// that connector's lane would leave it (84 bends).
#[test]
fn a_label_keeps_off_another_connectors_dummy() {
    assert_eq!(metrics("fuzz-elk-random-115", true), (13, 76, 0));
}

/// A lane moving onto a port's line keeps off the loops beside the items
/// between: a loop around the lane crosses it twice (crossings 11).
#[test]
fn a_lane_keeps_off_a_loop_beside_its_run() {
    assert_eq!(metrics("fuzz-elk-random-406", false), (9, 58, 0));
}

/// A search pays a crossing for each planned run of a connector still to
/// come (a labeled lane's carrier): free, it crosses that lane twice
/// (crossings 7).
#[test]
fn a_search_pays_for_pending_runs() {
    assert_eq!(metrics("fuzz-elk-random-512", false), (5, 74, 0));
}

/// A connector whose transit passes a label on one side, while both its
/// end columns lie under or beyond that label, takes two pieces around its
/// transit: planned whole, its track passes the label on the other side and
/// crosses both labeled connectors out to their labels and back (crossings
/// 8, two pairs crossing twice).
#[test]
fn a_transit_beside_a_label_splits_its_connector() {
    assert_eq!(metrics("fuzz-elk-random-543", false), (4, 52, 0));
}

/// A lane does not move onto a port's line past a label in its exit gap:
/// there its exit piece would pass the label on the other side than its
/// dummies do, and the labeled connector crosses it out to the label and
/// back (crossings 4, a pair crossing twice).
#[test]
fn a_lane_keeps_its_side_of_a_label_in_its_exit_gap() {
    assert_eq!(metrics("fuzz-elk-random-894", false), (2, 50, 0));
}

/// `nclamvn__Viet-ERP__2` under `layout: grid` (20 nodes, 56 labeled
/// connectors, most at four nodes): labels on the legs walled routes in,
/// whatever room the space repairs gave, until a relaxed-retry pass (since
/// removed) shelved them all (23 solves). Carriers now keep
/// room off the stub tips of crowded sides (`grid::labels::place`): the
/// first round lays every label out on its connector.
#[test]
fn a_grid_whose_labels_walled_routes_in_lays_them_out_at_once() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/captures");
    let read = |ext: &str| std::fs::read_to_string(format!("{dir}/viet-erp-2-grid.{ext}.json")).unwrap();
    let g: MeasuredGraph = serde_json::from_str(&read("graph")).unwrap();
    let options: LayoutOptions = serde_json::from_str(&read("options")).unwrap();
    let r = layout(LayoutRequest::new(&g, &options)).unwrap_or_else(|e| panic!("{e}"));
    validate::scene(&g, &options, &r.scene).unwrap();
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    assert_eq!((r.metrics.candidates, r.scene.labels.len()), (1, 56));
}

/// An edge between two sibling boxes on adjacent layers, ending on each box
/// itself, docks on the line of its other portal where that fits: the parent
/// aligned the boxes by predicted slots their places did not match, and the
/// link jogged once (bends 4 in both layouts). In boxes only as tall as
/// their members need (`scope::finish`) that line can lie nearer a corner
/// than the side's port spacing: it still fits as near as docking puts the
/// other portal (`visual-check-71` and `-67` jogged, bends +2).
#[test]
fn a_box_link_docks_on_its_facing_portal() {
    assert_eq!(metrics("e2e-flowchart-visual-check-70", false), (0, 2, 0));
    assert_eq!(metrics("e2e-flowchart-visual-check-70", true), (0, 2, 0));
    assert_eq!(metrics("e2e-flowchart-visual-check-71", false), (0, 4, 0));
    assert_eq!(metrics("e2e-flowchart-visual-check-71", true), (0, 2, 0));
    assert_eq!(metrics("e2e-flowchart-visual-check-67", false), (0, 0, 0));
    assert_eq!(metrics("e2e-flowchart-visual-check-67", true), (0, 0, 0));
}

/// Two loops on one side of a node, a labeled one declared first and an
/// unlabeled one: side by side, the labeled loop's return around its label
/// came down between the other loop's legs, and the two crossed twice
/// (crossings 2, 46 bends; at a narrower node the label left for the shelf,
/// crossing two other routes twice). Nested, the labeled loop's ports
/// enclose the other's (`docks::nest_loops`).
#[test]
fn loops_on_one_side_nest_around_a_labeled_one() {
    assert_eq!(metrics("fuzz-elk-random-452", false), (0, 40, 0));
}

/// A nested box whose side of border ports has several outer ends: the
/// parent aligned it by even slots, which its compact side's places did
/// not match, and both connectors through it jogged twice, once inside
/// the outer box and once between the two (bends 12 in both layouts).
/// Placed again with the ports' own places, the box lines up with the
/// run of corridors below its sibling (`scope::ordering::ports`; the
/// default layout took 6 bends before a lone member's fan packed by its
/// clearance, jdi #372).
#[test]
fn a_box_side_of_several_outer_ends_tries_its_own_places() {
    assert_eq!(metrics("fuzz-elk-random-370", false), (0, 10, 0));
    assert_eq!(metrics("fuzz-elk-random-370", true), (0, 10, 0));
}
