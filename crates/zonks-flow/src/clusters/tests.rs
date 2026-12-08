use super::*;
fn ix(c: usize) -> Option<ClusterIx> {
    Some(ClusterIx::new(c))
}
fn clusters(parent: Vec<Option<usize>>, spans: Vec<(i64, i64)>) -> Clusters {
    Clusters {
        scopes: (0..parent.len()).map(|i| ScopeId(i as u32 + 1)).collect(),
        parent: parent.into_iter().map(|p| p.map(ClusterIx::new)).collect(),
        items: vec![],
        lanes: vec![None; spans.len()],
        spans,
        index: BTreeMap::new(),
    }
}
#[test]
fn dummies_stay_in_the_source_cluster_then_enter_the_target_cluster() {
    // Cluster 0 spans ranks 0..4, cluster 1 (nested in 2) spans 8..10,
    // cluster 2 spans 6..12.
    let c = clusters(vec![None, Some(2), None], vec![(0, 4), (8, 10), (6, 12)]);
    assert_eq!(c.dummy(ix(0), ix(1), 2), ix(0));
    assert_eq!(c.dummy(ix(0), ix(1), 4), ix(0));
    assert_eq!(c.dummy(ix(0), ix(1), 5), None);
    assert_eq!(c.dummy(ix(0), ix(1), 6), ix(2));
    assert_eq!(c.dummy(ix(0), ix(1), 8), ix(1));
    // Inside one cluster, dummies belong to it.
    assert_eq!(c.dummy(ix(1), ix(2), 11), ix(2));
}
#[test]
fn labels_prefer_ranks_between_the_one_sided_clusters() {
    let c = clusters(vec![None, None], vec![(0, 6), (10, 12)]);
    // Middle of 0..12 is 6, inside cluster 0: the label moves to 7..9.
    assert_eq!(c.label_rank(ix(0), ix(1), 0, 12, false), 7);
    // Without room between the clusters, the middle wins.
    let tight = clusters(vec![None, None], vec![(0, 6), (6, 12)]);
    assert_eq!(tight.label_rank(ix(0), ix(1), 0, 12, false), 5);
    // A label inside one cluster takes the plain middle.
    assert_eq!(c.label_rank(ix(0), ix(0), 0, 4, false), 1);
    // On item ranks: the next rank, where it stays between the ends and
    // before the target's cluster.
    assert_eq!(c.label_rank(ix(0), ix(0), 0, 4, true), 2);
    assert_eq!(c.label_rank(ix(0), ix(1), 0, 12, true), 8);
    assert_eq!(c.label_rank(ix(0), ix(0), 0, 2, true), 1);
    // Without room between the clusters, never onto the target cluster's first rank.
    assert_eq!(tight.label_rank(ix(0), ix(1), 0, 12, true), 5);
}
