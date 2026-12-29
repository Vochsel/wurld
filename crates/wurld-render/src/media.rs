//! Participating media: height fog, the procedural cloud layer and volume
//! grids. Fog is sampled in closed form; the others by delta tracking, with
//! ratio tracking for shadows.

use crate::sky::basis;
use glam::Affine3A;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use wurld_core::math::{cos, exp, ln, sin};
use wurld_core::noise::{fbm, perlin3};
use wurld_core::{Clouds, Fog, Rng, Vec2, Vec3, Volume, VolumeObject};

/// Henyey-Greenstein phase function value for the cosine between the
/// directions of travel before and after scattering.
pub fn phase_hg(cos_theta: f32, g: f32) -> f32 {
    let d = 1.0 + g * g - 2.0 * g * cos_theta;
    (1.0 - g * g) / (4.0 * PI * d * d.sqrt())
}

/// A direction of travel after scattering, for travel along `d` before.
pub fn sample_hg(d: Vec3, g: f32, u: [f32; 2]) -> Vec3 {
    let cos_t = if g.abs() < 1e-3 {
        1.0 - 2.0 * u[0]
    } else {
        let s = (1.0 - g * g) / (1.0 - g + 2.0 * g * u[0]);
        ((1.0 + g * g - s * s) / (2.0 * g)).clamp(-1.0, 1.0)
    };
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = TAU * u[1];
    let (t, b) = basis(d);
    (t * (sin_t * cos(phi)) + b * (sin_t * sin(phi)) + d * cos_t).normalize()
}

/// Height fog, thinning exponentially upwards.
#[derive(Clone, Copy, Debug)]
pub struct FogMedium {
    pub(crate) density: f32,
    pub(crate) base: f32,
    /// Decay per metre of height.
    pub(crate) k: f32,
    pub albedo: Vec3,
}

impl FogMedium {
    pub fn new(fog: &Fog) -> Option<Self> {
        (fog.density > 0.0).then(|| Self {
            density: fog.density,
            base: fog.base,
            k: std::f32::consts::LN_2 / fog.falloff.max(0.01),
            albedo: fog.color.clamp(Vec3::ZERO, Vec3::ONE),
        })
    }

    /// Density at the ray's origin and the rate at which it changes along the ray.
    fn along(&self, o: Vec3, d: Vec3) -> (f32, f32) {
        // Below the base the fog stops thickening after a few falloffs.
        (self.density * exp((-self.k * (o.y - self.base)).min(4.0)), self.k * d.y)
    }

    pub fn optical_depth(&self, o: Vec3, d: Vec3, t: f32) -> f32 {
        let (rho, a) = self.along(o, d);
        if a.abs() * t < 1e-4 {
            rho * t
        } else {
            rho * (1.0 - exp((-a * t).min(30.0))) / a
        }
    }

    /// The distance at which the optical depth along the ray reaches `tau`, if it ever does.
    pub fn distance(&self, o: Vec3, d: Vec3, tau: f32) -> Option<f32> {
        let (rho, a) = self.along(o, d);
        if a.abs() * (tau / rho).min(1e7) < 1e-4 {
            Some(tau / rho)
        } else {
            let x = 1.0 - tau * a / rho;
            (x > 0.0).then(|| -ln(x) / a)
        }
    }

    /// How much brighter light scattered once at `p` looks for the light scattered there
    /// twice and more: the sum of a series in which each further scattering keeps the share
    /// that a ray leaving `p` loses to the fog within a couple of its falloff heights.
    pub fn scatters_again(&self, p: Vec3) -> Vec3 {
        let (rho, _) = self.along(p, Vec3::X);
        let caught = (1.0 - exp(-rho * 2.0 * std::f32::consts::LN_2 / self.k)).min(0.6);
        Vec3::ONE / (Vec3::ONE - self.albedo * caught)
    }

    /// The distance to the first collision before `t_max`, if any.
    pub fn sample(&self, o: Vec3, d: Vec3, t_max: f32, u: f32) -> Option<f32> {
        let t = self.distance(o, d, -ln((1.0 - u).max(1e-12)))?;
        (t < t_max).then_some(t)
    }

    /// A point of the first `t_max` metres of the ray, chosen in proportion to the light
    /// that fog there scatters towards the ray's origin, and the fraction of the ray's light
    /// that the fog on that stretch scatters or absorbs. `None` where there is next to none.
    pub fn sample_within(&self, o: Vec3, d: Vec3, t_max: f32, u: f32) -> Option<(f32, f32)> {
        let tau = self.optical_depth(o, d, t_max.min(1e6));
        if tau < 1e-5 {
            return None;
        }
        let caught = 1.0 - exp(-tau);
        let t = self.distance(o, d, -ln((1.0 - u * caught).max(1e-12)))?;
        Some((t.min(t_max), caught))
    }
}

/// Cauliflower noise that repeats: Worley cells turned over, so each is a round puff, in three
/// sizes laid on one another. Stored once as a cube and read with wrap-around, which is far
/// cheaper than searching cells at every density lookup.
pub(crate) struct Puffs {
    pub(crate) data: Vec<f32>,
}

pub(crate) const PUFF_SIZE: usize = 64;

impl Puffs {
    fn get() -> &'static Puffs {
        static PUFFS: std::sync::OnceLock<Puffs> = std::sync::OnceLock::new();
        PUFFS.get_or_init(Puffs::build)
    }

    fn build() -> Self {
        let n = PUFF_SIZE;
        // A feature point in each cell of a grid that repeats after `cells`.
        let feature = |cells: i32, octave: u32, x: i32, y: i32, z: i32| -> Vec3 {
            let (wx, wy, wz) = (x.rem_euclid(cells), y.rem_euclid(cells), z.rem_euclid(cells));
            let key = wurld_core::hash::mix32(
                (wx as u32).wrapping_mul(0x8da6_b343)
                    ^ (wy as u32).wrapping_mul(0xd816_3841)
                    ^ (wz as u32).wrapping_mul(0xcb1a_b31f)
                    ^ octave.wrapping_mul(0x9e37_79b9),
            );
            let r = |salt: u32| wurld_core::hash::unit_f32(wurld_core::hash::mix32(key ^ salt));
            Vec3::new(x as f32 + r(1), y as f32 + r(2), z as f32 + r(3))
        };
        let puff = |p: Vec3, cells: i32, octave: u32| -> f32 {
            let q = p * cells as f32;
            let base = q.floor();
            let mut nearest = f32::MAX;
            for dz in -1..=1 {
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let f = feature(
                            cells,
                            octave,
                            base.x as i32 + dx,
                            base.y as i32 + dy,
                            base.z as i32 + dz,
                        );
                        nearest = nearest.min((f - q).length_squared());
                    }
                }
            }
            (1.0 - nearest.sqrt()).max(0.0)
        };
        let mut data = vec![0.0f32; n * n * n];
        for_each_chunk(&mut data, n, &|row, out| {
            let (y, z) = (row % n, row / n);
            for (x, value) in out.iter_mut().enumerate() {
                let p = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5) / n as f32;
                *value = 0.57 * puff(p, 3, 0) + 0.28 * puff(p, 6, 1) + 0.15 * puff(p, 12, 2);
            }
        });
        Self { data }
    }

    /// The noise at `p`, in periods: about 0.1 to 0.9, mostly near 0.45.
    fn sample(&self, p: Vec3) -> f32 {
        let n = PUFF_SIZE as i32;
        let q = p * n as f32 - 0.5;
        let b = q.floor();
        let f = q - b;
        let wrap = |v: f32| (v as i32).rem_euclid(n) as usize;
        let (x0, y0, z0) = (wrap(b.x), wrap(b.y), wrap(b.z));
        let (x1, y1, z1) = ((x0 + 1) % PUFF_SIZE, (y0 + 1) % PUFF_SIZE, (z0 + 1) % PUFF_SIZE);
        let at = |x: usize, y: usize, z: usize| self.data[(z * PUFF_SIZE + y) * PUFF_SIZE + x];
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let row = |y: usize, z: usize| mix(at(x0, y, z), at(x1, y, z), f.x);
        mix(
            mix(row(y0, z0), row(y1, z0), f.y),
            mix(row(y0, z1), row(y1, z1), f.y),
            f.z,
        )
    }
}

/// The cloud layer: cumulus that thickens into a sheet as the cover closes. The broad shape
/// is baked to a grid around the camera; rounded detail is carved from it as it is read. The
/// layer also keeps the shadow it casts on the ground and how deep each part of it lies in
/// cloud as the sun sees it.
pub struct CloudLayer {
    pub(crate) base: f32,
    pub(crate) top: f32,
    /// Grid of cloud shape in 0..1, column by column.
    pub(crate) grid: Vec<f32>,
    pub(crate) n: usize,
    pub(crate) ny: usize,
    pub(crate) min: Vec2,
    pub(crate) cell: f32,
    pub(crate) offset: Vec3,
    /// Extinction per metre at full density.
    pub sigma: f32,
    pub(crate) sun: Vec3,
    /// Fraction of sunlight reaching the ground, indexed by where the ray to the sun crosses the cloud base.
    pub(crate) shadow: Vec<f32>,
    /// Optical depth from each cell of a coarser grid towards the sun.
    pub(crate) light: Vec<f32>,
    pub(crate) puffs: &'static Puffs,
}

/// What [`CloudLayer::march`] finds along a ray.
#[derive(Clone, Copy, Debug)]
pub struct CloudSeen {
    /// The fraction of the light from behind the layer that comes through.
    pub through: f32,
    /// The layer's light, as a multiple of the sun's irradiance.
    pub sun: f32,
    /// The layer's light, as a multiple of the sky's mean radiance.
    pub ambient: f32,
    /// More of the layer's light, as a multiple of the radiance of the sky overhead.
    pub above: f32,
    /// The mean distance of that light, in metres.
    pub distance: f32,
}

/// Horizontal reach of the cloud grid from its centre, in metres.
const CLOUD_REACH: f32 = 22_000.0;
pub(crate) const SHADOW_SIZE: usize = 512;
const CLOUD_SIGMA: f32 = 0.045;
/// Cells of the cloud grid per cell of the light grid, across the ground.
const LIGHT_STEP: usize = 2;
/// How far the sun's light is followed through the cloud's fine detail before the baked grid takes over.
const NEAR_LIGHT: f32 = 420.0;
/// Metres after which the large and the small puffs repeat.
const LUMP_PERIOD: f32 = 5200.0;
const DETAIL_PERIOD: f32 = 1150.0;

/// Puffy noise: ridges of Perlin noise turned over, so the lumps are round.
fn billow(p: Vec3, octaves: u32, seed: u32) -> f32 {
    fbm(p, octaves, 2.3, 0.5, |q, o| 1.0 - 2.0 * perlin3(q, seed + o).abs())
}

impl CloudLayer {
    /// Bakes the layer around `centre` (the camera) at `time` seconds, with
    /// the shadow it casts for light from `sun`.
    pub fn new(clouds: &Clouds, centre: Vec3, time: f32, sun: Vec3) -> Option<Self> {
        if clouds.coverage <= 0.0 || clouds.density <= 0.0 || clouds.top <= clouds.base {
            return None;
        }
        let puffs = Puffs::get();
        let (n, ny) = (448usize, 32usize);
        let cell = 2.0 * CLOUD_REACH / n as f32;
        // Snapping the grid to its cells keeps the clouds still when the camera moves.
        let middle = Vec2::new((centre.x / cell).floor() * cell, (centre.z / cell).floor() * cell);
        let min = middle - CLOUD_REACH;
        let seed = clouds.seed.wrapping_mul(7919).wrapping_add(11);
        // The seed also moves the repeating noise, so two seeds do not share puffs.
        let shift = Vec3::new(
            wurld_core::hash::rand01(seed, 1),
            wurld_core::hash::rand01(seed, 2),
            wurld_core::hash::rand01(seed, 3),
        ) * 40_000.0;
        let offset = Vec3::new(-clouds.wind.x * time, 0.0, -clouds.wind.y * time) + shift;
        // The shape noise is close to a bell curve around 0.5 with deviation 0.075; this is the
        // level that the wanted fraction of it lies above (a logistic fit to the normal quantile).
        let c = clouds.coverage.clamp(0.01, 0.99);
        let threshold = 0.5 + 0.075 * (0.61 * ln((1.0 - c) / c) - 0.35);
        // Broken cloud is heaps with flat bases; as the cover closes it becomes a sheet.
        let sheet = ((c - 0.6) / 0.3).clamp(0.0, 1.0);
        // Fair-weather heaps are a kilometre or two across; a closing sky gathers into wider masses.
        let spread = 3300.0 + 2400.0 * sheet;
        let thickness = clouds.top - clouds.base;
        let mut grid = vec![0.0f32; n * n * ny];
        let column = |ix: usize, iz: usize, out: &mut [f32]| {
            let flat = Vec2::new(min.x + (ix as f32 + 0.5) * cell, min.y + (iz as f32 + 0.5) * cell);
            let p = Vec3::new(flat.x, 0.0, flat.y) + offset;
            // Where clouds are, and how tall each one grows.
            let shape = 0.5
                + 0.5
                    * fbm(Vec3::new(p.x, 0.0, p.z) / spread, 4, 2.1, 0.5, |q, o| {
                        perlin3(q, seed + o)
                    });
            // Clouds grow fewer and smaller before the grid ends, so its edge never shows.
            // (Making them thinner instead would leave a ring of flat veil: a line in the sky.)
            let edge = (1.0 - (flat - middle).length() / CLOUD_REACH).clamp(0.0, 0.25) / 0.25;
            let amount = ((shape - threshold - 0.5 * (1.0 - edge)) / 0.05).clamp(0.0, 1.0);
            if amount <= 0.0 {
                return;
            }
            // Small clouds stay low; the middle of a big one towers.
            let tall = 0.5 + 0.5 * perlin3(p / 2600.0, seed + 17);
            // Turrets: each puff of the plan pushes up its own dome.
            let turret = puffs.sample(Vec3::new(p.x, 0.0, p.z) / (LUMP_PERIOD * 0.6) + Vec3::splat(0.21));
            let height = (0.2 + 0.8 * amount * (0.35 + 0.3 * tall + 0.75 * (turret - 0.25)).clamp(0.1, 1.0))
                * (1.0 - 0.35 * sheet);
            for (iy, value) in out.iter_mut().enumerate() {
                let h = (iy as f32 + 0.5) / ny as f32;
                // A flat base, a swelling middle and a domed top.
                let rise = (h / 0.06).clamp(0.0, 1.0);
                let dome = (1.0 - (h / height) * (h / height)).max(0.0);
                let q = Vec3::new(p.x, h * thickness, p.z);
                // Heaped puffs, with slower lumps to keep them from looking stamped out.
                let lumps =
                    0.62 * puffs.sample(q / LUMP_PERIOD) + 0.38 * (0.5 + 0.5 * billow(q / 1700.0, 3, seed + 31));
                let body = amount * rise * dome;
                // The base is cut flat however the puffs fall; higher up they shape everything.
                let carve = (1.0 - sheet * 0.6) * (0.3 + 0.7 * (h / 0.2).clamp(0.0, 1.0));
                *value = ((body - 0.36 - (0.5 - lumps) * 2.0 * carve) * 3.5).clamp(0.0, 1.0);
            }
        };
        // Each column of the grid is independent, so order does not matter.
        for_each_chunk(&mut grid, ny, &|i, out| column(i % n, i / n, out));
        let mut layer = Self {
            base: clouds.base,
            top: clouds.top,
            grid,
            n,
            ny,
            min,
            cell,
            offset,
            sigma: CLOUD_SIGMA * clouds.density,
            sun,
            shadow: Vec::new(),
            light: Vec::new(),
            puffs,
        };
        layer.light = layer.bake_light();
        if sun.y > 0.01 {
            let mut shadow = vec![1.0f32; SHADOW_SIZE * SHADOW_SIZE];
            let step = 2.0 * CLOUD_REACH / SHADOW_SIZE as f32;
            let length = thickness / sun.y;
            const STEPS: usize = 28;
            for_each_chunk(&mut shadow, SHADOW_SIZE, &|z, row| {
                for (x, value) in row.iter_mut().enumerate() {
                    let from = Vec3::new(
                        min.x + (x as f32 + 0.5) * step,
                        clouds.base,
                        min.y + (z as f32 + 0.5) * step,
                    );
                    let mut depth = 0.0;
                    for i in 0..STEPS {
                        depth += layer.density(from + sun * (length * (i as f32 + 0.5) / STEPS as f32));
                    }
                    *value = exp(-depth * layer.sigma * length / STEPS as f32);
                }
            });
            layer.shadow = shadow;
        }
        Some(layer)
    }

    /// The shape of the cloud without its fine detail.
    fn coarse(&self, p: Vec3) -> f32 {
        if p.y <= self.base || p.y >= self.top {
            return 0.0;
        }
        let q = Vec3::new(
            (p.x - self.min.x) / self.cell - 0.5,
            (p.y - self.base) / (self.top - self.base) * self.ny as f32 - 0.5,
            (p.z - self.min.y) / self.cell - 0.5,
        );
        let b = q.floor();
        let f = q - b;
        let (x, y, z) = (b.x as i32, b.y as i32, b.z as i32);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let row = |dy: i32, dz: i32| {
            mix(
                self.cell_value(x, y + dy, z + dz),
                self.cell_value(x + 1, y + dy, z + dz),
                f.x,
            )
        };
        mix(mix(row(0, 0), row(1, 0), f.y), mix(row(0, 1), row(1, 1), f.y), f.z)
    }

    /// Optical depth towards the sun from the middle of every cell of the light grid.
    fn bake_light(&self) -> Vec<f32> {
        let m = self.n / LIGHT_STEP;
        let mut light = vec![0.0f32; m * m * self.ny];
        if self.sun.y <= 0.01 {
            light.fill(50.0);
            return light;
        }
        let cell = self.cell * LIGHT_STEP as f32;
        let thickness = self.top - self.base;
        const STEPS: usize = 20;
        for_each_chunk(&mut light, self.ny, &|i, out| {
            let (x, z) = (i % m, i / m);
            for (y, value) in out.iter_mut().enumerate() {
                let from = Vec3::new(
                    self.min.x + (x as f32 + 0.5) * cell,
                    self.base + (y as f32 + 0.5) / self.ny as f32 * thickness,
                    self.min.y + (z as f32 + 0.5) * cell,
                );
                let length = ((self.top - from.y) / self.sun.y).min(9000.0);
                let mut depth = 0.0;
                for k in 0..STEPS {
                    // Steps crowd towards the start, where the detail of the shadow matters.
                    let (a, b) = (k as f32 / STEPS as f32, (k + 1) as f32 / STEPS as f32);
                    let (t0, t1) = (a * a * length, b * b * length);
                    depth += self.coarse(from + self.sun * (0.5 * (t0 + t1))) * (t1 - t0);
                }
                *value = depth * self.sigma;
            }
        });
        light
    }

    /// Optical depth from a point in the layer towards the sun, through the cloud's broad shape.
    fn far_depth(&self, p: Vec3) -> f32 {
        let m = (self.n / LIGHT_STEP) as i32;
        let ny = self.ny as i32;
        let cell = self.cell * LIGHT_STEP as f32;
        let q = Vec3::new(
            (p.x - self.min.x) / cell - 0.5,
            (p.y - self.base) / (self.top - self.base) * self.ny as f32 - 0.5,
            (p.z - self.min.y) / cell - 0.5,
        );
        let b = q.floor();
        let f = q - b;
        let at = |x: i32, y: i32, z: i32| {
            let (x, y, z) = (x.clamp(0, m - 1), y.clamp(0, ny - 1), z.clamp(0, m - 1));
            self.light[((z * m + x) * ny + y) as usize]
        };
        let (x, y, z) = (b.x as i32, b.y as i32, b.z as i32);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let row = |dy: i32, dz: i32| mix(at(x, y + dy, z + dz), at(x + 1, y + dy, z + dz), f.x);
        mix(mix(row(0, 0), row(1, 0), f.y), mix(row(0, 1), row(1, 1), f.y), f.z)
    }

    /// Optical depth from a point in the layer towards the sun.
    pub fn sun_depth(&self, p: Vec3) -> f32 {
        if self.sun.y <= 0.01 {
            return 50.0;
        }
        // Nearby, every puff counts: it is their shadows on each other that give a cloud its
        // form. Steps lengthen with distance; beyond them the baked grid knows the rest.
        const STEPS: [(f32, f32); 5] = [(0.04, 0.08), (0.14, 0.12), (0.3, 0.2), (0.53, 0.26), (0.83, 0.34)];
        let mut depth = 0.0;
        for (at, length) in STEPS {
            depth += self.density(p + self.sun * (at * NEAR_LIGHT)) * length * NEAR_LIGHT;
        }
        let beyond = p + self.sun * NEAR_LIGHT;
        depth * self.sigma
            + if beyond.y < self.top {
                self.far_depth(beyond)
            } else {
                0.0
            }
    }

    /// Light leaving a point in a cloud towards the eye, as multiples of the sun's irradiance
    /// and of the sky's mean radiance, and the share of that sky light that comes from
    /// straight above (the tops of clouds are lit by the blue overhead, their sides and bases
    /// by the whole sky and the ground). `cos_sun` is between the view ray and the sun.
    ///
    /// Sunlight scatters hundreds of times in a cloud. Rather than follow it, this sums a few
    /// "octaves" of single scattering, each standing for a higher order: dimmer, less shadowed
    /// and less directional than the one before (Wrenninge, Kulla and Fajardo 2013).
    pub fn glow(&self, p: Vec3, cos_sun: f32) -> (f32, f32, f32) {
        let depth = self.sun_depth(p);
        let (mut energy, mut shadow, mut spread) = (1.0f32, 1.0f32, 1.0f32);
        let mut sun = 0.0;
        for _ in 0..8 {
            // Droplets throw most light forwards (the silver lining) and a little straight back.
            let phase = 0.82 * phase_hg(cos_sun, 0.8 * spread) + 0.18 * phase_hg(cos_sun, -0.3 * spread);
            sun += energy * exp(-depth * shadow) * phase;
            energy *= 0.64;
            shadow *= 0.42;
            spread *= 0.5;
        }
        // Sky light soaks in from the top and sides; the base sees the darker ground, and the
        // heart of a thick cloud sees little of either.
        let h = ((p.y - self.base) / (self.top - self.base)).clamp(0.0, 1.0);
        let buried = exp(-depth * 0.06);
        (sun, (0.3 + 0.7 * h) * (0.45 + 0.55 * buried), h * h)
    }

    /// Whether a point is under the layer, where the shadow map answers for the sun.
    pub fn below(&self, p: Vec3) -> bool {
        p.y < self.base
    }

    /// The fraction of sunlight that reaches a point below the layer.
    pub fn sun_shadow(&self, p: Vec3) -> f32 {
        if self.shadow.is_empty() {
            return 1.0;
        }
        let q = p + self.sun * ((self.base - p.y) / self.sun.y);
        let step = 2.0 * CLOUD_REACH / SHADOW_SIZE as f32;
        let (fx, fz) = ((q.x - self.min.x) / step - 0.5, (q.z - self.min.y) / step - 0.5);
        let (x0, z0) = (fx.floor(), fz.floor());
        let (tx, tz) = (fx - x0, fz - z0);
        let at = |x: i32, z: i32| {
            if x < 0 || z < 0 || x >= SHADOW_SIZE as i32 || z >= SHADOW_SIZE as i32 {
                1.0
            } else {
                self.shadow[z as usize * SHADOW_SIZE + x as usize]
            }
        };
        let (x0, z0) = (x0 as i32, z0 as i32);
        let near = at(x0, z0) + (at(x0 + 1, z0) - at(x0, z0)) * tx;
        let far = at(x0, z0 + 1) + (at(x0 + 1, z0 + 1) - at(x0, z0 + 1)) * tx;
        near + (far - near) * tz
    }

    fn cell_value(&self, x: i32, y: i32, z: i32) -> f32 {
        let (n, ny) = (self.n as i32, self.ny as i32);
        if x < 0 || z < 0 || x >= n || z >= n || y < 0 || y >= ny {
            return 0.0;
        }
        self.grid[((z * n + x) * ny + y) as usize]
    }

    /// Density in 0..1 at a point.
    pub fn density(&self, p: Vec3) -> f32 {
        let coarse = self.coarse(p);
        if coarse <= 0.0 {
            return 0.0;
        }
        if coarse >= 0.999 {
            return 1.0;
        }
        // Carve the soft edge of the broad shape into small round puffs with hard edges; the
        // deeper into the cloud, the less is carved.
        let q = p + self.offset;
        let detail = 0.65 * self.puffs.sample(q / DETAIL_PERIOD)
            + 0.35 * self.puffs.sample(q / (DETAIL_PERIOD * 0.31) + Vec3::splat(0.37));
        ((coarse - (1.0 - coarse) * (0.92 - 1.55 * detail)) * 3.5).clamp(0.0, 1.0)
    }

    /// The part of a ray inside the layer and its reach.
    fn span(&self, o: Vec3, d: Vec3, t_max: f32) -> Option<(f32, f32)> {
        let (mut t0, mut t1) = (0.0f32, t_max);
        if d.y.abs() < 1e-6 {
            if o.y <= self.base || o.y >= self.top {
                return None;
            }
        } else {
            let (a, b) = ((self.base - o.y) / d.y, (self.top - o.y) / d.y);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        // Stop where the grid ends.
        let flat = Vec2::new(d.x, d.z).length();
        if flat > 1e-6 {
            let centre = self.min + CLOUD_REACH;
            let from = (Vec2::new(o.x, o.z) - centre).length();
            t1 = t1.min((CLOUD_REACH * 1.05 + from) / flat);
        }
        (t0 < t1).then_some((t0, t1))
    }

    /// What an eye at `o` sees of the layer towards `d`, as far as `t_max`: the fraction of
    /// what is behind that shows through, the layer's own light as multiples of the sun's
    /// irradiance and of the sky's mean radiance, and how far away that light comes from on
    /// average. `jitter` in 0..1 places the steps.
    ///
    /// The layer is marched in even steps rather than sampled by chance collisions: a thin
    /// veil of cloud then gives every ray a little light, instead of a few rays a lot (which
    /// shows as white specks), and it costs fewer density lookups too.
    pub fn march(&self, o: Vec3, d: Vec3, t_max: f32, jitter: f32, fine: bool, cos_sun: f32) -> CloudSeen {
        let mut seen = CloudSeen {
            through: 1.0,
            sun: 0.0,
            ambient: 0.0,
            above: 0.0,
            distance: 0.0,
        };
        let Some((t0, t1)) = self.span(o, d, t_max) else {
            return seen;
        };
        let steps = if fine {
            (((t1 - t0) / 70.0).ceil() as usize).clamp(8, 80)
        } else {
            24
        };
        let step = (t1 - t0) / steps as f32;
        let mut weight = 0.0;
        for i in 0..steps {
            let t = t0 + (i as f32 + jitter) * step;
            let p = o + d * t;
            let density = self.density(p);
            if density <= 0.0 {
                continue;
            }
            let stays = exp(-density * self.sigma * step);
            let (sun, ambient, above) = self.glow(p, cos_sun);
            let share = seen.through * (1.0 - stays);
            seen.sun += share * sun;
            seen.ambient += share * ambient * (1.0 - 0.6 * above);
            seen.above += share * ambient * 0.6 * above;
            seen.distance += share * t;
            weight += share;
            seen.through *= stays;
            if seen.through < 0.005 {
                seen.through = 0.0;
                break;
            }
        }
        if weight > 0.0 {
            seen.distance /= weight;
        }
        seen
    }

    /// Ratio tracking: the fraction of light that crosses the layer along the ray.
    pub fn transmittance(&self, o: Vec3, d: Vec3, t_max: f32, rng: &mut Rng) -> f32 {
        let Some((mut t, t1)) = self.span(o, d, t_max) else {
            return 1.0;
        };
        let mut tr = 1.0;
        loop {
            t -= ln((1.0 - rng.f32()).max(1e-12)) / self.sigma;
            if t >= t1 {
                return tr;
            }
            tr *= 1.0 - self.density(o + d * t);
            if tr < 0.003 {
                return 0.0;
            }
        }
    }
}

/// Runs `work(index, chunk)` over consecutive chunks of `data`, in parallel when it can.
#[cfg(feature = "parallel")]
fn for_each_chunk(data: &mut [f32], size: usize, work: &(impl Fn(usize, &mut [f32]) + Sync)) {
    use rayon::prelude::*;
    data.par_chunks_mut(size).enumerate().for_each(|(i, out)| work(i, out));
}

#[cfg(not(feature = "parallel"))]
fn for_each_chunk(data: &mut [f32], size: usize, work: &impl Fn(usize, &mut [f32])) {
    for (i, out) in data.chunks_mut(size).enumerate() {
        work(i, out);
    }
}

/// A volume grid placed in the world.
pub struct VolumeBox {
    pub(crate) volume: Arc<Volume>,
    pub(crate) to_local: Affine3A,
    /// Extinction per metre at the densest voxel.
    pub(crate) majorant: f32,
    pub(crate) density: f32,
    pub albedo: Vec3,
    pub emission: Vec3,
}

impl VolumeBox {
    pub fn new(object: &VolumeObject) -> Option<Self> {
        let peak = object.volume.data().iter().fold(0.0f32, |m, &v| m.max(v));
        let to_world = Affine3A::from_mat4(object.transform);
        (peak > 0.0 && object.density > 0.0 && to_world.matrix3.determinant().abs() > 1e-20).then(|| Self {
            volume: object.volume.clone(),
            to_local: to_world.inverse(),
            majorant: peak * object.density,
            density: object.density,
            albedo: object.albedo.clamp(Vec3::ZERO, Vec3::ONE),
            emission: object.emission,
        })
    }

    /// The ray in the grid's space and the part of it inside the grid's box.
    fn span(&self, o: Vec3, d: Vec3, t_max: f32) -> Option<(Vec3, Vec3, f32, f32)> {
        let (lo, ld) = (self.to_local.transform_point3(o), self.to_local.transform_vector3(d));
        let bounds = self.volume.bounds();
        let inv = crate::bvh::inverse_direction(ld);
        let (a, b) = ((bounds.min - lo) * inv, (bounds.max - lo) * inv);
        let t0 = a.min(b).max_element().max(0.0);
        let t1 = a.max(b).min_element().min(t_max);
        (t0 < t1).then_some((lo, ld, t0, t1))
    }

    /// Delta tracking. Returns the distance and the density (0..peak) there.
    pub fn sample(&self, o: Vec3, d: Vec3, t_max: f32, rng: &mut Rng) -> Option<(f32, f32)> {
        let (lo, ld, mut t, t1) = self.span(o, d, t_max)?;
        loop {
            t -= ln((1.0 - rng.f32()).max(1e-12)) / self.majorant;
            if t >= t1 {
                return None;
            }
            let value = self.volume.sample(lo + ld * t);
            if rng.f32() * self.majorant < value * self.density {
                return Some((t, value));
            }
        }
    }

    pub fn transmittance(&self, o: Vec3, d: Vec3, t_max: f32, rng: &mut Rng) -> f32 {
        let Some((lo, ld, mut t, t1)) = self.span(o, d, t_max) else {
            return 1.0;
        };
        let mut tr = 1.0;
        loop {
            t -= ln((1.0 - rng.f32()).max(1e-12)) / self.majorant;
            if t >= t1 {
                return tr;
            }
            tr *= 1.0 - self.volume.sample(lo + ld * t) * self.density / self.majorant;
            if tr < 0.003 {
                return 0.0;
            }
        }
    }
}

/// Small waves on water: the surface normal at a point and time.
pub fn wave_normal(x: f32, z: f32, time: f32, height: f32, length: f32, flow: Vec2, footprint: f32) -> Vec3 {
    // Waves shorter than what a pixel covers there are left out: they would only be noise.
    let resolved = |wavelength: f32| ((wavelength / footprint.max(1e-6) - 1.0) * 0.5).clamp(0.0, 1.0);
    if height <= 0.0 || length <= 0.0 {
        return Vec3::Y;
    }
    let (mut dx, mut dz) = (0.0f32, 0.0f32);
    // A handful of wave trains fanned around the flow, each shorter and lower than the last.
    let heading = if flow.length_squared() > 1e-8 {
        wurld_core::math::atan2(flow.y, flow.x)
    } else {
        0.6
    };
    let (px, pz) = (x - flow.x * time, z - flow.y * time);
    // Slow noise shifts and swells the trains, so the crests wander and break up into patches.
    let slow = Vec3::new(px * 0.3 / length, time * 0.07, pz * 0.3 / length);
    let warp = perlin3(slow, 9) * 7.0;
    let swell = 0.55 + 0.9 * (0.5 + 0.5 * perlin3(slow * 0.6, 13));
    let mut amplitude = height * 0.5 * swell;
    let mut wavelength = length;
    for i in 0..7 {
        let angle = heading + [0.0, 0.9, -0.7, 1.9, -1.6, 2.7, -2.4][i];
        let (cx, cz) = (cos(angle), sin(angle));
        let k = TAU / wavelength;
        // Deep-water waves: speed grows with the root of the wavelength.
        let speed = (9.81 / k).sqrt();
        let phase = k * (px * cx + pz * cz) - k * speed * time + i as f32 * 1.7 + warp * (1.0 + 0.6 * i as f32);
        let slope = amplitude * k * cos(phase) * resolved(wavelength);
        dx += slope * cx;
        dz += slope * cz;
        // Each shorter train is also a little less steep, as on real water.
        amplitude *= 0.5;
        wavelength *= 0.68;
    }
    // Fine ripples from noise keep the pattern from looking regular.
    let ripple = |ox: f32, oz: f32| {
        perlin3(
            Vec3::new((px + ox) * 9.0 / length, time * 0.8, (pz + oz) * 9.0 / length),
            5,
        )
    };
    let e = length * 0.01;
    let scale = height * 0.08 / e * resolved(length / 9.0);
    dx += (ripple(e, 0.0) - ripple(-e, 0.0)) * scale;
    dz += (ripple(0.0, e) - ripple(0.0, -e)) * scale;
    Vec3::new(-dx, 1.0, -dz).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fog_sampling_follows_its_optical_depth() {
        let fog = FogMedium::new(&Fog {
            density: 0.02,
            base: 0.0,
            falloff: 50.0,
            color: Vec3::ONE,
        })
        .unwrap();
        for d in [Vec3::X, Vec3::new(0.6, 0.8, 0.0), Vec3::new(0.8, -0.6, 0.0)] {
            let o = Vec3::new(0.0, 30.0, 0.0);
            // Level ray: plain exponential.
            let tau = fog.optical_depth(o, d, 40.0);
            let n = 20_000;
            let mut rng = Rng::new(1);
            let passed = (0..n).filter(|_| fog.sample(o, d, 40.0, rng.f32()).is_none()).count();
            assert!((passed as f32 / n as f32 - exp(-tau)).abs() < 0.012, "{d}");
        }
        let level = fog.optical_depth(Vec3::ZERO, Vec3::X, 100.0);
        assert!((level - 2.0).abs() < 1e-4);
        assert!(
            fog.optical_depth(Vec3::Y * 50.0, Vec3::X, 100.0) - 1.0 < 1e-3,
            "half as dense one falloff up"
        );
        assert!(
            fog.sample(Vec3::ZERO, Vec3::Y, f32::MAX, 0.999_999).is_none(),
            "upward rays can escape"
        );
    }

    #[test]
    fn tracking_agrees_with_beer_lambert() {
        // A uniform block 10 m thick with extinction 0.2 per metre.
        let volume = Volume::from_fn([4, 4, 4], Vec3::new(-5.0, -5.0, -5.0), 2.5, |_| 1.0);
        let block = VolumeBox::new(&VolumeObject {
            name: "smoke".into(),
            volume: Arc::new(volume),
            transform: wurld_core::Mat4::from_translation(Vec3::X * 20.0),
            density: 0.2,
            albedo: Vec3::ONE,
            emission: Vec3::ZERO,
        })
        .unwrap();
        // Rays through the middle stay clear of the soft edge of the trilinear filter.
        let (o, d) = (Vec3::new(18.0, 0.0, 0.0), Vec3::X);
        let mut rng = Rng::new(2);
        let n = 20_000;
        let expect = exp(-0.2 * 4.0);
        let mut ratio = 0.0;
        let mut passed = 0;
        for _ in 0..n {
            ratio += block.transmittance(o, d, 4.0, &mut rng) / n as f32;
            passed += block.sample(o, d, 4.0, &mut rng).is_none() as u32;
        }
        assert!((ratio - expect).abs() < 0.01, "{ratio} vs {expect}");
        assert!((passed as f32 / n as f32 - expect).abs() < 0.012);
        assert_eq!(block.transmittance(Vec3::ZERO, Vec3::Y, 100.0, &mut rng), 1.0);
    }

    #[test]
    fn clouds_cover_about_the_fraction_asked() {
        let sun = Vec3::new(0.6, 0.8, 0.0);
        let layer = |coverage| {
            CloudLayer::new(
                &Clouds {
                    coverage,
                    ..Default::default()
                },
                Vec3::ZERO,
                0.0,
                sun,
            )
            .unwrap()
        };
        let fraction = |layer: &CloudLayer| {
            let mut rng = Rng::new(4);
            let n = 1500;
            (0..n)
                .filter(|_| {
                    let o = Vec3::new(rng.range(-15_000.0, 15_000.0), 0.0, rng.range(-15_000.0, 15_000.0));
                    layer.transmittance(o, Vec3::Y, f32::MAX, &mut rng) < 0.7
                })
                .count() as f32
                / n as f32
        };
        let (few, many) = (fraction(&layer(0.25)), fraction(&layer(0.8)));
        assert!(few > 0.08 && few < 0.45, "{few}");
        assert!(many > 0.5, "{many}");
        assert!(CloudLayer::new(&Clouds::default(), Vec3::ZERO, 0.0, sun).is_none());
        // The same world position reads the same from a grid centred elsewhere.
        let (a, b) = (
            layer(0.5),
            CloudLayer::new(
                &Clouds {
                    coverage: 0.5,
                    ..Default::default()
                },
                Vec3::new(3000.0, 0.0, -2000.0),
                0.0,
                sun,
            )
            .unwrap(),
        );
        let mut differ = 0.0f32;
        for i in 0..200 {
            let p = Vec3::new(i as f32 * 37.0 - 3000.0, 1500.0, i as f32 * 21.0);
            differ = differ.max((a.density(p) - b.density(p)).abs());
        }
        assert!(differ < 0.12, "{differ}");
        // The shadow map agrees with tracking the ray to the sun.
        let mut rng = Rng::new(9);
        let (mut mapped, mut tracked) = (0.0, 0.0);
        for i in 0..400 {
            let p = Vec3::new(i as f32 * 53.0 - 9000.0, 2.0, i as f32 * 31.0 - 4000.0);
            mapped += a.sun_shadow(p) / 400.0;
            tracked += a.transmittance(p, sun, f32::MAX, &mut rng) / 400.0;
        }
        assert!((mapped - tracked).abs() < 0.04, "{mapped} vs {tracked}");
        assert!(mapped > 0.2 && mapped < 0.9);
    }

    #[test]
    fn phase_function_is_normalised_and_sampled_by_itself() {
        let g = 0.6;
        let n = 20_000;
        let (mut integral, mut mean_cos) = (0.0f64, 0.0f64);
        let mut rng = Rng::new(6);
        for i in 0..n {
            let c = -1.0 + 2.0 * (i as f32 + 0.5) / n as f32;
            integral += (phase_hg(c, g) * TAU * 2.0 / n as f32) as f64;
            mean_cos += sample_hg(Vec3::Z, g, [rng.f32(), rng.f32()]).z as f64 / n as f64;
        }
        assert!((integral - 1.0).abs() < 1e-3);
        assert!((mean_cos - g as f64).abs() < 0.01, "the mean cosine of HG is g");
    }

    #[test]
    fn still_water_is_flat_and_waves_tilt_it() {
        assert_eq!(wave_normal(1.0, 2.0, 3.0, 0.0, 2.0, Vec2::ZERO, 0.0), Vec3::Y);
        let n = wave_normal(1.0, 2.0, 3.0, 0.1, 2.0, Vec2::ZERO, 0.0);
        assert!(n.y > 0.5 && n.y < 0.9999 && (n.length() - 1.0).abs() < 1e-5);
    }
}
