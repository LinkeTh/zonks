//! The hierarchy sweep's per-child decision: a large child fixed as a
//! block where that lowers the summed score.
use super::*;

/// A pseudo-random source (xorshift) from `seed`.
fn rng(seed: u64) -> impl FnMut(usize) -> usize {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    move |n| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    }
}

/// A layer of `n` new vertices of `g` on rank `rank`, ports where `ports`.
fn add_layer(g: &mut Layered, n: usize, rank: i64, ports: bool) -> Vec<VertexIx> {
    let layer: Vec<VertexIx> = (0..n)
        .map(|_| {
            g.nodes.push(WorkNode {
                size: Size::new(10.0, 10.0),
                rank,
                original: None,
            });
            g.cluster.push(None);
            g.border.push(None);
            g.ports.push(ports);
            VertexIx::new(g.nodes.len() - 1)
        })
        .collect();
    g.layers.push(layer.clone());
    layer
}

/// A link of `g` from `source` to `target`.
fn link(g: &mut Layered, source: VertexIx, target: VertexIx) -> usize {
    g.links.push(Link {
        source,
        target,
        edge: EdgeId(g.links.len() as u32),
        source_offset: 0.0,
        target_offset: 0.0,
        source_port: None,
        target_port: None,
    });
    g.links.len() - 1
}

/// A parent of three layers of `side` vertices, the middle one holding a
/// closed child, and the child: `ports` border ports above and below
/// `inner` layers of `width` vertices. Every parent vertex above the child
/// links into it through a pseudo-random top port, every one below out of
/// it through a bottom port; the child's layers link pseudo-randomly, each
/// vertex to two above it, each bottom port from one above; or, not
/// `tangled`, as straight chains (`ports` equal to `width`).
fn pair(seed: u64, side: usize, ports: usize, inner: usize, width: usize, tangled: bool) -> Vec<Nest> {
    let mut next = rng(seed);
    let mut p = Layered::default();
    let above = add_layer(&mut p, side, 0, false);
    let middle = add_layer(&mut p, side, 2, false);
    let below = add_layer(&mut p, side, 4, false);
    for k in 0..side {
        link(&mut p, above[k], middle[next(side)]);
        link(&mut p, middle[k], below[next(side)]);
    }
    let vertex = middle[side / 2];
    let mut c = Layered::default();
    let mut layers = vec![add_layer(&mut c, ports, 0, true)];
    for li in 0..inner {
        layers.push(add_layer(&mut c, width, 2 + 2 * li as i64, false));
    }
    layers.push(add_layer(&mut c, ports, 2 + 2 * inner as i64, true));
    for li in 1..layers.len() {
        let (up, here) = (layers[li - 1].clone(), layers[li].clone());
        let fan = if li == layers.len() - 1 { 1 } else { 2 };
        for (k, &v) in here.iter().enumerate() {
            if !tangled {
                link(&mut c, up[k], v);
                continue;
            }
            for _ in 0..fan {
                link(&mut c, up[next(up.len())], v);
            }
        }
    }
    let (top, bottom) = (&layers[0], &layers[layers.len() - 1]);
    let mut outer = vec![];
    for &v in &above {
        outer.push((top[next(ports)], link(&mut p, v, vertex), false));
    }
    for &v in &below {
        outer.push((bottom[next(ports)], link(&mut p, vertex, v), true));
    }
    vec![
        Nest {
            g: p,
            parent: None,
            children: vec![(1, vertex)],
            outer: vec![],
        },
        Nest {
            g: c,
            parent: Some(0),
            children: vec![],
            outer,
        },
    ]
}

/// The nests `hierarchy` fixes as blocks in `pair`'s layerings.
fn fixed(seed: u64, side: usize, ports: usize, width: usize, tangled: bool) -> Vec<usize> {
    let inner = if tangled { 2 } else { 1 };
    let mut nests = pair(seed, side, ports, inner, width, tangled);
    hierarchy(&mut nests, WorkBudget::default()).unwrap()
}

/// A tangled child of 264 vertices orders better on its own, and its
/// small parent follows its ports: it is fixed.
#[test]
fn a_large_child_ordered_alone_is_fixed() {
    for seed in 0..3 {
        assert_eq!(fixed(seed, 12, 12, 120, true), [1], "seed {seed}");
    }
}

/// A child of straight chains (384 vertices) gains nothing on its own,
/// while its free ports cost the parent crossings: the trial is undone.
#[test]
fn a_child_that_does_not_lower_the_summed_score_stays_in_the_sweep() {
    for seed in 0..3 {
        assert!(fixed(seed, 30, 128, 128, false).is_empty(), "seed {seed}");
    }
}

/// A tangled child of 244 vertices (fixed in a trial, were it tried) is
/// below twice `SWEEP_VERTICES`: never tried.
#[test]
fn a_child_below_the_threshold_is_never_tried() {
    for seed in 0..3 {
        assert!(fixed(seed, 12, 12, 110, true).is_empty(), "seed {seed}");
    }
}
