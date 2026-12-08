use super::*;
use crate::diagrams::graph::data::LayoutEdge;

#[test]
fn short_jogs_and_marker_stubs_share_at_most_half_a_run() {
    for (route, start_marker, expected) in [
        (
            &[(0., 0.), (20., 0.), (20., 4.), (40., 4.)][..],
            "none",
            "M0,0L18,0Q20,0 20,2L20,2Q20,4 22,4L40,4",
        ),
        (&[(0., 0.), (6., 0.), (6., 20.)][..], "arrow_point", "M4,0L5,0Q6,0 6,1L6,20"),
    ] {
        let edge = LayoutEdge {
            arrow_type_start: start_marker.into(),
            ..Default::default()
        };
        let placed = PlacedEdge {
            points: route.iter().map(|&(x, y)| P { x, y }).collect(),
            x: None,
            y: None,
            curve: "rounded",
            radius: 5.0,
            data_points: None,
            terminal_centers: vec![],
        };
        assert_eq!(edge_path_d(&edge, &placed, false).unwrap().0, expected);
    }
}

#[test]
fn two_offsets_use_the_original_direction_even_when_the_markers_overlap() {
    let mut points = [P { x: 0.0, y: 1.0 }, P { x: 2.0, y: 1.0 }];
    apply_marker_offsets(&mut points, "arrow_point", "arrow_point");
    assert_eq!(points_json(&points), r#"[{"x":4,"y":1},{"x":-2,"y":1}]"#);
    assert_eq!(points_json(&[]), "[]");
}

#[test]
fn linear_bounds_match_the_emitted_path_in_every_spelling() {
    // Plain numbers, both exponent spellings and a negative zero.
    let mut path = EdgeCommands::default();
    path.move_to(P { x: -0.0, y: 3e16 });
    path.line_to(P { x: 12.5, y: -1e-7 });
    path.line_to(P { x: -4.0, y: 2.0 });
    assert_eq!(path.data, "M0,3e16L12.5,-1e-7L-4,2");
    assert_eq!(path.bounds.bounds(), crate::svg::path::bounding_box(&path.data));
}

#[test]
fn rounded_bounds_match_the_emitted_path_at_curved_extrema() {
    let points = [P { x: -0.0, y: 1e-8 }, P { x: -4.25, y: 9.0 }, P { x: 7.0, y: 3.125 }];
    let (path, _, bounds) = rounded_path(&points, 2.5, false).unwrap();
    assert_eq!(bounds, crate::svg::path::bounding_box(&path));
    let zero = P { x: -0.0, y: -0.0 };
    let (_, _, bounds) = rounded_path(&[zero, zero], 2.5, false).unwrap();
    assert_eq!(bounds.x.to_bits(), 0.0_f64.to_bits());
    assert_eq!(bounds.y.to_bits(), 0.0_f64.to_bits());
}
