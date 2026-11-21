//! The pseudo-random stream of the algorithms that draw random numbers
//! (venn.js's initial layout):
//! xorshift32 from a fixed seed, fresh for every render, so a render never
//! depends on the renders before it.
use std::sync::atomic::AtomicU32;

/// The state every render's stream starts from.
const SEED: u32 = next(1);

/// The xorshift32 step: the state after `seed`.
pub(crate) const fn next(mut seed: u32) -> u32 {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    seed
}

/// A fresh stream for one render.
pub(crate) fn stream() -> AtomicU32 {
    AtomicU32::new(SEED)
}

/// The stream's next number in `[0, 1)`.
pub(crate) fn unit(stream: &AtomicU32) -> f64 {
    use std::sync::atomic::Ordering::Relaxed;
    let previous = stream.fetch_update(Relaxed, Relaxed, |s| Some(next(s))).unwrap_or_else(|s| s);
    f64::from(next(previous)) / 4294967296.0
}
