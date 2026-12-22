use super::{PathVertices, path_ends, push_display, simple_segments};

/// A vertex: its point, incoming and outgoing directions.
type Walked = (f64, f64, (f64, f64), (f64, f64));

/// The vertices `svgtypes` walks of `d`.
fn walked(d: &str) -> Option<Vec<Walked>> {
    let mut path = PathVertices::default();
    for segment in svgtypes::SimplifyingPathParser::from(d) {
        use svgtypes::SimplePathSegment as S;
        match segment.ok()? {
            S::MoveTo { x, y } => path.move_to(x, y),
            S::LineTo { x, y } => path.segment((x, y), (x, y), (x, y)),
            S::CurveTo { x1, y1, x2, y2, x, y } => path.segment((x1, y1), (x2, y2), (x, y)),
            S::Quadratic { x1, y1, x, y } => path.segment((x1, y1), (x1, y1), (x, y)),
            S::ClosePath => path.close(),
        }
    }
    Some(vertices(&path))
}

fn vertices(path: &PathVertices) -> Vec<Walked> {
    path.vertices.iter().map(|v| (v.x, v.y, v.incoming, v.outgoing)).collect()
}

/// The painters' path data walks as `svgtypes` walks it; other data is
/// left to `svgtypes`.
#[test]
fn simple_path_data_walks_as_svgtypes_does() {
    let simple = [
        "M2642.004097519133,1469.5079999999998L2642.0040975191337,694.8567820975799Q2642.0040975191337,687.7857142857143 2649.075165330999,687.7857142857143L3019.0932297072677,687.7857142857143",
        "M 0 0.5 L 11.5 7 L 0 13.5 L 3 7 z",
        "M0,0C1,2,3,4,5,6L-1500,+.5Z",
        "M0,0C1,2,3,4,5,6L-1500,+.5",
        "M1.,2 L3 , 4",
        " M1-2L.5.5 ",
        "M0,0Q0,0 0,0",
        "M0,0",
        "M0,0L0,0L1,1",
        "M0,0L1,1L1,1",
        "M0,0L0,0L0,0Q2,2 3,3C3,3 3,3 3,3",
    ];
    for d in simple {
        let mut path = PathVertices::default();
        assert!(simple_segments(d, &mut path).is_some(), "{d}");
        assert_eq!(Some(vertices(&path)), walked(d), "{d}");
        let mut full = PathVertices::default();
        for segment in svgtypes::SimplifyingPathParser::from(d) {
            use svgtypes::SimplePathSegment as S;
            match segment.expect("simple data") {
                S::MoveTo { x, y } => full.move_to(x, y),
                S::LineTo { x, y } => full.segment((x, y), (x, y), (x, y)),
                S::CurveTo { x1, y1, x2, y2, x, y } => full.segment((x1, y1), (x2, y2), (x, y)),
                S::Quadratic { x1, y1, x, y } => full.segment((x1, y1), (x1, y1), (x, y)),
                S::ClosePath => full.close(),
            }
        }
        let (first, last) = (&full.vertices[0], full.vertices.last().expect("a vertex"));
        let expected = [(first.x, first.y, first.angle(true, false)), (last.x, last.y, last.angle(false, false))];
        assert_eq!(path_ends(d), Some(expected), "{d}");
    }
    for d in [
        "M0,0 10,10",
        "m0,0l1,1",
        "M0,0H5",
        "M0,0L1",
        "M0,0Zx",
        "M0,0L1e,2",
        "M0,0L1em,2",
        "M0,0L1e3,2",
        "L0,0",
        "M0,0M1,1",
        "M0,0A1,1,0,0,1,2,2",
    ] {
        assert!(simple_segments(d, &mut PathVertices::default()).is_none(), "{d}");
    }
}

/// Matrix numbers are written as `Display` writes them.
#[test]
fn numbers_are_written_as_display_writes_them() {
    let mut value: f64 = 1.234567890123456e-9;
    while value < 1e19 {
        for n in [value, -value, (value * 1e9).round() / 1e9, value.round(), -value.round()] {
            let mut out = String::new();
            push_display(&mut out, n);
            assert_eq!(out, n.to_string());
        }
        value *= 1.37;
    }
}
