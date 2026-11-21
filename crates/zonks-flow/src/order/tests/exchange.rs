//! Chain exchange.
use super::super::exchange::exchange;
use super::super::hierarchy::Nest;
use super::*;

/// Two long connectors (A→X and B→Y over two transits each) that cross
/// between the first two layers and cross back between the last two
/// exchange their transits: no crossing is left.
/// The two chains of `chains_crossing_twice_exchange_their_transits`,
/// before any exchange.
fn two_chains() -> Layered {
    let mut g = Layered::default();
    for rank in [0, 0, 1, 1, 2, 2, 3, 3] {
        g.nodes.push(WorkNode {
            size: Size::new(10.0, 10.0),
            rank,
            original: None,
        });
        g.cluster.push(None);
        g.border.push(None);
        g.transits.push(rank == 1 || rank == 2);
    }
    // A = 0 over 2 and 4 to X = 6; B = 1 over 3 and 5 to Y = 7.
    g.layers.push(vec![v(0), v(1)]);
    g.layers.push(vec![v(3), v(2)]);
    g.layers.push(vec![v(5), v(4)]);
    g.layers.push(vec![v(6), v(7)]);
    for (edge, path) in [(0, [0, 2, 4, 6]), (1, [1, 3, 5, 7])] {
        for w in path.windows(2) {
            g.links.push(Link {
                source: v(w[0]),
                target: v(w[1]),
                edge: EdgeId(edge),
                source_offset: 0.0,
                target_offset: 0.0,
                source_port: None,
                target_port: None,
            });
        }
    }
    g
}

#[test]
fn chains_crossing_twice_exchange_their_transits() {
    let g = two_chains();
    assert_eq!(Scorer::new(&g).unwrap().scored(&g).0, 2);
    let mut nests = [Nest {
        g,
        parent: None,
        children: Vec::new(),
        outer: Vec::new(),
    }];
    exchange(&mut nests, &[0], WorkBudget::default()).unwrap();
    let g = &nests[0].g;
    assert_eq!(g.layers[l(1)], vec![v(2), v(3)]);
    assert_eq!(g.layers[l(2)], vec![v(4), v(5)]);
    assert_eq!(Scorer::new(g).unwrap().scored(g).0, 0);
}

/// A hard precedence that the exchange would break keeps the chains: the
/// exchange is weighed by the scorer, which counts a broken precedence as
/// infinitely many crossings.
#[test]
fn an_exchange_keeps_hard_precedence() {
    let mut g = two_chains();
    g.precedence.push((v(3), v(2)));
    let mut nests = [Nest {
        g,
        parent: None,
        children: Vec::new(),
        outer: Vec::new(),
    }];
    exchange(&mut nests, &[0], WorkBudget::default()).unwrap();
    assert_eq!(nests[0].g.layers[l(1)], vec![v(3), v(2)]);
}
