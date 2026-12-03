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
