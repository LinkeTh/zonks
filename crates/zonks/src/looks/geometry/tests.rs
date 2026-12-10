use super::{Subpath, ellipse, fillet, flatten, pixel, slant};

fn square() -> Vec<Subpath> {
    flatten("M0 0H40V20H0Z").unwrap()
}

#[test]
fn flatten_samples_curves_and_closes_rings() {
    let subs = flatten("M0 0L10 0Q20 0 20 10ZM5 5l1 1").unwrap();
    assert_eq!(subs.len(), 2);
    assert!(subs[0].closed && !subs[1].closed);
    assert_eq!(subs[0].points.len(), 2 + 12, "the quadratic is sampled");
    assert_eq!(subs[1].points, vec![(5.0, 5.0), (6.0, 6.0)], "relative commands are absolute");
    assert!(flatten("M0 0 L").is_none());
    // Back at its start without `Z`: a ring all the same.
    let ring = flatten("M0 0L10 0L10 10L0 0").unwrap();
    assert!(ring[0].closed && ring[0].points.len() == 3);
}

#[test]
fn fillet_rounds_each_corner_within_its_segments() {
    let d = fillet(&square(), 11.0);
    assert_eq!(d.matches('C').count(), 4, "{d}");
    // The 20 px sides cap the cut at 10.
    assert!(d.starts_with("M10 0") && d.ends_with('Z'), "{d}");
    // A smooth ellipse has no corner to round.
    assert!(!fillet(&[ellipse(0.0, 0.0, 30.0, 20.0)], 11.0).contains('C'));
}

#[test]
fn pixel_traces_the_enclosed_cells() {
    // Cells whose centres the 40 × 20 rectangle encloses: exactly its own.
    assert_eq!(pixel(&square(), 5.0), "M0 0L40 0L40 20L0 20Z");
    // A ring traces its hole as a second loop.
    let ring = flatten("M0 0H30V30H0ZM10 10V20H20V10Z").unwrap();
    assert_eq!(pixel(&ring, 5.0).matches('M').count(), 2);
    // Open strokes step between snapped vertices.
    let open = flatten("M1 1L9 6").unwrap();
    assert_eq!(pixel(&open, 5.0), "M0 0H10V5");
    // Rings under two cells across keep their snapped box: a dot is one
    // cell, a thin bar a row of cells.
    assert_eq!(pixel(&[ellipse(12.0, 12.0, 2.5, 2.5)], 5.0), "M10 10H15V15H10Z");
    assert_eq!(pixel(&flatten("M2 1H60V9H2Z").unwrap(), 5.0), "M0 0H60V10H0Z");
}

#[test]
fn slant_turns_then_shears() {
    let (x, y) = slant((10.0, 10.0), 45.0, 0.0);
    assert!((x - 20.0).abs() < 1e-9 && (y - 10.0).abs() < 1e-9);
    let (x, y) = slant((10.0, 0.0), 0.0, 90.0);
    assert!(x.abs() < 1e-9 && (y - 10.0).abs() < 1e-9);
}
