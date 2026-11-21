use super::*;

#[test]
fn num_is_total() {
    let mut v = [2.0, f64::NAN, -0.0, 1.0, 0.0, f64::NEG_INFINITY, f64::NAN];
    v.sort_by(|a, b| num(*a, *b));
    assert_eq!(v[0], f64::NEG_INFINITY);
    assert!(v[1] == 0.0 && v[1].is_sign_negative() && v[2] == 0.0);
    assert_eq!(&v[3..5], &[1.0, 2.0]);
    assert!(v[5].is_nan() && v[6].is_nan());
}
