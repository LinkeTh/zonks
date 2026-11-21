const LEGACY_MULTIPLIER: i32 = 48_271;
const LEGACY_MASK: u32 = 0x7fff_ffff;
const LEGACY_DENOMINATOR: f64 = 2_147_483_648.0;

#[derive(Debug, Clone)]
pub struct RngHelper {
    seed: i32,
}

impl RngHelper {
    /// rough.js's `Random(seed)`.
    pub fn new(seed: u64) -> Self {
        Self { seed: seed as i32 }
    }

    pub fn next_f64(&mut self) -> f64 {
        if self.seed == 0 {
            return random_unit();
        }

        self.seed = self.seed.wrapping_mul(LEGACY_MULTIPLIER);
        ((self.seed as u32) & LEGACY_MASK) as f64 / LEGACY_DENOMINATOR
    }

    pub fn offset(&mut self, min: f64, max: f64, roughness: f64, roughness_gain: f64) -> f64 {
        roughness * roughness_gain * (self.next_f64() * (max - min) + min)
    }

    pub fn offset_symmetric(&mut self, x: f64, roughness: f64, roughness_gain: f64) -> f64 {
        self.offset(-x, x, roughness, roughness_gain)
    }
}

/// `Math.random()` without a random source (rough-rs's `rand` feature,
/// never enabled here): 0.
pub(crate) fn random_unit() -> f64 {
    0.0
}

#[cfg(test)]
mod tests {
    use super::RngHelper;

    /// rough.js's seeded `Random.next()`:
    /// `(2 ** 31 - 1 & (seed = Math.imul(48271, seed))) / 2 ** 31`.
    #[test]
    fn seeded_values_follow_roughjs() {
        let expected: [(u64, [f64; 5]); 2] = [
            (
                1,
                [
                    2.2477935999631882e-05,
                    0.08503244863823056,
                    0.6013282160274684,
                    0.714315861929208,
                    0.7409711848013103,
                ],
            ),
            (
                42,
                [
                    0.000944073311984539,
                    0.5713628428056836,
                    0.2557850731536746,
                    0.00126620102673769,
                    0.12078976165503263,
                ],
            ),
        ];
        for (seed, values) in expected {
            let mut rng = RngHelper::new(seed);
            for value in values {
                assert_eq!(rng.next_f64(), value, "seed {seed}");
            }
        }
    }
}
