//! Elementary functions for geometry, computed by the pure-Rust `libm` crate
//! (deterministic on every platform, unlike the platform's own `sin`/`pow`),
//! plus JavaScript-shaped `round`, `min` and `max` helpers whose NaN,
//! signed-zero and tie rules the callers rely on.

/// Sine.
#[inline]
pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}

/// Cosine.
#[inline]
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}

/// Tangent.
#[inline]
pub fn tan(x: f64) -> f64 {
    libm::tan(x)
}

/// Arctangent.
#[inline]
pub fn atan(x: f64) -> f64 {
    libm::atan(x)
}

/// Sine and cosine together.
#[inline]
pub fn sin_cos(x: f64) -> (f64, f64) {
    libm::sincos(x)
}

/// Natural logarithm.
#[inline]
pub fn ln(x: f64) -> f64 {
    libm::log(x)
}

/// Arcsine.
#[inline]
pub fn asin(x: f64) -> f64 {
    libm::asin(x)
}

/// Arccosine.
#[inline]
pub fn acos(x: f64) -> f64 {
    libm::acos(x)
}

/// Four-quadrant arctangent of `y / x`.
#[inline]
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}

/// Base-10 logarithm.
#[inline]
pub fn log10(x: f64) -> f64 {
    libm::log10(x)
}

/// `x` raised to `y`.
#[inline]
pub fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

/// `sqrt(x * x + y * y)` without undue overflow.
#[inline]
pub fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}

/// `Math.round`: ties toward +infinity.
pub fn round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let floor = x.floor();
    if x - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// `Math.min(...values)` (`Infinity` when empty, NaN wins).
pub fn min_of(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut m = f64::INFINITY;
    for v in values {
        if v.is_nan() {
            return f64::NAN;
        }
        if v < m || (v == 0.0 && m == 0.0 && v.is_sign_negative()) {
            m = v;
        }
    }
    m
}

/// `Math.max(...values)` (`-Infinity` when empty, NaN wins).
pub fn max_of(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut m = f64::NEG_INFINITY;
    for v in values {
        if v.is_nan() {
            return f64::NAN;
        }
        if v > m || (v == 0.0 && m == 0.0 && m.is_sign_negative()) {
            m = v;
        }
    }
    m
}

/// `Math.min(a, b)`.
pub fn min(a: f64, b: f64) -> f64 {
    min_of([a, b])
}

/// `Math.max(a, b)`.
pub fn max(a: f64, b: f64) -> f64 {
    max_of([a, b])
}

#[cfg(test)]
mod tests;
