//! `layout: grid`: the settings and cells of Mermaid 12.4.1's
//! `placement.spec.ts`, and the examples of its `grid-layout.md` per family.
use super::*;
use crate::diagrams::graph::data::LayoutNode;
use serde_json::json;

fn node(id: &str, metadata: Option<Value>, placement_id: Option<&str>) -> LayoutNode {
    LayoutNode {
        id: id.into(),
        metadata: metadata.and_then(|m| m.as_object().cloned()),
        placement_id: placement_id.map(str::to_owned),
        ..LayoutNode::default()
    }
}

fn cells_of(nodes: Vec<LayoutNode>, grid: Value) -> Result<Vec<CellPlacement>> {
    let items: Vec<Item> = nodes
        .iter()
        .map(|_| Item {
            parent: None,
            kind: ItemKind::Node {
                size: flow::Size::new(1.0, 1.0),
                outline: crate::diagrams::graph::measure::Outline::Rect,
                fixed_size: false,
            },
        })
        .collect();
    let data = LayoutData { nodes, edges: vec![] };
    settings(&json!({ "grid": grid })).cells(&data, &items)
}

fn cell(c: &CellPlacement) -> (Option<i64>, Option<i64>) {
    (c.row, c.column)
}

#[test]
fn settings_take_defaults_for_invalid_values() {
    let s = settings(&json!({}));
    assert_eq!(s.spacing, CellSpacing::default());
    assert_eq!((s.curve, s.corner_radius), ("rounded", 5.0));
    let s = settings(&json!({"grid": {"curve": "rounded", "edgeCornerRadius": 12, "rowGap": 7, "columns": 3.9}}));
    assert_eq!(
        (s.curve, s.corner_radius, s.spacing.row_gap, s.spacing.columns),
        ("rounded", 12.0, 7.0, 3)
    );
    let s = settings(&json!({"grid": {"curve": "unknown", "edgeCornerRadius": -1, "rowGap": -3, "cellGap": "9", "columns": -1}}));
    assert_eq!((s.curve, s.corner_radius), ("rounded", 5.0));
    assert_eq!(s.spacing, CellSpacing::default());
    for curve in CURVES {
        assert_eq!(settings(&json!({"grid": {"curve": curve}})).curve, curve);
    }
}

#[test]
fn inline_metadata_wins_field_by_field() {
    let cells = cells_of(
        vec![
            node("map-only", None, None),
            node("metadata-wins", Some(json!({"column": 4, "horizontalAlign": "left"})), None),
        ],
        json!({"placements": {
            "map-only": {"row": 3, "column": 3},
            "metadata-wins": {"row": 4, "column": 2, "horizontalAlign": "right", "verticalAlign": "bottom"},
        }}),
    )
    .unwrap();
    assert_eq!(cell(&cells[0]), (Some(3), Some(3)));
    assert_eq!(cell(&cells[1]), (Some(4), Some(4)));
    assert_eq!((cells[1].horizontal, cells[1].vertical), (CellAlign::Start, CellAlign::End));
}

#[test]
fn placement_ids_take_their_occurrences_in_source_order() {
    let service = |id| node(id, None, Some("service"));
    let cells = cells_of(
        vec![service("1"), service("2"), service("3")],
        json!({"placements": {"service": [{"row": 1, "column": 1}, {"row": 1, "column": 2}], "1": {"row": 9, "column": 9}}}),
    )
    .unwrap();
    assert_eq!(
        cells.iter().map(cell).collect::<Vec<_>>(),
        [(Some(1), Some(1)), (Some(1), Some(2)), (None, None)]
    );
    // A single object is a one-item array; an array of placements is ignored.
    let cells = cells_of(
        vec![service("1"), service("2")],
        json!({"placements": {"service": {"row": 1, "column": 2}}}),
    )
    .unwrap();
    assert_eq!(cells.iter().map(cell).collect::<Vec<_>>(), [(Some(1), Some(2)), (None, None)]);
    let cells = cells_of(vec![node("a", None, None)], json!({"placements": [{"row": 1, "column": 1}]})).unwrap();
    assert_eq!(cell(&cells[0]), (None, None));
}

#[test]
fn invalid_coordinates_fail_explicitly() {
    for (value, received) in [
        (json!(1.5), "1.5 (number)"),
        (json!("2"), "\"2\" (string)"),
        (json!(null), "null (null)"),
        (json!(true), "true (boolean)"),
        (json!([1]), "[array] (object)"),
        (json!(9_007_199_254_740_992.0), "9007199254740992 (number)"),
    ] {
        let error = cells_of(vec![node("bad", Some(json!({"row": value})), None)], json!({})).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("GRID_INVALID_COORDINATE: Invalid row for placement \"bad\": expected a safe integer; received {received}.")
        );
    }
    assert!(cells_of(vec![node("ok", Some(json!({"row": 1.0, "column": -5})), None)], json!({})).is_ok());
    let error = cells_of(
        vec![node("entity-CUSTOMER-0", None, Some("CUSTOMER"))],
        json!({"placements": {"CUSTOMER": {"row": 0.5, "column": 1}}}),
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "GRID_INVALID_COORDINATE: Invalid row for placement \"CUSTOMER\" (node \"entity-CUSTOMER-0\"): expected a safe integer; received 0.5 (number)."
    );
    let error = check_placements(&json!({"grid": {"placements": {"x": [{"row": 1}, {"column": "a"}]}}})).unwrap_err();
    assert!(error.to_string().contains("placement \"x[1]\""), "{error}");
}

/// The layout's node boxes by id.
fn layout(source: &str) -> Vec<crate::inspect::PlacedNode> {
    let (svg, mut inspection) = crate::inspect::capture(|| crate::EngineSession::new(crate::fonts::default()).render_svg(source, "g"));
    svg.unwrap_or_else(|e| panic!("{source}: {e}"));
    let layout = inspection.layouts.pop().expect("a layout");
    assert_eq!(layout.engine, "grid");
    layout.nodes
}

/// Each `(name, row, column)` placed in its cell: one track's items share
/// their centre, and tracks follow their numbers.
fn assert_cells(source: &str, cells: &[(&str, i64, i64)]) {
    let nodes = layout(source);
    let centre = |name: &str| {
        let n = nodes
            .iter()
            .find(|n| n.id == name || n.id.contains(&format!("-{name}-")))
            .unwrap_or_else(|| panic!("{name} in {nodes:?}"));
        (n.x, n.y)
    };
    for &(a, ra, ca) in cells {
        for &(b, rb, cb) in cells {
            let ((xa, ya), (xb, yb)) = (centre(a), centre(b));
            let order = |p: f64, q: f64| {
                if (p - q).abs() < 1e-6 {
                    std::cmp::Ordering::Equal
                } else {
                    p.total_cmp(&q)
                }
            };
            assert_eq!(order(ya, yb), ra.cmp(&rb), "rows of {a} and {b}");
            assert_eq!(order(xa, xb), ca.cmp(&cb), "columns of {a} and {b}");
        }
    }
}

#[test]
fn flowchart_inline_cells() {
    let source =
        "---\nconfig:\n  layout: grid\n---\nflowchart TB\n  A@{ row: 1, column: 1 } --> B@{ row: 1, column: 2 }\n  B --> C@{ row: 2, column: 2 }\n";
    assert_cells(source, &[("A", 1, 1), ("B", 1, 2), ("C", 2, 2)]);
}

#[test]
fn flowchart_nested_group_cells() {
    let source = "---\nconfig:\n  layout: grid\n  grid:\n    placements:\n      A: { row: 1, column: 1 }\n      B: { row: 2, column: 1 }\n      C: { row: 1, column: 2 }\n      G: { row: 1, column: 1 }\n---\nflowchart TB\n  subgraph G[\"Group One\"]\n    A[\"Alpha\"]\n    B[\"Beta\"]\n  end\n  C[\"Peer\"]\n  A --> C\n  B --> C\n";
    assert_cells(source, &[("A", 1, 1), ("B", 2, 1)]);
    assert_cells(source, &[("G", 1, 1), ("C", 1, 2)]);
    // Subgraph metadata as a statement of its own.
    let source =
        "---\nconfig:\n  layout: grid\n---\nflowchart LR\n  C\n  subgraph G\n    A\n  end\n  G@{ row: 1, column: 2 }\n  C@{ row: 1, column: 1 }\n";
    assert_cells(source, &[("C", 1, 1), ("G", 1, 2)]);
}

#[test]
fn flowchart_stacks_align_within_their_cell() {
    let source = "---\nconfig:\n  layout: grid\n  grid:\n    cellGap: 25\n---\nflowchart TB\n  A((A))@{ row: 1, column: 1, horizontalAlign: left, verticalAlign: bottom }\n  B[\"Beta\"]@{ row: 1, column: 1, horizontalAlign: right, verticalAlign: bottom }\n  A --> B\n";
    let nodes = layout(source);
    let by = |id: &str| nodes.iter().find(|n| n.id == id).expect("a node");
    let (a, b) = (by("A"), by("B"));
    // Alpha on the column's left, Beta (the wider) filling it, below.
    let (left, right) = (a.x - a.width / 2.0, b.x + b.width / 2.0);
    assert!(a.width < b.width, "{} {}", a.width, b.width);
    assert!((right - left - b.width).abs() < 1e-6, "{left} {right}");
    assert!(a.y < b.y, "a vertical stack");
    let source = "---\nconfig:\n  layout: grid\n---\nflowchart TB\n  A@{ row: 1, column: 1, verticalAlign: top }\n  B@{ row: 1, column: 1, verticalAlign: bottom }\n";
    let mut s = crate::EngineSession::new(crate::fonts::default());
    let error = s.render_svg(source, "g").unwrap_err();
    assert!(error.message.contains("GRID_CELL_ALIGNMENT_CONFLICT"), "{}", error.message);
}

#[test]
fn flowchart_partial_and_automatic_cells() {
    // Row only, column only, neither (two columns for four items).
    let source = "---\nconfig:\n  layout: grid\n---\nflowchart TB\n  A@{ row: 1, column: 1 }\n  B@{ row: 1 }\n  C@{ column: 1 }\n  D\n";
    assert_cells(source, &[("A", 1, 1), ("B", 1, 2), ("C", 2, 1), ("D", 2, 2)]);
    let source = "---\nconfig:\n  layout: grid\n  grid:\n    columns: 3\n---\nflowchart TB\n  A\n  B\n  C\n  D\n";
    assert_cells(source, &[("A", 1, 1), ("B", 1, 2), ("C", 1, 3), ("D", 2, 1)]);
    // Coordinates are ordered tracks, zero and negative ones too.
    let source = "---\nconfig:\n  layout: grid\n---\nflowchart TB\n  A@{ row: -5, column: 0 }\n  B@{ row: 100, column: -1 }\n";
    assert_cells(source, &[("A", -5, 0), ("B", 100, -1)]);
}

#[test]
fn agentflow_cells() {
    let source = "---\nconfig:\n  layout: grid\n---\nagentflow-beta\n  request[\"Receive request\"]@{ shape: input, row: 1, column: 1 }\n  plan[\"Plan work\"]@{ shape: task, row: 1, column: 2  }\n  run[\"Run tool\"]@{ shape: tool, row: 1, column: 3  }\n  publish[\"Publish result\"]@{ shape: action, row: 1, column: 4  }\n\n  request --> plan --> run --> publish\n";
    assert_cells(source, &[("request", 1, 1), ("plan", 1, 2), ("run", 1, 3), ("publish", 1, 4)]);
}

#[test]
fn state_cells() {
    let source = "---\nconfig:\n  layout: grid\n  grid:\n    columnGap: 300\n    placements:\n      Draft: { row: 1, column: 1 }\n      Review: { row: 1, column: 2 }\n      Published: { row: 2, column: 2 }\n---\nstateDiagram-v2\n\n  Draft --> Review\n  Review --> Published\n  Review --> Draft : changes requested\n";
    assert_cells(source, &[("Draft", 1, 1), ("Review", 1, 2), ("Published", 2, 2)]);
}

#[test]
fn class_cells() {
    let source = "---\nconfig:\n  layout: grid\n  grid:\n   columnGap: 100\n   rowGap: 100\n   placements:\n    Customer: { row: 1, column: 1 }\n    Order: {row: 1, column: 2}\n    Payment: {row: 2, column: 2}\n    Shipment: {row: 1, column: 3}\n---\nclassDiagram\n  Customer --> Order : places\n  Customer --> Payment : makes\n  Order --> Payment : pays with\n  Order --> Shipment : creates\n";
    assert_cells(source, &[("Customer", 1, 1), ("Order", 1, 2), ("Payment", 2, 2), ("Shipment", 1, 3)]);
}

#[test]
fn er_cells_by_entity_name() {
    let source = "---\nconfig:\n  layout: grid\n  grid:\n   columnGap: 150\n   rowGap: 100\n   placements:\n    CUSTOMER: { row: 1, column: 1 }\n    ORDER: { row: 1, column: 2 }\n    PAYMENT: { row: 2, column: 2 }\n    LINE_ITEM: { row: 1, column: 3 }\n---\nerDiagram\n  CUSTOMER ||--o{ ORDER : places\n  ORDER ||--|{ LINE_ITEM : contains\n  ORDER ||--o| PAYMENT : has\n";
    assert_cells(source, &[("CUSTOMER", 1, 1), ("ORDER", 1, 2), ("PAYMENT", 2, 2), ("LINE_ITEM", 1, 3)]);
}

#[test]
fn requirement_cells() {
    let source = "---\nconfig:\n  layout: grid\n  grid:\n   columnGap: 200\n---\nrequirementDiagram\n  requirement checkout {\n    id: 1\n    text: \"Customers can complete an order\"\n    risk: high\n    verifymethod: test\n  }\n\n  element storefront {\n    type: service\n    docref: \"checkout\"\n  }\n\n  storefront - satisfies -> checkout\n";
    assert_cells(source, &[("checkout", 1, 1), ("storefront", 1, 2)]);
}

#[test]
fn usecase_cells() {
    let source = "---\nconfig:\n  layout: grid\n  grid:\n    placements:\n      Customer: {row: 2, column: 1}\n      Browse: {row: 1, column: 2}\n      Checkout: {row: 2, column: 2}\n      Track: {row: 3, column: 2}\n---\nusecase-beta\n  actor Customer\n  Browse(\"Browse products\")\n  Checkout(\"Complete checkout\")\n  Track(\"Track order\")\n\n  Customer --> Browse\n  Customer --> Checkout\n  Customer --> Track\n";
    assert_cells(source, &[("Customer", 2, 1), ("Browse", 1, 2), ("Checkout", 2, 2), ("Track", 3, 2)]);
}

#[test]
fn mindmap_cells_by_authored_id() {
    // Node ids are tree numbers: root 0, Plan 1, Build 2, Test 3, Deploy 4.
    let source = "---\nconfig:\n  layout: grid\n  grid:\n    placements:\n      root: {row: 2, column: 2}\n      Plan: {row: 1, column: 1}\n      Build: {row: 1, column: 3}\n      Test: {row: 1, column: 4}\n      Deploy: {row: 3, column: 3}\n---\nmindmap\n  root((Release))\n    Plan\n    Build\n      Test\n    Deploy\n";
    assert_cells(source, &[("0", 2, 2), ("1", 1, 1), ("2", 1, 3), ("3", 1, 4), ("4", 3, 3)]);
    let source = "---\nconfig:\n  layout: grid\n  grid:\n    placements:\n      service:\n        - { row: 1, column: 1 }\n        - { row: 1, column: 2 }\n---\nmindmap\n  root((Services))\n    service[API]\n    service[Worker]\n    service[Automatically placed]\n";
    assert_cells(source, &[("1", 1, 1), ("2", 1, 2), ("0", 2, 1), ("3", 2, 2)]);
}

#[test]
fn every_grid_curve_paints() {
    for curve in CURVES {
        let source = format!(
            "---\nconfig:\n  layout: grid\n  grid:\n    curve: {curve}\n    edgeCornerRadius: 10\n---\nflowchart TB\n  A@{{ row: 1, column: 1 }} --> B@{{ row: 2, column: 2 }}\n"
        );
        let svg = crate::EngineSession::new(crate::fonts::default())
            .render_svg(&source, "g")
            .unwrap_or_else(|e| panic!("{curve}: {e}"));
        let d = (svg.split("data-edge=\"true\"").next())
            .and_then(|s| s.rsplit(" d=\"").next())
            .and_then(|s| s.split('"').next())
            .expect("an edge path");
        let curved = d.contains('C') || d.contains('Q');
        assert_eq!(curved, !matches!(curve, "linear" | "step" | "stepAfter" | "stepBefore"), "{curve}: {d}");
    }
}

/// Mermaid's `sanitizeGridPlacements` rejects a directive's invalid grid
/// coordinate whatever the layout.
#[test]
fn directive_coordinates_are_checked_under_every_layout() {
    let front = |row: &str| format!("---\nconfig:\n  grid:\n    placements:\n      A: {{ row: {row} }}\n---\nflowchart TB\n  A --> B\n");
    let error = crate::render(&front("1.5"), "a").unwrap_err();
    assert!(
        error.to_string().contains("GRID_INVALID_COORDINATE: Invalid row for placement \"A\""),
        "{error}"
    );
    assert!(crate::render(&front("2"), "a").is_ok());
    let pie = "%%{init: {\"grid\": {\"placements\": {\"A\": {\"column\": \"x\"}}}}}%%\npie\n  \"a\": 1\n";
    let error = crate::render(pie, "a").unwrap_err();
    assert!(
        error.to_string().contains("GRID_INVALID_COORDINATE: Invalid column for placement \"A\""),
        "{error}"
    );
    assert_eq!(error.category, crate::ErrorCategory::Preprocess);
    // A mixed sequence is dropped before the coordinates are checked.
    let mixed = "---\nconfig:\n  grid:\n    placements:\n      A: [{ row: 1.5 }, 1]\n---\nflowchart TB\n  A --> B\n";
    assert!(crate::render(mixed, "a").is_ok());
}
