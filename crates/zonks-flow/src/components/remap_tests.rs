use super::*;
#[test]
fn related_diagnostics_move_to_the_full_graph_scopes() {
    // Two components; the later one's group is scope 1 locally and
    // scope 2 in the full graph (scope 1 there is the first one's).
    let mut full = MeasuredGraph::default();
    for id in [100, 101] {
        full.add_group(Group::new(id), GroupMeasurement::new(id));
    }
    for (id, group) in [(0, 100), (1, 101)] {
        let mut node = Node::new(id);
        node.parent = Some(GroupId(group));
        full.add_node(node, NodeMeasurement::new(id, 10.0, 10.0));
    }
    let options = LayoutOptions::default();
    let to = Hierarchy::build(&full, &options).unwrap();
    let later = split(&full, component_ids(&full.semantic, false))
        .into_iter()
        .find(|c| c.semantic.groups.iter().any(|g| g.id == GroupId(101)))
        .unwrap();
    let from = Hierarchy::build(&later, &options).unwrap();
    let local = from.scope(Some(GroupId(101)));
    let global = to.scope(Some(GroupId(101)));
    assert_ne!(local, global);
    let scoped = |code: &str| Diagnostic {
        scope: Some(local),
        ..Diagnostic::new(code, "")
    };
    let mut internal = scoped("open-group-order");
    internal.relate([scoped("nested")]);
    let mut dropped = scoped("budget-relaxed");
    dropped.relate([internal]);
    remap_diagnostic(&mut dropped, &from, &to);
    let internal = &dropped.related()[0];
    assert_eq!(dropped.scope, Some(global));
    assert_eq!(internal.scope, Some(global));
    assert_eq!(internal.related()[0].scope, Some(global));
}
