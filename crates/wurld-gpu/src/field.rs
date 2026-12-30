//! Maps the frame's shaders read that are worked out on the CPU: the cloud layer of
//! `wurld_render`, baked exactly as the path tracer bakes it, tree cover, and the
//! level of the water under and beside every point of its banks.

use crate::sky::f16_bits;
use wurld_core::{Camera, Environment, Scene, Vec2, Vec3, WaterSurface};
use wurld_render::pack::{Packed, Slot};

/// The cloud layer around a point, as textures.
pub(crate) struct CloudField {
    /// Corner of the grid on the ground and its width in metres.
    pub min: Vec2,
    pub extent: f32,
    /// Extinction per metre where the cloud is whole.
    pub sigma: f32,
    /// The drift of the fine detail when it was baked: `-wind * time` and the seed's shift.
    pub offset: Vec3,
    /// The fraction of the sky within a few kilometres that is cloud.
    pub cover: f32,
    /// When it was baked, and around where.
    pub time: f32,
    pub centre: Vec3,
    /// The broad shape, 0 to 255: `n` by `n` on the ground (x, then z), `ny` up.
    pub n: u32,
    pub ny: u32,
    pub shape: Vec<u8>,
    /// Optical depth towards the sun from each cell of a grid half as fine, as
    /// `255 * sqrt(depth / LIGHT_RANGE)`.
    pub light: Vec<u8>,
    /// Per texel of a `MAP` square over the same ground: sunlight let through (by where the
    /// ray to the sun crosses the base), cloud overhead, and two unused, as half floats.
    pub map: Vec<u16>,
    /// The puffs of the fine detail: a cube of `puff` that repeats.
    pub puff: u32,
    pub puffs: Vec<u8>,
}

pub(crate) const MAP: u32 = 512;
/// The largest optical depth the light grid tells apart.
pub(crate) const LIGHT_RANGE: f32 = 24.0;

impl CloudField {
    /// Bakes the layer of `environment` around `centre` at `time`, or `None` under a clear sky.
    pub fn bake(environment: &Environment, centre: Vec3, time: f32) -> Option<Self> {
        let clouds = &environment.clouds;
        if clouds.coverage <= 0.0 || clouds.density <= 0.0 || clouds.top <= clouds.base {
            return None;
        }
        // The path tracer packs its cloud layer for the GPU; an empty scene under the same
        // sky gives the same layer and nothing else.
        let scene = Scene {
            environment: *environment,
            ..Default::default()
        };
        let settings = wurld_render::RenderSettings {
            width: 1,
            height: 1,
            samples: 1,
            time,
            camera: Some(Camera {
                position: centre,
                target: centre + Vec3::NEG_Z,
                ..Default::default()
            }),
            ..Default::default()
        };
        let packed = Packed::new(&scene, &settings);
        let global = |slot: Slot| packed.globals[slot as usize];
        let f = f32::from_bits;
        let [_, _, sigma, has] = global(Slot::CLOUD);
        if has == 0 {
            return None;
        }
        let [min_x, min_z, cell, n] = global(Slot::CLOUD_GRID);
        let [ox, oy, oz, ny] = global(Slot::CLOUD_OFFSET);
        let [grid_at, light_at, shadow_at, puffs_at] = global(Slot::CLOUD_BASE);
        let (n, ny) = (n as usize, ny as usize);
        let words = |at: u32, count: usize| &packed.words[at as usize..at as usize + count];
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        // Stored column by column ((z, x), then y); a texture wants x fastest, then z, then y.
        let grid = words(grid_at, n * n * ny);
        let mut shape = vec![0u8; n * n * ny];
        let thickness = clouds.top - clouds.base;
        let sigma = f(sigma);
        let mut cover = vec![0.0f32; n * n];
        for z in 0..n {
            for x in 0..n {
                let mut depth = 0.0;
                for y in 0..ny {
                    let value = f(grid[(z * n + x) * ny + y]);
                    shape[(y * n + z) * n + x] = byte(value);
                    depth += value;
                }
                cover[z * n + x] = 1.0 - wurld_core::math::exp(-depth * sigma * thickness / ny as f32);
            }
        }
        let near = n * 3 / 8..n * 5 / 8;
        let mut overhead = 0.0;
        for z in near.clone() {
            for x in near.clone() {
                overhead += cover[z * n + x];
            }
        }
        let overhead = overhead / (near.len() * near.len()) as f32;
        let m = n / 2;
        let baked = words(light_at, m * m * ny);
        let mut light = vec![0u8; m * m * ny];
        for z in 0..m {
            for x in 0..m {
                for y in 0..ny {
                    let depth = f(baked[(z * m + x) * ny + y]);
                    light[(y * m + z) * m + x] = byte((depth / LIGHT_RANGE).max(0.0).sqrt());
                }
            }
        }
        let size = MAP as usize;
        let has_shadow = global(Slot::CLOUD_SUN)[3] != 0;
        let shadow = has_shadow.then(|| words(shadow_at, size * size));
        let mut map = vec![0u16; size * size * 4];
        for z in 0..size {
            for x in 0..size {
                let through = shadow.map_or(1.0, |s| f(s[z * size + x]));
                let over = cover[(z * n / size) * n + x * n / size];
                let texel = &mut map[(z * size + x) * 4..][..4];
                texel[0] = f16_bits(through);
                texel[1] = f16_bits(over);
            }
        }
        // `wurld_render`'s cube of puffs is 64 texels a side.
        let puff = 64u32;
        if packed.words.len() < puffs_at as usize + (puff * puff * puff) as usize {
            return None;
        }
        let cube = words(puffs_at, (puff * puff * puff) as usize);
        Some(Self {
            min: Vec2::new(f(min_x), f(min_z)),
            extent: f(cell) * n as f32,
            sigma,
            offset: Vec3::new(f(ox), f(oy), f(oz)),
            cover: overhead,
            time,
            centre,
            n: n as u32,
            ny: ny as u32,
            shape,
            light,
            map,
            puff,
            puffs: cube.iter().map(|v| byte(f(*v))).collect(),
        })
    }
}

/// The forest outside the detailed cascades still intercepts sky and sun.
/// Four quadrants share one binding. The top row looks down, the bottom
/// looks along the light. Each pair covers the whole wood and its centre
/// at four times the density. Neither projection follows the eye.
pub(crate) struct CanopyField {
    pub map: [f32; 4],
    pub sun: [[f32; 4]; 3],
    pub side: u32,
    pub texels: Vec<u16>,
}

impl CanopyField {
    pub fn bake(roots: &[[f32; 4]], light: Vec3) -> Option<Self> {
        if roots.is_empty() {
            return None;
        }
        let sun = light.normalize_or(Vec3::Y);
        let u = Vec3::Y.cross(sun).normalize_or(Vec3::X);
        let v = sun.cross(u);
        let project = |p: Vec3| Vec2::new(u.dot(p), v.dot(p));
        let mut low = Vec2::splat(f32::MAX);
        let mut high = -low;
        let mut near = low;
        let mut far = high;
        let mut base = f32::MAX;
        let mut height = 0.;
        let mut mid = 0.;
        for &[x, y, z, h] in roots {
            let p = Vec2::new(x, z);
            low = low.min(p - h);
            high = high.max(p + h);
            let centre = Vec3::new(x, y + h * 0.69, z);
            let q = project(centre);
            near = near.min(q - h);
            far = far.max(q + h);
            base = base.min(y);
            height += h;
            // Use the middle of the forest as depth zero to preserve precision
            // in the half-float texture on raised sites.
            mid += centre.dot(sun);
        }
        mid /= roots.len() as f32;
        let extent = (high - low).max_element();
        let n = ((extent / (height / roots.len() as f32 * 0.10)).ceil() as usize).clamp(12, 764) + 4;
        let span = extent * (n as f32 / (n - 4) as f32);
        let at = (low + high) * 0.5;
        let origin = at - span * 0.5;
        let size = (far - near) * (n as f32 / (n - 4) as f32);
        let eye = (near + far) * 0.5;
        let rows = [
            (u / size.x).extend(0.5 - eye.x / size.x).to_array(),
            (v / size.y).extend(0.5 - eye.y / size.y).to_array(),
            sun.extend(-mid).to_array(),
        ];
        let mut cells = vec![[0.0f32; 4]; n * n];
        let mut result = Self {
            map: [origin.x, origin.y, 1. / span, base],
            sun: rows,
            side: 2 * n as u32,
            texels: vec![0; 16 * n * n],
        };
        for (tile, zoom) in [(0, 1.0), (1, 4.0)] {
            let rate = n as f32 * zoom / span;
            let centre = Vec2::splat((n - 1) as f32 * 0.5);
            cells.fill([0.; 4]);
            for &[x, y, z, h] in roots {
                let p = (Vec2::new(x, z) - at) * rate + centre;
                let r = 0.66 * h * rate;
                let radius = r.max(1.5);
                let area = (r / radius) * (r / radius);
                splat(&mut cells, n, p, Vec2::splat(radius), |cell, t| {
                    let w = area * t * t;
                    cell[0] += w;
                    cell[1] += w * (y - base + h);
                    cell[2] += w * h;
                    cell[3] += w * t * t;
                });
            }
            for [w, top, h, core] in &mut cells {
                let scale = 1. / (0.65 + *w);
                *w *= scale;
                *top *= scale;
                *h *= scale;
                *core /= *core + 0.43;
            }
            result.tile(tile, &cells);

            // Project a rounded crown in light space. Accumulate optical
            // cover independently of depth. A gap in the upper branches can
            // still be filled by a second tree. Broaden a sub-texel crown
            // without increasing its integrated shaded area.
            cells.fill([0.; 4]);
            let density = n as f32 * zoom / size;
            for &[x, y, z, h] in roots {
                let top = Vec3::new(x, y + 0.69 * h, z);
                let p = (project(top) - eye) * density + centre;
                let r = density * (0.285 * h);
                let radius = r.max(Vec2::splat(1.3));
                let area = (r.x * r.y) / (radius.x * radius.y);
                let depth = top.dot(sun) - mid;
                splat(&mut cells, n, p, radius, |cell, t| {
                    let profile = t.sqrt();
                    let through = 1.0 - 0.93 * area * profile;
                    let front = depth + 0.265 * h * profile;
                    if cell[0] == 0.0 || front > cell[1] {
                        cell[1] = front;
                        cell[2] = h;
                    }
                    cell[0] = 1.0 - (1.0 - cell[0]) * through;
                });
            }
            for [w, depth, h, _] in &mut cells {
                *depth *= *w;
                *h *= *w;
            }
            result.tile(tile + 2, &cells);
        }
        Some(result)
    }

    fn tile(&mut self, tile: usize, cells: &[[f32; 4]]) {
        let n = self.side as usize / 2;
        for (j, row) in cells.chunks_exact(n).enumerate() {
            let first = 4 * ((tile / 2 * n + j) * 2 * n + tile % 2 * n);
            let out = &mut self.texels[first..first + 4 * n];
            for (pixel, sample) in out.as_chunks_mut::<4>().0.iter_mut().zip(row) {
                *pixel = sample.map(f16_bits);
            }
        }
    }
}

/// Rasterise a soft elliptical footprint. Only covered texels enter the
/// callback, including where the support straddles the local map boundary.
fn splat(cells: &mut [[f32; 4]], n: usize, p: Vec2, r: Vec2, mut deposit: impl FnMut(&mut [f32; 4], f32)) {
    let first = (p - r).ceil().max(Vec2::ZERO);
    let last = (p + r).floor().min(Vec2::splat((n - 1) as f32));
    if first.cmpgt(last).any() {
        return;
    }
    let inv = (r * r).recip();
    for j in first.y as usize..=last.y as usize {
        let dy = j as f32 - p.y;
        for i in first.x as usize..=last.x as usize {
            let dx = i as f32 - p.x;
            let t = 1.0 - (dx * dx * inv.x + dy * dy * inv.y);
            if t > 0.0 {
                deposit(&mut cells[j * n + i], t);
            }
        }
    }
}

/// The height of the water over a square of ground, for wetting what stands in and beside it.
pub(crate) struct WaterLevels {
    pub surfaces: crate::reflection::Surfaces,
    pub min: Vec2,
    pub size: Vec2,
    /// Heights in the map are relative to this, to keep half floats exact enough.
    pub base: f32,
    /// `LEVELS` by `LEVELS` heights as half floats, four to a texel; far below where there is no water near.
    pub texels: Vec<u16>,
}

pub(crate) const LEVELS: u32 = 512;
const NO_WATER: f32 = -1.0e4;

impl WaterLevels {
    pub fn new(waters: &[WaterSurface]) -> Option<Self> {
        let meshes: Vec<_> = waters
            .iter()
            .filter_map(|w| Some(w.surface.realize().ok()?.tri_mesh()))
            .filter(|m| !m.indices.is_empty())
            .collect();
        let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for p in meshes.iter().flat_map(|m| &m.positions) {
            low = low.min(*p);
            high = high.max(*p);
        }
        if meshes.is_empty() || low.x > high.x {
            return None;
        }
        // Room for the banks around the water.
        let margin = 6.0;
        let min = Vec2::new(low.x - margin, low.z - margin);
        let size = Vec2::new(high.x - low.x, high.z - low.z) + 2.0 * margin;
        let n = LEVELS as usize;
        let base = 0.5 * (low.y + high.y);
        let mut levels = vec![NO_WATER; n * n];
        let to_cell = |p: Vec3| Vec2::new((p.x - min.x) / size.x, (p.z - min.y) / size.y) * n as f32;
        for mesh in &meshes {
            for tri in &mesh.indices {
                let [a, b, c] = tri.map(|i| mesh.positions[i as usize]);
                let (pa, pb, pc) = (to_cell(a), to_cell(b), to_cell(c));
                let area = (pb - pa).perp_dot(pc - pa);
                if area.abs() < 1e-9 {
                    continue;
                }
                let lo = pa.min(pb).min(pc).floor().max(Vec2::ZERO);
                let hi = pa.max(pb).max(pc).ceil().min(Vec2::splat(n as f32 - 1.0));
                for z in lo.y as usize..=hi.y as usize {
                    for x in lo.x as usize..=hi.x as usize {
                        // A cell is wet if the triangle touches it at all: test its centre a little generously.
                        let p = Vec2::new(x as f32 + 0.5, z as f32 + 0.5);
                        let wa = (pb - p).perp_dot(pc - p) / area;
                        let wb = (pc - p).perp_dot(pa - p) / area;
                        let wc = 1.0 - wa - wb;
                        let slack = -0.75 / area.abs().sqrt().max(1.0);
                        if wa < slack || wb < slack || wc < slack {
                            continue;
                        }
                        let y = (wa * a.y + wb * b.y + wc * c.y).clamp(low.y, high.y);
                        levels[z * n + x] = levels[z * n + x].max(y - base);
                    }
                }
            }
        }
        let surfaces = crate::reflection::Surfaces::from_grid(&levels, n, min, size, base, NO_WATER);
        // Spread the level outwards a few metres, so the bank beside the water knows it.
        let reach = ((4.0 / (size.x.max(size.y) / n as f32)).ceil() as usize).clamp(2, 24);
        for _ in 0..reach {
            let before = levels.clone();
            for z in 0..n {
                for x in 0..n {
                    if before[z * n + x] > NO_WATER {
                        continue;
                    }
                    let (mut sum, mut count) = (0.0, 0);
                    for (dx, dz) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let (qx, qz) = (x as i32 + dx, z as i32 + dz);
                        if qx < 0 || qz < 0 || qx >= n as i32 || qz >= n as i32 {
                            continue;
                        }
                        let value = before[qz as usize * n + qx as usize];
                        if value > NO_WATER {
                            sum += value;
                            count += 1;
                        }
                    }
                    if count > 0 {
                        levels[z * n + x] = sum / count as f32;
                    }
                }
            }
        }
        let mut texels = vec![0u16; n * n * 4];
        for (texel, level) in texels.as_chunks_mut::<4>().0.iter_mut().zip(&levels) {
            texel[0] = f16_bits(*level);
        }
        Some(Self {
            min,
            size,
            base,
            surfaces,
            texels,
        })
    }
}

#[cfg(test)]
mod canopy_tests {
    use super::{CanopyField, Vec3, f16_bits};

    #[test]
    fn slant_light_shades_the_same_receiver_in_both_maps_and_turns_with_the_sun() {
        // A 20 m tree on a plateau. A ray from the western receiver
        // passes straight through the centre of its crown in morning light.
        let trees = [[0.0, 80.0, 0.0, 20.0], [-100., 80., -160., 20.], [100., 80., 160., 20.]];
        let west = Vec3::new(-13.8, 80.0, 0.0);
        for sign in [1.0, -1.0] {
            let field = CanopyField::bake(&trees, Vec3::new(sign, 1.0, 0.0)).unwrap();
            let n = field.side as usize / 2;
            let [u, v, _] = field.sun;
            let project = |p: Vec3, r: [f32; 4]| Vec3::new(r[0], r[1], r[2]).dot(p) + r[3];
            let sunward = Vec3::new(-west.x, west.y, west.z);
            for (tile, zoom) in [(0, 1.0), (1, 4.0)] {
                let cover = |p| {
                    let index = |row| (((project(p, row) - 0.5) * zoom + 0.5) * n as f32) as usize;
                    let x = tile * n + index(u);
                    let y = n + index(v);
                    field.texels[4 * (y * 2 * n + x)]
                };
                assert_eq!(cover(west) > f16_bits(0.8), sign > 0.0);
                assert_eq!(cover(sunward) > f16_bits(0.8), sign < 0.0);
            }
        }
    }

    #[test]
    fn crowns_leave_clearings_open_and_follow_the_ground_on_a_slope() {
        assert!(CanopyField::bake(&[], Vec3::Y).is_none());
        let trees = [[-12.0, 120.0, 6.0, 10.0], [12.0, 135.0, 6.0, 10.0]];
        let field = CanopyField::bake(&trees, Vec3::Y).unwrap();
        let [west, north, scale, base] = field.map;
        assert_eq!(base, 120.0);
        let side = field.side as usize;
        let at = |x: f32, z: f32| {
            let col = ((x - west) * scale * (side / 2) as f32) as usize;
            let row = ((z - north) * scale * (side / 2) as f32) as usize;
            &field.texels[4 * (row * side + col)..][..4]
        };
        let lower = at(-12.0, 6.0);
        let upper = at(12.0, 6.0);
        assert!(lower[0] > f16_bits(0.5) && lower[3] > f16_bits(0.5));
        assert_eq!(lower[1], lower[2]);
        assert_eq!(lower[2], upper[2]);
        assert!(upper[1] > lower[1]);
        assert_eq!(at(0.0, 6.0), &[0; 4]);
        assert_eq!(at(west, north), &[0; 4]);
    }
}
