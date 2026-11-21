use super::*;

/// `round` and a copy without the finiteness guard (d3-format's) agree on
/// every input, including the non-finite and signed-zero ones.
#[test]
fn round_matches_the_unguarded_copy() {
    let unguarded = |x: f64| {
        let f = x.floor();
        if x - f >= 0.5 { f + 1.0 } else { f }
    };
    for x in [
        0.0,
        -0.0,
        0.5,
        -0.5,
        1.5,
        -1.5,
        2.4999999999999996,
        0.49999999999999994,
        -0.49999999999999994,
        4503599627370495.5,
        4503599627370497.0,
        -4503599627370495.5,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        assert_eq!(round(x).to_bits(), unguarded(x).to_bits(), "{x}");
    }
    assert!(round(f64::NAN).is_nan() && unguarded(f64::NAN).is_nan());
}

#[test]
fn min_max_follow_javascript() {
    assert_eq!(min_of([]), f64::INFINITY);
    assert_eq!(max_of([]), f64::NEG_INFINITY);
    assert!(min(1.0, f64::NAN).is_nan());
    assert!(min(0.0, -0.0).is_sign_negative());
    assert!(max(-0.0, 0.0).is_sign_positive());
}
