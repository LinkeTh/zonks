use super::mermaid_labels;
use crate::svg::Bounds;

/// Whether `b` meets the axis-parallel segment from `p` to `q`.
fn crosses(b: Bounds, p: (f64, f64), q: (f64, f64)) -> bool {
    let (x0, x1) = (p.0.min(q.0), p.0.max(q.0));
    let (y0, y1) = (p.1.min(q.1), p.1.max(q.1));
    x0 <= b.x + b.w && x1 >= b.x && y0 <= b.y + b.h && y1 >= b.y
}

/// The turned label of `a:B -[…]- T:c` (zonks-suite
/// architecture-edge-label-wrap-icon-40): `drawEdges` puts it right of its
/// edge, where the route of `b:B -- T:d` runs. It moves to the left of its
/// edge instead of staying on zonks-flow's box centred across the edge
/// (jdi #321).
#[test]
fn a_label_whose_mermaid_spot_is_taken_moves_beside_its_edge_not_across_it() {
    let config = serde_json::json!({});
    let db = |source: &str| crate::parse::from_source(super::super::parse_db_with, source, &config).unwrap().1;
    let blocked = db("architecture-beta\n  service a\n  service c\n  service b\n  service d\n  a:B -[x]- T:c\n  b:B -- T:d\n");
    let free = db("architecture-beta\n  service a\n  service c\n  a:B -[x]- T:c\n");
    // The label's turned box around its origin and its centre's offset from the midpoint, as `Painter::label_box` gives them.
    let label = Bounds {
        x: 5.808,
        y: -18.84,
        w: 193.872,
        h: 37.68,
    };
    let drawn = [Some((label, (label.x + label.w / 2.0, 0.0))), None];
    let node = |x: f64, y: f64| Bounds { x, y, w: 80.0, h: 80.0 };
    let nodes = [node(-40.0, -80.0), node(-40.0, 300.0), node(120.0, -80.0), node(120.0, 300.0)];
    let (from, to) = ((0.0, 0.0), (0.0, 300.0));
    let path = |points: Vec<(f64, f64)>| super::EdgePath { points, label: (0.0, 150.0) };
    let placed = |db: &super::Db, k: usize| {
        let mut edges = vec![path(vec![from, to]), path(vec![(160.0, 0.0), (160.0, 300.0)])];
        edges.truncate(db.edges.len());
        mermaid_labels(db, &drawn[..k], &nodes[..2 * k], &[], &mut edges, 8.0);
        let (cx, cy) = edges[0].label;
        Bounds {
            x: cx - label.w / 2.0,
            y: cy - label.h / 2.0,
            ..label
        }
    };
    // Unblocked, the label takes `drawEdges`' spot right of the edge.
    let right = placed(&free, 1);
    assert!((right.x - label.x).abs() < 1e-9, "{right:?}");
    // Blocked, the mirrored spot left of the edge, at the same distance.
    let left = placed(&blocked, 2);
    assert!((left.x + left.w + label.x).abs() < 1e-9, "{left:?}");
    for b in [right, left] {
        assert!(!crosses(b, from, to), "{b:?} meets its edge");
    }
}

/// The inspection reports an edge label's box where it is drawn: a lone
/// edge's long label is the drawing's outermost part (right of a vertical
/// edge, turned; below a horizontal one), so the painted extent, the
/// viewBox less its padding, ends at the inspected box (jdi #331).
#[test]
fn the_inspected_label_box_is_the_drawn_one() {
    let words = "a fairly long label that should wrap somewhere ".repeat(6);
    for (sides, far) in [("a:B -[{}]- T:c", 0), ("a:R -[{}]- L:c", 1)] {
        let source = format!("architecture-beta\n  service a\n  service c\n  {}\n", sides.replace("{}", words.trim()));
        let (svg, inspection) = crate::inspect::capture(|| crate::render(&source, "arch").unwrap());
        let xml = roxmltree::Document::parse(&svg).unwrap();
        let view: Vec<f64> = xml
            .root_element()
            .attribute("viewBox")
            .unwrap()
            .split(' ')
            .map(|v| v.parse().unwrap())
            .collect();
        let edge = &inspection.layouts[0].edges[0];
        let (cx, cy, w, h) = edge.label.expect("a labelled edge");
        let (&(x0, y0), &(x1, y1)) = (edge.points.first().unwrap(), edge.points.last().unwrap());
        let label = Bounds {
            x: cx - w / 2.0,
            y: cy - h / 2.0,
            w,
            h,
        };
        // Beside its edge, not across it, as `drawEdges` puts it.
        assert!(!crosses(label, (x0, y0), (x1, y1)), "{label:?} meets its edge");
        // `architecture.padding`, 40 by default, around the painted extent.
        let pad = 40.0;
        let painted_end = view[far] + view[far + 2] - pad;
        let label_end = [label.x + label.w, label.y + label.h][far];
        assert!(
            (painted_end - label_end).abs() < 1e-3,
            "{sides}: painted to {painted_end}, inspected label to {label_end}"
        );
    }
}

/// Two labelled connectors that leave one group's side and enter another's
/// stay straight: the gap between the groups holds each label with the room
/// `labels::place` keeps off crowded ends, so neither label falls back to a
/// shelf row that sends its edge around the drawing (jdi #355, zonks-suite
/// regressions/architecture/grid-caption-and-label).
#[test]
fn labelled_connectors_sharing_group_sides_stay_straight() {
    let source = "architecture-beta
  group top(cloud)[Entry services]
  service left(server)[Short] in top
  service right(database)[Database] in top
  group bottom(cloud)[A group title over arriving ports]
  service out(disk)[Store] in bottom
  service backup(disk)[Backup] in bottom
  left:B -[write]-> T:out
  right:B -[copy]-> T:backup
  align row left right
  align row out backup
  align column left out
  align column right backup
";
    let (_, inspection) = crate::inspect::capture(|| crate::render(source, "arch").unwrap());
    let edges = &inspection.layouts[0].edges;
    assert_eq!(edges.len(), 2);
    for edge in edges {
        assert_eq!(edge.points.len(), 2, "a bent connector: {:?}", edge.points);
        let (cx, cy, _, _) = edge.label.expect("a labelled edge");
        let (&(x0, y0), &(x1, y1)) = (edge.points.first().unwrap(), edge.points.last().unwrap());
        // The label sits on its connector's straight run, between its ends.
        assert!((x0 - x1).abs() < 1e-9, "{:?}", edge.points);
        assert!(y0.min(y1) < cy && cy < y0.max(y1), "label at ({cx}, {cy}), edge {:?}", edge.points);
    }
}
