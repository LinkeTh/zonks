use super::*;
use crate::model::NodeId;

/// 0 ─┬─ 1 ── 3 ── 4
///    └─ 2
fn parent(s: ScopeId) -> Option<ScopeId> {
    [None, Some(0), Some(0), Some(1), Some(3)][s.0 as usize].map(ScopeId)
}

#[test]
fn walks_up_the_tree() {
    let tree = Tree::new(parent);
    let up: Vec<_> = tree.up_from(ScopeId(4)).map(|s| s.0).collect();
    assert_eq!(up, [4, 3, 1, 0]);
    assert_eq!(tree.chain(None).count(), 0);
    let below: Vec<_> = tree.below(ScopeId(4), ScopeId(1)).map(|s| s.0).collect();
    assert_eq!(below, [4, 3]);
    assert_eq!(tree.below(ScopeId(1), ScopeId(1)).count(), 0);
    assert!(tree.is_ancestor(ScopeId(1), ScopeId(4)));
    assert!(tree.is_ancestor(ScopeId(4), ScopeId(4)));
    assert!(!tree.is_ancestor(ScopeId(2), ScopeId(4)));
    assert!(!tree.is_ancestor(ScopeId(4), ScopeId(1)));
}

#[test]
fn common_ancestors() {
    let tree = Tree::new(parent);
    let lca = |a, b| tree.common_ancestor(ScopeId(a), ScopeId(b)).0;
    assert_eq!(lca(4, 2), 0);
    assert_eq!(lca(4, 3), 3);
    assert_eq!(lca(3, 4), 3);
    assert_eq!(lca(4, 4), 4);
    assert_eq!(lca(0, 4), 0);
    assert_eq!(lca(2, 2), 2);
    // Siblings and cousins.
    assert_eq!(lca(1, 2), 0);
    assert_eq!(lca(3, 2), 0);
}

#[test]
fn edge_spans() {
    // Nodes: 10 in scope 4, 11 in scope 2; groups g1, g2 and g3 own scopes
    // 1, 2 and 3 (g1 and g2 siblings at the root, g3 inside g1).
    let tree = Tree::new(parent);
    let parent_of = |e: Endpoint| match e {
        Endpoint::Node(NodeId(10)) => ScopeId(4),
        Endpoint::Node(_) => ScopeId(2),
        Endpoint::Group(GroupId(1) | GroupId(2)) => ScopeId(0),
        Endpoint::Group(_) => ScopeId(1),
    };
    let scope_of = |g: GroupId| ScopeId(g.0);
    let span = |a, b| {
        let s = tree.span(a, b, parent_of, scope_of);
        (s.start.0, s.end.0, s.owner.0)
    };
    let (n10, n11) = (Endpoint::Node(NodeId(10)), Endpoint::Node(NodeId(11)));
    let (g1, g2, g3) = (Endpoint::Group(GroupId(1)), Endpoint::Group(GroupId(2)), Endpoint::Group(GroupId(3)));
    assert_eq!(span(n10, n11), (4, 2, 0));
    // A group end with the other end inside it starts inside the group.
    assert_eq!(span(g1, n10), (1, 4, 1));
    assert_eq!(span(n10, g3), (4, 3, 3));
    // A group end with the other end outside it starts in its parent.
    assert_eq!(span(g3, n11), (1, 2, 0));
    // A self-loop on a group stays in its parent.
    assert_eq!(span(g1, g1), (0, 0, 0));
    // Nested group ends: the inner group lies inside the outer one.
    assert_eq!(span(g1, g3), (1, 1, 1));
    // Sibling groups (neither contains the other) meet in their parent.
    assert_eq!(span(g1, g2), (0, 0, 0));
    assert_eq!(span(g3, g2), (1, 0, 0));
    assert_eq!(span(n10, g2), (4, 0, 0));
}
