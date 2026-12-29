//! Smoke and fire: a stable-fluids simulation on a grid, giving a volume.
//!
//! The solver follows Stam's "Stable Fluids": add sources and forces,
//! carry the velocity along itself, make it divergence-free, then carry
//! the smoke and heat along it. Heat rises (buoyancy), smoke is heavy,
//! and vorticity confinement puts back the small swirls that the grid
//! blurs away. Only the part of the grid that holds smoke is worked on,
//! so a tall empty box costs little until the plume fills it.
//!
//! The floor of the box is solid; smoke that reaches the other sides leaves.

use crate::sim::{frame_seconds, start_param};
use std::sync::Arc;
use wurld_core::{Geometry, Vec3, Volume, names, noise};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// The grids of a smoke simulation: `dims` voxels of `voxel` metres from
/// the corner `min`, x fastest, then y, then z.
#[derive(Clone, Debug, PartialEq)]
pub struct Smoke {
    pub dims: [usize; 3],
    pub min: Vec3,
    pub voxel: f32,
    /// What renders: soot per voxel, about 1 where it is thick.
    pub density: Vec<f32>,
    /// Heat, 1 at a typical source. It drives the smoke upward and cools.
    pub temperature: Vec<f32>,
    /// Velocity in metres per second along X, Y and Z.
    pub velocity: [Vec<f32>; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmokeSettings {
    /// Upward acceleration per unit of temperature, in metres per second squared.
    pub buoyancy: f32,
    /// Downward acceleration per unit of density.
    pub weight: f32,
    /// Fraction of density lost per second.
    pub dissipation: f32,
    /// Fraction of heat lost per second.
    pub cooling: f32,
    /// Strength of vorticity confinement, which keeps small swirls alive.
    pub vorticity: f32,
    /// Velocity of the surrounding air.
    pub wind: Vec3,
    /// How quickly the smoke takes up the wind, per second.
    pub wind_pull: f32,
    /// Sweeps of the pressure solver. More keeps swirls tighter.
    pub iterations: u32,
}

impl Default for SmokeSettings {
    fn default() -> Self {
        Self {
            buoyancy: 8.0,
            weight: 0.5,
            dissipation: 0.25,
            cooling: 0.3,
            vorticity: 2.0,
            wind: Vec3::ZERO,
            wind_pull: 0.5,
            iterations: 24,
        }
    }
}

/// Somewhere smoke comes from: a ball that adds soot, heat and a push.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub centre: Vec3,
    pub radius: f32,
    /// Density added per second at the middle.
    pub density: f32,
    /// Temperature held at the middle.
    pub temperature: f32,
    /// Velocity the smoke is given at the middle.
    pub velocity: Vec3,
}

/// A box of cells, `min` inclusive and `max` exclusive.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Region {
    min: [usize; 3],
    max: [usize; 3],
}

impl Smoke {
    pub fn new(dims: [usize; 3], min: Vec3, voxel: f32) -> Self {
        let len = dims[0] * dims[1] * dims[2];
        Self {
            dims,
            min,
            voxel,
            density: vec![0.0; len],
            temperature: vec![0.0; len],
            velocity: [vec![0.0; len], vec![0.0; len], vec![0.0; len]],
        }
    }

    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.dims[1] + y) * self.dims[0] + x
    }

    /// The centre of a voxel in metres.
    pub fn centre(&self, x: usize, y: usize, z: usize) -> Vec3 {
        self.min + (Vec3::new(x as f32, y as f32, z as f32) + 0.5) * self.voxel
    }

    /// A grid as a volume for rendering.
    pub fn volume(&self, data: &[f32]) -> Volume {
        let mut volume = Volume::new(self.dims.map(|d| d as u32), self.min, self.voxel);
        volume.data_mut().copy_from_slice(data);
        volume
    }

    /// Total soot, in voxels' worth.
    pub fn mass(&self) -> f32 {
        self.density.iter().sum()
    }

    /// The cells worth working on: those with smoke or heat and the
    /// sources, with room around them for the smoke to move into.
    fn active(&self, sources: &[Source], reach: usize) -> Option<Region> {
        let [nx, ny, nz] = self.dims;
        let (mut lo, mut hi) = ([usize::MAX; 3], [0usize; 3]);
        let mut any = false;
        for z in 0..nz {
            for y in 0..ny {
                let row = self.index(0, y, z);
                for x in 0..nx {
                    if self.density[row + x] > 1e-4 || self.temperature[row + x] > 1e-4 {
                        any = true;
                        for (axis, v) in [x, y, z].into_iter().enumerate() {
                            lo[axis] = lo[axis].min(v);
                            hi[axis] = hi[axis].max(v);
                        }
                    }
                }
            }
        }
        for source in sources {
            let a = ((source.centre - source.radius - self.min) / self.voxel).floor();
            let b = ((source.centre + source.radius - self.min) / self.voxel).ceil();
            for axis in 0..3 {
                let n = self.dims[axis] as f32;
                if b[axis] < 0.0 || a[axis] >= n {
                    continue;
                }
                any = true;
                lo[axis] = lo[axis].min(a[axis].clamp(0.0, n - 1.0) as usize);
                hi[axis] = hi[axis].max(b[axis].clamp(0.0, n - 1.0) as usize);
            }
        }
        any.then(|| {
            let mut region = Region {
                min: [0; 3],
                max: [0; 3],
            };
            for axis in 0..3 {
                region.min[axis] = lo[axis].min(self.dims[axis] - 1).saturating_sub(reach);
                region.max[axis] = (hi[axis] + reach + 1).min(self.dims[axis]);
            }
            region
        })
    }

    /// Trilinear read of a grid at a position measured in voxels from the
    /// first voxel's centre. Positions outside read the nearest voxel.
    fn sample(&self, data: &[f32], q: Vec3) -> f32 {
        let [nx, ny, nz] = self.dims;
        let q = q.clamp(Vec3::ZERO, Vec3::new((nx - 1) as f32, (ny - 1) as f32, (nz - 1) as f32));
        let base = q.floor();
        let f = q - base;
        let (x, y, z) = (base.x as usize, base.y as usize, base.z as usize);
        let (x1, y1, z1) = ((x + 1).min(nx - 1), (y + 1).min(ny - 1), (z + 1).min(nz - 1));
        let at = |x: usize, y: usize, z: usize| data[(z * ny + y) * nx + x];
        let along_x = |y: usize, z: usize| at(x, y, z) + (at(x1, y, z) - at(x, y, z)) * f.x;
        let along_y = |z: usize| along_x(y, z) + (along_x(y1, z) - along_x(y, z)) * f.y;
        along_y(z) + (along_y(z1) - along_y(z)) * f.z
    }
}

/// Advances smoke by `dt` seconds.
pub fn step_smoke(smoke: &Smoke, sources: &[Source], settings: &SmokeSettings, dt: f32) -> Smoke {
    let mut s = smoke.clone();
    let [nx, ny, nz] = s.dims;
    if nx < 2 || ny < 2 || nz < 2 {
        return s;
    }
    let h = s.voxel;
    // Room to move: as far as the fastest smoke goes in a step, and a margin.
    let fastest = s
        .velocity
        .iter()
        .flat_map(|v| v.iter())
        .fold(0.0f32, |m, v| m.max(v.abs()));
    let reach = ((fastest * dt / h).ceil() as usize + 3).min(nx.max(ny).max(nz));
    let Some(region) = s.active(sources, reach) else {
        return s;
    };
    let (lo, hi) = (region.min, region.max);
    let stride = [1, nx, nx * ny];
    macro_rules! cells {
        (|$x:ident, $y:ident, $z:ident, $i:ident| $body:block) => {
            for $z in lo[2]..hi[2] {
                for $y in lo[1]..hi[1] {
                    for $x in lo[0]..hi[0] {
                        let $i = ($z * ny + $y) * nx + $x;
                        $body
                    }
                }
            }
        };
    }

    // Sources.
    for source in sources {
        let radius = source.radius.max(h * 0.75);
        cells!(|x, y, z, i| {
            let d = s.centre(x, y, z).distance(source.centre) / radius;
            if d < 1.0 {
                let w = 1.0 - d * d;
                s.density[i] += source.density * w * dt;
                s.temperature[i] = s.temperature[i].max(source.temperature * w);
                for axis in 0..3 {
                    s.velocity[axis][i] += (source.velocity[axis] - s.velocity[axis][i]) * w;
                }
            }
        });
    }

    // Forces: buoyancy, weight and the pull of the wind.
    let pull = settings.wind_pull * dt;
    cells!(|x, y, z, i| {
        let _ = (x, y, z);
        s.velocity[1][i] += (settings.buoyancy * s.temperature[i] - settings.weight * s.density[i]) * dt;
        for axis in 0..3 {
            s.velocity[axis][i] = (s.velocity[axis][i] + settings.wind[axis] * pull) / (1.0 + pull);
        }
    });

    // Vorticity confinement: push along N × ω, where N points up the
    // gradient of |ω|, which spins the existing vortices up again.
    if settings.vorticity > 0.0 {
        let len = s.density.len();
        let mut curl = [vec![0.0f32; len], vec![0.0f32; len], vec![0.0f32; len]];
        let mut strength = vec![0.0f32; len];
        let inner = |axis: usize, v: usize| v > lo[axis] && v + 1 < hi[axis];
        cells!(|x, y, z, i| {
            if inner(0, x) && inner(1, y) && inner(2, z) {
                let d = |field: usize, axis: usize| {
                    (s.velocity[field][i + stride[axis]] - s.velocity[field][i - stride[axis]]) / (2.0 * h)
                };
                let w = Vec3::new(d(2, 1) - d(1, 2), d(0, 2) - d(2, 0), d(1, 0) - d(0, 1));
                (curl[0][i], curl[1][i], curl[2][i]) = (w.x, w.y, w.z);
                strength[i] = w.length();
            }
        });
        cells!(|x, y, z, i| {
            if inner(0, x) && inner(1, y) && inner(2, z) {
                let g = |axis: usize| (strength[i + stride[axis]] - strength[i - stride[axis]]) / (2.0 * h);
                let n = Vec3::new(g(0), g(1), g(2));
                let length = n.length();
                if length > 1e-6 {
                    let force =
                        (n / length).cross(Vec3::new(curl[0][i], curl[1][i], curl[2][i])) * settings.vorticity * h;
                    for axis in 0..3 {
                        s.velocity[axis][i] += force[axis] * dt;
                    }
                }
            }
        });
    }

    // Carry the velocity along itself.
    let before = s.velocity.clone();
    let back = |s: &Smoke, velocity: &[Vec<f32>; 3], x: usize, y: usize, z: usize, i: usize| {
        Vec3::new(x as f32, y as f32, z as f32)
            - Vec3::new(velocity[0][i], velocity[1][i], velocity[2][i]) * (dt / s.voxel)
    };
    cells!(|x, y, z, i| {
        let from = back(&s, &before, x, y, z, i);
        for axis in 0..3 {
            s.velocity[axis][i] = s.sample(&before[axis], from);
        }
    });

    // The floor is solid: nothing flows down through it.
    if lo[1] == 0 {
        for z in lo[2]..hi[2] {
            for x in lo[0]..hi[0] {
                let i = s.index(x, 0, z);
                s.velocity[1][i] = s.velocity[1][i].max(0.0);
            }
        }
    }

    // Projection: find the pressure whose gradient removes the divergence.
    // Outside the region and the box the pressure is 0 (open air); below
    // the floor it mirrors the cell above (a wall).
    let len = s.density.len();
    let mut divergence = vec![0.0f32; len];
    let mut pressure = vec![0.0f32; len];
    let velocity_at = |s: &Smoke, axis: usize, x: usize, y: usize, z: usize, step: isize| -> f32 {
        let mut c = [x as isize, y as isize, z as isize];
        c[axis] += step;
        if c[axis] < 0 || c[axis] >= s.dims[axis] as isize {
            // Mirror at the floor so no flow crosses it; hold the value at open sides.
            let here = s.velocity[axis][s.index(x, y, z)];
            return if axis == 1 && step < 0 { -here } else { here };
        }
        s.velocity[axis][s.index(c[0] as usize, c[1] as usize, c[2] as usize)]
    };
    cells!(|x, y, z, i| {
        let mut sum = 0.0;
        for axis in 0..3 {
            sum += velocity_at(&s, axis, x, y, z, 1) - velocity_at(&s, axis, x, y, z, -1);
        }
        divergence[i] = sum * 0.5 * h;
    });
    let omega = 1.6;
    for _ in 0..settings.iterations {
        cells!(|x, y, z, i| {
            let c = [x, y, z];
            let mut sum = 0.0;
            for axis in 0..3 {
                if c[axis] + 1 < hi[axis] {
                    sum += pressure[i + stride[axis]];
                }
                if c[axis] > lo[axis] {
                    sum += pressure[i - stride[axis]];
                } else if axis == 1 && lo[1] == 0 {
                    sum += pressure[i];
                }
            }
            let solved = (sum - divergence[i]) / 6.0;
            pressure[i] += (solved - pressure[i]) * omega;
        });
    }
    cells!(|x, y, z, i| {
        let c = [x, y, z];
        for axis in 0..3 {
            let ahead = if c[axis] + 1 < hi[axis] {
                pressure[i + stride[axis]]
            } else {
                0.0
            };
            let behind = if c[axis] > lo[axis] {
                pressure[i - stride[axis]]
            } else if axis == 1 && lo[1] == 0 {
                pressure[i]
            } else {
                0.0
            };
            s.velocity[axis][i] -= (ahead - behind) * 0.5 / h;
        }
    });

    // Carry the smoke and the heat along the velocity, and let them fade.
    let (density, temperature) = (s.density.clone(), s.temperature.clone());
    let keep = 1.0 / (1.0 + settings.dissipation * dt);
    let cool = 1.0 / (1.0 + settings.cooling * dt);
    cells!(|x, y, z, i| {
        let from = back(&s, &s.velocity, x, y, z, i);
        s.density[i] = s.sample(&density, from) * keep;
        s.temperature[i] = s.sample(&temperature, from) * cool;
        // Smoke that reaches an open side of the box has left.
        let edge = x == 0 || x + 1 == nx || z == 0 || z + 1 == nz || y + 1 == ny;
        if edge {
            s.density[i] = 0.0;
            s.temperature[i] = 0.0;
        }
    });
    s
}

/// The surface where a volume crosses `threshold`, as quads with normals,
/// by surface nets: one point in every cell the surface passes through,
/// placed at the average of where it crosses the cell's edges.
pub fn volume_surface(volume: &Volume, threshold: f32) -> Geometry {
    let dims = volume.dims().map(|d| d as i32);
    let (voxel, min) = (volume.voxel(), volume.bounds().min);
    // Cells sit between samples; one more on every side closes the surface
    // where the volume is cut off by its box.
    let cells = [dims[0] + 1, dims[1] + 1, dims[2] + 1];
    let cell_index = |x: i32, y: i32, z: i32| ((z * cells[1] + y) * cells[0] + x) as usize;
    let position = |x: i32, y: i32, z: i32| min + (Vec3::new(x as f32, y as f32, z as f32) + 0.5) * voxel;
    let mut point_of = vec![u32::MAX; (cells[0] * cells[1] * cells[2]) as usize];
    let mut out = Geometry::new();
    let mut normals = Vec::new();
    const CORNERS: [[i32; 3]; 8] = [
        [0, 0, 0],
        [1, 0, 0],
        [0, 1, 0],
        [1, 1, 0],
        [0, 0, 1],
        [1, 0, 1],
        [0, 1, 1],
        [1, 1, 1],
    ];
    const EDGES: [[usize; 2]; 12] = [
        [0, 1],
        [2, 3],
        [4, 5],
        [6, 7],
        [0, 2],
        [1, 3],
        [4, 6],
        [5, 7],
        [0, 4],
        [1, 5],
        [2, 6],
        [3, 7],
    ];
    for z in 0..cells[2] {
        for y in 0..cells[1] {
            for x in 0..cells[0] {
                // The cell's corners are the samples x - 1 to x, and so on.
                let values = CORNERS.map(|c| volume.at(x - 1 + c[0], y - 1 + c[1], z - 1 + c[2]) - threshold);
                let inside = values.iter().filter(|v| **v > 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut crossings) = (Vec3::ZERO, 0.0);
                for [a, b] in EDGES {
                    if (values[a] > 0.0) != (values[b] > 0.0) {
                        let t = values[a] / (values[a] - values[b]);
                        let (pa, pb) = (CORNERS[a], CORNERS[b]);
                        let corner = |c: [i32; 3]| position(x - 1 + c[0], y - 1 + c[1], z - 1 + c[2]);
                        sum += corner(pa).lerp(corner(pb), t);
                        crossings += 1.0;
                    }
                }
                let p = sum / crossings;
                point_of[cell_index(x, y, z)] = out.add_point(p);
                // The normal points down the gradient, out of the dense part.
                let e = voxel * 0.5;
                let g = Vec3::new(
                    volume.sample(p + Vec3::X * e) - volume.sample(p - Vec3::X * e),
                    volume.sample(p + Vec3::Y * e) - volume.sample(p - Vec3::Y * e),
                    volume.sample(p + Vec3::Z * e) - volume.sample(p - Vec3::Z * e),
                );
                normals.push((-g).normalize_or(Vec3::Y));
            }
        }
    }
    // A quad for every edge between two samples that the surface crosses,
    // joining the four cells around that edge.
    for z in -1..dims[2] {
        for y in -1..dims[1] {
            for x in -1..dims[0] {
                let here = volume.at(x, y, z) > threshold;
                for axis in 0..3 {
                    let mut next = [x, y, z];
                    next[axis] += 1;
                    let there = volume.at(next[0], next[1], next[2]) > threshold;
                    if here == there {
                        continue;
                    }
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    // The cells around the edge, in order about the axis.
                    let ring = [[0, 0], [1, 0], [1, 1], [0, 1]].map(|[du, dv]| {
                        let mut c = [x + 1, y + 1, z + 1];
                        c[u] -= 1 - du;
                        c[v] -= 1 - dv;
                        point_of[cell_index(c[0], c[1], c[2])]
                    });
                    if ring.contains(&u32::MAX) {
                        continue;
                    }
                    // Face away from the dense side.
                    if here {
                        out.add_polygon(&ring);
                    } else {
                        out.add_polygon(&[ring[3], ring[2], ring[1], ring[0]]);
                    }
                }
            }
        }
    }
    out.points_mut().set(names::N, normals).expect("one normal per point");
    out
}

/// The sources a geometry stands for: a ball at each of its points, as big
/// as the point's `pscale` or `radius`, moving with the point's `v`.
pub fn sources_from(geometry: &Geometry, radius: f32, density: f32, temperature: f32, velocity: Vec3) -> Vec<Source> {
    let points = geometry.points();
    let (radii, v) = (points.get::<f32>(names::PSCALE), points.get::<Vec3>(names::V));
    geometry
        .positions()
        .iter()
        .enumerate()
        .map(|(i, &centre)| Source {
            centre,
            radius: radii.map_or(radius, |r| r[i].max(radius)),
            density,
            temperature,
            velocity: velocity + v.map_or(Vec3::ZERO, |v| v[i]),
        })
        .collect()
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "smoke",
            "fx",
            "Simulates smoke or fire in a box and gives it as a volume. Smoke pours from the points of `source` (or from one place if nothing is wired), rises with its heat, curls, drifts with the wind and thins out. Output `temperature` instead of `density` for the flames: wire two of these with the same settings into `scene_volume`, one grey, one glowing.",
        )
        .optional_input("source", ValueType::Geometry)
        .output(ValueType::Volume)
        .param(start_param(0))
        .param(ParamDef::vec3("size", [4.0, 6.0, 4.0]).doc("Extent of the box in metres. Smoke that reaches its sides or top is gone."))
        .param(ParamDef::vec3("centre", [0.0, 3.0, 0.0]).doc("Middle of the box. Its bottom is a solid floor."))
        .param(ParamDef::float("voxel", 0.1).range(0.01, 10.0).doc("Size of one voxel in metres. Halving it costs eight times as much."))
        .param(ParamDef::vec3("source_position", [0.0, 0.3, 0.0]).doc("Where smoke comes from when nothing is wired into `source`."))
        .param(ParamDef::float("source_radius", 0.3).range(0.01, 50.0).doc("Radius of each source in metres. Points of `source` with a larger `pscale` use that."))
        .param(ParamDef::vec3("source_velocity", [0.0, 1.2, 0.0]).doc("Velocity smoke leaves a source with, in metres per second, added to the source point's own."))
        .param(ParamDef::float("density", 4.0).range(0.0, 100.0).doc("Smoke added per second at the middle of a source."))
        .param(ParamDef::float("temperature", 1.0).range(0.0, 10.0).doc("Heat at a source. Hotter smoke rises faster."))
        .param(ParamDef::float("flicker", 0.3).range(0.0, 1.0).doc("How much the sources pulse and wander, which breaks the plume into puffs."))
        .param(ParamDef::float("buoyancy", 8.0).range(0.0, 50.0).doc("Upward acceleration of hot smoke, per unit of temperature."))
        .param(ParamDef::float("weight", 0.5).range(0.0, 10.0).doc("Downward acceleration of dense smoke. More makes cool smoke hang and sink."))
        .param(ParamDef::float("cooling", 0.3).range(0.0, 20.0).doc("Fraction of heat lost per second. High values give short flames and lazy smoke."))
        .param(ParamDef::float("dissipation", 0.25).range(0.0, 10.0).doc("Fraction of smoke that fades per second."))
        .param(ParamDef::float("vorticity", 2.0).range(0.0, 20.0).doc("Puts back small swirls the grid smooths away. 0 gives soft, laminar smoke."))
        .param(ParamDef::vec3("wind", [0.0, 0.0, 0.0]).doc("Velocity of the surrounding air in metres per second."))
        .param(ParamDef::float("wind_pull", 0.5).range(0.0, 10.0).doc("How quickly the smoke takes up the wind, per second."))
        .param(ParamDef::int("iterations", 24).range(4.0, 200.0).doc("Sweeps of the pressure solver per frame. More keeps the motion tighter."))
        .param(ParamDef::choice("output", &["density", "temperature"]).doc("Which grid to give: the smoke, or its heat (for flames)."))
        .param(ParamDef::int("seed", 0).doc("Changes the flicker."))
        .feedback()
        .cook(|c| {
            let (size, voxel) = (c.vec3("size").max(Vec3::splat(1e-3)), c.f32("voxel").max(1e-3));
            let dims = [size.x, size.y, size.z].map(|s| ((s / voxel).round() as usize).max(2));
            let cells = dims[0] * dims[1] * dims[2];
            if cells > 6_000_000 {
                return Err(format!("the grid would have {} by {} by {} voxels; use a larger `voxel` or a smaller `size`", dims[0], dims[1], dims[2]).into());
            }
            let min = c.vec3("centre") - Vec3::new(dims[0] as f32, dims[1] as f32, dims[2] as f32) * voxel * 0.5;
            let empty;
            let before = match c.state::<Smoke>().filter(|s| s.dims == dims && s.min == min && s.voxel == voxel) {
                Some(smoke) => smoke,
                None => {
                    empty = Smoke::new(dims, min, voxel);
                    &empty
                }
            };
            let (radius, density, temperature) = (c.f32("source_radius"), c.f32("density"), c.f32("temperature"));
            let mut sources = match c.opt::<Arc<Geometry>>("source")? {
                Some(geometry) => sources_from(&geometry, radius, density, temperature, c.vec3("source_velocity")),
                None => vec![Source { centre: c.vec3("source_position"), radius, density, temperature, velocity: c.vec3("source_velocity") }],
            };
            // Flicker: each source pulses and leans a little, smoothly in time.
            let (flicker, seed, time) = (c.f32("flicker"), c.seed("seed"), c.time() as f32);
            if flicker > 0.0 {
                for (i, source) in sources.iter_mut().enumerate() {
                    let at = Vec3::new(time * 1.7, i as f32 * 7.3, 0.0);
                    let lean = Vec3::new(noise::perlin3(at, seed), 0.0, noise::perlin3(at + Vec3::Z * 9.1, seed));
                    source.velocity += lean * flicker * (source.velocity.length() + 0.5);
                    source.density *= 1.0 + flicker * noise::perlin3(at * 2.3 + Vec3::Z * 3.3, seed ^ 0x6a09_e667);
                }
            }
            let settings = SmokeSettings {
                buoyancy: c.f32("buoyancy"),
                weight: c.f32("weight"),
                dissipation: c.f32("dissipation"),
                cooling: c.f32("cooling"),
                vorticity: c.f32("vorticity"),
                wind: c.vec3("wind"),
                wind_pull: c.f32("wind_pull"),
                iterations: c.usize("iterations") as u32,
            };
            let after = step_smoke(before, &sources, &settings, frame_seconds(c));
            let volume = after.volume(if c.str("output") == "temperature" { &after.temperature } else { &after.density });
            c.set_state(after);
            Ok(volume.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "volume_surface",
            "fx",
            "The skin of a volume: a mesh where its values cross a threshold. Shows smoke and clouds as a solid shape for previews and for renderers without volumes, and turns any volume into geometry.",
        )
        .input("volume", ValueType::Volume)
        .param(ParamDef::float("threshold", 0.1).range(0.0, 100.0).doc("The value the surface follows. Lower shows the thin outer smoke too."))
        .param(ParamDef::color("color", [0.5, 0.5, 0.5]).doc("Colour of the surface."))
        .cook(|c| {
            let volume = c.get::<Arc<Volume>>("volume")?;
            let mut out = volume_surface(&volume, c.f32("threshold"));
            let n = out.num_points();
            out.points_mut().set(names::CD, vec![c.vec3("color"); n])?;
            Ok(out.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chimney() -> (Smoke, Vec<Source>) {
        let smoke = Smoke::new([20, 32, 20], Vec3::new(-1.0, 0.0, -1.0), 0.1);
        let source = Source {
            centre: Vec3::new(0.0, 0.3, 0.0),
            radius: 0.25,
            density: 4.0,
            temperature: 1.0,
            velocity: Vec3::new(0.0, 0.5, 0.0),
        };
        (smoke, vec![source])
    }

    fn run(frames: usize, settings: &SmokeSettings) -> Smoke {
        let (mut smoke, sources) = chimney();
        for _ in 0..frames {
            smoke = step_smoke(&smoke, &sources, settings, 1.0 / 24.0);
        }
        smoke
    }

    /// Height of the centre of mass above the floor, in metres.
    fn height(smoke: &Smoke) -> f32 {
        let mut sum = 0.0;
        for z in 0..smoke.dims[2] {
            for y in 0..smoke.dims[1] {
                for x in 0..smoke.dims[0] {
                    sum += smoke.density[smoke.index(x, y, z)] * smoke.centre(x, y, z).y;
                }
            }
        }
        sum / smoke.mass()
    }

    #[test]
    fn hot_smoke_rises_into_a_plume() {
        let settings = SmokeSettings::default();
        let (early, late) = (run(6, &settings), run(72, &settings));
        assert!(early.mass() > 0.0 && late.mass() > early.mass());
        assert!(
            height(&late) > height(&early) + 0.4,
            "{} then {}",
            height(&early),
            height(&late)
        );
        // It has climbed well above the source, and stays about the axis.
        let top = (0..late.dims[1])
            .rev()
            .find(|&y| (0..20).any(|x| (0..20).any(|z| late.density[late.index(x, y, z)] > 0.02)))
            .unwrap();
        assert!(top as f32 * 0.1 > 1.5, "the plume tops out at {} m", top as f32 * 0.1);
        let all = |f: &dyn Fn(f32) -> bool| {
            late.density
                .iter()
                .chain(&late.temperature)
                .chain(late.velocity.iter().flatten())
                .all(|v| f(*v))
        };
        assert!(all(&|v| v.is_finite()) && late.density.iter().all(|d| *d >= 0.0 && *d < 20.0));
        assert!(late.velocity.iter().flatten().all(|v| v.abs() < 30.0));
    }

    #[test]
    fn the_same_steps_give_the_same_smoke() {
        let settings = SmokeSettings::default();
        assert_eq!(run(12, &settings), run(12, &settings));
    }

    #[test]
    fn smoke_without_a_source_fades_and_an_empty_box_stays_empty() {
        let (empty, _) = chimney();
        assert_eq!(step_smoke(&empty, &[], &SmokeSettings::default(), 0.04), empty);
        let settings = SmokeSettings {
            dissipation: 2.0,
            ..Default::default()
        };
        let mut smoke = run(12, &settings);
        let before = smoke.mass();
        for _ in 0..48 {
            smoke = step_smoke(&smoke, &[], &settings, 1.0 / 24.0);
        }
        assert!(smoke.mass() < before * 0.1, "{} of {before} left", smoke.mass());
    }

    #[test]
    fn wind_carries_the_plume_downwind() {
        let still = run(40, &SmokeSettings::default());
        let windy = run(
            40,
            &SmokeSettings {
                wind: Vec3::new(1.5, 0.0, 0.0),
                wind_pull: 2.0,
                ..Default::default()
            },
        );
        let lean = |s: &Smoke| {
            let mut sum = 0.0;
            for z in 0..20 {
                for y in 0..32 {
                    for x in 0..20 {
                        sum += s.density[s.index(x, y, z)] * s.centre(x, y, z).x;
                    }
                }
            }
            sum / s.mass()
        };
        assert!(lean(&still).abs() < 0.08, "still air leans {}", lean(&still));
        assert!(lean(&windy) > 0.15, "wind leans it {}", lean(&windy));
    }

    #[test]
    fn projection_removes_divergence() {
        // A burst outward from the middle: after a step with no forces the flow should be nearly solenoidal.
        let (mut smoke, _) = chimney();
        for z in 0..20 {
            for y in 0..32 {
                for x in 0..20 {
                    let i = smoke.index(x, y, z);
                    let p = smoke.centre(x, y, z) - Vec3::new(0.0, 1.6, 0.0);
                    if p.length() < 0.6 {
                        // Smooth, so the measure is of the flow and not of a sharp edge.
                        let w = (1.0 - p.length_squared() / 0.36) * (1.0 - p.length_squared() / 0.36) * 4.0;
                        smoke.density[i] = 1.0;
                        (smoke.velocity[0][i], smoke.velocity[1][i], smoke.velocity[2][i]) =
                            (p.x * w, p.y * w, p.z * w);
                    }
                }
            }
        }
        let divergence = |s: &Smoke| {
            let mut total = 0.0;
            for z in 1..19 {
                for y in 1..31 {
                    for x in 1..19 {
                        let i = s.index(x, y, z);
                        let d = (s.velocity[0][i + 1] - s.velocity[0][i - 1])
                            + (s.velocity[1][i + 20] - s.velocity[1][i - 20])
                            + (s.velocity[2][i + 400] - s.velocity[2][i - 400]);
                        total += d.abs();
                    }
                }
            }
            total
        };
        let quiet = SmokeSettings {
            buoyancy: 0.0,
            weight: 0.0,
            vorticity: 0.0,
            wind_pull: 0.0,
            iterations: 80,
            ..Default::default()
        };
        let after = step_smoke(&smoke, &[], &quiet, 1.0 / 24.0);
        assert!(
            divergence(&after) < divergence(&smoke) * 0.25,
            "{} from {}",
            divergence(&after),
            divergence(&smoke)
        );
    }

    #[test]
    fn a_ball_of_volume_has_a_closed_skin_facing_out() {
        let centre = Vec3::new(1.0, 1.0, 1.0);
        let ball = Volume::from_fn([20, 20, 20], Vec3::ZERO, 0.1, |p| {
            (1.0 - p.distance(centre) / 0.7).max(0.0)
        });
        let skin = volume_surface(&ball, 0.3);
        skin.validate().unwrap();
        assert!(skin.num_prims() > 200);
        // Every point is near the sphere of radius 0.49 where the value is 0.3.
        for p in skin.positions() {
            assert!((p.distance(centre) - 0.49).abs() < 0.04, "{}", p.distance(centre));
        }
        // Faces and normals point outwards.
        let normals = skin.points().get::<Vec3>(names::N).unwrap();
        for prim in 0..skin.num_prims() {
            let middle = skin
                .prim_points(prim)
                .iter()
                .map(|&i| skin.positions()[i as usize])
                .sum::<Vec3>()
                / 4.0;
            assert!(skin.prim_area_normal(prim).dot(middle - centre) > 0.0);
        }
        assert!(
            skin.positions()
                .iter()
                .zip(normals)
                .all(|(p, n)| n.dot((*p - centre).normalize()) > 0.9)
        );
        // Closed: every edge is shared by exactly two faces, in opposite directions.
        let mut edges = std::collections::BTreeMap::new();
        for prim in 0..skin.num_prims() {
            let points = skin.prim_points(prim);
            for k in 0..4 {
                *edges.entry((points[k], points[(k + 1) % 4])).or_insert(0) += 1;
            }
        }
        assert!(
            edges
                .iter()
                .all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1))
        );
        // A volume cut off by its box is closed there too.
        let slab = Volume::from_fn([6, 6, 6], Vec3::ZERO, 1.0, |_| 1.0);
        let skin = volume_surface(&slab, 0.5);
        assert_eq!(skin.num_prims(), 6 * 6 * 6);
    }
}
