//! Static diffuse lighting inside tagged rooms. Rasterise barriers on
//! *links* between probes, so even a single sheet can close off the sky.
//! The grid is fixed in world space and independent of the moving sun.

use crate::{
    field::Crown,
    flat::Flat,
    window::{Outlook, Sheets, Windows},
};
use wurld_core::{Aabb, PrimKind, Scene, Vec3, Vec4, names};

pub(crate) struct Bounce {
    /// Minimum corner. UVW = (world - origin) / (step * vec3(dims)).
    /// Offset the sample roughly 0.7 steps along the geometric normal.
    pub origin: Vec3,
    pub step: f32,
    pub dims: [u32; 3],
    /// X runs fastest. RGBA8Unorm. Square RGB for incident lamp light
    /// divided by pi (linear, 0..1). A is diffuse sky access including
    /// one return from below. Outside the box use (0, 0, 0, 1).
    pub texels: Vec<u8>,
    pub panes: Windows,
    pub outlook: Option<Outlook>,
}

const PAD: usize = 4;
const MAX_CELLS: usize = 320_000;

struct Grid {
    size: [usize; 3],
    stride: [usize; 3],
    /// Bits 0..2 close links in +X,+Y,+Z. Bits 3..5 close the reverse.
    walls: Vec<u8>,
    source: Vec<Vec4>,
}

fn opaque(m: &wurld_core::Material) -> bool {
    !m.shell && m.alpha >= 0.5 && (m.transmission <= 0.0 || m.metallic >= 1.0)
}

/// Walk only tagged meshes. Resolve a material once per palette entry,
/// even for a shelf made from thousands of individual triangles.
fn triangles(flat: &Flat, scene: &Scene, mut visit: impl FnMut([Vec3; 3], Vec3), mut glass: Option<&mut Sheets>) {
    let tags: Vec<_> = flat.meshes.iter().map(|g| g.prims().get::<f32>("light_room")).collect();
    if tags.iter().all(Option::is_none) {
        return;
    }
    for at in &flat.instances {
        let i = at.mesh as usize;
        let Some(&Some(tag)) = tags.get(i) else { continue };
        let geo = &flat.meshes[i];
        let points = geo.positions();
        let cd = geo.points().get::<Vec3>(names::CD);
        let materials = geo.prims().strings(names::MATERIAL).map(|labels| {
            let (names, ids) = labels.table();
            let slots: Vec<_> = names
                .iter()
                .map(|name| {
                    let Some(m) = scene.materials.get(name.as_ref()) else {
                        return (false, Some(Vec3::ZERO));
                    };
                    (m.shell, opaque(m).then_some(m.emission * at.tint))
                })
                .collect();
            (ids, slots)
        });
        for (p, &room) in tag.iter().enumerate() {
            if room < 0.5 || geo.prim_kind(p) != PrimKind::Polygon {
                continue;
            }
            let (sheet, light) = materials
                .as_ref()
                .map_or((false, Some(Vec3::ZERO)), |(ids, slots)| slots[ids[p] as usize]);
            if light.is_none() && !(sheet && glass.is_some()) {
                continue;
            }
            let polygon = geo.prim_points(p);
            for edge in polygon[1..].windows(2) {
                let idx = [polygon[0], edge[0], edge[1]].map(|j| j as usize);
                let tri = idx.map(|j| at.transform.transform_point3(points[j]));
                let Some(light) = light else {
                    if let Some(panes) = glass.as_deref_mut() {
                        panes.add(tri);
                    }
                    continue;
                };
                let tint = match cd {
                    Some(c) if light != Vec3::ZERO => (c[idx[0]] + c[idx[1]] + c[idx[2]]) / 3.0,
                    _ => Vec3::ONE,
                };
                visit(tri, light * tint);
            }
        }
    }
}

impl Bounce {
    /// Scene updates keep the previous GPU meshes alive until this check.
    /// Their Arc identity covers points, connectivity, paint and lamp tags.
    /// Only a change to the building, its barriers, or the view from its
    /// windows requires another light solve. Sun direction is dynamic.
    pub fn key(flat: &Flat, scene: &Scene, crowns: &[Crown]) -> Option<u64> {
        if !flat.meshes.iter().any(|g| g.prims().get::<f32>("light_room").is_some()) {
            return None;
        }
        let mut key = wurld_core::StableHasher::new();
        key.bytes(bytemuck::cast_slice(crowns));
        let relevant: Vec<_> = flat
            .meshes
            .iter()
            .map(|g| {
                let room = g.prims().get::<f32>("light_room").is_some();
                if room && let Some(labels) = g.prims().strings(names::MATERIAL) {
                    for name in labels.table().0 {
                        if let Some(m) = scene.materials.get(name.as_ref()) {
                            key.u64(1)
                                .u64(u64::from(m.shell))
                                .u64(u64::from(opaque(m)))
                                .bytes(bytemuck::bytes_of(&m.emission.to_array()));
                        } else {
                            key.u64(0);
                        }
                    }
                }
                room || Outlook::ground(g)
            })
            .collect();
        for at in &flat.instances {
            let i = at.mesh as usize;
            if relevant.get(i) == Some(&true) {
                key.u64(std::sync::Arc::as_ptr(&flat.meshes[i]) as usize as u64)
                    .bytes(bytemuck::bytes_of(&at.transform.to_cols_array()))
                    .bytes(bytemuck::bytes_of(&at.tint.to_array()));
            }
        }
        Some(key.finish())
    }

    pub fn bake(flat: &Flat, scene: &Scene, crowns: &[Crown]) -> Option<Self> {
        let mut bounds = Aabb::EMPTY;
        let mut sheets = Sheets::default();
        triangles(
            flat,
            scene,
            |points, _| {
                for p in points {
                    bounds.add(p);
                }
            },
            Some(&mut sheets),
        );
        if bounds.is_empty() || !bounds.size().is_finite() {
            return None;
        }
        // The grid also fits the WebGL2 minimum 3D texture limit. Leave
        // a guard ring outside the building to fade back to open sky.
        let extent = bounds.size();
        let mut step = 0.33_f32.max(extent.max_element() / 119.0);
        let size = loop {
            let size = extent.to_array().map(|d| (d / step).ceil() as usize + 2 * PAD);
            if size.iter().product::<usize>() <= MAX_CELLS {
                break size;
            }
            step *= 1.125;
        };
        let origin = bounds.min - Vec3::splat(PAD as f32 * step);
        let mut grid = Grid::new(size);
        triangles(
            flat,
            scene,
            |points, light| {
                let tri = points.map(|p| (p - bounds.min) / step + Vec3::splat(PAD as f32 - 0.5));
                grid.triangle(tri, light);
            },
            None,
        );
        let panes = sheets.finish();
        Some(Self {
            origin,
            step,
            dims: size.map(|n| n as u32),
            texels: grid.solve(),
            panes,
            outlook: Outlook::bake(&panes, flat, crowns),
        })
    }
}

impl Grid {
    fn new(size: [usize; 3]) -> Self {
        let [nx, ny, nz] = size;
        Self {
            size,
            stride: [1, nx, nx * ny],
            walls: vec![0; nx * ny * nz],
            source: vec![Vec4::ZERO; nx * ny * nz],
        }
    }

    /// Voxel-space coordinates put probe centres on the integers.
    /// Each projection covers just the links crossing this triangle.
    /// Include shared edges and let adjacent faces set the same bit.
    fn triangle(&mut self, [a, b, c]: [Vec3; 3], light: Vec3) {
        let (ab, ac) = (b - a, c - a);
        let n = ab.cross(ac);
        let lo = a.min(b).min(c).ceil();
        let hi = a.max(b).max(c).floor();
        for d in 0..3 {
            let (u, v) = ((d + 1) % 3, (d + 2) % 3);
            if n[d].abs() < 1e-8 || lo[u] > hi[u] || lo[v] > hi[v] {
                continue;
            }
            let inv = 1.0 / n[d];
            for y in lo[v] as usize..=hi[v] as usize {
                let dv = y as f32 - a[v];
                for x in lo[u] as usize..=hi[u] as usize {
                    let du = x as f32 - a[u];
                    let s = (du * ac[v] - dv * ac[u]) * inv;
                    let t = (dv * ab[u] - du * ab[v]) * inv;
                    if s < -1e-5 || t < -1e-5 || s + t > 1.00001 {
                        continue;
                    }
                    let k = (a[d] + s * ab[d] + t * ac[d]) as usize;
                    let j = x * self.stride[u] + y * self.stride[v] + k * self.stride[d];
                    self.walls[j] |= 1 << d;
                    self.walls[j + self.stride[d]] |= 8 << d;
                }
            }
        }
        if light.max_element() > 0.0 {
            // A two-sided fixture is usually a thin closed box. Share
            // its integrated emission across both sides. Keep small
            // fixtures even when no probe link happens to hit one.
            let flux = light * (0.25 * n.length());
            self.lamp(a, b, c, flux);
        }
    }

    /// Split long strips along their longest edge. The same power lands
    /// under the fitting regardless of how a modeller triangulated it.
    fn lamp(&mut self, a: Vec3, b: Vec3, c: Vec3, flux: Vec3) {
        let ab = a.distance_squared(b);
        let bc = b.distance_squared(c);
        let ca = c.distance_squared(a);
        if ab.max(bc).max(ca) > 0.49 {
            let (p, q, r) = if ab >= bc && ab >= ca {
                (a, b, c)
            } else if bc >= ca {
                (b, c, a)
            } else {
                (c, a, b)
            };
            let m = (p + q) * 0.5;
            self.lamp(p, m, r, flux * 0.5);
            self.lamp(m, q, r, flux * 0.5);
            return;
        }
        let p = (a + b + c) / 3.0;
        let j = p.x as usize + p.y as usize * self.stride[1] + p.z as usize * self.stride[2];
        let dx = p.x.fract();
        let dz = p.z.fract();
        for (off, w) in [(0, 1.0 - dz), (self.stride[2], dz)] {
            self.source[j + off] += (flux * (w * (1.0 - dx))).extend(0.0);
            self.source[j + off + 1] += (flux * (w * dx)).extend(0.0);
        }
    }

    /// Trace one broad cone in a single upwind sweep. Interpolation of
    /// three incident neighbours widens the footprint with distance.
    /// Blocked links carry no flux, including along sloping thin sheets.
    /// Splitting the source by the vertical step prevents shallow rays
    /// from integrating a whole strip of lamps at full power repeatedly.
    fn sweep(&self, work: &mut [Vec4], sum: &mut [Vec4], positive: [bool; 3], cone: [f32; 4]) {
        let [nx, ny, nz] = self.size;
        let [dx, dy, dz] = std::array::from_fn(|a| {
            if positive[a] {
                self.stride[a]
            } else {
                self.stride[a].wrapping_neg()
            }
        });
        let [mx, my, mz] = std::array::from_fn(|a| if positive[a] { 1u8 << a } else { 8u8 << a });
        let [wx, wy, wz, weight] = cone;
        for row in 1..nz - 1 {
            let z = if positive[2] { nz - 1 - row } else { row };
            for line in 1..ny - 1 {
                let y = if positive[1] { ny - 1 - line } else { line };
                let first = z * self.stride[2] + y * nx;
                for column in 1..nx - 1 {
                    let x = if positive[0] { nx - 1 - column } else { column };
                    let i = first + x;
                    let wall = self.walls[i];
                    let mut light = self.source[i] * wy;
                    if wall & my == 0 {
                        light += work[i.wrapping_add(dy)] * wy;
                    }
                    if wall & mx == 0 {
                        light += work[i.wrapping_add(dx)] * wx;
                    }
                    if wall & mz == 0 {
                        light += work[i.wrapping_add(dz)] * wz;
                    }
                    work[i] = light;
                    sum[i] += light * weight;
                }
            }
        }
    }

    fn solve(mut self) -> Vec<u8> {
        let count = self.walls.len();
        let mut work = vec![Vec4::W; count];
        let mut sum = vec![Vec4::ZERO; count];
        let quadrants = [[false, false], [true, false], [false, true], [true, true]];
        // One high and two low cones per quadrant, weights summing
        // to one for a probe seeing the full sky.
        for [x, z] in quadrants {
            for cone in [
                [0.16, 0.68, 0.16, 0.10],
                [0.56, 0.29, 0.15, 0.075],
                [0.15, 0.29, 0.56, 0.075],
            ] {
                self.sweep(&mut work, &mut sum, [x, true, z], cone);
            }
        }
        // Return a fraction of the incoming field from floors, counters
        // and shelves to the ceiling. Boundary probes emit no light from
        // below. The sky channel tracks daylight independently of lamps.
        work.fill(Vec4::ZERO);
        for ((incident, source), wall) in sum.iter().zip(&mut self.source).zip(&self.walls) {
            *source = if wall & 16 != 0 { *incident * 0.25 } else { Vec4::ZERO };
        }
        for [x, z] in quadrants {
            self.sweep(&mut work, &mut sum, [x, false, z], [0.25, 0.5, 0.25, 0.25]);
        }
        drop(work);
        drop(self.source);
        let [nx, ny, nz] = self.size;
        let mut texels = Vec::with_capacity(count * 4);
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let edge = x.min(nx - 1 - x).min(y.min(ny - 1 - y)).min(z.min(nz - 1 - z));
                    let fade = (edge as f32 / (PAD - 1) as f32).min(1.0);
                    let tap = sum[x + nx * (y + ny * z)].clamp(Vec4::ZERO, Vec4::ONE);
                    let [r, g, b, a] = Vec4::W.lerp(tap, fade).to_array();
                    texels.extend([r.sqrt(), g.sqrt(), b.sqrt(), a].map(|v| (255.0 * v + 0.5) as u8));
                }
            }
        }
        texels
    }
}

/// Stand in for a room field when a scene has no indoor probes.
/// A single white-alpha texel keeps the layout common to all viewers.
pub(crate) fn upload(device: &wgpu::Device, queue: &wgpu::Queue, room: Option<&Bounce>) -> wgpu::TextureView {
    use wgpu::util::{DeviceExt, TextureDataOrder};
    let [width, height, depth_or_array_layers] = room.map_or([1; 3], |r| r.dims);
    let bytes = room.map_or([0, 0, 0, 255].as_slice(), |r| r.texels.as_slice());
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("room light"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::MipMajor,
            bytes,
        )
        .create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use wurld_core::{Geometry, Mat4, Material};

    #[test]
    fn roof_occludes_from_above_only_when_tagged_and_opaque() {
        let centre = Vec3::new(41.0, 26.0, -50.0);
        let bake = |tag, shell| {
            let mut roof = Geometry::from_points(vec![
                Vec3::new(-4.0, 0.0, -4.0),
                Vec3::new(4.0, 0.0, -4.0),
                Vec3::new(4.0, 0.0, 4.0),
                Vec3::new(-4.0, 0.0, 4.0),
            ]);
            roof.add_polygon(&[0, 1, 2, 3]);
            if tag {
                roof.prims_mut().set("light_room", vec![1.0_f32]).unwrap();
            }
            roof.prims_mut().set_constant_str(names::MATERIAL, "roof");
            let mut world = Geometry::new();
            let mesh = world.instances.add_prototype(Arc::new(roof));
            world.instances.push(mesh, Mat4::from_translation(centre));
            let mut scene = Scene::new(Arc::new(world)).unwrap();
            scene.materials.insert(
                "roof".into(),
                Arc::new(Material {
                    shell,
                    ..Default::default()
                }),
            );
            let flat = crate::flat::flatten(&scene.root, 100);
            Bounce::bake(&flat, &scene, &[])
        };
        assert!(bake(false, false).is_none());
        assert!(bake(true, true).is_none());
        let room = bake(true, false).unwrap();
        let [x, y, z] = ((centre - room.origin) / room.step)
            .round()
            .to_array()
            .map(|f| f as usize);
        let [nx, ny, nz] = room.dims.map(|n| n as usize);
        assert_eq!(room.texels.len(), 4 * nx * ny * nz);
        let sky = |h| room.texels[4 * (x + nx * (h + ny * z)) + 3];
        assert!(sky(y - 1) < 12);
        assert_eq!(sky(y), 255);
        assert_eq!(room.texels, bake(true, false).unwrap().texels);
    }

    #[test]
    fn room_solve_tracks_lamps_and_placements_but_ignores_daylight() {
        let mut lamp = Geometry::from_points(vec![Vec3::ZERO, Vec3::X, Vec3::Y]);
        lamp.add_polygon(&[0, 1, 2]);
        lamp.prims_mut().set("light_room", vec![1.0_f32]).unwrap();
        lamp.prims_mut().set_constant_str(names::MATERIAL, "fixture");
        let mut scene = Scene::new(Arc::new(lamp)).unwrap();
        let mut flat = crate::flat::flatten(&scene.root, 100);
        let key = Bounce::key(&flat, &scene, &[]);
        assert!(key.is_some());
        scene.environment.sky_intensity = 0.1;
        assert_eq!(key, Bounce::key(&flat, &scene, &[]));
        scene.materials.insert(
            "fixture".into(),
            Arc::new(Material {
                emission: Vec3::X,
                ..Default::default()
            }),
        );
        let lit = Bounce::key(&flat, &scene, &[]);
        assert_ne!(key, lit);
        flat.instances[0].transform = Mat4::from_translation(Vec3::Z);
        assert_ne!(lit, Bounce::key(&flat, &scene, &[]));
    }

    #[test]
    fn small_warm_fixture_reaches_the_floor_but_stops_at_a_partition() {
        let mut room = Grid::new([24, 20, 20]);
        // Neither the floor nor the partition has thickness.
        for [a, b, c, d] in [
            [
                [11.5, 0.5, 0.5],
                [11.5, 18.5, 0.5],
                [11.5, 18.5, 18.5],
                [11.5, 0.5, 18.5],
            ],
            [[0.5, 3.5, 0.5], [22.5, 3.5, 0.5], [22.5, 3.5, 18.5], [0.5, 3.5, 18.5]],
        ] {
            for triangle in [[a, b, c], [c, d, a]] {
                room.triangle(triangle.map(Vec3::from_array), Vec3::ZERO);
            }
        }
        let lamp = [[7.7, 14.3, 9.75], [8.3, 14.3, 9.75], [8.0, 14.3, 10.25]];
        room.triangle(lamp.map(Vec3::from_array), Vec3::new(3.0, 1.8, 0.6));
        let texels = room.solve();
        let at = |x: usize, y: usize| {
            let k = 4 * (x + 24 * (y + 20 * 10));
            [texels[k], texels[k + 1], texels[k + 2]]
        };
        let [r, g, b] = at(8, 12);
        assert!(r > g && g > b && b > 0);
        assert!(at(8, 4)[0] > 0 && at(8, 4)[0] < r);
        assert_eq!(at(8, 3), [0; 3]);
        assert_eq!(at(12, 12), [0; 3]);
    }
}
