//! Stable hashing. The results never depend on the platform, the process or
//! the Rust version, so they are safe to use as cache keys and random seeds.

/// Finaliser of splitmix64: a bijective mix of 64 bits.
pub fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A bijective mix of 32 bits (lowbias32).
pub fn mix32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

/// Hash of an integer lattice point and a seed.
pub fn hash_coords(seed: u32, x: i32, y: i32, z: i32) -> u32 {
    let mut h = mix32(seed ^ 0x9E37_79B9);
    h = mix32(h ^ (x as u32).wrapping_mul(0x85EB_CA6B));
    h = mix32(h ^ (y as u32).wrapping_mul(0xC2B2_AE35));
    mix32(h ^ (z as u32).wrapping_mul(0x27D4_EB2F))
}

/// Maps 32 random bits to `[0, 1)` using the top 24 bits, which f32 holds exactly.
pub fn unit_f32(bits: u32) -> f32 {
    (bits >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// A random number in `[0, 1)` for element `index` of stream `seed`.
/// Use this instead of a sequential [`crate::Rng`] when elements are made in parallel.
pub fn rand01(seed: u32, index: u32) -> f32 {
    unit_f32(hash_coords(seed, index as i32, 0x5bd1, 0))
}

/// Streaming 64-bit hasher for content hashes.
#[derive(Clone, Copy, Debug)]
pub struct StableHasher(u64);

impl Default for StableHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl StableHasher {
    pub fn new() -> Self {
        Self(0x5755_524C_4400_0001)
    }

    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.0 = mix64(self.0.rotate_left(23) ^ v).wrapping_add(0x9E37_79B9_7F4A_7C15);
        self
    }

    /// Hashes the bit pattern, with `-0.0` folded into `0.0`.
    pub fn f64(&mut self, v: f64) -> &mut Self {
        self.u64(if v == 0.0 { 0 } else { v.to_bits() })
    }

    pub fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.u64(bytes.len() as u64);
        for chunk in bytes.chunks(8) {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.u64(u64::from_le_bytes(word));
        }
        self
    }

    pub fn str(&mut self, s: &str) -> &mut Self {
        self.bytes(s.as_bytes())
    }

    pub fn finish(&self) -> u64 {
        mix64(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_pinned() {
        // These values are part of the determinism contract. Changing them
        // changes every seeded result in every library asset.
        assert_eq!(mix32(1), 1_753_845_952);
        assert_eq!(hash_coords(7, 1, -2, 3), hash_coords(7, 1, -2, 3));
        assert_ne!(hash_coords(7, 1, -2, 3), hash_coords(8, 1, -2, 3));
        let a = StableHasher::new().str("box").f64(1.5).finish();
        let b = StableHasher::new().str("box").f64(1.5).finish();
        let c = StableHasher::new().str("box").f64(2.5).finish();
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(
            StableHasher::new().str("ab").str("c").finish(),
            StableHasher::new().str("a").str("bc").finish()
        );
    }

    #[test]
    fn unit_range() {
        assert_eq!(unit_f32(0), 0.0);
        assert!(unit_f32(u32::MAX) < 1.0);
        for i in 0..1000 {
            let r = rand01(3, i);
            assert!((0.0..1.0).contains(&r));
        }
    }
}
