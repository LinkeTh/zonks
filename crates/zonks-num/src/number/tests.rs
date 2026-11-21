use super::*;

#[test]
fn shortest_round_trip_with_exponent_thresholds() {
    for (v, expected) in [
        (143.6_f32 as f64, "143.60000610351562"),
        (0.1 + 0.2, "0.30000000000000004"),
        (-0.0, "0"),
        (-2.5, "-2.5"),
        (1e-5, "0.00001"),
        (1.2e-6, "1.2e-6"),
        (-1.5e-7, "-1.5e-7"),
        (1e15, "1000000000000000"),
        (1e16, "1e16"),
    ] {
        assert_eq!(to_string_finite(v), expected);
    }
    assert_eq!(to_string(f64::NAN), "NaN");
    assert_eq!(to_string(f64::NEG_INFINITY), "-Infinity");
}

#[test]
fn fixed_digits_round_the_exact_value_half_to_even() {
    for (v, digits, expected) in [
        (1.005, 2, "1.00"),
        (99.995, 2, "100.00"),
        (2.5, 0, "2"),
        (3.5, 0, "4"),
        (0.125, 2, "0.12"),
        (-1.25, 1, "-1.2"),
        (-0.001, 2, "0.00"),
        (-0.0, 0, "0"),
        (12.0, 3, "12.000"),
    ] {
        assert_eq!(to_fixed(v, digits).unwrap(), expected, "{v} {digits}");
    }
    assert!(to_fixed(f64::NAN, 1).is_err());
}

/// A deterministic sample of doubles of the kinds drawings write: any bit
/// pattern, magnitudes across the plain range, jittered coordinates, short
/// decimals, dyadic fractions (the half-way candidates), integers, and the
/// neighbours of powers of ten (the exponent thresholds).
fn sample(count: usize) -> impl Iterator<Item = f64> {
    let mut state = 0x5eed_u64;
    let mut next = move || {
        // splitmix64
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    (0..count).map(move |i| {
        let unit = |r: u64| (r >> 11) as f64 / (1_u64 << 53) as f64;
        let sign = if next() & 1 == 0 { 1.0 } else { -1.0 };
        sign * match i % 8 {
            0 => f64::from_bits(next() >> 1),
            1 => crate::math::pow(10.0, -7.0 + 29.0 * unit(next())) * (1.0 + unit(next())),
            2 => unit(next()) * 40_000.0 + unit(next()) * 3.0,
            3 => (next() % 2_000_000) as f64 / crate::math::pow(10.0, (next() % 7) as f64),
            4 => (next() % (1 << 40)) as f64 / (1_u64 << (next() % 60)) as f64,
            5 => f64::from_bits(((next() % (1 << 54)) as f64).to_bits() + next() % 3),
            6 => {
                let power = crate::math::pow(10.0, (next() % 40) as f64 - 10.0);
                f64::from_bits((power.to_bits() as i64 + (next() % 9) as i64 - 4) as u64)
            }
            _ => f64::from_bits((next() % (1 << 52)) + (next() % 3) * (1 << 52)),
        }
    })
}

#[test]
fn spellings_are_the_shortest_round_trip() {
    let edges = [
        5e-324,
        2.2250738585072014e-308,
        f64::MAX,
        1e-5,
        1e-5_f64.next_down(),
        1e16,
        1e16_f64.next_down(),
        9007199254740993.0,
        0.5,
        143.6_f32 as f64,
    ];
    for value in edges.into_iter().chain(sample(400_000)) {
        if !value.is_finite() || value == 0.0 {
            continue;
        }
        let text = to_string_finite(value);
        assert_eq!(text.parse::<f64>().ok(), Some(value), "{text}");
        // As many significant digits as Rust's shortest spelling.
        let digits = |s: &str| {
            s.split('e')
                .next()
                .unwrap_or(s)
                .trim_start_matches(['-', '0', '.'])
                .replace('.', "")
                .trim_end_matches('0')
                .len()
        };
        assert_eq!(digits(&text), digits(&format!("{value:e}")), "{text}");
        assert_eq!(text.contains('e'), !(1e-5..1e16).contains(&value.abs()), "{text}");
    }
}
