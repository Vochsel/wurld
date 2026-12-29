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
    density: f32,
    base: f32,
    /// Decay per metre of height.
    k: f32,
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

    /// The distance to the first collision before `t_max`, if any.
    pub fn sample(&self, o: Vec3, d: Vec3, t_max: f32, u: f32) -> Option<f32> {
        let (rho, a) = self.along(o, d);
        let tau = -ln((1.0 - u).max(1e-12));
        let t = if a.abs() * t_max.min(1e7) < 1e-4 {
            tau / rho
        } else {
            let x = 1.0 - tau * a / rho;
            if x <= 0.0 {
                return None;
            }
            -ln(x) / a
        };
        (t < t_max).then_some(t)
    }
}

/// The cloud layer: a baked grid for shape, with procedural detail, and a
/// map of the shadow it casts on the ground.
pub struct CloudLayer {
    base: f32,
    top: f32,
    /// Grid of cloud shape in 0..1, column by column.
    grid: Vec<f32>,
    n: usize,
    ny: usize,
    min: Vec2,
    cell: f32,
    seed: u32,
    offset: Vec3,
    /// Extinction per metre at full density.
    pub sigma: f32,
    sun: Vec3,
    /// Fraction of sunlight reaching the ground, indexed by where the ray to the sun crosses the cloud base.
    shadow: Vec<f32>,
    /// Optical depth from each cell of a coarser grid towards the sun.
    light: Vec<f32>,
}

/// Horizontal reach of the cloud grid from its centre, in metres.
const CLOUD_REACH: f32 = 22_000.0;
const SHADOW_SIZE: usize = 512;
/// The phase function of cloud droplets is sharply forward; over many
/// scatterings it behaves like a mild one in thinner air, which is what a path
/// tracer can afford. These are the reduced values.
pub const CLOUD_G: f32 = 0.6;
const CLOUD_SIGMA: f32 = 0.03;
/// Cells of the cloud grid per cell of the light grid, across the ground.
const LIGHT_STEP: usize = 2;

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
        let (n, ny) = (448usize, 28usize);
        let cell = 2.0 * CLOUD_REACH / n as f32;
        // Snapping the grid to its cells keeps the clouds still when the camera moves.
        let middle = Vec2::new((centre.x / cell).floor() * cell, (centre.z / cell).floor() * cell);
        let min = middle - CLOUD_REACH;
        let offset = Vec3::new(-clouds.wind.x * time, 0.0, -clouds.wind.y * time);
        // The shape noise is close to a bell curve around 0.5 with deviation 0.075; this is the
        // level that the wanted fraction of it lies above (a logistic fit to the normal quantile).
        let c = clouds.coverage.clamp(0.01, 0.99);
        let threshold = 0.5 + 0.075 * (0.61 * ln((1.0 - c) / c) - 0.35);
        let thickness = clouds.top - clouds.base;
        let seed = clouds.seed.wrapping_mul(7919).wrapping_add(11);
        let mut grid = vec![0.0f32; n * n * ny];
        let column = |ix: usize, iz: usize, out: &mut [f32]| {
            let flat = Vec2::new(min.x + (ix as f32 + 0.5) * cell, min.y + (iz as f32 + 0.5) * cell);
            let p = Vec3::new(flat.x, 0.0, flat.y) + offset;
            // Where clouds are, and how tall each one grows.
            let shape = 0.5
                + 0.5
                    * fbm(Vec3::new(p.x, 0.0, p.z) / 5200.0, 4, 2.1, 0.5, |q, o| {
                        perlin3(q, seed + o)
                    });
            // Clouds thin out before the grid ends, so its edge never shows.
            let edge = (1.0 - (flat - middle).length() / CLOUD_REACH).clamp(0.0, 0.12) / 0.12;
            let amount = ((shape - threshold) / 0.045).clamp(0.0, 1.0) * edge;
            if amount <= 0.0 {
                return;
            }
            let height = 0.3 + 0.7 * amount * (0.6 + 0.4 * (0.5 + 0.5 * perlin3(p / 2600.0, seed + 17)));
            for (iy, value) in out.iter_mut().enumerate() {
                let h = (iy as f32 + 0.5) / ny as f32;
                // A flat base, a swelling middle and a domed top.
                let profile = (h / 0.07).clamp(0.0, 1.0) * (1.0 - (h / height) * (h / height)).max(0.0);
                let lumps = billow(Vec3::new(p.x, h * thickness * 1.3, p.z) / 1500.0, 4, seed + 31);
                *value = ((amount * profile - 0.62 + 0.75 * lumps) * 2.4).clamp(0.0, 1.0);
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
            seed,
            offset,
            sigma: CLOUD_SIGMA * clouds.density,
            sun,
            shadow: Vec::new(),
            light: Vec::new(),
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

    /// Optical depth from a point in the layer towards the sun.
    pub fn sun_depth(&self, p: Vec3) -> f32 {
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

    /// Light leaving a point in a cloud towards the eye, as multiples of the sun's irradiance
    /// and of the sky's mean radiance. `cos_sun` is between the view ray and the sun.
    ///
    /// Sunlight scatters hundreds of times in a cloud. Rather than follow it, this sums a few
    /// "octaves" of single scattering, each standing for a higher order: dimmer, less shadowed
    /// and less directional than the one before (Wrenninge, Kulla and Fajardo 2013).
    pub fn glow(&self, p: Vec3, cos_sun: f32) -> (f32, f32) {
        let depth = self.sun_depth(p);
        let (mut energy, mut shadow, mut g) = (1.0f32, 1.0f32, CLOUD_G);
        let mut sun = 0.0;
        for _ in 0..8 {
            sun += energy * exp(-depth * shadow) * phase_hg(cos_sun, g);
            energy *= 0.8;
            shadow *= 0.42;
            g *= 0.5;
        }
        // Sky light soaks in from the top and sides; the base sees the darker ground.
        let h = ((p.y - self.base) / (self.top - self.base)).clamp(0.0, 1.0);
        (sun, 0.45 + 0.55 * h)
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
        // Carve the soft edges with finer lumps than the grid can hold.
        let detail = billow((p + self.offset) / 420.0, 4, self.seed + 71);
        ((coarse - 0.5 * (1.0 - coarse) * (0.9 - detail)) * 1.25).clamp(0.0, 1.0)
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

    /// Delta tracking: the distance to a real collision before `t_max`.
    pub fn sample(&self, o: Vec3, d: Vec3, t_max: f32, rng: &mut Rng) -> Option<f32> {
        let (mut t, t1) = self.span(o, d, t_max)?;
        loop {
            t -= ln((1.0 - rng.f32()).max(1e-12)) / self.sigma;
            if t >= t1 {
                return None;
            }
            if rng.f32() < self.density(o + d * t) {
                return Some(t);
            }
        }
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
    volume: Arc<Volume>,
    to_local: Affine3A,
    /// Extinction per metre at the densest voxel.
    majorant: f32,
    density: f32,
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
pub fn wave_normal(x: f32, z: f32, time: f32, height: f32, length: f32, flow: Vec2) -> Vec3 {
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
        let slope = amplitude * k * cos(phase);
        dx += slope * cx;
        dz += slope * cz;
        amplitude *= 0.74;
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
    let scale = height * 0.12 / e;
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
        assert_eq!(wave_normal(1.0, 2.0, 3.0, 0.0, 2.0, Vec2::ZERO), Vec3::Y);
        let n = wave_normal(1.0, 2.0, 3.0, 0.1, 2.0, Vec2::ZERO);
        assert!(n.y > 0.5 && n.y < 0.9999 && (n.length() - 1.0).abs() < 1e-5);
    }
}
