//! Seeded random numbers (PCG32). Integer state only, so a seed gives the same
//! sequence on every platform.

use crate::hash::{mix64, unit_f32};
use crate::math::{Vec2, Vec3, cos, sin};

#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
    inc: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self::with_stream(seed, 0)
    }

    /// An independent sequence for each `stream` of the same seed.
    pub fn with_stream(seed: u64, stream: u64) -> Self {
        let mut rng = Self {
            state: 0,
            inc: (mix64(stream) << 1) | 1,
        };
        rng.next_u32();
        rng.state = rng.state.wrapping_add(mix64(seed));
        rng.next_u32();
        rng
    }

    /// A child generator that does not disturb this one's sequence.
    pub fn fork(&self, key: u64) -> Self {
        Self::with_stream(self.state ^ mix64(key), self.inc >> 1)
    }

    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        xorshifted.rotate_right((old >> 59) as u32)
    }

    /// Uniform in `[0, 1)`.
    pub fn f32(&mut self) -> f32 {
        unit_f32(self.next_u32())
    }

    /// Uniform in `[lo, hi)`.
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }

    /// Uniform integer in `[0, n)`. Returns 0 when `n` is 0.
    pub fn below(&mut self, n: u32) -> u32 {
        ((self.next_u32() as u64 * n as u64) >> 32) as u32
    }

    pub fn chance(&mut self, probability: f32) -> bool {
        self.f32() < probability
    }

    /// Uniform point inside the unit disc.
    pub fn in_disc(&mut self) -> Vec2 {
        let r = self.f32().sqrt();
        let a = self.f32() * std::f32::consts::TAU;
        Vec2::new(r * cos(a), r * sin(a))
    }

    /// Uniform direction on the unit sphere.
    pub fn on_sphere(&mut self) -> Vec3 {
        let y = 1.0 - 2.0 * self.f32();
        let r = (1.0 - y * y).max(0.0).sqrt();
        let a = self.f32() * std::f32::consts::TAU;
        Vec3::new(r * cos(a), y, r * sin(a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_is_pinned() {
        // Part of the determinism contract: the same on native and wasm.
        let mut rng = Rng::new(42);
        let got: Vec<u32> = (0..4).map(|_| rng.next_u32()).collect();
        assert_eq!(got, PINNED);
    }
    const PINNED: [u32; 4] = [14_978_923, 1_283_476_080, 3_188_903_341, 2_031_288_498];

    #[test]
    fn streams_differ_and_ranges_hold() {
        let mut a = Rng::with_stream(1, 0);
        let mut b = Rng::with_stream(1, 1);
        assert_ne!(a.next_u32(), b.next_u32());
        let mut rng = Rng::new(9);
        let mut sum = 0.0;
        for _ in 0..10_000 {
            let x = rng.range(2.0, 4.0);
            assert!((2.0..4.0).contains(&x));
            sum += x;
            assert!(rng.below(7) < 7);
            assert!((rng.on_sphere().length() - 1.0).abs() < 1e-5);
            assert!(rng.in_disc().length() <= 1.0);
        }
        assert!((sum / 10_000.0 - 3.0).abs() < 0.05);
    }
}
