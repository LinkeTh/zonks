//! CSSOM number serialization of generated style values.
/// CSSOM serializes finite numeric values with six significant decimal digits.
pub fn css_number(value: f64) -> String {
    assert!(value.is_finite());
    if value == 0.0 {
        return "0".into();
    }
    let scientific = format!("{value:.5e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap();
    let exponent = exponent.parse::<i32>().unwrap();
    if (-4..6).contains(&exponent) {
        let fixed = format!("{value:.digits$}", digits = (5 - exponent) as usize);
        if fixed.contains('.') {
            fixed.trim_end_matches('0').trim_end_matches('.').into()
        } else {
            fixed
        }
    } else {
        format!(
            "{}e{}{:02}",
            mantissa.trim_end_matches('0').trim_end_matches('.'),
            if exponent >= 0 { "+" } else { "-" },
            exponent.abs()
        )
    }
}

#[cfg(test)]
mod tests;
