//! Seeded hash noise. Only exactly rounded operations are used (add, multiply,
//! divide, floor, sqrt), so a seed gives the same bits natively and in wasm.
//!
//! Ranges: `value*` is in `[0, 1]`; `perlin*` and `simplex2` are in about
//! `[-1, 1]`; `worley*` is the distance to the nearest feature point in cells,
//! from 0 to about 1. One unit of input is one lattice cell.

use crate::hash::{hash_coords, unit_f32};
use crate::math::{Vec2, Vec3, lerp};
use serde::{Deserialize, Serialize};

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn cell(x: f32) -> (i32, f32) {
    let f = x.floor();
    (f as i32, x - f)
}

pub fn value2(p: Vec2, seed: u32) -> f32 {
    let ((ix, fx), (iy, fy)) = (cell(p.x), cell(p.y));
    let h = |dx, dy| unit_f32(hash_coords(seed, ix + dx, iy + dy, 0));
    let (u, v) = (fade(fx), fade(fy));
    lerp(lerp(h(0, 0), h(1, 0), u), lerp(h(0, 1), h(1, 1), u), v)
}

pub fn value3(p: Vec3, seed: u32) -> f32 {
    let ((ix, fx), (iy, fy), (iz, fz)) = (cell(p.x), cell(p.y), cell(p.z));
    let h = |dx, dy, dz| unit_f32(hash_coords(seed, ix + dx, iy + dy, iz + dz));
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    lerp(
        lerp(lerp(h(0, 0, 0), h(1, 0, 0), u), lerp(h(0, 1, 0), h(1, 1, 0), u), v),
        lerp(lerp(h(0, 0, 1), h(1, 0, 1), u), lerp(h(0, 1, 1), h(1, 1, 1), u), v),
        w,
    )
}

const GRAD2: [Vec2; 8] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(-1.0, 0.0),
    Vec2::new(0.0, 1.0),
    Vec2::new(0.0, -1.0),
    Vec2::new(0.707_106_77, 0.707_106_77),
    Vec2::new(-0.707_106_77, 0.707_106_77),
    Vec2::new(0.707_106_77, -0.707_106_77),
    Vec2::new(-0.707_106_77, -0.707_106_77),
];

const GRAD3: [Vec3; 12] = [
    Vec3::new(1.0, 1.0, 0.0),
    Vec3::new(-1.0, 1.0, 0.0),
    Vec3::new(1.0, -1.0, 0.0),
    Vec3::new(-1.0, -1.0, 0.0),
    Vec3::new(1.0, 0.0, 1.0),
    Vec3::new(-1.0, 0.0, 1.0),
    Vec3::new(1.0, 0.0, -1.0),
    Vec3::new(-1.0, 0.0, -1.0),
    Vec3::new(0.0, 1.0, 1.0),
    Vec3::new(0.0, -1.0, 1.0),
    Vec3::new(0.0, 1.0, -1.0),
    Vec3::new(0.0, -1.0, -1.0),
];

fn grad2(seed: u32, x: i32, y: i32) -> Vec2 {
    GRAD2[(hash_coords(seed, x, y, 0) >> 29) as usize]
}

pub fn perlin2(p: Vec2, seed: u32) -> f32 {
    let ((ix, fx), (iy, fy)) = (cell(p.x), cell(p.y));
    let g = |dx: i32, dy: i32| grad2(seed, ix + dx, iy + dy).dot(Vec2::new(fx - dx as f32, fy - dy as f32));
    let (u, v) = (fade(fx), fade(fy));
    lerp(lerp(g(0, 0), g(1, 0), u), lerp(g(0, 1), g(1, 1), u), v) * std::f32::consts::SQRT_2
}

pub fn perlin3(p: Vec3, seed: u32) -> f32 {
    let ((ix, fx), (iy, fy), (iz, fz)) = (cell(p.x), cell(p.y), cell(p.z));
    let g = |dx: i32, dy: i32, dz: i32| {
        let h = hash_coords(seed, ix + dx, iy + dy, iz + dz);
        GRAD3[((h >> 16) % 12) as usize].dot(Vec3::new(fx - dx as f32, fy - dy as f32, fz - dz as f32))
    };
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    lerp(
        lerp(lerp(g(0, 0, 0), g(1, 0, 0), u), lerp(g(0, 1, 0), g(1, 1, 0), u), v),
        lerp(lerp(g(0, 0, 1), g(1, 0, 1), u), lerp(g(0, 1, 1), g(1, 1, 1), u), v),
        w,
    )
}

pub fn simplex2(p: Vec2, seed: u32) -> f32 {
    const F2: f32 = 0.366_025_42; // (sqrt(3) - 1) / 2
    const G2: f32 = 0.211_324_87; // (3 - sqrt(3)) / 6
    let s = (p.x + p.y) * F2;
    let (i, j) = ((p.x + s).floor(), (p.y + s).floor());
    let t = (i + j) * G2;
    let d0 = Vec2::new(p.x - (i - t), p.y - (j - t));
    let (i1, j1) = if d0.x > d0.y { (1, 0) } else { (0, 1) };
    let d1 = d0 - Vec2::new(i1 as f32, j1 as f32) + G2;
    let d2 = d0 - 1.0 + 2.0 * G2;
    let (i, j) = (i as i32, j as i32);
    let corner = |d: Vec2, x: i32, y: i32| {
        let t = 0.5 - d.length_squared();
        if t < 0.0 {
            0.0
        } else {
            t * t * t * t * grad2(seed, x, y).dot(d)
        }
    };
    70.0 * (corner(d0, i, j) + corner(d1, i + i1, j + j1) + corner(d2, i + 1, j + 1))
}

pub fn worley2(p: Vec2, seed: u32) -> f32 {
    let ((ix, _), (iy, _)) = (cell(p.x), cell(p.y));
    let mut best = f32::MAX;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (ix + dx, iy + dy);
            let h = hash_coords(seed, cx, cy, 0);
            let q = Vec2::new(
                cx as f32 + unit_f32(h),
                cy as f32 + unit_f32(h.rotate_left(13).wrapping_mul(0x9E37_79B9)),
            );
            best = best.min(q.distance_squared(p));
        }
    }
    best.sqrt()
}

pub fn worley3(p: Vec3, seed: u32) -> f32 {
    let ((ix, _), (iy, _), (iz, _)) = (cell(p.x), cell(p.y), cell(p.z));
    let mut best = f32::MAX;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (cx, cy, cz) = (ix + dx, iy + dy, iz + dz);
                let h = hash_coords(seed, cx, cy, cz);
                let h2 = h.rotate_left(13).wrapping_mul(0x9E37_79B9);
                let h3 = h2.rotate_left(13).wrapping_mul(0x85EB_CA6B);
                let q = Vec3::new(
                    cx as f32 + unit_f32(h),
                    cy as f32 + unit_f32(h2),
                    cz as f32 + unit_f32(h3),
                );
                best = best.min(q.distance_squared(p));
            }
        }
    }
    best.sqrt()
}

/// Divergence-free 2D flow from the curl of a perlin potential.
pub fn curl2(p: Vec2, seed: u32) -> Vec2 {
    const E: f32 = 0.01;
    let n = |q: Vec2| perlin2(q, seed);
    let dx = (n(p + Vec2::X * E) - n(p - Vec2::X * E)) / (2.0 * E);
    let dy = (n(p + Vec2::Y * E) - n(p - Vec2::Y * E)) / (2.0 * E);
    Vec2::new(dy, -dx)
}

/// Divergence-free 3D flow from the curl of three perlin potentials.
pub fn curl3(p: Vec3, seed: u32) -> Vec3 {
    const E: f32 = 0.01;
    let potential = |q: Vec3| {
        Vec3::new(
            perlin3(q, seed),
            perlin3(q, seed.wrapping_add(101)),
            perlin3(q, seed.wrapping_add(211)),
        )
    };
    let d = |axis: Vec3| (potential(p + axis * E) - potential(p - axis * E)) / (2.0 * E);
    let (dx, dy, dz) = (d(Vec3::X), d(Vec3::Y), d(Vec3::Z));
    Vec3::new(dy.z - dz.y, dz.x - dx.z, dx.y - dy.x)
}

/// Sum of `octaves` layers of `base`, normalised back to the range of `base`.
pub fn fbm(mut p: Vec3, octaves: u32, lacunarity: f32, gain: f32, base: impl Fn(Vec3, u32) -> f32) -> f32 {
    let (mut sum, mut amplitude, mut total) = (0.0, 1.0, 0.0);
    for octave in 0..octaves.max(1) {
        sum += amplitude * base(p, octave);
        total += amplitude;
        amplitude *= gain;
        p *= lacunarity;
    }
    sum / total
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseKind {
    Value,
    #[default]
    Perlin,
    Simplex,
    Worley,
}

impl NoiseKind {
    pub const NAMES: [&'static str; 4] = ["value", "perlin", "simplex", "worley"];

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "value" => Self::Value,
            "perlin" => Self::Perlin,
            "simplex" => Self::Simplex,
            "worley" => Self::Worley,
            _ => return None,
        })
    }
}

/// A serialisable noise recipe shared by nodes, materials and renderers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoiseSpec {
    pub kind: NoiseKind,
    pub seed: u32,
    /// Cells per metre.
    pub frequency: f32,
    pub octaves: u32,
    pub lacunarity: f32,
    pub gain: f32,
    /// Fold each octave into ridges: `1 - |2n - 1|` of the 0..1 signal.
    pub ridged: bool,
}

impl Default for NoiseSpec {
    fn default() -> Self {
        Self {
            kind: NoiseKind::Perlin,
            seed: 0,
            frequency: 1.0,
            octaves: 1,
            lacunarity: 2.0,
            gain: 0.5,
            ridged: false,
        }
    }
}

impl NoiseSpec {
    /// Samples at a position in metres. The result is always in about `[0, 1]`.
    /// Simplex is 2D and reads the X and Z of the position.
    pub fn sample(&self, p: Vec3) -> f32 {
        fbm(
            p * self.frequency,
            self.octaves,
            self.lacunarity,
            self.gain,
            |q, octave| {
                let seed = self.seed.wrapping_add(octave.wrapping_mul(0x9E37_79B9));
                let n = match self.kind {
                    NoiseKind::Value => value3(q, seed),
                    NoiseKind::Perlin => perlin3(q, seed) * 0.5 + 0.5,
                    NoiseKind::Simplex => simplex2(Vec2::new(q.x, q.z), seed) * 0.5 + 0.5,
                    NoiseKind::Worley => worley3(q, seed).min(1.0),
                };
                if self.ridged { 1.0 - (2.0 * n - 1.0).abs() } else { n }
            },
        )
    }

    /// Like [`NoiseSpec::sample`], centred on zero: about `[-1, 1]`.
    pub fn sample_signed(&self, p: Vec3) -> f32 {
        self.sample(p) * 2.0 - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> impl Iterator<Item = Vec3> {
        (0..2000).map(|i| {
            let t = i as f32;
            Vec3::new(t * 0.173 - 91.0, t * 0.071 + 3.3, t * -0.137 + 40.0)
        })
    }

    #[test]
    fn ranges_hold() {
        for p in samples() {
            let q = Vec2::new(p.x, p.z);
            assert!((0.0..=1.0).contains(&value2(q, 1)));
            assert!((0.0..=1.0).contains(&value3(p, 1)));
            assert!(perlin2(q, 1).abs() <= 1.0001);
            assert!(perlin3(p, 1).abs() <= 1.0001);
            assert!(simplex2(q, 1).abs() <= 1.0001);
            assert!((0.0..1.5).contains(&worley2(q, 1)));
            assert!((0.0..1.8).contains(&worley3(p, 1)));
            for kind in [
                NoiseKind::Value,
                NoiseKind::Perlin,
                NoiseKind::Simplex,
                NoiseKind::Worley,
            ] {
                let spec = NoiseSpec {
                    kind,
                    octaves: 4,
                    ridged: true,
                    ..Default::default()
                };
                assert!((-0.0001..=1.0001).contains(&spec.sample(p)), "{kind:?}");
            }
        }
    }

    #[test]
    fn continuous_and_seeded() {
        let p = Vec3::new(3.999_99, 2.0, 7.5);
        let q = Vec3::new(4.000_01, 2.0, 7.5);
        assert!((perlin3(p, 5) - perlin3(q, 5)).abs() < 1e-3);
        assert!((value3(p, 5) - value3(q, 5)).abs() < 1e-3);
        assert!((simplex2(Vec2::new(p.x, p.z), 5) - simplex2(Vec2::new(q.x, q.z), 5)).abs() < 1e-3);
        assert_ne!(perlin3(Vec3::splat(0.4), 1), perlin3(Vec3::splat(0.4), 2));
        // Lattice points of gradient noise are zero.
        assert_eq!(perlin3(Vec3::new(2.0, -3.0, 5.0), 9), 0.0);
    }

    #[test]
    fn perlin_uses_its_range() {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for p in samples() {
            let n = perlin3(p * 3.7, 2);
            lo = lo.min(n);
            hi = hi.max(n);
        }
        assert!(lo < -0.5 && hi > 0.5, "{lo}..{hi}");
    }

    #[test]
    fn curl_has_no_divergence() {
        const E: f32 = 0.05;
        for p in samples().take(50) {
            let d = |axis: Vec3| (curl3(p + axis * E, 3) - curl3(p - axis * E, 3)) / (2.0 * E);
            let div = d(Vec3::X).x + d(Vec3::Y).y + d(Vec3::Z).z;
            assert!(div.abs() < 0.2, "{div}");
        }
    }

    #[test]
    fn values_are_pinned() {
        // Part of the determinism contract: the same bits on native and wasm.
        let p = Vec3::new(1.37, -2.71, 9.2);
        let got = [
            value3(p, 7),
            perlin3(p, 7),
            simplex2(Vec2::new(p.x, p.z), 7),
            worley3(p, 7),
        ]
        .map(f32::to_bits);
        assert_eq!(got, PINNED);
    }
    const PINNED: [u32; 4] = [1_057_257_179, 1_056_327_608, 3_202_021_423, 1_058_908_903];
}
