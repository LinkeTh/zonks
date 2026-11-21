use super::*;

#[test]
fn object_keys_put_array_indices_first() {
    let keys: Vec<String> = ["b", "10", "a", "2", "01"].iter().map(|s| (*s).into()).collect();
    let order: Vec<&str> = key_order(&keys).iter().map(|&i| keys[i].as_str()).collect();
    assert_eq!(order, ["2", "10", "b", "a", "01"]);
}
