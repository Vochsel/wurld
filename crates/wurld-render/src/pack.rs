//! The scene as flat 32-bit words, for a path tracer that runs somewhere
//! without pointers: `wurld-gpu` uploads [`Packed::words`] as storage buffers
//! and its WGSL follows the same structures as the code in this crate.
//!
//! Nothing here decides a picture. The trees, tables and constants are the
//! ones [`crate::render_frame`] builds ([`crate::prepare`]), copied out.
//!
//! Words come in fours ("quads"), because a GPU reads a `vec4` at a time.
//! [`Packed::globals`] names where each section starts; `SLOT_NAMES` lists
//! the slots in order, so a shader's constants can be generated from it.

use crate::accel::{Accel, Child, NO_ID, Object};
use crate::bvh::Bvh;
use crate::integrator::{LightShape, World};
use crate::media::{PUFF_SIZE, SHADOW_SIZE};
use crate::{RenderSettings, SceneStats, sky};
use glam::Affine3A;
use std::sync::Arc;
use wurld_core::math::tan;
use wurld_core::{Camera, Material, Scene, Vec3};

/// Marks something an object does not have.
pub const NONE: u32 = u32::MAX;
/// What the items of a tree's leaves are, in the top three bits of a node's count.
pub const KIND_TRIANGLE: u32 = 0;
pub const KIND_SEGMENT: u32 = 1;
pub const KIND_SPHERE: u32 = 2;
pub const KIND_CHILD: u32 = 3;
pub const KIND_SOLID: u32 = 4;
pub const KIND_SHIFT: u32 = 29;

macro_rules! slots {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        /// Index of each global, in quads.
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(usize)]
        pub enum Slot { $($(#[$doc])* $name),*, COUNT }
        /// The names of the globals, in order.
        pub const SLOT_NAMES: &[&str] = &[$(stringify!($name)),*];
    };
}

slots! {
    // Filled by the renderer that runs the frame.
    /// width, height, sample index, seed
    FRAME,
    /// first x, first y, samples in this pass, 0
    TILE,
    // The camera when the shutter opens and when it closes.
    /// position, fov (degrees)
    CAM_POS,
    /// target, fstop
    CAM_TARGET,
    /// up, focus distance
    CAM_UP,
    /// position, fov
    CAM2_POS,
    /// target, 1 if there is a second camera (with the shutter shut, for the motion image alone)
    CAM2_TARGET,
    /// up, 0
    CAM2_UP,
    /// shutter, motion time, 0, first index of the sample sequence
    TIMES,
    /// max bounces, max volume bounces, clamp (f32), pixel (f32)
    LIMITS,
    /// root object, waters, lights, volumes
    COUNTS,
    /// index of the water the camera is under or NONE, materials, 0, 0
    CAMERA,
    /// nodes (quad), order (word), triangles (quad), vertices (quad)
    BASE0,
    /// velocities (quad), integer words and columns (word), segments (quad), spheres (quad)
    BASE1,
    /// children (quad), motions (quad), objects (quad), materials (quad)
    BASE2,
    /// lights (quad), waters (quad), volumes (quad), volume data (word)
    BASE3,
    /// sky table (quad), lit sky table (quad), cdf (word), weights (word)
    SKY_BASE,
    /// sun direction, cosine of the disc's radius
    SUN_DIR,
    /// sun radiance, solid angle
    SUN_RAD,
    /// haze, total of the sky distribution
    HAZE,
    /// mean, 0
    SKY_MEAN,
    /// overhead, 0
    SKY_OVERHEAD,
    /// density, base, k, 1 if there is fog
    FOG,
    /// albedo, 0
    FOG_ALBEDO,
    /// base, top, sigma, 1 if there are clouds
    CLOUD,
    /// min x, min z, cell, n (u32)
    CLOUD_GRID,
    /// offset, ny (u32)
    CLOUD_OFFSET,
    /// sun, 1 if the layer has a shadow map
    CLOUD_SUN,
    /// grid (word), light (word), shadow (word), puffs (word)
    CLOUD_BASE,
}

/// Quads per record of each section.
pub const NODE_QUADS: u32 = 2;
pub const VERTEX_QUADS: u32 = 1;
pub const SEGMENT_QUADS: u32 = 3;
pub const SPHERE_QUADS: u32 = 3;
pub const CHILD_QUADS: u32 = 8;
pub const MOTION_QUADS: u32 = 2;
pub const OBJECT_QUADS: u32 = 5;
pub const LIGHT_QUADS: u32 = 5;
pub const WATER_QUADS: u32 = 3;
pub const VOLUME_QUADS: u32 = 7;

/// A scene ready for a renderer that reads words.
pub struct Packed {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub seed: u32,
    /// Everything but the materials, in quads. A renderer may append sections of its own.
    pub words: Vec<u32>,
    /// One quad per [`Slot`], as bits.
    pub globals: Vec<[u32; 4]>,
    /// The scene's materials in the order triangles name them: the default, then by name.
    pub materials: Vec<Arc<Material>>,
    /// Coverage of each material for camera and bounce rays, and for shadow rays.
    pub alphas: Vec<f32>,
    pub shadow_alphas: Vec<f32>,
    pub stats: SceneStats,
}

fn f(v: f32) -> u32 {
    v.to_bits()
}

fn v3(v: Vec3, w: u32) -> [u32; 4] {
    [f(v.x), f(v.y), f(v.z), w]
}

/// A unit vector in 32 bits (Meyer et al. 2010): exact to about a thousandth of a degree.
/// A vertex is then one quad, which halves the largest section of a big scene.
fn octahedral(n: Vec3) -> u32 {
    let n = n.normalize_or(Vec3::Y);
    let sum = n.x.abs() + n.y.abs() + n.z.abs();
    let (mut x, mut y) = (n.x / sum, n.y / sum);
    if n.z < 0.0 {
        (x, y) = ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y));
    }
    let pack = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0 + 32767.5).floor() as u32;
    pack(x) | pack(y) << 16
}

fn rows(a: &Affine3A) -> [[u32; 4]; 3] {
    let m = a.matrix3;
    let t = a.translation;
    [0, 1, 2].map(|i| [f(m.x_axis[i]), f(m.y_axis[i]), f(m.z_axis[i]), f(t[i])])
}

#[derive(Default)]
struct Sections {
    nodes: Vec<u32>,
    order: Vec<u32>,
    tris: Vec<u32>,
    verts: Vec<u32>,
    extra: Vec<u32>,
    iwords: Vec<u32>,
    segments: Vec<u32>,
    spheres: Vec<u32>,
    children: Vec<u32>,
    motions: Vec<u32>,
    objects: Vec<u32>,
}

impl Sections {
    /// Adds a tree and returns its root's node index.
    fn bvh(&mut self, bvh: &Bvh, kind: u32) -> u32 {
        if bvh.nodes.is_empty() {
            return NONE;
        }
        let first_node = self.nodes.len() as u32 / (4 * NODE_QUADS);
        let first_item = self.order.len() as u32;
        for node in &bvh.nodes {
            let (first, count) = if node.count == 0 {
                (node.first + first_node, 0)
            } else {
                (node.first + first_item, node.count | (kind << KIND_SHIFT))
            };
            self.nodes.extend_from_slice(&v3(node.min, first));
            self.nodes.extend_from_slice(&v3(node.max, count));
        }
        self.order.extend_from_slice(&bvh.order);
        first_node
    }

    /// A column of three floats per vertex, among the integer words.
    fn column(&mut self, values: Option<&Vec<Vec3>>) -> u32 {
        match values {
            None => NONE,
            Some(values) => {
                let base = self.iwords.len() as u32;
                self.iwords.extend(values.iter().flat_map(|v| [f(v.x), f(v.y), f(v.z)]));
                base
            }
        }
    }

    fn object(&mut self, object: &Object) {
        let mut o = [[NONE; 4]; OBJECT_QUADS as usize];
        o[2][1] = 0;
        o[2][2] = object.sphere_material;
        if let Some(mesh) = &object.mesh {
            let vertex_base = self.verts.len() as u32 / (4 * VERTEX_QUADS);
            o[0][0] = self.bvh(&mesh.bvh, KIND_TRIANGLE);
            o[1][0] = self.tris.len() as u32 / 4;
            o[1][1] = vertex_base;
            for (t, &m) in mesh.indices.iter().zip(&mesh.materials) {
                self.tris
                    .extend_from_slice(&[t[0] + vertex_base, t[1] + vertex_base, t[2] + vertex_base, m]);
            }
            for (&p, &n) in mesh.positions.iter().zip(&mesh.normals) {
                self.verts.extend_from_slice(&v3(p, octahedral(n)));
            }
            o[2][1] |= mesh.cutout as u32;
            o[2][3] = self.bvh(&mesh.solid_bvh, KIND_SOLID);
            o[3][0] = self.column(mesh.colors.as_ref());
            if let Some(velocities) = &mesh.velocities {
                // Read for every triangle a ray tests, so kept as whole quads.
                o[3][1] = self.extra.len() as u32 / 4;
                for &v in velocities {
                    self.extra.extend_from_slice(&v3(v, 0));
                }
            }
            o[3][2] = self.column(mesh.rest.as_ref());
            if let Some(ids) = &mesh.ids {
                o[3][3] = self.iwords.len() as u32;
                self.iwords.extend(ids.iter().map(|&i| i as u32));
            }
            o[4][0] = self.iwords.len() as u32;
            self.iwords.extend_from_slice(&mesh.solid);
        }
        if !object.segments.is_empty() {
            o[0][1] = self.bvh(&object.segment_bvh, KIND_SEGMENT);
            o[1][2] = self.segments.len() as u32 / (4 * SEGMENT_QUADS);
            for s in &object.segments {
                self.segments.extend_from_slice(&v3(s.a, f(s.ra)));
                self.segments.extend_from_slice(&v3(s.b, f(s.rb)));
                self.segments.extend_from_slice(&v3(s.color, s.material));
            }
            if !object.segment_velocities.is_empty() {
                o[2][1] |= 2;
                o[4][1] = self.extra.len() as u32 / 4;
                for [a, b] in &object.segment_velocities {
                    self.extra.extend_from_slice(&v3(*a, 0));
                    self.extra.extend_from_slice(&v3(*b, 0));
                }
            }
        }
        if !object.spheres.is_empty() {
            o[0][2] = self.bvh(&object.sphere_bvh, KIND_SPHERE);
            o[1][3] = self.spheres.len() as u32 / (4 * SPHERE_QUADS);
            for s in &object.spheres {
                self.spheres.extend_from_slice(&v3(s.centre, f(s.radius)));
                self.spheres.extend_from_slice(&v3(s.velocity, 0));
                self.spheres.extend_from_slice(&v3(s.color, 0));
            }
        }
        if !object.children.is_empty() {
            o[0][3] = self.bvh(&object.child_bvh, KIND_CHILD);
            o[2][0] = self.children.len() as u32 / (4 * CHILD_QUADS);
            for child in &object.children {
                self.child(child);
            }
        }
        for quad in o {
            self.objects.extend_from_slice(&quad);
        }
    }

    fn child(&mut self, child: &Child) {
        for row in rows(&child.to_local) {
            self.children.extend_from_slice(&row);
        }
        for row in rows(&child.to_parent) {
            self.children.extend_from_slice(&row);
        }
        let moving = child.velocity != Vec3::ZERO || child.spin != Vec3::ZERO;
        let flags = child.tint.is_some() as u32 | (child.id.is_some() as u32) << 1 | (moving as u32) << 2;
        self.children
            .extend_from_slice(&[child.object, child.index, child.id.unwrap_or(NO_ID) as u32, flags]);
        let motion = if moving {
            // A moving child turns about its own origin.
            debug_assert_eq!(child.pivot, Vec3::from(child.to_parent.translation));
            let index = self.motions.len() as u32 / (4 * MOTION_QUADS);
            self.motions.extend_from_slice(&v3(child.velocity, 0));
            self.motions.extend_from_slice(&v3(child.spin, 0));
            index
        } else {
            NONE
        };
        self.children
            .extend_from_slice(&v3(child.tint.unwrap_or(Vec3::ONE), motion));
    }
}

/// Appends a section and returns where it starts, in quads.
fn section(words: &mut Vec<u32>, part: &[u32]) -> u32 {
    let base = words.len() as u32 / 4;
    words.extend_from_slice(part);
    words.resize(words.len().next_multiple_of(4), 0);
    base
}

fn floats(words: &mut Vec<u32>, part: &[f32]) -> u32 {
    let base = words.len() as u32;
    words.extend(part.iter().map(|v| v.to_bits()));
    words.resize(words.len().next_multiple_of(4), 0);
    base
}

fn colours(words: &mut Vec<u32>, part: &[Vec3]) -> u32 {
    let base = words.len() as u32 / 4;
    words.extend(part.iter().flat_map(|&c| v3(c, 0)));
    base
}

fn camera_slots(globals: &mut [[u32; 4]], camera: &Camera, close: Option<&Camera>) {
    globals[Slot::CAM_POS as usize] = v3(camera.position, f(camera.fov));
    globals[Slot::CAM_TARGET as usize] = v3(camera.target, f(camera.fstop));
    globals[Slot::CAM_UP as usize] = v3(camera.up, f(camera.focus_distance().max(0.01)));
    let end = close.unwrap_or(camera);
    globals[Slot::CAM2_POS as usize] = v3(end.position, f(end.fov));
    globals[Slot::CAM2_TARGET as usize] = v3(end.target, close.is_some() as u32);
    globals[Slot::CAM2_UP as usize] = v3(end.up, 0);
}

impl Packed {
    /// Builds what [`crate::render_frame`] would for these settings, and flattens it.
    pub fn new(scene: &Scene, settings: &RenderSettings) -> Self {
        let camera = crate::render_camera(scene, settings);
        let world = crate::prepare(scene, settings, &camera);
        Self::from_world(&world, settings, &camera)
    }

    fn from_world(world: &World, settings: &RenderSettings, camera: &Camera) -> Self {
        let accel: &Accel = &world.accel;
        let mut s = Sections::default();
        for object in &accel.objects {
            s.object(object);
        }
        let mut globals = vec![[0u32; 4]; Slot::COUNT as usize];
        let mut words = Vec::new();
        globals[Slot::BASE0 as usize] = [
            section(&mut words, &s.nodes),
            section(&mut words, &s.order) * 4,
            section(&mut words, &s.tris),
            section(&mut words, &s.verts),
        ];
        globals[Slot::BASE1 as usize] = [
            section(&mut words, &s.extra),
            section(&mut words, &s.iwords) * 4,
            section(&mut words, &s.segments),
            section(&mut words, &s.spheres),
        ];
        globals[Slot::BASE2 as usize] = [
            section(&mut words, &s.children),
            section(&mut words, &s.motions),
            section(&mut words, &s.objects),
            NONE,
        ];
        drop(s);

        // Lights.
        let mut lights = Vec::new();
        for light in &world.lights {
            let mut l = [[0u32; 4]; LIGHT_QUADS as usize];
            l[1] = v3(light.emission, f(light.power));
            match light.shape {
                LightShape::Point { position, radius } => {
                    l[0] = v3(position, 0);
                    l[2] = v3(Vec3::ZERO, f(radius));
                }
                LightShape::Spot {
                    position,
                    radius,
                    axis,
                    cos_outer,
                    cos_inner,
                } => {
                    l[0] = v3(position, 1);
                    l[2] = v3(axis, f(radius));
                    l[3] = [f(cos_outer), f(cos_inner), 0, 0];
                }
                LightShape::Area {
                    position,
                    u,
                    v,
                    normal,
                    area,
                } => {
                    l[0] = v3(position, 2);
                    l[2] = v3(u, f(area));
                    l[3] = v3(v, 0);
                    l[4] = v3(normal, 0);
                }
            }
            lights.extend(l.iter().flatten());
        }
        let mut waters = Vec::new();
        for water in &world.waters {
            waters.extend_from_slice(&[water.root, f(water.sigma), f(water.wave_height), f(water.wave_length)]);
            waters.extend_from_slice(&v3(water.color, 0));
            waters.extend_from_slice(&[f(water.flow.x), f(water.flow.y), 0, 0]);
        }
        let mut volumes = Vec::new();
        let mut volume_data: Vec<f32> = Vec::new();
        for volume in &world.volumes {
            for row in rows(&volume.to_local) {
                volumes.extend_from_slice(&row);
            }
            let dims = volume.volume.dims();
            volumes.extend_from_slice(&v3(volume.volume.bounds().min, f(volume.volume.voxel())));
            volumes.extend_from_slice(&[dims[0], dims[1], dims[2], volume_data.len() as u32]);
            volumes.extend_from_slice(&v3(volume.albedo, f(volume.majorant)));
            volumes.extend_from_slice(&v3(volume.emission, f(volume.density)));
            volume_data.extend_from_slice(volume.volume.data());
        }
        globals[Slot::BASE3 as usize] = [
            section(&mut words, &lights),
            section(&mut words, &waters),
            section(&mut words, &volumes),
            floats(&mut words, &volume_data),
        ];

        // The sky.
        let dome = &world.sky;
        debug_assert_eq!(dome.table.len(), sky::WIDTH * sky::HEIGHT);
        let table = colours(&mut words, &dome.table);
        let lit = dome.lit.as_ref().map_or(table, |lit| colours(&mut words, lit));
        globals[Slot::SKY_BASE as usize] = [
            table,
            lit,
            floats(&mut words, &dome.cdf),
            floats(&mut words, &dome.weights),
        ];
        globals[Slot::SUN_DIR as usize] = v3(dome.sun_direction, f(dome.sun_cos));
        globals[Slot::SUN_RAD as usize] = v3(dome.sun_radiance, f(dome.sun_solid_angle));
        globals[Slot::HAZE as usize] = v3(dome.haze, f(dome.total));
        globals[Slot::SKY_MEAN as usize] = v3(dome.mean, 0);
        globals[Slot::SKY_OVERHEAD as usize] = v3(dome.overhead, 0);

        if let Some(fog) = &world.fog {
            globals[Slot::FOG as usize] = [f(fog.density), f(fog.base), f(fog.k), 1];
            globals[Slot::FOG_ALBEDO as usize] = v3(fog.albedo, 0);
        }
        if let Some(clouds) = &world.clouds {
            debug_assert_eq!(clouds.puffs.data.len(), PUFF_SIZE * PUFF_SIZE * PUFF_SIZE);
            debug_assert!(clouds.shadow.is_empty() || clouds.shadow.len() == SHADOW_SIZE * SHADOW_SIZE);
            globals[Slot::CLOUD as usize] = [f(clouds.base), f(clouds.top), f(clouds.sigma), 1];
            globals[Slot::CLOUD_GRID as usize] = [f(clouds.min.x), f(clouds.min.y), f(clouds.cell), clouds.n as u32];
            globals[Slot::CLOUD_OFFSET as usize] = v3(clouds.offset, clouds.ny as u32);
            globals[Slot::CLOUD_SUN as usize] = v3(clouds.sun, !clouds.shadow.is_empty() as u32);
            globals[Slot::CLOUD_BASE as usize] = [
                floats(&mut words, &clouds.grid),
                floats(&mut words, &clouds.light),
                floats(&mut words, &clouds.shadow),
                floats(&mut words, &clouds.puffs.data),
            ];
        }

        let shutter = settings.shutter.max(0.0);
        camera_slots(&mut globals, camera, settings.camera_close.as_ref());
        globals[Slot::TIMES as usize] = [
            f(shutter),
            f(if shutter > 0.0 { shutter } else { 1.0 / 24.0 }),
            0,
            settings.sample_offset,
        ];
        globals[Slot::LIMITS as usize] = [
            world.max_bounces,
            world.max_volume_bounces,
            f(world.clamp),
            f(world.pixel),
        ];
        globals[Slot::COUNTS as usize] = [
            world.root,
            world.waters.len() as u32,
            world.lights.len() as u32,
            world.volumes.len() as u32,
        ];
        globals[Slot::CAMERA as usize] = [
            world.water_at(camera.position).map_or(NONE, |i| i as u32),
            world.materials.len() as u32,
            0,
            0,
        ];
        let (width, height) = (settings.width.max(1), settings.height.max(1));
        globals[Slot::FRAME as usize] = [width, height, 0, settings.seed];
        Self {
            width,
            height,
            samples: settings.samples.max(1),
            seed: settings.seed,
            words,
            globals,
            materials: world.materials.clone(),
            alphas: accel.alphas.clone(),
            shadow_alphas: accel.shadow_alphas.clone(),
            stats: SceneStats {
                objects: accel.objects.len(),
                triangles: accel.triangles,
                instances: accel.instances,
            },
        }
    }

    /// Whether another camera can be put in with [`Packed::set_camera`] instead of packing
    /// again: nothing in the scene was built around the camera (the cloud layer is).
    pub fn camera_free(&self) -> bool {
        self.globals[Slot::CLOUD as usize][3] == 0 && self.globals[Slot::COUNTS as usize][1] == 0
    }

    /// Replaces the camera of a scene for which [`Packed::camera_free`] holds.
    pub fn set_camera(&mut self, camera: &Camera) {
        camera_slots(&mut self.globals, camera, None);
        let pixel = 2.0 * tan((camera.fov.clamp(0.1, 179.0) * 0.5).to_radians()) / self.height.max(1) as f32;
        self.globals[Slot::LIMITS as usize][3] = f(pixel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Geometry;

    #[test]
    fn packs_whole_quads_and_names_every_slot() {
        let mut geo = Geometry::new();
        geo.add_points([Vec3::ZERO, Vec3::X, Vec3::Z]);
        geo.add_polygon(&[0, 1, 2]);
        let scene = Scene::new(Arc::new(geo)).unwrap();
        let packed = Packed::new(
            &scene,
            &RenderSettings {
                width: 8,
                height: 8,
                no_clouds: true,
                ..Default::default()
            },
        );
        assert_eq!(packed.words.len() % 4, 0);
        assert_eq!(packed.globals.len(), SLOT_NAMES.len());
        assert_eq!(SLOT_NAMES[Slot::CLOUD_BASE as usize], "CLOUD_BASE");
        assert_eq!(packed.stats.triangles, 1);
        let base = packed.globals[Slot::BASE0 as usize];
        // One leaf holding the one triangle.
        let node = base[0] as usize * 4;
        assert_eq!(packed.words[node + 7], 1 | (KIND_TRIANGLE << KIND_SHIFT));
        let tri = base[2] as usize * 4;
        assert_eq!(&packed.words[tri..tri + 4], &[0, 1, 2, 0]);
        assert!(packed.camera_free());
    }
}
