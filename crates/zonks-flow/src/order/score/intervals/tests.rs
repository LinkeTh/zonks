//! Window membership remains exact after a sparse graph fills its mask budget.
use super::*;

#[test]
fn sparse_windows_match_direct_queries_when_the_mask_budget_runs_out() {
    const WINDOWS: usize = 1024;
    let mut links: Vec<_> = (0..4096)
        .map(|i| {
            let start = i / 32;
            let end = if i % 64 == 0 { WINDOWS } else { start + 2 };
            let piece = Piece {
                source: VertexIx::new(0),
                target: VertexIx::new(1),
                length: (end - start) as f64,
                shift: (0.0, 0.0),
                rows: (0, 1),
            };
            Interval::new(start, end, i, EdgeId(i as u32), start as i64, piece)
        })
        .collect();
    let coverage = Coverage::new(&mut links, WINDOWS);
    assert!(coverage.windows.iter().any(|w| matches!(w, Window::Masks(_))));
    assert!(coverage.windows.iter().any(|w| matches!(w, Window::Sparse)));
    assert!(coverage.masks.len() <= 4 * (links.len() + WINDOWS));
    for w in (0..WINDOWS).rev() {
        let mut active = Vec::new();
        coverage.visit(&links, w, &mut |p| active.push(p.link));
        let expected = links.iter().filter(|p| p.start <= w && w < p.end).map(|p| p.link);
        assert!(expected.eq(active), "window {w}");
    }
}
