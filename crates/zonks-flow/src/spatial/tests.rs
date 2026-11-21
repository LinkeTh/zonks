use super::*;
#[test]
fn index_matches_linear_queries_including_zero_width_tracks() {
    let rectangles: Vec<_> = (0..200)
        .map(|i| Rect::new((i % 20) as f64 * 10.0, (i / 20) as f64 * 10.0, if i % 3 == 0 { 0.0 } else { 5.0 }, 6.0))
        .collect();
    let index = Index::new(rectangles.clone());
    for i in 0..300 {
        let a = Point::new((i % 30) as f64 * 7.0, (i % 17) as f64 * 6.0);
        let b = Point::new(a.x + 42.0, a.y);
        let mut tests = 0;
        assert_eq!(index.blocked(a, b, &mut tests), rectangles.iter().any(|r| r.intersects_segment(a, b)));
        assert!(tests < rectangles.len());
    }
}
#[test]
fn envelopes_match_query_pruning_under_rounding() {
    // The root's right edge rounds below the second rectangle's.
    let mut rectangles = vec![Rect::new(378.12, 0.0, 1.0, 10.0)];
    rectangles.extend((0..12).map(|_| Rect::new(823.46, 0.0, 606.28, 10.0)));
    let index = Index::new(rectangles);
    for x in [1429.74, 1429.7400001, 1429.7400002, 379.12, 378.12] {
        let b = Rect::new(x, 2.0, 0.0, 5.0);
        let mut queried = vec![];
        index.query(b, |i| {
            queried.push(i);
            false
        });
        let mut enveloped = vec![];
        index.query_envelopes(Rect::new(0.0, 0.0, 2000.0, 10.0), |i, e| {
            if e.touches(b) {
                enveloped.push(i);
            }
        });
        assert_eq!(queried, enveloped, "x = {x}");
    }
}
