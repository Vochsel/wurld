//! Sample sequences. Every pixel sample draws from an Owen-scrambled Sobol
//! sequence (Burley 2020) keyed by `(seed, pixel, sample)`, so results never
//! depend on which thread ran them.

use wurld_core::hash::mix32;

/// Laine-Karras permutation: a hash that only carries upwards, which makes it
/// an Owen scramble when applied to reversed bits.
fn laine_karras(mut x: u32, seed: u32) -> u32 {
    x = x.wrapping_add(seed);
    x ^= x.wrapping_mul(0x6c50_b47c);
    x ^= x.wrapping_mul(0xb82f_1e52);
    x ^= x.wrapping_mul(0xc7af_e638);
    x ^= x.wrapping_mul(0x8d22_f6e6);
    x
}

fn owen(x: u32, seed: u32) -> u32 {
    laine_karras(x.reverse_bits(), seed).reverse_bits()
}

/// The second Sobol dimension (the first is the bit reversal of the index).
fn sobol1(mut index: u32) -> u32 {
    let mut v = 0x8000_0000u32;
    let mut x = 0;
    while index != 0 {
        if index & 1 != 0 {
            x ^= v;
        }
        v ^= v >> 1;
        index >>= 1;
    }
    x
}

pub fn combine(a: u32, b: u32) -> u32 {
    mix32(a ^ mix32(b.wrapping_add(0x9e37_79b9)))
}

fn unit(bits: u32) -> f32 {
    (bits >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// The stream of random numbers for one path.
#[derive(Clone, Debug)]
pub struct Sampler {
    index: u32,
    seed: u32,
    dimension: u32,
}

impl Sampler {
    pub fn new(seed: u32, pixel: u32, sample: u32) -> Self {
        Self {
            index: sample,
            seed: combine(seed, pixel),
            dimension: 0,
        }
    }

    /// Two stratified numbers in `[0, 1)`.
    pub fn next2(&mut self) -> [f32; 2] {
        let key = combine(self.seed, self.dimension);
        self.dimension += 1;
        // Shuffle the order per dimension pair, then scramble each coordinate.
        let i = owen(self.index, key);
        let x = owen(i.reverse_bits(), mix32(key ^ 0x1234_5678));
        let y = owen(sobol1(i), mix32(key ^ 0x9abc_def0));
        [unit(x), unit(y)]
    }

    pub fn next1(&mut self) -> f32 {
        let key = combine(self.seed, self.dimension);
        self.dimension += 1;
        let i = owen(self.index, key);
        unit(owen(i.reverse_bits(), mix32(key ^ 0x1234_5678)))
    }

    /// A plain hash for decisions that must not disturb the sequence.
    pub fn hash(&self, salt: u32) -> u32 {
        combine(combine(self.seed, self.index), salt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_stratified_and_in_range() {
        // 64 samples of a (0, 2)-sequence put exactly one point in each cell of 8 x 8.
        let mut cells = [0u32; 64];
        let mut sum = [0.0f64; 2];
        for s in 0..64 {
            let [x, y] = Sampler::new(7, 99, s).next2();
            assert!((0.0..1.0).contains(&x) && (0.0..1.0).contains(&y));
            cells[(x * 8.0) as usize + 8 * (y * 8.0) as usize] += 1;
            sum[0] += x as f64;
            sum[1] += y as f64;
        }
        assert!(cells.iter().all(|&c| c == 1), "{cells:?}");
        assert!((sum[0] / 64.0 - 0.5).abs() < 0.02 && (sum[1] / 64.0 - 0.5).abs() < 0.02);
    }

    #[test]
    fn dimensions_and_pixels_differ() {
        let mut a = Sampler::new(1, 5, 3);
        let first = a.next2();
        assert_ne!(first, a.next2());
        assert_ne!(first, Sampler::new(1, 6, 3).next2());
        assert_eq!(first, Sampler::new(1, 5, 3).next2());
    }
}
