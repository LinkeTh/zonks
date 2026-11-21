//! A total order on numbers for `slice::sort_by` (stable). Comparators ported
//! from JavaScript subtract numbers (`(a, b) => a - b`), which is not a total
//! order with NaN; Rust's sorts require one.
use std::cmp::Ordering;

/// Numbers ascending, `-0 == 0`, NaN after every number (NaNs equal).
pub fn num(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
}

#[cfg(test)]
mod tests;
