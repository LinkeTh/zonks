use super::ordering::exact_sides;
use super::*;
#[test]
fn docking_keeps_only_settled_exact_sides() {
    let side = |n: u32, s: Side| (Endpoint::Node(NodeId(n)), s);
    let ends = |e: &[u32]| e.iter().map(|&e| (EdgeId(e), true)).collect::<Vec<_>>();
    let order: SideOrders = [
        (side(0, Side::Bottom), (ends(&[1, 2]), true)),
        (side(1, Side::Top), (ends(&[3, 4]), true)),
        // An end toward a portal placed later (seed 1467): a stand-in.
        (side(2, Side::Right), (ends(&[5, 6]), false)),
    ]
    .into_iter()
    .collect();
    let settled = exact_sides(order.clone(), None);
    assert_eq!(settled.keys().copied().collect::<Vec<_>>(), [side(0, Side::Bottom), side(1, Side::Top)]);
    // The rounds ran out and the last coordinates reorder node 1's side
    // (seed 564): docking orders it by the real positions.
    let mut placed = order.clone();
    placed.get_mut(&side(1, Side::Top)).unwrap().0.reverse();
    let settled = exact_sides(order, Some(&placed));
    assert_eq!(settled.into_iter().collect::<Vec<_>>(), [(side(0, Side::Bottom), ends(&[1, 2]))]);
}
