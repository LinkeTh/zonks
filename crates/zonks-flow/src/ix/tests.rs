use super::*;

index_type!(
    /// A test index.
    Ix
);

#[test]
fn indices_order_as_their_positions() {
    assert!(Ix::new(1) < Ix::new(2));
    assert_eq!(Ix::new(7).index(), 7);
    assert_eq!(<Ix as Idx>::new(3), Ix::new(3));
}

#[test]
fn vectors_push_index_and_enumerate() {
    let mut v: IxVec<Ix, &str> = IxVec::new();
    assert!(v.is_empty());
    assert_eq!(v.next_index(), Ix::new(0));
    let a = v.push("a");
    let b = v.push("b");
    assert_eq!((a, b), (Ix::new(0), Ix::new(1)));
    assert_eq!((v[a], v[b], v.len()), ("a", "b", 2));
    v[a] = "c";
    v.swap(a, b);
    assert_eq!(v.as_raw(), &["b", "c"]);
    assert_eq!(v.indices().collect::<Vec<_>>(), [a, b]);
    let enumerated: Vec<_> = v.iter_enumerated().map(|(i, s)| (i, *s)).collect();
    assert_eq!(enumerated, [(a, "b"), (b, "c")]);
    assert_eq!(v.get(Ix::new(2)), None);
    let filled: IxVec<Ix, u8> = IxVec::filled(3, 9);
    assert_eq!(filled.as_raw(), [9, 9, 9]);
}

#[test]
#[should_panic]
fn indexing_past_the_end_panics_as_a_slice_does() {
    let v: IxVec<Ix, i32> = IxVec::filled(2, 0);
    let _ = v[Ix::new(2)];
}
