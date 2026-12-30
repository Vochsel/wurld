//! The GPU copy of a [`Scene`]: meshes keyed by the identity of their
//! geometry, instances grouped by mesh, materials, water, particles and ribbons.

use crate::field::Crown;
use crate::grain::{Print, Sprigs};
use crate::lod::{Mesh, Spray};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use wurld_core::material::Fibre;
use wurld_core::math::{exp, ln};
use wurld_core::{
    Aabb, AttribClass, Environment, Geometry, Light, Mat4, Material, Pattern, PatternSpace, PrimKind, Scene, TriMesh,
    Vec2, Vec3, Vec4, names,
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

/// An instance: the first three rows of its transform, and a tint. The fourth tint
/// component is a pose number in the scene and a signed tree fade distance on the GPU.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub(crate) struct InstanceRaw {
    pub rows: [[f32; 4]; 3],
    pub tint: [f32; 4],
    /// The plant this is part of: where it stands and how tall it is. See `shaders/wind.wgsl`.
    pub anchor: [f32; 4],
    /// Where the instance comes in the random order of its chunk, 0 to 1, and the size below
    /// which it may be left out. On a grass draw the second value is the
    /// end of the clump's fade in metres. The GPU sees a negative rank there.
    pub detail: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, PartialEq)]
pub(crate) struct MaterialUniform {
    pub base_color: [f32; 4],
    pub params: [f32; 4],
    pub emission: [f32; 4],
    pub subsurface_color: [f32; 4],
    pub pattern_i: [u32; 4],
    pub pattern_a: [f32; 4],
    pub pattern_b: [f32; 4],
    pub pattern_color: [f32; 4],
    pub scatter: [f32; 4],
    pub layers: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct WaterUniform {
    pub color: [f32; 4],
    pub waves: [f32; 4],
}

/// Water carries the current and the local slope of the river. Keep point
/// indices so a corner's velocity cannot be confused with the next section's.
fn water_stream(geo: &Geometry) -> (Vec<[f32; 9]>, Vec<u32>) {
    let current = geo
        .points()
        .get::<wurld_core::Vec2>("water_st")
        .zip(geo.points().get::<Vec3>(names::V));
    let mut vertices: Vec<_> = geo
        .positions()
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut v = [p.x, p.y, p.z, p.x, p.z, 0.0, 0.0, 0.0, 0.0];
            if let Some((st, velocity)) = current {
                let flow = velocity[i];
                v[3..7].copy_from_slice(&[st[i].x, st[i].y, flow.x, flow.z]);
            }
            v
        })
        .collect();
    let mut indices = Vec::with_capacity(geo.num_prims() * 6);
    for prim in 0..geo.num_prims() {
        if geo.prim_kind(prim) == PrimKind::Polygon {
            let points = geo.prim_points(prim);
            for tri in points.windows(3) {
                indices.extend_from_slice(&[points[0], tri[1], tri[2]]);
            }
        }
    }
    // Interpolate the area-weighted surface gradient along a reach.
    // Centre-line triangles in a river can have either winding.
    let mut areas = vec![0.0; vertices.len()];
    for &triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|i| geo.positions()[i as usize]);
        let area = (b - a).cross(c - a).y.abs();
        let g = crate::reflection::water_slope(a, b, c) * area;
        for i in triangle.map(|i| i as usize) {
            vertices[i][7] += g.x;
            vertices[i][8] += g.y;
            areas[i] += area;
        }
    }
    for (vertex, w) in vertices.iter_mut().zip(areas) {
        if w > 0.0 {
            vertex[7] /= w;
            vertex[8] /= w;
        }
    }
    (vertices, indices)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct SpriteRaw {
    pub centre: [f32; 4],
    pub color: [f32; 4],
    pub glow: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct RibbonVertex {
    pub position: [f32; 4],
    pub tangent: [f32; 4],
    pub color: [f32; 4],
    pub glow: [f32; 4],
}

/// Packs a pattern the way `pattern_eval` in `shaders/noise.wgsl` reads it.
pub fn pack_pattern(pattern: &Pattern) -> ([u32; 4], [f32; 4]) {
    match *pattern {
        Pattern::Noise { noise } => (
            [
                1,
                noise.kind as u32,
                noise.seed,
                noise.octaves.clamp(1, 12) | (noise.ridged as u32) << 8,
            ],
            [noise.frequency, noise.lacunarity, noise.gain, 0.0],
        ),
        Pattern::Bricks { size, mortar } => ([2, 0, 0, 0], [size.x, size.y, size.z, mortar]),
        Pattern::Wood { ring, wobble, seed } => ([3, 0, seed, 0], [ring, wobble, 0.0, 0.0]),
        Pattern::Grain { scale, stretch, seed } => ([4, 0, seed, 0], [scale, stretch, 0.0, 0.0]),
        Pattern::Checker { size } => ([5, 0, 0, 0], [size, 0.0, 0.0, 0.0]),
        Pattern::Pores { size, seed } => ([8, 0, seed, 0], [size, 0.0, 0.0, 0.0]),
        Pattern::Stripes { direction, width, duty } => {
            let d = direction.normalize_or(Vec3::X);
            // The duty rides in an integer slot as its bits.
            ([6, duty.to_bits(), 0, 0], [d.x, d.y, d.z, width])
        }
        Pattern::Tiles {
            plane,
            size,
            gap,
            bond,
            variation,
            seed,
        } => (
            // The plane rides in the low bits beside the variation's bits; the seed keeps its usual slot.
            [7, variation.clamp(0.0, 1.0).to_bits(), seed, plane as u32],
            [size.x.max(1e-4), size.y.max(1e-4), gap, bond],
        ),
    }
}

pub(crate) fn material_uniform(material: &Material) -> MaterialUniform {
    let v4 = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
    let mut uniform = MaterialUniform {
        base_color: v4(material.base_color, material.alpha),
        params: [
            material.roughness,
            material.metallic,
            material.transmission,
            material.ior,
        ],
        emission: v4(material.emission, material.subsurface),
        subsurface_color: v4(material.subsurface_color, material.double_sided as u32 as f32),
        pattern_i: [0; 4],
        pattern_a: [0.0; 4],
        pattern_b: [0.0; 4],
        pattern_color: [0.0; 4],
        scatter: v4(material.scatter_radius, material.shell as u32 as f32),
        layers: [
            material.coat,
            material.coat_roughness,
            material.sheen,
            material.sheen_roughness,
        ],
    };
    if let Some(layer) = &material.pattern {
        let (i, a) = pack_pattern(&layer.pattern);
        uniform.pattern_i = i;
        uniform.pattern_a = a;
        uniform.pattern_b = [
            layer.bump,
            layer.roughness,
            (layer.space == PatternSpace::World) as u32 as f32,
            0.0,
        ];
        uniform.pattern_color = v4(layer.color, 0.0);
    }
    uniform
}

/// One material's triangles in a mesh.
pub(crate) struct Part {
    pub indices: Range<u32>,
    pub material: String,
}

/// A contiguous stretch of a large fixed mesh. Vertices stay shared across its edges.
#[derive(Default)]
pub(crate) struct Patch {
    pub indices: Range<u32>,
    pub bounds: Aabb,
    /// A whole pane in its original index order. Leave the visibility
    /// and sorting of this part to the renderer.
    pub preserve: bool,
}

/// A particle in the space of its geometry.
#[derive(Clone, Copy)]
pub(crate) struct LocalSprite {
    position: Vec3,
    radius: f32,
    color: Vec4,
    glow: Vec3,
}

pub(crate) struct GpuMesh {
    /// Holds the geometry so its address, the cache key, cannot be reused.
    geometry: Arc<Geometry>,
    pub buffers: Option<(wgpu::Buffer, wgpu::Buffer)>,
    pub parts: Vec<Part>,
    pub patches: Vec<Patch>,
    pub centre: Vec3,
    pub radius: f32,
    pub triangles: u32,
    /// Whether this is a plant that is placed whole.
    whole: bool,
    /// This copy of the terrain carries the current trees' root contact shading.
    root_shade: bool,
    /// Whether its buffers wait until a view wants them: see [`GpuScene::fetch`].
    later: bool,
    /// Simpler copies for when it is small on screen, each for a smaller size than the last.
    pub levels: Vec<crate::lod::Level>,
    sprites: Vec<LocalSprite>,
    /// Ribbon vertices the geometry's curves make: two for each point of each polyline.
    /// The ribbons are made from the geometry at each `set_scene`, straight into buffers:
    /// the hair of a cast is gigabytes of vertices, too much to keep a second copy of here.
    curve_vertices: u64,
    last_used: u64,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct MaterialSlot {
    /// Byte offset of the material in the material buffer.
    pub offset: u32,
    pub double_sided: bool,
    /// Material opacity may discard a fragment using a dithered threshold.
    pub cutout: bool,
    /// Blend a clear shell or glass over opaque geometry, skipping it in shadow maps.
    pub transmissive: bool,
}

/// A mesh part with its material resolved.
pub(crate) struct DrawPart {
    pub indices: Range<u32>,
    pub material: MaterialSlot,
    /// Simplified copies of this part can carry a perforated leaf print.
    pub leaf_print: bool,
}

/// A run of neighbouring instances in a draw's buffer, culled as one. Chunks are a tree: four
/// neighbours are the children of a larger one, so what is far away is a few large chunks and
/// what is near is small ones, each with the detail its own distance asks for.
#[derive(Clone)]
pub(crate) struct Chunk {
    pub first: u32,
    pub count: u32,
    /// Bounding sphere of the chunk's instances: centre and radius.
    pub sphere: Vec4,
    /// Radius of the largest instance in the chunk, and of the largest sphere about an
    /// instance's origin that holds it.
    pub instance_radius: f32,
    pub instance_reach: f32,
    /// The largest [`InstanceRaw::detail`] size in the chunk, with its sign. 0: never thinned.
    pub thin: f32,
    /// The part of the random order, 0 to 1, that the chunk's instances have places in: while
    /// the share that is kept is less, none of them is drawn.
    pub ranks: [f32; 2],
    /// The chunks this one is made of. Empty for the smallest.
    pub children: Range<u32>,
}

/// How things that a place has by the ten thousand (leaves, blades, pebbles) are thinned as
/// they get small on screen: a share of them is left out and the rest grow to cover the same
/// area. `size` is an instance's diameter over the pixels below which this starts; negative
/// for what stands on the ground, which may only double or it would show. The same rule is in
/// `shaders/wind.wgsl`, where each instance is tested by its own distance.
pub(crate) fn keep(size: f32, pixels_per_metre: f32) -> f32 {
    let q = size.abs() * pixels_per_metre;
    let least = if size < 0.0 { GROUND } else { CROWN };
    (q * q).clamp(least, 1.0)
}

/// An instance starts to shrink away when the share that is kept is this much over its place in
/// the order. `detail_scale` in `shaders/wind.wgsl` has the same number.
pub(crate) const FADE: f32 = 1.12;

/// The pixels per metre from which an instance is drawn: [`keep`] solved for its place in the
/// random order.
pub(crate) fn turn([rank, size]: [f32; 2]) -> f32 {
    let share = rank / FADE;
    if size == 0.0 || share < if size < 0.0 { GROUND } else { CROWN } {
        0.0
    } else {
        share.sqrt() / size.abs()
    }
}

/// The least share that is kept: of what stands on the ground, and of the leaves of a crown.
const GROUND: f32 = 0.25;
const CROWN: f32 = 0.04;

/// The size at which the instances of a draw begin to thin, as in [`keep`], before scale.
fn thinning(mesh: &GpuMesh, placed: usize, anchor: &[f32; 4], scale: f32) -> f32 {
    // Growing happens about the instance's origin: that has to be at the thing itself.
    // Whole trees already thin their foliage. Scaling them again moves the treeline.
    if mesh.whole || placed < 3000 || mesh.centre.length() > 1.6 * mesh.radius {
        return 0.0;
    }
    let diameter = 2.0 * mesh.radius * scale;
    if diameter < 0.4 * anchor[3].abs() {
        // Part of a crown: the more there are, the sooner.
        let pixels = (3.0 + 4.0 * ln(placed as f32 / 3000.0) / ln(10.0)).min(10.0);
        diameter / pixels
    } else {
        -diameter / 3.5
    }
}

/// A plant that is placed whole. Its mesh is only the simpler copies; near the camera a view
/// draws its wood and lists its leaves, from the geometry itself.
pub(crate) struct Plant {
    /// Its geometry in each gust, with the draw of the wood. An instance has the number of its
    /// pose in the last place of its tint.
    pub poses: Vec<(Arc<Geometry>, Option<u32>)>,
    /// The draw of each of its instance prototypes, and that mesh's radius.
    pub sprays: Vec<(u32, f32)>,
}

/// The size on screen below which the leaves of a plant start to thin.
pub(crate) const SPRAY_PIXELS: f32 = 7.0;

impl Plant {
    pub fn pose(&self, at: &InstanceRaw) -> &(Arc<Geometry>, Option<u32>) {
        &self.poses[at.tint[3] as usize]
    }

    /// The instances of its leaves for the plant at `at`: for each the draw, and the radius.
    pub fn leaves(&self, at: &InstanceRaw) -> impl Iterator<Item = (u32, f32, InstanceRaw)> {
        let [x, y, z] = at.rows.map(Vec4::from_array);
        let place = Mat4::from_cols(x, y, z, Vec4::W).transpose();
        let instances = &self.pose(at).0.instances;
        let tints = instances.attribs.get::<Vec3>(names::CD);
        let each = instances.prototype_ids().iter().zip(instances.transforms());
        let (tint, anchor) = (at.tint, at.anchor);
        each.enumerate().map(move |(i, (&prototype, transform))| {
            let (draw, radius) = self.sprays[prototype as usize];
            let world = place * *transform;
            let radius = radius * world.x_axis.truncate().length();
            let t = world.transpose();
            let own = tints.map_or(Vec3::ONE, |t| t[i]);
            let raw = InstanceRaw {
                rows: [t.x_axis.to_array(), t.y_axis.to_array(), t.z_axis.to_array()],
                tint: [tint[0] * own.x, tint[1] * own.y, tint[2] * own.z, tint[3]],
                anchor,
                // Leaves are listed limb by limb, so this thins every limb alike.
                detail: [reversed(i as u32), 2.0 * radius / SPRAY_PIXELS],
            };
            (draw, radius, raw)
        })
    }
}

/// All instances of one mesh.
pub(crate) struct MeshDraw {
    pub mesh: usize,
    pub parts: Vec<DrawPart>,
    pub triangles: u32,
    /// Farthest grass fade end in this draw, or zero on all other meshes.
    pub grass_end: f32,
    /// Kept here, not on the GPU: a view copies what it draws into a buffer of its own.
    pub instances: Vec<InstanceRaw>,
    /// Each origin and its culling measurement. The fourth component
    /// holds the world radius for a printed shoot, the fade end in metres
    /// for a grass clump, and the thinning threshold elsewhere (see [`turn`]).
    pub places: Vec<[f32; 4]>,
    pub chunks: Vec<Chunk>,
    /// The chunks that are not part of a larger one.
    pub roots: Vec<u32>,
    /// What to draw instead where it is too near for its simpler copies: see [`Plant`].
    pub plant: Option<Plant>,
    /// A whole tree, including single meshes with a rooted crown.
    /// Their original geometry can be drawn directly at level zero.
    pub whole: bool,
    /// Hash of the instances.
    hash: u64,
}

pub(crate) struct GpuWater {
    pub vertex: wgpu::Buffer,
    pub index: wgpu::Buffer,
    pub count: u32,
    pub bind_group: wgpu::BindGroup,
    /// Short stretches of bank give a much tighter test than one box for an
    /// entire meandering river. Waves affect normals only, so these are exact.
    pub reaches: Vec<Aabb>,
}

/// What the last [`GpuScene::set`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UploadStats {
    pub meshes: usize,
    pub meshes_uploaded: usize,
    pub instances: usize,
    /// Placements in the scene before thinning to the budget.
    pub placed: u64,
    /// Ribbon vertices the scene's curves would make unthinned.
    pub curve_vertices: u64,
    pub materials: usize,
    pub materials_uploaded: bool,
    /// Instance buffers written; the rest were reused.
    pub instance_buffers_uploaded: usize,
}

pub(crate) struct GpuScene {
    meshes: HashMap<usize, GpuMesh>,
    grass: crate::grass::Grass,
    generation: u64,
    pub draws: Vec<MeshDraw>,
    pub bounds: Aabb,
    material_stride: u32,
    material_data: Vec<u8>,
    material_buffer: wgpu::Buffer,
    /// Each material's buffer offset and the passes it needs.
    slots: HashMap<String, MaterialSlot>,
    pub material_bind_group: wgpu::BindGroup,
    pub water: Vec<GpuWater>,
    /// Particles: instance buffers and their counts. Split so none passes [`CHUNK_BYTES`].
    pub sprites: Vec<(wgpu::Buffer, u32)>,
    /// Curves: vertex and index buffers and index counts, split the same way.
    pub ribbons: Vec<(wgpu::Buffer, wgpu::Buffer, u32)>,
    pub environment: Environment,
    pub lights: Vec<Light>,
    /// Each canopy caster, before camera culling or changes of detail.
    pub crowns: Vec<Crown>,
    pub landscape: Vec<Arc<Geometry>>,
    pub land_version: u64,
    pub room_key: Option<u64>,
    pub sprigs: Sprigs,
    /// Changes whenever the instances do, so views know to cull again.
    pub instance_version: u64,
    pub stats: UploadStats,
}

pub(crate) fn material_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("materials"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer,
                offset: 0,
                size: wgpu::BufferSize::new(size_of::<MaterialUniform>() as u64),
            }),
        }],
    })
}

impl GpuScene {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, material_layout: &wgpu::BindGroupLayout) -> Self {
        let stride = device
            .limits()
            .min_uniform_buffer_offset_alignment
            .max(size_of::<MaterialUniform>() as u32);
        let material_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("materials"),
            size: stride as u64 * 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let material_bind_group = material_bind_group(device, material_layout, &material_buffer);
        Self {
            meshes: HashMap::new(),
            grass: crate::grass::Grass::default(),
            slots: HashMap::new(),
            generation: 0,
            draws: Vec::new(),
            bounds: Aabb::EMPTY,
            material_stride: stride,
            material_data: Vec::new(),
            material_buffer,
            material_bind_group,
            water: Vec::new(),
            sprites: Vec::new(),
            ribbons: Vec::new(),
            environment: Environment::default(),
            lights: Vec::new(),
            crowns: Vec::new(),
            landscape: Vec::new(),
            land_version: 0,
            room_key: None,
            sprigs: Sprigs::new(device, queue),
            instance_version: 0,
            stats: UploadStats::default(),
        }
    }

    /// Uploads what of `draws` has been waiting for a view to want it. Returns whether anything
    /// had. `keep` says which draws other views still use, for when there is too much.
    pub fn fetch(
        &mut self,
        device: &wgpu::Device,
        draws: impl Iterator<Item = u32>,
        keep: impl Fn(u32) -> bool,
    ) -> bool {
        let mut any = false;
        for d in draws {
            let mesh = self
                .meshes
                .get_mut(&self.draws[d as usize].mesh)
                .expect("a draw's mesh");
            if mesh.later && mesh.buffers.is_none() {
                let last_used = mesh.last_used;
                *mesh = GpuMesh {
                    later: true,
                    last_used,
                    ..upload_mesh(device, &mesh.geometry.clone(), &crate::lod::WOOD, &[], None)
                };
                self.draws[d as usize].parts = draw_parts(&self.slots, mesh);
                any = true;
            }
        }
        const MOST: usize = 48;
        if any && self.meshes.values().filter(|m| m.later && m.buffers.is_some()).count() > MOST {
            for d in 0..self.draws.len() as u32 {
                let mesh = self
                    .meshes
                    .get_mut(&self.draws[d as usize].mesh)
                    .expect("a draw's mesh");
                if mesh.later && mesh.buffers.is_some() && !keep(d) {
                    *mesh = GpuMesh {
                        last_used: mesh.last_used,
                        ..wood_for_later(&mesh.geometry.clone())
                    };
                }
            }
        }
        any
    }

    pub fn mesh(&self, key: usize) -> &GpuMesh {
        &self.meshes[&key]
    }

    /// Existing views own a copy of all plants within their travel margin.
    /// Only the outer, invisible cells change as this window advances.
    pub fn update_grass(&mut self, eye: Vec3, margin: f32, film: Option<crate::cull::FilmRail>) {
        self.grass.update(&mut self.draws, eye, margin, film);
    }

    pub fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material_layout: &wgpu::BindGroupLayout,
        water_layout: &wgpu::BindGroupLayout,
        scene: &Scene,
        (instance_budget, curve_budget): (usize, usize),
    ) -> Option<crate::bounce::Bounce> {
        self.generation += 1;
        self.environment = scene.environment;
        self.lights = scene.lights.clone();
        let mut stats = UploadStats::default();

        // Materials: slot 0 is the default, then the scene's in name order.
        let stride = self.material_stride as usize;
        self.slots.clear();
        let mut data = vec![0u8; stride * (scene.materials.len() + 1)];
        let default = Material::default();
        let all = std::iter::once(("", &default)).chain(scene.materials.iter().map(|(k, v)| (k.as_str(), &**v)));
        for (slot, (name, material)) in all.enumerate() {
            let bytes = material_uniform(material);
            data[slot * stride..slot * stride + size_of::<MaterialUniform>()]
                .copy_from_slice(bytemuck::bytes_of(&bytes));
            self.slots.insert(
                name.to_string(),
                MaterialSlot {
                    offset: (slot * stride) as u32,
                    double_sided: material.double_sided,
                    cutout: material.alpha < 1.0,
                    transmissive: material.shell || (material.transmission > 0.0 && material.metallic < 1.0),
                },
            );
        }
        stats.materials = scene.materials.len();
        if data != self.material_data {
            if data.len() as u64 > self.material_buffer.size() {
                self.material_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("materials"),
                    size: (data.len() as u64).next_power_of_two(),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.material_bind_group = material_bind_group(device, material_layout, &self.material_buffer);
            }
            queue.write_buffer(&self.material_buffer, 0, &data);
            self.material_data = data;
            stats.materials_uploaded = true;
        }

        // Meshes: upload the ones not seen before, keyed by their address.
        let flat = crate::flat::flatten(&scene.root, instance_budget);
        // Layer numbers are part of the vertex data of both the shoot
        // and its parent tree. A shared Arc can move slots on a scene edit.
        let revised = self.sprigs.update(queue, &flat.meshes);
        if !revised.is_empty() {
            self.meshes.retain(|k, m| {
                !revised.contains(k)
                    && (!m.whole
                        || !m
                            .geometry
                            .instances
                            .prototypes()
                            .iter()
                            .any(|p| revised.contains(&(Arc::as_ptr(p) as usize))))
            });
        }
        let crowns = Crown::gather(&flat, self.crowns.len());
        let roots_changed = crowns.iter().map(|c| c.root).ne(self.crowns.iter().map(|c| c.root));
        self.crowns = crowns;
        let key = crate::bounce::Bounce::key(&flat, scene, &self.crowns);
        let room_light = if key.is_some() && self.room_key != key {
            crate::bounce::Bounce::bake(&flat, scene, &self.crowns)
        } else {
            None
        };
        self.room_key = key;
        stats.placed = flat.placed;
        let mut keys = Vec::with_capacity(flat.meshes.len());
        // Meshes that are gone leave before new ones arrive, so that changing from one large
        // scene to another does not hold both.
        // Geometry is at least four-byte aligned. Bit zero identifies
        // a whole plant, bit one the thin blades derived from a clump.
        let fringe = crate::grass::fringe_source(&flat.meshes).map(|g| (Arc::as_ptr(g) as usize | 2, g));
        let wanted: std::collections::HashSet<usize> = flat
            .meshes
            .iter()
            .map(|g| Arc::as_ptr(g) as usize)
            .chain(flat.plants.iter().map(|p| plant_key(&p.poses[0].geometry)))
            .chain(fringe.map(|(key, _)| key))
            .collect();
        let before = self.meshes.len();
        self.grass.retain(|key| wanted.contains(&key));
        self.meshes.retain(|key, _| wanted.contains(key));
        if self.meshes.len() < before {
            // Dropped buffers are freed when the device next looks.
            #[cfg(not(target_arch = "wasm32"))]
            let _ = device.poll(wgpu::PollType::Poll);
        }
        let mut placed = vec![0u32; flat.meshes.len() + flat.plants.len()];
        let mut world_space = vec![false; placed.len()];
        for instance in &flat.instances {
            let i = instance.mesh as usize;
            if placed[i] == 0 {
                world_space[i] = instance.transform == Mat4::IDENTITY;
            }
            placed[i] += 1;
        }
        // Survey rings are world-aligned, singly placed heightfields.
        // Keep their identity separate from the moving wind and cast.
        let landscape: Vec<_> = flat
            .meshes
            .iter()
            .enumerate()
            .filter(|(i, g)| placed[*i] == 1 && world_space[*i] && crate::hills::surveyed(g))
            .map(|(_, g)| g.clone())
            .collect();
        if landscape.len() != self.landscape.len()
            || landscape.iter().zip(&self.landscape).any(|(a, b)| !Arc::ptr_eq(a, b))
        {
            self.landscape = landscape;
            self.land_version = self.land_version.wrapping_add(1);
        }
        // The parts of plants are drawn too, though none is placed on its own.
        let mut sizes: Vec<&[f32]> = vec![&[]; flat.meshes.len()];
        for plant in &flat.plants {
            for &spray in &plant.sprays {
                sizes[spray as usize] = &crate::lod::MESH;
            }
            for wood in plant.poses.iter().filter_map(|p| p.wood) {
                sizes[wood as usize] = &crate::lod::WOOD;
            }
        }
        for (i, ((geometry, placed), mut sizes)) in flat.meshes.iter().zip(&placed).zip(sizes).enumerate() {
            let key = Arc::as_ptr(geometry) as usize;
            let generation = self.generation;
            if *placed > 2
                && (!sizes.is_empty() || simplify_repeated(*placed, geometry.num_vertices(), geometry.materials.len()))
            {
                sizes = &crate::lod::MESH;
            }
            let later = *placed == 0 && std::ptr::eq(sizes, &crate::lod::WOOD);
            // Only the untransformed, uniquely placed ground can carry a
            // world-space bake. Adding, moving or removing trees must also
            // invalidate a cached copy of that ground, even if its Arc survived.
            let shade = *placed == 1 && world_space[i] && !self.crowns.is_empty() && turf_grid(geometry);
            if self
                .meshes
                .get(&key)
                .is_some_and(|m| m.root_shade != shade || (shade && roots_changed))
            {
                self.meshes.remove(&key);
            }
            let roots = if shade { self.crowns.as_slice() } else { &[] };
            let print = self.sprigs.get(key);
            let mesh = self.meshes.entry(key).or_insert_with(|| {
                if later {
                    return wood_for_later(geometry);
                }
                stats.meshes_uploaded += 1;
                upload_mesh(device, geometry, sizes, roots, print)
            });
            if mesh.buffers.is_none() && !later && mesh.later {
                *mesh = upload_mesh(device, geometry, sizes, roots, print);
            }
            mesh.last_used = generation;
            keys.push(key);
        }
        for plant in &flat.plants {
            let geometry = &plant.poses[0].geometry;
            let key = plant_key(geometry);
            let generation = self.generation;
            let mesh = self.meshes.entry(key).or_insert_with(|| {
                stats.meshes_uploaded += 1;
                upload_plant(device, geometry, &self.sprigs)
            });
            mesh.last_used = generation;
            keys.push(key);
        }
        if let Some((key, source)) = fringe {
            let mesh = self.meshes.entry(key).or_insert_with(|| {
                stats.meshes_uploaded += 1;
                upload_mesh(device, &crate::grass::fringe_mesh(source), &[], &[], None)
            });
            mesh.last_used = self.generation;
        }
        self.meshes.retain(|_, mesh| mesh.last_used == self.generation);
        stats.meshes = self.meshes.len();

        // Instances, grouped by mesh. A draw whose instances are the same
        // as last time keeps its buffer.
        let mut order: Vec<u32> = (0..flat.instances.len() as u32).collect();
        order.sort_by_key(|&i| flat.instances[i as usize].mesh);
        let mut old: HashMap<usize, MeshDraw> = self.draws.drain(..).map(|d| (d.mesh, d)).collect();
        let mut draws: Vec<MeshDraw> = Vec::new();
        let mut draw_of = vec![u32::MAX; keys.len()];
        let draw_parts = |mesh: &GpuMesh| draw_parts(&self.slots, mesh);
        let mut bounds = Aabb::EMPTY;
        let mut sprites: Vec<SpriteRaw> = Vec::new();
        // Curves over the budget are thinned, every mesh's by the same fraction.
        let curve_vertices: u64 = flat
            .instances
            .iter()
            .map(|i| self.meshes[&keys[i.mesh as usize]].curve_vertices)
            .sum();
        let keep_curves = if curve_budget > 0 && curve_vertices > curve_budget as u64 {
            curve_budget as f32 / curve_vertices as f32
        } else {
            1.0
        };
        stats.curve_vertices = curve_vertices;
        // The last scene's curves go before this one's are made, not after.
        self.ribbons = Vec::new();
        self.sprites = Vec::new();
        let mut ribbon_buffers = Vec::new();
        let mut ribbons = Ribbons::new(chunk_bytes(device) / size_of::<RibbonVertex>(), |vertices, indices| {
            let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ribbon vertices"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ribbon indices"),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            ribbon_buffers.push((vertex, index, indices.len() as u32));
        });
        let mut changed = !revised.is_empty();
        let limit = (device.limits().max_buffer_size / size_of::<InstanceRaw>() as u64).min(4_000_000) as usize;
        let mut start = 0;
        while start < order.len() {
            let mesh_index = flat.instances[order[start] as usize].mesh;
            let mut end = start;
            while end < order.len() && flat.instances[order[end] as usize].mesh == mesh_index {
                end += 1;
            }
            let run = &order[start..end];
            start = end;
            let key = keys[mesh_index as usize];
            let mesh = &self.meshes[&key];
            if !mesh.sprites.is_empty() || mesh.curve_vertices > 0 {
                for &i in run {
                    let instance = &flat.instances[i as usize];
                    add_curves_and_points(
                        mesh,
                        &instance.transform,
                        max_scale(&instance.transform),
                        instance.tint,
                        &mut sprites,
                        keep_curves,
                        &mut ribbons,
                    );
                }
            }
            if mesh.buffers.is_none() {
                continue;
            }
            let blade = blade_height(&mesh.geometry);
            let (raw, places, chunks, roots) = build_chunks(mesh, run, &flat.instances, &flat.anchors, limit, blade);
            let grass_end = if blade > 0.0 {
                raw.iter().map(|i| i.detail[1]).fold(0.0, f32::max)
            } else {
                0.0
            };
            for chunk in roots.iter().map(|&r| &chunks[r as usize]) {
                let (c, r) = (chunk.sphere.truncate(), chunk.sphere.w);
                bounds.add(c - Vec3::splat(r));
                bounds.add(c + Vec3::splat(r));
            }
            stats.instances += raw.len();
            let bytes: &[u8] = bytemuck::cast_slice(&raw);
            let mut hasher = wurld_core::StableHasher::new();
            hasher.bytes(bytes);
            let hash = hasher.finish();
            if old.remove(&key).is_none_or(|previous| previous.hash != hash) {
                changed = true;
                stats.instance_buffers_uploaded += 1;
            }
            draw_of[mesh_index as usize] = draws.len() as u32;
            draws.push(MeshDraw {
                mesh: key,
                grass_end,
                parts: draw_parts(mesh),
                triangles: mesh.triangles,
                places,
                instances: raw,
                chunks,
                roots,
                whole: mesh.whole,
                plant: None,
                hash,
            });
        }
        // Draws for the wood and the leaves of plants, and where to find them.
        for plant in &flat.plants {
            let woods = plant.poses.iter().filter_map(|p| p.wood);
            for index in plant.sprays.iter().copied().chain(woods).map(|i| i as usize) {
                let mesh = &self.meshes[&keys[index]];
                if draw_of[index] == u32::MAX && mesh.triangles > 0 {
                    draw_of[index] = draws.len() as u32;
                    old.remove(&keys[index]);
                    draws.push(MeshDraw {
                        mesh: keys[index],
                        grass_end: 0.0,
                        parts: draw_parts(mesh),
                        triangles: mesh.triangles,
                        instances: Vec::new(),
                        places: Vec::new(),
                        chunks: Vec::new(),
                        roots: Vec::new(),
                        whole: false,
                        plant: None,
                        hash: 0,
                    });
                }
            }
        }
        for (i, plant) in flat.plants.iter().enumerate() {
            let draw = draw_of[flat.meshes.len() + i];
            if draw != u32::MAX {
                draws[draw as usize].plant = Some(Plant {
                    poses: plant
                        .poses
                        .iter()
                        .map(|pose| {
                            let wood = pose.wood.map(|w| draw_of[w as usize]);
                            (pose.geometry.clone(), wood.filter(|d| *d != u32::MAX))
                        })
                        .collect(),
                    sprays: plant
                        .sprays
                        .iter()
                        .map(|&s| (draw_of[s as usize], self.meshes[&keys[s as usize]].radius))
                        .collect(),
                });
            }
        }
        if let Some((key, _)) = fringe {
            let mesh = &self.meshes[&key];
            changed |= old.remove(&key).is_none();
            draws.push(MeshDraw {
                mesh: key,
                grass_end: crate::grass::FRINGE,
                parts: draw_parts(mesh),
                triangles: mesh.triangles,
                instances: Vec::new(),
                places: Vec::new(),
                chunks: Vec::new(),
                roots: Vec::new(),
                whole: false,
                plant: None,
                hash: 0,
            });
        }
        if changed || !old.is_empty() {
            self.instance_version += 1;
        }
        self.grass.configure(
            &draws,
            |key| {
                let mesh = &self.meshes[&key];
                (&mesh.geometry, mesh.radius)
            },
            instance_budget.saturating_sub(stats.instances),
        );
        self.draws = draws;

        for s in &sprites {
            let (c, r) = (Vec3::new(s.centre[0], s.centre[1], s.centre[2]), s.centre[3]);
            bounds.add(c - Vec3::splat(r));
            bounds.add(c + Vec3::splat(r));
        }
        self.sprites = sprites
            .chunks((chunk_bytes(device) / size_of::<SpriteRaw>()).max(1))
            .map(|part| {
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("sprites"),
                    contents: bytemuck::cast_slice(part),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                (buffer, part.len() as u32)
            })
            .collect();
        ribbons.flush();
        drop(ribbons);
        self.ribbons = ribbon_buffers;

        self.water = scene
            .water
            .iter()
            .filter_map(|water| {
                let geo = water.surface.realize().ok()?;
                let (vertices, indices) = water_stream(&geo);
                if indices.is_empty() {
                    return None;
                }
                let reaches = indices
                    .chunks(96)
                    .map(|chunk| {
                        let reach = Aabb::from_points(chunk.iter().map(|&i| &geo.positions()[i as usize]));
                        bounds = bounds.union(&reach);
                        reach
                    })
                    .collect();
                let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("water vertices"),
                    contents: bytemuck::cast_slice(&vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("water indices"),
                    contents: bytemuck::cast_slice(&indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
                let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("water"),
                    contents: bytemuck::bytes_of(&WaterUniform {
                        color: [water.color.x, water.color.y, water.color.z, water.clarity],
                        waves: [water.wave_height, water.wave_length, water.flow.x, water.flow.y],
                    }),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("water"),
                    layout: water_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    }],
                });
                Some(GpuWater {
                    vertex,
                    index,
                    count: indices.len() as u32,
                    bind_group,
                    reaches,
                })
            })
            .collect();
        self.bounds = bounds;
        self.stats = stats;
        room_light
    }
}

fn max_scale(m: &Mat4) -> f32 {
    m.x_axis
        .truncate()
        .length()
        .max(m.y_axis.truncate().length())
        .max(m.z_axis.truncate().length())
}

/// Spreads the low 16 bits of `v` so there is a zero between each.
fn spread_bits(v: u32) -> u32 {
    let mut x = v & 0xffff;
    x = (x | (x << 8)) & 0x00ff_00ff;
    x = (x | (x << 4)) & 0x0f0f_0f0f;
    x = (x | (x << 2)) & 0x3333_3333;
    (x | (x << 1)) & 0x5555_5555
}

/// The bits of `n` in reverse, as a fraction: 0, 1/2, 1/4, 3/4, ... Any run of 2^k numbers
/// has one in each 2^k-th of 0 to 1.
fn reversed(n: u32) -> f32 {
    n.reverse_bits() as f32 / 4_294_967_296.0
}

/// Only whole clumps qualify. Baking a lawn into one mesh or merging it
/// with anything else changes its point count and disables the clump fade.
pub(crate) fn blade_height(geo: &Geometry) -> f32 {
    let count = geo.attribs(AttribClass::Detail).get::<i32>("grass_blade_points");
    if count.is_some_and(|v| v[0] as usize == geo.num_points()) {
        geo.positions().iter().map(|p| p.y).fold(0.0, f32::max)
    } else {
        0.0
    }
}

/// Stagger adjacent clumps by their spatially stratified rank. The farthest
/// quarter of the fade is sparse even at a grazing angle. A camera or budget
/// change never moves a blade's range.
fn grass_end(height: f32, rank: f32) -> f32 {
    (14.0 + 100.0 * height) * (1.0 - 0.28 * rank)
}

/// Raw placements, their CPU culling measurements, spatial chunks and roots.
type PackedChunks = (Vec<InstanceRaw>, Vec<[f32; 4]>, Vec<Chunk>, Vec<u32>);

/// A shoot print and a cluster of simplified corollas both have
/// one complementary transition about the shoot's own origin.
pub(crate) fn printed_shoot(whole: bool, levels: &[crate::lod::Level]) -> bool {
    !whole && matches!(levels, [level] if level.pixels == crate::lod::PRINT_PIXELS)
}

/// Packs the instances of one mesh for the GPU: sorted along a space-filling curve over the
/// ground and cut into a tree of chunks. At most `limit` instances are kept, thinned evenly.
///
/// Every instance has a place in a random order (`detail.x`) that is even over any
/// neighbourhood, and what thins with distance is kept in three groups by it, each with a tree
/// of its own: the first sixteenth, which is all that is drawn far away, the rest of the first
/// quarter, and the rest.
fn build_chunks(
    mesh: &GpuMesh,
    run: &[u32],
    instances: &[wurld_core::FlatInstance],
    anchors: &[[f32; 4]],
    limit: usize,
    blade: f32,
) -> PackedChunks {
    struct Item {
        key: u64,
        index: u32,
        centre: Vec3,
        radius: f32,
        rank: f32,
    }
    let mut items: Vec<Item> = run
        .iter()
        .map(|&index| {
            let m = &instances[index as usize].transform;
            Item {
                key: 0,
                index,
                centre: m.transform_point3(mesh.centre),
                radius: mesh.radius * max_scale(m),
                rank: 0.0,
            }
        })
        .collect();
    let extent = Aabb::from_points(items.iter().map(|i| &i.centre));
    let size = extent.size().max(Vec3::splat(1e-3));
    for (n, item) in items.iter_mut().enumerate() {
        let u = ((item.centre.x - extent.min.x) / size.x * 65535.0) as u32;
        let v = ((item.centre.z - extent.min.z) / size.z * 65535.0) as u32;
        let morton = (spread_bits(u) | (spread_bits(v) << 1)) as u64;
        item.key = (morton << 32) | n as u64;
    }
    items.sort_unstable_by_key(|i| i.key);
    for (n, item) in items.iter_mut().enumerate() {
        item.rank = reversed(n as u32);
    }
    if items.len() > limit {
        let keep = limit as f32 / items.len() as f32;
        items.retain(|i| i.rank < keep);
        items.truncate(limit);
        for item in &mut items {
            item.rank /= keep;
        }
    }
    let thin = |item: &Item| {
        if blade > 0.0 {
            return 0.0;
        }
        let scale = item.radius / mesh.radius.max(1e-9);
        thinning(mesh, run.len(), &anchors[item.index as usize], scale)
    };
    let groups: &[(f32, f32)] = if items.first().is_some_and(|i| thin(i) != 0.0) {
        &[(0.0, 1.0 / 16.0), (1.0 / 16.0, 0.25), (0.25, 1.0)]
    } else {
        &[(0.0, 1.0)]
    };
    // A heavy mesh, such as a whole tree, is a chunk of its own.
    let smallest = match mesh.triangles {
        _ if mesh.whole => 1,
        2000.. => 1,
        500.. => 8,
        _ => 64,
    };
    let printed = printed_shoot(mesh.whole, &mesh.levels);
    let mut places = Vec::with_capacity(items.len());
    let mut raw = Vec::with_capacity(items.len());
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut roots = Vec::new();
    for &(low, high) in groups {
        let group: Vec<&Item> = items
            .iter()
            .filter(|i| i.rank >= low && (i.rank < high || high == 1.0))
            .collect();
        let mut level = chunks.len()..chunks.len();
        for chunk in group.chunks(smallest) {
            let centre = chunk.iter().map(|i| i.centre).sum::<Vec3>() / chunk.len() as f32;
            let (mut radius, mut largest, mut reach, mut size) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let first = raw.len() as u32;
            for item in chunk {
                radius = radius.max(item.centre.distance(centre) + item.radius);
                largest = largest.max(item.radius);
                let instance = &instances[item.index as usize];
                reach = reach.max(item.radius + item.centre.distance(instance.transform.w_axis.truncate()));
                let t = instance.transform.transpose();
                let thin = thin(item);
                if thin.abs() > size.abs() {
                    size = thin;
                }
                let cutoff = if blade > 0.0 {
                    grass_end(blade * instance.transform.y_axis.truncate().length(), item.rank)
                } else {
                    thin
                };
                let measure = if printed {
                    item.radius
                } else if blade > 0.0 {
                    cutoff
                } else {
                    turn([item.rank, cutoff])
                };
                places.push(instance.transform.w_axis.truncate().extend(measure).to_array());
                raw.push(InstanceRaw {
                    rows: [t.x_axis.to_array(), t.y_axis.to_array(), t.z_axis.to_array()],
                    tint: [instance.tint.x, instance.tint.y, instance.tint.z, instance.id as f32],
                    anchor: anchors[item.index as usize],
                    detail: [item.rank, cutoff],
                });
            }
            chunks.push(Chunk {
                first,
                count: chunk.len() as u32,
                sphere: centre.extend(radius),
                instance_radius: largest,
                instance_reach: reach,
                thin: size,
                ranks: [low, high],
                children: 0..0,
            });
        }
        level.end = chunks.len();
        // Four neighbours at a time become one, up to a few thousand instances.
        while level.len() > 1 && chunks[level.start].count <= 2048 {
            let next = chunks.len();
            for start in level.clone().step_by(4) {
                let children = start..(start + 4).min(level.end);
                let of = &chunks[children.clone()];
                let count: u32 = of.iter().map(|c| c.count).sum();
                let centre = of.iter().map(|c| c.sphere.truncate() * c.count as f32).sum::<Vec3>() / count as f32;
                let radius = of
                    .iter()
                    .map(|c| c.sphere.truncate().distance(centre) + c.sphere.w)
                    .fold(0.0, f32::max);
                chunks.push(Chunk {
                    first: of[0].first,
                    count,
                    sphere: centre.extend(radius),
                    instance_radius: of.iter().map(|c| c.instance_radius).fold(0.0, f32::max),
                    instance_reach: of.iter().map(|c| c.instance_reach).fold(0.0, f32::max),
                    thin: of
                        .iter()
                        .map(|c| c.thin)
                        .fold(0.0, |a: f32, b| if b.abs() > a.abs() { b } else { a }),
                    ranks: [low, high],
                    children: children.start as u32..children.end as u32,
                });
            }
            level = next..chunks.len();
        }
        roots.extend(level.start as u32..level.end as u32);
    }
    (raw, places, chunks, roots)
}

fn bank_strips(material: &str) -> bool {
    material.starts_with("survey/rush-") || material.starts_with("survey/sedge-")
}

/// Individual shoots can also simplify into cards, even on a tree
/// placed just once. Leave the bark in that same mesh solid.
fn leaf_print(geometry: &Geometry, name: &str) -> bool {
    geometry.points().has("flex")
        && !bank_strips(name)
        && !geometry.attribs(AttribClass::Detail).has("grass_blade_points")
        && geometry
            .materials
            .get(name)
            .is_some_and(|m| m.double_sided && m.subsurface > 0.0)
}

/// The parts of a mesh with their materials found in `slots`.
fn draw_parts(slots: &HashMap<String, MaterialSlot>, mesh: &GpuMesh) -> Vec<DrawPart> {
    mesh.parts
        .iter()
        .map(|part| DrawPart {
            indices: part.indices.clone(),
            material: slots.get(&part.material).copied().unwrap_or_default(),
            leaf_print: !mesh.levels.is_empty() && leaf_print(&mesh.geometry, &part.material),
        })
        .collect()
}

/// The key of a plant that is placed whole, next to that of its geometry's own mesh.
fn plant_key(geometry: &Arc<Geometry>) -> usize {
    Arc::as_ptr(geometry) as usize | 1
}

/// Bin one material's triangles in Morton order on the two longest axes. A counting
/// sort goes straight into the upload buffer, with no second copy of the triangles.
/// Only the first corner decides the bin, but all three extend its bounds. Even a
/// triangle spanning the entire map therefore survives clipping at either end.
fn pack_patches(mesh: &TriMesh, order: &[u32], indices: &mut Vec<u32>, patches: &mut Vec<Patch>) {
    let side = match order.len() {
        0..8192 => 1,
        8192..32768 => 16,
        32768..131072 => 32,
        131072..524288 => 64,
        _ => 128,
    };
    let corner = |t: u32| &mesh.positions[mesh.indices[t as usize][0] as usize];
    let bounds = Aabb::from_points(order.iter().copied().map(corner));
    let size = bounds.size().max(Vec3::splat(1e-6));
    let mut axes = [0, 1, 2];
    axes.sort_by(|&a, &b| size[b].total_cmp(&size[a]));
    let scale = Vec3::splat(side as f32) / size;
    let bin = |t| {
        let p = (*corner(t) - bounds.min) * scale;
        let axis = |i: usize| spread_bits((p[i] as u32).min(side - 1));
        (axis(axes[0]) | (axis(axes[1]) << 1)) as usize
    };
    let mut bins = Vec::new();
    bins.resize_with((side * side) as usize, Patch::default);
    for &t in order {
        bins[bin(t)].indices.end += 3;
    }
    let mut end = indices.len() as u32;
    for patch in &mut bins {
        let start = end;
        end += patch.indices.end;
        patch.indices = start..start;
    }
    indices.resize(end as usize, 0);
    for &t in order {
        let patch = &mut bins[bin(t)];
        let triangle = mesh.indices[t as usize];
        indices[patch.indices.end as usize..][..3].copy_from_slice(&triangle);
        patch.indices.end += 3;
        for i in triangle {
            patch.bounds.add(mesh.positions[i as usize]);
        }
    }
    patches.extend(bins.into_iter().filter(|p| !p.indices.is_empty()));
}

/// Mixed fixed meshes use the original index stream, preserving both
/// panes and the order of coincident surfaces. Survey builders usually
/// emit neighbouring pieces together, so small runs have useful bounds.
fn fixed_indices(mesh: &TriMesh, geometry: &Geometry, patches: &mut Vec<Patch>) -> (Vec<Vertex>, Vec<u32>, Vec<Part>) {
    let glass = |name: &str| {
        geometry
            .materials
            .get(name)
            .is_some_and(|m| m.shell || m.transmission > 0.0)
    };
    if !mesh.materials.iter().any(|name| glass(name)) {
        return vertices_and_indices(mesh, Some(patches));
    }
    let (vertices, indices, parts) = vertices_and_indices(mesh, None);
    if parts.iter().any(|part| !glass(&part.material)) {
        for part in &parts {
            let preserve = glass(&part.material);
            let step = if preserve { part.indices.len() } else { 256 * 3 };
            let mut start = part.indices.start;
            for chunk in indices[start as usize..part.indices.end as usize].chunks(step) {
                let end = start + chunk.len() as u32;
                patches.push(Patch {
                    indices: start..end,
                    bounds: Aabb::from_points(chunk.iter().map(|&i| &mesh.positions[i as usize])),
                    preserve,
                });
                start = end;
            }
        }
    }
    (vertices, indices, parts)
}

/// Each material occupies one index range even when its interior has spatial patches.
pub(crate) fn vertices_and_indices(
    mesh: &TriMesh,
    mut patches: Option<&mut Vec<Patch>>,
) -> (Vec<Vertex>, Vec<u32>, Vec<Part>) {
    let mut order: Vec<u32> = (0..mesh.indices.len() as u32).collect();
    order.sort_by_key(|&t| mesh.tri_material[t as usize]);
    let mut indices: Vec<u32> = Vec::with_capacity(order.len() * 3);
    let mut parts: Vec<Part> = Vec::new();
    let material = |t: u32| mesh.tri_material[t as usize] as usize;
    for part in order.chunk_by(|a, b| material(*a) == material(*b)) {
        let start = indices.len() as u32;
        if let Some(patches) = &mut patches {
            pack_patches(mesh, part, &mut indices, patches);
        } else {
            for &t in part {
                indices.extend_from_slice(&mesh.indices[t as usize]);
            }
        }
        parts.push(Part {
            indices: start..indices.len() as u32,
            material: mesh.materials[material(part[0])].clone(),
        });
    }
    let vertices = (0..mesh.positions.len())
        .map(|i| Vertex {
            position: mesh.positions[i].to_array(),
            normal: mesh.normals[i].to_array(),
            color: mesh.colors.as_ref().map_or([1.0; 3], |c| c[i].to_array()),
        })
        .collect();
    (vertices, indices, parts)
}

fn mesh_buffers(device: &wgpu::Device, vertices: &[Vertex], indices: &[u32]) -> Option<(wgpu::Buffer, wgpu::Buffer)> {
    (!indices.is_empty()).then(|| {
        (
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh vertices"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh indices"),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
        )
    })
}

/// A mesh whose buffers wait: the wood of a plant is only wanted while the camera is near, and
/// that of a whole forest is hundreds of megabytes.
fn wood_for_later(geometry: &Arc<Geometry>) -> GpuMesh {
    let bounds = Aabb::from_points(geometry.positions());
    let centre = if bounds.is_empty() { Vec3::ZERO } else { bounds.centre() };
    GpuMesh {
        geometry: geometry.clone(),
        buffers: None,
        parts: Vec::new(),
        patches: Vec::new(),
        centre,
        radius: 0.5 * bounds.size().length(),
        triangles: geometry.tri_mesh().indices.len() as u32,
        whole: false,
        root_shade: false,
        later: true,
        levels: Vec::new(),
        sprites: Vec::new(),
        curve_vertices: 0,
        last_used: 0,
    }
}

/// The simpler copies of a plant that is placed whole: see [`crate::lod::plant`].
fn upload_plant(device: &wgpu::Device, geometry: &Arc<Geometry>, atlas: &Sprigs) -> GpuMesh {
    let wood = vertices_and_indices(&geometry.tri_mesh(), None);
    let sprays: Vec<_> = geometry
        .instances
        .prototypes()
        .iter()
        .map(|p| vertices_and_indices(&p.tri_mesh(), None))
        .collect();
    let mut materials: Vec<String> = Vec::new();
    let mut numbered = |parts: &[Part]| -> Vec<(Range<u32>, usize)> {
        parts
            .iter()
            .map(|part| {
                let known = materials.iter().position(|m| *m == part.material);
                let number = known.unwrap_or_else(|| {
                    materials.push(part.material.clone());
                    materials.len() - 1
                });
                (part.indices.clone(), number)
            })
            .collect()
    };
    let wood_parts = numbered(&wood.2);
    let sprays: Vec<Spray> = sprays
        .iter()
        .zip(geometry.instances.prototypes())
        .map(|(spray, prototype)| {
            // The print already contains the fine twigs. Sampling one
            // of them to stand for a whole shoot would turn a patch of
            // foliage into an opaque, greatly enlarged splinter of bark.
            let all = numbered(&spray.2);
            let printed = spray.2.iter().any(|part| leaf_print(prototype, &part.material));
            let parts: Vec<_> = all
                .into_iter()
                .zip(&spray.2)
                .filter_map(|(range, part)| (!printed || leaf_print(prototype, &part.material)).then_some(range))
                .collect();
            if let Some(print) = atlas.get(Arc::as_ptr(prototype) as usize)
                && let [(_, part)] = parts.as_slice()
            {
                return Spray::printed(print, *part, spray.1.len() / 3);
            }
            Spray::new(&Mesh {
                parts,
                vertices: &spray.0,
                indices: &spray.1,
            })
        })
        .collect();
    let wood = Mesh {
        vertices: &wood.0,
        indices: &wood.1,
        parts: wood_parts,
    };
    let instances = &geometry.instances;
    let tints = instances.attribs.get::<Vec3>(names::CD);
    let leaves = instances
        .prototype_ids()
        .iter()
        .zip(instances.transforms())
        .enumerate()
        .map(|(i, (id, transform))| (*id as usize, *transform, tints.map_or(Vec3::ONE, |t| t[i])));
    let bounds = geometry.bounds();
    let centre = if bounds.is_empty() { Vec3::ZERO } else { bounds.centre() };
    // Not the corner of the box: a crown is round.
    let radius = bounds.size().max_element() * 0.6;
    let (vertices, indices, levels) = crate::lod::plant(&wood, &sprays, leaves, materials.len(), radius);
    GpuMesh {
        geometry: geometry.clone(),
        buffers: mesh_buffers(device, &vertices, &indices),
        patches: Vec::new(),
        parts: materials
            .into_iter()
            .map(|material| Part {
                indices: 0..0,
                material,
            })
            .collect(),
        centre,
        radius,
        triangles: levels.first().map_or(0, |l| l.triangles()),
        whole: true,
        root_shade: false,
        later: false,
        levels,
        sprites: Vec::new(),
        curve_vertices: 0,
        last_used: 0,
    }
}

// Clustering separate materials on rigid models can leave holes at their
// seams and collapse long, thin panels such as a roof. Keep the mesh when
// small batches together cost at most 96 Ki corners. Plants have
// their own level selection, even when only one of them was placed.
fn simplify_repeated(placements: u32, corners: usize, materials: usize) -> bool {
    placements > 32 || materials < 3 || corners.saturating_mul(placements as usize) > 96 * 1024
}

// Match a layered hf_mesh with a world-space turf material. Its first
// cell runs NW, SW, SE, NE, with UV increasing east and south. Reject
// coarse landscape grids, draped paths, props and mixed meshes.
pub(crate) fn turf_grid(geo: &Geometry) -> bool {
    let points = geo.points();
    if geo.num_prims() < 16
        || geo.prim_kind(0) != PrimKind::Polygon
        || geo.materials.len() != 1
        || points.has("inside")
        || points.get::<Vec3>(names::CD).is_none()
        || points.get::<Vec3>(names::N).is_none()
        || !points.columns().any(|(_, c)| matches!(c, wurld_core::Column::F32(_)))
    {
        return false;
    }
    let Some(material) = geo.prims().strings(names::MATERIAL) else {
        return false;
    };
    // Other faces could still use a material defined on the scene.
    let [name] = material.table().0 else {
        return false;
    };
    let Some(m) = geo.materials.get(name.as_ref()) else {
        return false;
    };
    if m.roughness < 0.75
        || m.sheen <= 0.0
        || m.transmission + m.metallic + m.subsurface > 0.0
        || !m.pattern.is_some_and(|layer| {
            layer.space == PatternSpace::World
                && matches!(layer.pattern, Pattern::Noise { .. } | Pattern::Stripes { .. })
        })
    {
        return false;
    }
    let Some(uv) = points.get::<Vec2>(names::UV) else {
        return false;
    };
    let [a, b, c, d] = geo.prim_points(0) else { return false };
    let [a, b, c, d] = [a, b, c, d].map(|&i| i as usize);
    let p = geo.positions();
    let step = p[b].z - p[a].z;
    step > 0.0
        && step <= 1.5
        && (p[d].x - p[a].x - step).abs() < step * 0.001
        && p[a].x == p[b].x
        && p[c].x == p[d].x
        && p[a].z == p[d].z
        && p[b].z == p[c].z
        && uv[b].x == uv[a].x
        && uv[d].y == uv[a].y
        && uv[c].cmpgt(uv[a]).all()
        && uv[a].min_element() >= 0.0
        && uv[c].max_element() <= 1.0
}

// A root flare is smaller than a canopy-map texel on a large site.
// Splat each root into the bins it touches and attenuate the ground's
// diffuse return locally. No lookup or camera-dependent cost at draw time.
fn shade_roots(vertices: &mut [Vertex], bounds: Aabb, roots: &[Crown]) {
    let size = bounds.size();
    let pitch = (size.x.max(size.z) / 255.0).max(6.0);
    let cols = (size.x / pitch) as usize + 1;
    let rows = (size.z / pitch) as usize + 1;
    let mut bins = vec![Vec::new(); cols * rows];
    let cell = |x: f32, z: f32| {
        (
            ((x - bounds.min.x) / pitch) as usize,
            ((z - bounds.min.z) / pitch) as usize,
        )
    };
    for crown in roots {
        let [x, y, z, height] = crown.root;
        let radius = (0.65 + height * 0.13).min(3.5);
        if x + radius < bounds.min.x
            || x - radius > bounds.max.x
            || z + radius < bounds.min.z
            || z - radius > bounds.max.z
        {
            continue;
        }
        let (left, top) = cell(x - radius, z - radius);
        let (right, bottom) = cell(x + radius, z + radius);
        for j in top..=bottom.min(rows - 1) {
            for i in left..=right.min(cols - 1) {
                bins[j * cols + i].push((Vec3::new(x, y, z), 1.0 / (radius * radius)));
            }
        }
    }
    for v in vertices {
        let [x, _, z] = v.position;
        let (i, j) = cell(x, z);
        let mut cover = 0.0f32;
        for &(root, inv) in &bins[j * cols + i] {
            let d = Vec3::from_array(v.position) - root;
            // A root on another terrace should not stain the slope below.
            let gap = d.dot(Vec3::from_array(v.normal));
            cover = cover.max(1.0 - d.length_squared() * inv - 3.0 * gap * gap);
        }
        if cover > 0.0 {
            // Neighbouring roots share the same foot shadow. A slightly
            // warmer tone represents exposed soil between the buttresses.
            let loss = Vec3::new(0.57, 0.72, 0.62) * (cover * cover);
            v.color = (Vec3::from_array(v.color) * (Vec3::ONE - loss)).to_array();
        }
    }
}

/// `sizes` are the sizes on screen to make simpler copies for, in pixels.
fn upload_mesh(
    device: &wgpu::Device,
    geometry: &Arc<Geometry>,
    sizes: &[f32],
    roots: &[Crown],
    print: Option<Print>,
) -> GpuMesh {
    let mesh = geometry.tri_mesh();
    let mut patches = Vec::new();
    let (mut vertices, mut indices, parts) = if sizes.is_empty() && mesh.indices.len() >= 16384 {
        fixed_indices(&mesh, geometry, &mut patches)
    } else {
        vertices_and_indices(&mesh, None)
    };
    let bounds = Aabb::from_points(&mesh.positions);
    if !roots.is_empty() {
        shade_roots(&mut vertices, bounds, roots);
    }
    let centre = if bounds.is_empty() { Vec3::ZERO } else { bounds.centre() };
    let radius = mesh
        .positions
        .iter()
        .map(|p| p.distance_squared(centre))
        .fold(0.0, f32::max)
        .sqrt();
    drop(mesh);
    let triangles = indices.len() as u32 / 3;
    let ranges: Vec<_> = parts
        .iter()
        .map(|p| (p.indices.clone(), leaf_print(geometry, &p.material)))
        .collect();
    let (levels, whole) = if let Some(print) = print
        && !sizes.is_empty()
        && ranges.iter().filter(|(_, leaf)| *leaf).count() == 1
    {
        (vec![print.level(&mut vertices, &mut indices, &ranges)], false)
    } else if !sizes.is_empty()
        && let [part] = parts.as_slice()
        && part.material.starts_with("survey/petal-")
        && leaf_print(geometry, &part.material)
        && let Some(head) = crate::lod::flower_level(&mut vertices, &mut indices, radius)
    {
        (vec![head], false)
    } else if !sizes.is_empty()
        && let [part] = parts.as_slice()
        && bank_strips(&part.material)
        && let Some(levels) = crate::lod::bank_levels(&mut vertices, &mut indices)
    {
        (levels, false)
    } else {
        crate::lod::levels(&mut vertices, &mut indices, &ranges, radius, sizes)
    };
    let buffers = mesh_buffers(device, &vertices, &indices);
    let mut curve_vertices = 0;
    let sprites = points_and_curves(geometry, 1.0, |curve| curve_vertices += curve.len() as u64);
    GpuMesh {
        geometry: geometry.clone(),
        buffers,
        parts,
        patches,
        centre,
        radius,
        triangles,
        whole,
        root_shade: !roots.is_empty(),
        later: false,
        levels,
        sprites,
        curve_vertices,
        last_used: 0,
    }
}

/// The colour of a mass of fibres with a tint on top of the pigment: the fit of
/// Chiang et al. 2016 that the path tracer's fibres use, read the other way.
fn mass_color(fibre: &Fibre, tint: Vec3) -> Vec3 {
    let b = fibre.radial_roughness;
    let b2 = b * b;
    let k = 5.969 - 0.215 * b + 2.532 * b2 - 10.73 * b2 * b + 5.574 * b2 * b2 + 0.245 * b2 * b2 * b;
    let amount = -ln((1.0 - fibre.melanin).max(1e-4));
    let pigment = Vec3::new(0.419, 0.697, 1.37).lerp(Vec3::new(0.187, 0.4, 1.05), fibre.redness) * amount;
    // Strands lit from outside look brighter than the inside of the mass the fit describes.
    let through = |pigment: f32| (2.4 * exp(-k * pigment.sqrt())).min(1.0);
    Vec3::new(through(pigment.x), through(pigment.y), through(pigment.z)) * tint
}

/// Bare points with `pscale` become particles, by the same rule as the path tracer; polylines
/// become ribbons: `curve` is given each polyline's vertices, two for every point of it,
/// which are the corners of a triangle strip. Returns the particles.
///
/// `keep` below 1 thins the curves to that fraction, at random by their number, and widens
/// the ones kept so that together they cover what all did (by at most [`MAX_WIDENING`]):
/// half the hairs, each twice as wide.
fn points_and_curves(geometry: &Geometry, keep: f32, mut curve: impl FnMut(&[RibbonVertex])) -> Vec<LocalSprite> {
    let points = geometry.points();
    let positions = geometry.positions();
    let colors = points.get::<Vec3>(names::CD);
    let alphas = points.get::<f32>("Alpha");
    let scales = points.get::<f32>(names::PSCALE);
    let widths = points.get::<f32>("width");
    let ages = points.get::<f32>("age");
    let lives = points.get::<f32>("life");
    let emission = points.get::<Vec3>("emission");
    let alpha = |p: usize| {
        let mut a = alphas.map_or(1.0, |a| a[p]);
        if let (Some(age), Some(life)) = (ages, lives)
            && life[p] > 0.0
        {
            // Particles fade out over the last fifth of their life.
            a *= ((1.0 - age[p] / life[p]) * 5.0).clamp(0.0, 1.0);
        }
        a
    };

    let bare = if geometry.num_prims() == 0 && scales.is_some() {
        positions.len()
    } else {
        0
    };
    let sprites = (0..bare)
        .map(|p| LocalSprite {
            position: positions[p],
            radius: scales.map_or(0.05, |s| s[p]),
            color: colors.map_or(Vec3::ONE, |c| c[p]).extend(alpha(p)),
            glow: emission.map_or(Vec3::ZERO, |e| e[p]),
        })
        .collect();

    let prim_materials = geometry.prims().strings(names::MATERIAL);
    let mut vertices = Vec::new();
    let threshold = (keep.clamp(0.0, 1.0) as f64 * u32::MAX as f64) as u32;
    let widening = if keep < 1.0 {
        (1.0 / keep.max(1e-6)).min(MAX_WIDENING)
    } else {
        1.0
    };
    for prim in 0..geometry.num_prims() {
        let line = geometry.prim_points(prim);
        if geometry.prim_kind(prim) != PrimKind::Polyline || line.len() < 2 {
            continue;
        }
        if keep < 1.0 && crate::flat::mix(prim as u32) > threshold {
            continue;
        }
        let material = prim_materials.and_then(|m| geometry.materials.get(m.get(prim)));
        let glow = material.map_or(Vec3::ZERO, |m| m.emission);
        let base_color = material.map_or(Vec3::ONE, |m| m.base_color);
        // Hair and yarn are solid; trails and sparks glow or fade and are blended.
        let solid = glow == Vec3::ZERO && emission.is_none() && alphas.is_none() && ages.is_none();
        let fibre = material.and_then(|m| m.fibre.as_ref());
        let kind = match fibre {
            Some(_) if solid => 2.0,
            _ if solid => 1.0,
            _ => 0.0,
        };
        vertices.clear();
        for (i, &point) in line.iter().enumerate() {
            let p = point as usize;
            let before = positions[line[i.saturating_sub(1)] as usize];
            let after = positions[line[(i + 1).min(line.len() - 1)] as usize];
            let tangent = (after - before).normalize_or_zero();
            let half = 0.5 * widening * widths.map_or_else(|| scales.map_or(0.02, |s| s[p] * 2.0), |w| w[p]);
            let color = colors.map_or(Vec3::ONE, |c| c[p]);
            let color = match fibre {
                Some(fibre) if kind == 2.0 => mass_color(fibre, color),
                _ => color * base_color,
            };
            let along = i as f32 / (line.len() - 1) as f32;
            let glow = glow + emission.map_or(Vec3::ZERO, |e| e[p]);
            for side in [-1.0, 1.0] {
                vertices.push(RibbonVertex {
                    position: positions[p].extend(half * side).to_array(),
                    tangent: tangent.extend(alpha(p)).to_array(),
                    color: color.extend(kind).to_array(),
                    glow: glow.extend(along).to_array(),
                });
            }
        }
        curve(&vertices);
    }
    let _ = AttribClass::Point;
    sprites
}

/// A curve kept by thinning grows by at most this factor.
const MAX_WIDENING: f32 = 8.0;

/// The most bytes in one buffer of particles or curves. Every WebGPU and WebGL2 device
/// allows 256 MB; the hair of a cast of characters is several times that, so it is split.
const CHUNK_BYTES: u64 = 64 << 20;

fn chunk_bytes(device: &wgpu::Device) -> usize {
    CHUNK_BYTES.min(device.limits().max_buffer_size) as usize
}

/// Gathers curve vertices and their triangles into chunks of at most `most` vertices and
/// hands each full chunk to `emit`, which makes a vertex buffer and an index buffer of it:
/// one draw. Only the chunk being filled is held, so the hair of a whole cast (gigabytes
/// of vertices) is never in memory twice.
struct Ribbons<F: FnMut(&[RibbonVertex], &[u32])> {
    most: usize,
    vertices: Vec<RibbonVertex>,
    indices: Vec<u32>,
    emit: F,
}

impl<F: FnMut(&[RibbonVertex], &[u32])> Ribbons<F> {
    fn new(most: usize, emit: F) -> Self {
        Self {
            most: most.max(3),
            vertices: Vec::new(),
            indices: Vec::new(),
            emit,
        }
    }

    /// Hands over the chunk being filled, if it holds anything.
    fn flush(&mut self) {
        if !self.indices.is_empty() {
            (self.emit)(&self.vertices, &self.indices);
        }
        self.vertices.clear();
        self.indices.clear();
    }

    /// Adds a mesh's curves. `indices` are triangles into `vertices`. A mesh that fits a
    /// chunk stays whole; a larger one is split between triangles.
    fn add(&mut self, vertices: impl ExactSizeIterator<Item = RibbonVertex>, indices: &[u32]) {
        let count = vertices.len();
        if count <= self.most {
            if self.vertices.len() + count > self.most {
                self.flush();
            }
            let base = self.vertices.len() as u32;
            self.vertices.extend(vertices);
            self.indices.extend(indices.iter().map(|i| i + base));
            return;
        }
        let vertices: Vec<RibbonVertex> = vertices.collect();
        // Where each vertex went, and in which chunk (counted in `chunk`) that was.
        let mut placed = vec![(usize::MAX, 0u32); count];
        let mut chunk = 0;
        for triangle in indices.as_chunks::<3>().0 {
            let new = triangle.iter().filter(|&&i| placed[i as usize].0 != chunk).count();
            if self.vertices.len() + new > self.most {
                self.flush();
                chunk += 1;
            }
            for &i in triangle {
                if placed[i as usize].0 != chunk {
                    placed[i as usize] = (chunk, self.vertices.len() as u32);
                    self.vertices.push(vertices[i as usize]);
                }
                self.indices.push(placed[i as usize].1);
            }
        }
    }
}

fn add_curves_and_points<F: FnMut(&[RibbonVertex], &[u32])>(
    mesh: &GpuMesh,
    m: &Mat4,
    scale: f32,
    tint: Vec3,
    sprites: &mut Vec<SpriteRaw>,
    keep: f32,
    ribbons: &mut Ribbons<F>,
) {
    sprites.extend(mesh.sprites.iter().map(|s| SpriteRaw {
        centre: m.transform_point3(s.position).extend(s.radius * scale).to_array(),
        color: (s.color * tint.extend(1.0)).to_array(),
        glow: s.glow.extend(0.0).to_array(),
    }));
    if mesh.curve_vertices == 0 {
        return;
    }
    let mut indices: Vec<u32> = Vec::new();
    points_and_curves(&mesh.geometry, keep, |curve| {
        let vertices = curve.iter().map(|v| {
            let p = m.transform_point3(Vec3::new(v.position[0], v.position[1], v.position[2]));
            let t = m
                .transform_vector3(Vec3::new(v.tangent[0], v.tangent[1], v.tangent[2]))
                .normalize_or_zero();
            RibbonVertex {
                position: p.extend(v.position[3] * scale).to_array(),
                tangent: t.extend(v.tangent[3]).to_array(),
                color: [
                    v.color[0] * tint.x,
                    v.color[1] * tint.y,
                    v.color[2] * tint.z,
                    v.color[3],
                ],
                glow: v.glow,
            }
        });
        // Two triangles between each pair of points and the next.
        indices.clear();
        for v in (2..curve.len() as u32).step_by(2) {
            indices.extend_from_slice(&[v - 2, v - 1, v, v, v - 1, v + 1]);
        }
        ribbons.add(vertices, &indices);
    });
}

#[cfg(test)]
mod patch_tests {
    use super::*;
    use crate::cull::{Culling, Lens, Selection, Stock, select};

    #[test]
    fn root_shade_requires_a_layered_turf_grid() {
        let uv: Vec<_> = (0..25)
            .map(|i| Vec2::new((i % 5) as f32, (i / 5) as f32) / 4.0)
            .collect();
        let mut geo = Geometry::from_points(uv.iter().map(|p| Vec3::new(p.x, 0.0, p.y) * 4.0).collect());
        for i in (0..20).filter(|i| i % 5 != 4) {
            geo.add_polygon(&[i, i + 5, i + 6, i + 1]);
        }
        geo.points_mut().set(names::UV, uv).unwrap();
        geo.points_mut().set(names::N, vec![Vec3::Y; 25]).unwrap();
        geo.points_mut().set(names::CD, vec![Vec3::ONE; 25]).unwrap();
        geo.prims_mut().set_constant_str(names::MATERIAL, "grass");
        let mut turf = Material::named("grass");
        turf.roughness = 0.95;
        turf.sheen = 0.016;
        turf.pattern = Some(wurld_core::material::PatternLayer {
            pattern: Pattern::Stripes {
                direction: Vec3::X,
                width: 3.0,
                duty: 0.5,
            },
            space: PatternSpace::World,
            color: Vec3::ONE,
            roughness: 0.95,
            bump: 0.0,
        });
        geo.materials.insert("grass".into(), Arc::new(turf));
        assert!(!turf_grid(&geo)); // A plain subdivided prop.
        geo.points_mut().set("slope", vec![0.0f32; 25]).unwrap();
        assert!(turf_grid(&geo));
        let mut mixed = wurld_core::StrColumn::constant(geo.num_prims(), "grass");
        mixed.set(8, "paving");
        geo.prims_mut().insert(names::MATERIAL, mixed.into_column()).unwrap();
        assert!(!turf_grid(&geo));
        geo.prims_mut().set_constant_str(names::MATERIAL, "grass");
        geo.points_mut().set("inside", vec![1.0f32; 25]).unwrap();
        assert!(!turf_grid(&geo)); // Draped paths also have scalar attributes.
        geo.points_mut().remove("inside");
        geo.points_mut().get_mut::<Vec2>(names::UV).unwrap()[5].x = 0.1;
        assert!(!turf_grid(&geo));
    }

    #[test]
    fn root_shade_crosses_bins_but_not_terraces_and_does_not_stack() {
        let at = |x, y| Vertex {
            position: [x, y, 0.0],
            normal: Vec3::Y.to_array(),
            color: [1.0; 3],
        };
        let mut vertices = [
            at(0.0, 0.0),
            at(5.0, 0.0),
            at(6.0, 0.0),
            at(7.0, 0.0),
            at(6.0, 1.0),
            at(12.0, 0.0),
        ];
        let mut single = vertices;
        let bounds = Aabb {
            min: Vec3::ZERO,
            max: Vec3::new(12.0, 1.0, 0.0),
        };
        let root = Crown::new([6.0, 0.0, 0.0, 12.0]);
        shade_roots(&mut single, bounds, &[root]);
        shade_roots(&mut vertices, bounds, &[root, root]);
        assert_eq!(vertices.map(|v| v.color), single.map(|v| v.color));
        assert_eq!(vertices[1].color, vertices[3].color);
        assert!(vertices[2].color[1] < vertices[1].color[1] && vertices[1].color[1] < 1.0);
        assert!(vertices[2].color[1] > 0.25 && vertices[2].color[1] < vertices[2].color[0]);
        for i in [0, 4, 5] {
            assert_eq!(vertices[i].color, [1.0; 3]);
        }
    }

    #[test]
    fn keep_the_seams_of_sparsely_placed_rigid_assemblies() {
        assert!(!simplify_repeated(5, 14_000, 9));
        // A row of pennants must remain opaque in the light projection.
        // Clustering the thin sheets can turn their folds into holes.
        assert!(!simplify_repeated(18, 2_000, 4));
        assert!(simplify_repeated(18, 6_000, 4));
        assert!(simplify_repeated(5, 14_000, 1));
        assert!(simplify_repeated(5, 90_000, 9));
        assert!(simplify_repeated(500, 120, 9));
    }

    #[test]
    fn patches_preserve_every_triangle_and_its_material() {
        let mut mesh = TriMesh {
            materials: vec!["stone".into(), "grass".into()],
            ..Default::default()
        };
        for z in 0..=96 {
            for x in 0..=96 {
                mesh.positions.push(Vec3::new(x as f32, 0.0, z as f32));
                mesh.normals.push(Vec3::Y);
                if x < 96 && z < 96 {
                    let a = z * 97 + x;
                    mesh.indices.extend([[a, a + 97, a + 1], [a + 1, a + 97, a + 98]]);
                    mesh.tri_material.extend([0, 1]);
                }
            }
        }
        // This one crosses every bin in the X direction.
        mesh.indices.push([0, 97, 96]);
        mesh.tri_material.push(1);
        let mut patches = Vec::new();
        let (vertices, indices, parts) = vertices_and_indices(&mesh, Some(&mut patches));
        assert_eq!(vertices.len(), mesh.positions.len());
        assert_eq!(parts.len(), 2);
        for (i, part) in parts.iter().enumerate() {
            assert_eq!(part.material, mesh.materials[i]);
            let mut wanted: Vec<_> = mesh
                .indices
                .iter()
                .zip(&mesh.tri_material)
                .filter_map(|(&tri, &m)| (m as usize == i).then_some(tri))
                .collect();
            let mut got = indices[part.indices.start as usize..part.indices.end as usize]
                .as_chunks::<3>()
                .0
                .to_vec();
            wanted.sort_unstable();
            got.sort_unstable();
            assert_eq!(got, wanted);
        }
        assert!(patches.len() > parts.len());
        let mut end = 0;
        for patch in patches {
            assert_eq!(patch.indices.start, end);
            end = patch.indices.end;
            for i in patch.indices {
                let p = mesh.positions[indices[i as usize] as usize];
                assert!(p.cmpge(patch.bounds.min).all() && p.cmple(patch.bounds.max).all());
            }
        }
        assert_eq!(end as usize, indices.len());
    }

    #[test]
    fn mixed_fixed_mesh_keeps_each_pane_once_and_removes_hidden_solids() {
        let mut geometry = Geometry::new();
        let mut mesh = TriMesh {
            materials: vec!["block".into(), "window".into(), "metal".into(), "pane".into()],
            positions: vec![
                Vec3::new(0.0, 0.0, 0.5),
                Vec3::new(0.1, 0.0, 0.5),
                Vec3::new(0.0, 0.1, 0.5),
                Vec3::new(4.0, 0.0, 0.5),
                Vec3::new(4.1, 0.0, 0.5),
                Vec3::new(4.0, 0.1, 0.5),
            ],
            normals: vec![Vec3::Z; 6],
            ..Default::default()
        };
        for (i, name) in mesh.materials.iter().enumerate() {
            let mut m = Material::named(name);
            m.shell = i == 1;
            if i == 3 {
                m.transmission = 0.8;
            }
            geometry.materials.insert(name.clone(), Arc::new(m));
        }
        // Two hidden walls longer than the gap worth joining. Glass
        // stays intact, even off camera and across many patch lengths.
        for i in 0..4096 {
            mesh.indices.extend([
                if i < 256 { [0, 1, 2] } else { [3, 4, 5] },
                if i % 2 == 0 { [3, 4, 5] } else { [4, 5, 3] },
                [3, 4, 5],
                [4, 5, 3],
            ]);
            mesh.tri_material.extend([0, 1, 2, 3]);
        }
        let mut patches = Vec::new();
        let (_, indices, parts) = fixed_indices(&mesh, &geometry, &mut patches);
        assert_eq!(indices, vertices_and_indices(&mesh, None).1);
        let parts = parts
            .into_iter()
            .enumerate()
            .map(|(i, part)| DrawPart {
                indices: part.indices,
                leaf_print: false,
                material: MaterialSlot {
                    transmissive: i % 2 == 1,
                    ..Default::default()
                },
            })
            .collect();
        let mut draw = MeshDraw {
            mesh: 0,
            grass_end: 0.0,
            triangles: mesh.indices.len() as u32,
            parts,
            instances: vec![InstanceRaw {
                rows: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
                ..InstanceRaw::zeroed()
            }],
            places: vec![[0.0; 4]],
            chunks: vec![Chunk {
                first: 0,
                count: 1,
                sphere: Vec4::new(2.0, 0.0, 0.5, 3.0),
                instance_radius: 3.0,
                instance_reach: 6.0,
                thin: 0.0,
                ranks: [0.0, 1.0],
                children: 0..0,
            }],
            roots: vec![0],
            whole: false,
            plant: None,
            hash: 0,
        };
        let choose = |draw: &MeshDraw, lens| {
            let stock = [Stock {
                draw,
                levels: &[],
                patches: &patches,
            }];
            let view = Culling {
                matrix: Mat4::IDENTITY,
                lens,
                eye: Vec3::ZERO,
                pixels: 100.0,
                budget: 0,
                limit: 0,
                finest: 1.0,
                coarsest: 0.1,
                margin: [0.0; 2],
                film: None,
            };
            let mut out = Selection::default();
            select(&stock, &view, &mut out);
            out
        };
        for lens in [Lens::Perspective, Lens::Parallel(20.0)] {
            let out = choose(&draw, lens);
            assert_eq!(out.instances.len(), 1);
            assert_eq!(out.triangles, 256 + 2 * 4096);
            let mut solid = 0;
            let mut panes = Vec::new();
            for run in &out.runs {
                for part in &draw.parts {
                    let clipped = run.indices(part.indices.clone());
                    if clipped.is_empty() {
                        continue;
                    }
                    if part.material.transmissive {
                        panes.push(clipped);
                    } else {
                        solid += clipped.len() / 3;
                    }
                }
            }
            // The mirror and shadow passes skip these same glass ranges.
            assert_eq!(solid, 256);
            assert_eq!(panes, [draw.parts[1].indices.clone(), draw.parts[3].indices.clone()]);
        }
        // A later material override can make a previously tiled part
        // transmissive. Revert to the original single submission.
        draw.parts[0].material.transmissive = true;
        let out = choose(&draw, Lens::Perspective);
        assert_eq!(out.triangles, mesh.indices.len());
        assert_eq!(out.runs.len(), 1);
    }

    #[test]
    fn a_clipped_surface_stays_whole_under_the_budget_and_in_shadows() {
        let patch = |indices, z| Patch {
            indices,
            preserve: false,
            bounds: Aabb::new(Vec3::Z * z - Vec3::splat(0.1), Vec3::Z * z + Vec3::splat(0.1)),
        };
        let patches = [
            patch(0..12000, 0.5),
            patch(12000..15000, 1.5),
            patch(15000..16500, 0.0), // A short gap worth drawing.
            patch(16500..18000, 2.0),
            patch(18000..30000, 4.0),
            patch(30000..33000, 2.5),
            patch(33000..45000, 2.75),
        ];
        let draw = MeshDraw {
            mesh: 0,
            grass_end: 0.0,
            triangles: 15000,
            parts: Vec::new(),
            instances: vec![InstanceRaw {
                // Non-uniform scale and a quarter turn. World x is 4 - 2z.
                rows: [[0.0, 0.0, -2.0, 4.0], [0.0, 1.0, 0.0, 0.0], [0.5, 0.0, 0.0, 0.5]],
                ..InstanceRaw::zeroed()
            }],
            places: vec![[4.0, 0.0, 0.5, 0.0]],
            chunks: vec![Chunk {
                first: 0,
                count: 1,
                sphere: Vec4::new(0.0, 0.0, 0.5, 10.0),
                instance_radius: 10.0,
                instance_reach: 15.0,
                thin: 0.0,
                ranks: [0.0, 1.0],
                children: 0..0,
            }],
            roots: vec![0],
            whole: false,
            plant: None,
            hash: 0,
        };
        let stock = [Stock {
            draw: &draw,
            levels: &[],
            patches: &patches,
        }];
        for lens in [Lens::Perspective, Lens::Parallel(20.0)] {
            let mut view = Culling {
                matrix: Mat4::IDENTITY,
                lens,
                eye: Vec3::ZERO,
                pixels: 100.0,
                budget: 3000,
                limit: 3000,
                finest: 1.0,
                coarsest: 0.1,
                margin: [0.0; 2],
                film: None,
            };
            let mut out = Selection::default();
            select(&stock, &view, &mut out);
            assert_eq!(out.instances.len(), 1);
            assert_eq!(out.detail, 1.0);
            assert_eq!(out.triangles, 3000);
            assert_eq!(out.runs.len(), 2);
            assert_eq!(out.runs[0].indices(0..13500), 12000..13500);
            assert_eq!(out.runs[0].indices(13500..45000), 13500..18000);
            assert!(out.runs[1].indices(0..13500).is_empty());
            assert_eq!(out.runs[1].indices(0..45000), 30000..33000);
            // The cached view must include the next patch, even if the complete
            // terrain is now too expensive for the hard ceiling.
            view.margin[0] = 0.6;
            select(&stock, &view, &mut out);
            assert_eq!(out.triangles, 7000);
            assert_eq!(out.runs[1].indices(0..45000), 30000..45000);
        }
    }
}

#[cfg(test)]
mod plant_tests {
    use super::*;
    use crate::cull::{Culling, Lens, Selection, Stock, select};
    use crate::lod::Level;

    #[test]
    fn streamed_grass_preserves_static_plants_and_returns_to_the_same_slope() {
        let mut slope = Geometry::from_points(vec![
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 4.0),
            Vec3::new(4.0, 1.0, 4.0),
            Vec3::new(4.0, 1.0, 0.0),
        ]);
        slope.add_polygon(&[0, 1, 2, 3]);
        slope.points_mut().set("turf_density", vec![1.0f32; 4]).unwrap();
        let mut tuft = Geometry::from_points(vec![-0.1 * Vec3::X, 0.1 * Vec3::X, 0.04 * Vec3::Y]);
        tuft.add_polygon(&[0, 1, 2]);
        tuft.attribs_mut(AttribClass::Detail)
            .set("grass_blade_points", vec![3i32])
            .unwrap();
        let meshes = [Arc::new(slope), Arc::new(tuft)];
        let mesh = |key: usize| (&meshes[key], 0.11);
        let mut original = InstanceRaw {
            rows: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
            ..InstanceRaw::zeroed()
        };
        let mut draws = [0, 1].map(|key| MeshDraw {
            mesh: key,
            parts: vec![],
            triangles: 1,
            grass_end: if key == 0 { 0.0 } else { 15.0 },
            instances: vec![original],
            places: vec![[0.0; 4]],
            chunks: vec![],
            roots: vec![],
            whole: false,
            plant: None,
            hash: 0,
        });
        original.detail = [0.25, 15.0];
        draws[1].instances[0] = original;
        draws[1].places[0][3] = 15.0;
        let mut grass = crate::grass::Grass::default();
        grass.configure(&draws, mesh, 100_000);
        let here = Vec3::new(2.0, 1.5, 2.0);
        grass.update(&mut draws, here, 1.0, None);
        let local = draws[1].instances.clone();
        assert_eq!(local.len(), 1 + 16 * 16);
        for tuft in &local[1..] {
            let [x, y, z, height] = tuft.anchor;
            assert!((0.0..4.0).contains(&x) && (0.0..4.0).contains(&z));
            assert!((y - x * 0.25).abs() < 1e-6 && height > 0.0);
            assert!((tuft.rows[0][1] + 0.25 * tuft.rows[1][1]).abs() < 1e-6);
            assert!((6.0..=12.0).contains(&tuft.detail[1]));
        }
        // The slope is far outside either end of this shot. The middle
        // passes over it. All its roots must be present throughout, even
        // when the first subframe requested is at the end of the take.
        let places = draws[1].places.clone();
        let path = [Vec3::new(-35.0, 1.5, 2.0), here, Vec3::new(48.0, 1.5, 2.0)].map(|position| wurld_core::Camera {
            position,
            ..Default::default()
        });
        let rail = crate::cull::FilmRail::new(&path);
        grass.update(&mut draws, path[2].position, 1.0, rail);
        assert_eq!(draws[1].instances, local);
        assert_eq!(draws[1].grass_end, 20.0);
        grass.update(&mut draws, path[0].position, 1.0, rail);
        assert_eq!(draws[1].instances, local);
        for (old, new) in places.iter().zip(&draws[1].places) {
            assert_eq!(&old[..3], &new[..3]);
            assert_eq!(new[3], old[3] * (4.0 / 3.0));
        }
        grass.update(&mut draws, here, 1.0, None);
        assert_eq!(draws[1].places, places);
        assert_eq!(draws[1].grass_end, 15.0);
        // Cross the cache boundary and expand the travel margin. Every
        // overlapping root retains its original transform, tint and rank.
        grass.update(&mut draws, Vec3::new(4.1, 1.5, 2.0), 4.0, None);
        assert_eq!(draws[1].instances, local);
        grass.update(&mut draws, Vec3::splat(90.0), 15.0, None);
        assert_eq!(draws[1].instances, [original]);
        assert!(draws[1].chunks.is_empty() && draws[1].roots.is_empty());
        grass.update(&mut draws, here, 1.0, None);
        assert_eq!(draws[1].instances, local);
        assert_eq!(draws[1].places.len(), local.len());
        let mut selection = Selection::default();
        let stock = [Stock {
            draw: &draws[1],
            levels: &[],
            patches: &[],
        }];
        let view = Culling {
            matrix: Mat4::ZERO,
            lens: Lens::Perspective,
            eye: here,
            pixels: 600.0,
            budget: 0,
            limit: 0,
            finest: 1.0,
            coarsest: 0.1,
            margin: [1.0, 0.1],
            film: None,
        };
        select(&stock, &view, &mut selection);
        assert_eq!(selection.triangles, 256);
        assert!(selection.instances.iter().all(|at| at.detail[0] < 0.0));
        grass.update(&mut draws, path[2].position, 1.0, rail);
        let stock = [Stock {
            draw: &draws[1],
            levels: &[],
            patches: &[],
        }];
        for lens in [Lens::Perspective, Lens::Parallel(64.0)] {
            let mut first = None;
            for camera in &path {
                let at = Culling {
                    lens,
                    eye: camera.position,
                    film: rail,
                    ..view
                };
                select(&stock, &at, &mut selection);
                assert_eq!(selection.triangles, 256);
                let first = first.get_or_insert_with(|| selection.instances.clone());
                assert_eq!(*first, selection.instances);
            }
        }
    }

    #[test]
    fn only_flexing_leaf_materials_get_shoot_prints() {
        let mut shoot = Geometry::from_points(vec![Vec3::ZERO, Vec3::X, Vec3::Y]);
        shoot.materials.insert(
            "leaf".into(),
            Arc::new(Material {
                double_sided: true,
                subsurface: 0.45,
                ..Default::default()
            }),
        );
        shoot.materials.insert("twig".into(), Arc::new(Material::default()));
        assert!(!leaf_print(&shoot, "leaf"));
        shoot.points_mut().set("flex", vec![0.0f32, 0.2, 1.0]).unwrap();
        assert!(leaf_print(&shoot, "leaf"));
        assert!(!leaf_print(&shoot, "twig"));
        assert!(!leaf_print(&shoot, "unknown"));
        shoot
            .attribs_mut(AttribClass::Detail)
            .set("grass_blade_points", vec![3i32])
            .unwrap();
        assert!(!leaf_print(&shoot, "leaf"));
    }

    #[test]
    fn grass_marker_follows_the_packed_clump_but_never_a_merged_mesh() {
        let mut tuft = Geometry::from_points(vec![-0.1 * Vec3::X, 0.1 * Vec3::X, 0.04 * Vec3::Y]);
        tuft.add_polygon(&[0, 1, 2]);
        tuft.attribs_mut(AttribClass::Detail)
            .set("grass_blade_points", vec![3i32])
            .unwrap();
        let mut lawn = Geometry::new();
        let id = lawn.instances.add_prototype(Arc::new(tuft.clone()));
        lawn.instances.push(id, Mat4::IDENTITY);
        lawn.transform(&Mat4::from_scale(Vec3::new(1.0, 2.0, 1.0)));
        let mut root = Geometry::new();
        root.merge(&lawn).unwrap();
        let flat = Arc::new(root).flatten();
        let mesh = wood_for_later(&flat.meshes[0]);
        let blade = blade_height(&mesh.geometry);
        let (raw, places, chunks, roots) = build_chunks(&mesh, &[0], &flat.instances, &[[0.0; 4]], 10, blade);
        let end = grass_end(0.08, 0.0);
        assert_eq!(raw[0].detail, [0.0, end]);
        assert!(grass_end(0.08, 0.9) < end);
        let mut merged = tuft.clone();
        merged.merge(&tuft).unwrap();
        assert_eq!(blade_height(&merged), 0.0);
        tuft.merge(&Geometry::from_points(vec![Vec3::Y])).unwrap();
        assert_eq!(blade_height(&tuft), 0.0);

        let draw = MeshDraw {
            mesh: 0,
            grass_end: end,
            triangles: 1,
            parts: Vec::new(),
            instances: raw,
            places,
            chunks,
            roots,
            whole: false,
            plant: None,
            hash: 0,
        };
        let stock = [Stock {
            draw: &draw,
            levels: &[],
            patches: &[],
        }];
        for lens in [Lens::Perspective, Lens::Parallel(40.0)] {
            let mut view = Culling {
                matrix: Mat4::ZERO,
                lens,
                eye: Vec3::Z * (end + 0.5),
                pixels: 600.0,
                budget: 0,
                limit: 0,
                finest: 1.0,
                coarsest: 0.1,
                margin: [0.0; 2],
                film: None,
            };
            let mut out = Selection::default();
            select(&stock, &view, &mut out);
            assert!(out.instances.is_empty());
            // A cached camera can move into the last half metre of the fade.
            view.margin[0] = 1.0;
            select(&stock, &view, &mut out);
            assert_eq!(out.instances[0].detail, [-1.0, end]);
            view.eye = Vec3::Z * (end + 4.0);
            select(&stock, &view, &mut out);
            assert!(out.instances.is_empty());
        }
    }

    // Three trees in one Morton cell. The middle one is in the transition between
    // the other two. A non-zero pose number must never become a GPU fade distance.
    fn trees(lens: Lens, detail: f32, limit: usize, standalone: bool) -> Selection {
        let mut chunks = Vec::new();
        let mut instances = Vec::new();
        for z in [3.0, 0.0, -3.0] {
            chunks.push(Chunk {
                first: instances.len() as u32,
                count: 1,
                sphere: Vec4::new(0.0, 0.0, z, 1.0),
                instance_radius: 1.0,
                instance_reach: 2.0,
                thin: 0.0,
                ranks: [0.0, 1.0],
                children: 0..0,
            });
            instances.push(InstanceRaw {
                anchor: [0.0, -1.0, z, 2.0],
                tint: [1.0; 4],
                ..InstanceRaw::zeroed()
            });
        }
        chunks.push(Chunk {
            count: 3,
            sphere: Vec4::W * 4.0,
            children: 0..3,
            ..chunks[0].clone()
        });
        let draw = MeshDraw {
            mesh: 0,
            grass_end: 0.0,
            triangles: 4,
            parts: Vec::new(),
            instances,
            places: Vec::new(),
            chunks,
            roots: vec![3],
            whole: true,
            plant: (!standalone).then(|| Plant {
                poses: vec![(Arc::new(Geometry::new()), None); 2],
                sprays: Vec::new(),
            }),
            hash: 0,
        };
        let levels = [(48.0, 0..12), (10.0, 12..18)].map(|(pixels, indices)| Level {
            pixels,
            indices,
            parts: Vec::new(),
        });
        let view = Culling {
            matrix: Mat4::ZERO,
            lens,
            eye: Vec3::Z * 19.0,
            pixels: 100.0,
            budget: 0,
            limit,
            finest: detail,
            coarsest: detail,
            margin: [0.0; 2],
            film: None,
        };
        let mut out = Selection::default();
        select(
            &[Stock {
                draw: &draw,
                levels: if standalone { &levels[1..] } else { &levels },
                patches: &[],
            }],
            &view,
            &mut out,
        );
        out
    }

    #[test]
    fn splitting_a_cell_preserves_each_shoot_and_its_budget() {
        let geo = Arc::new(Geometry::from_points(vec![-Vec3::X, Vec3::X]));
        let mut mesh = wood_for_later(&geo);
        mesh.triangles = 4096;
        mesh.levels.push(Level {
            pixels: crate::lod::PRINT_PIXELS,
            indices: 0..6,
            parts: Vec::new(),
        });
        // Three neighbouring sprays project to 50, 105 and 125 pixels.
        // One print, one pair and one full shoot fit the triangle target.
        let instances = [0.5, 1.05, 1.25].map(|width| wurld_core::FlatInstance {
            transform: Mat4::from_scale(Vec3::new(0.4, width, 0.25)),
            tint: Vec3::ONE,
            mesh: 0,
            id: -1,
        });
        let (instances, places, chunks, roots) = build_chunks(&mesh, &[0, 1, 2], &instances, &[[0.0; 4]; 3], 3, 0.0);
        assert_eq!(roots, [3]);
        let mut draw = MeshDraw {
            mesh: 0,
            grass_end: 0.0,
            triangles: mesh.triangles,
            parts: Vec::new(),
            instances,
            places,
            chunks,
            roots,
            whole: false,
            plant: None,
            hash: 0,
        };
        let choose = |draw: &MeshDraw| {
            let view = Culling {
                matrix: Mat4::ZERO,
                lens: Lens::Perspective,
                eye: 10.0 * Vec3::Z,
                pixels: 500.0,
                budget: 8196,
                limit: 8196,
                finest: 1.0,
                coarsest: 0.25,
                margin: [1.0, 0.0],
                film: None,
            };
            let mut out = Selection::default();
            let stock = Stock {
                draw,
                levels: &mesh.levels,
                patches: &[],
            };
            select(&[stock], &view, &mut out);
            out
        };
        let grouped = choose(&draw);
        assert_eq!(grouped.detail, 1.0);
        assert_eq!(grouped.triangles, 8196);
        assert_eq!(grouped.instances.len(), 4);
        assert_eq!(grouped.runs[0].count, 2);
        assert_eq!(grouped.runs[1].count, 2);
        draw.roots = vec![0, 1, 2];
        let split = choose(&draw);
        assert_eq!(grouped.detail, split.detail);
        assert_eq!(grouped.runs, split.runs);
        assert_eq!(grouped.instances, split.instances);
        assert_eq!(grouped.travel, split.travel);
    }

    #[test]
    fn a_flattened_crown_still_casts_across_the_outer_split() {
        // A rare tree's shoots have their own draw, with no parent
        // crown in the GPU scene. Each casts just one outer-map texel.
        let draw = MeshDraw {
            mesh: 0,
            grass_end: 0.0,
            triangles: 300,
            parts: Vec::new(),
            instances: vec![InstanceRaw::zeroed()],
            places: vec![[0.0, 0.0, 0.0, 1.0]],
            chunks: vec![Chunk {
                first: 0,
                count: 1,
                sphere: Vec4::W,
                instance_radius: 1.0,
                instance_reach: 1.0,
                thin: 0.0,
                ranks: [0.0, 1.0],
                children: 0..0,
            }],
            roots: vec![0],
            whole: false,
            plant: None,
            hash: 0,
        };
        let levels = [Level {
            pixels: crate::lod::PRINT_PIXELS,
            indices: 0..6,
            parts: Vec::new(),
        }];
        let choose = |lens, pixels, levels: &[Level]| {
            let stock = [Stock {
                draw: &draw,
                levels,
                patches: &[],
            }];
            let view = Culling {
                lens,
                pixels,
                eye: 200.0 * Vec3::Z,
                matrix: Mat4::ZERO,
                budget: 0,
                limit: 0,
                finest: 1.0,
                coarsest: 0.1,
                margin: [0.0; 2],
                film: None,
            };
            let mut selection = Selection::default();
            select(&stock, &view, &mut selection);
            selection.triangles
        };
        for pixels in [40.0, 720.0] {
            assert_eq!(choose(Lens::Parallel(3.0), pixels, &levels), 2);
            assert_eq!(choose(Lens::Parallel(0.5), pixels, &levels), 2);
            assert_eq!(choose(Lens::Parallel(0.49), pixels, &levels), 0);
            assert_eq!(choose(Lens::Parallel(0.5), pixels, &[]), 0);
        }
        assert_eq!(choose(Lens::Perspective, 40.0, &levels), 0);
        assert_eq!(choose(Lens::Perspective, 720.0, &levels), 2);
    }

    #[test]
    fn standalone_fronds_fade_from_the_original_mesh_without_merging_the_pair() {
        let out = trees(Lens::Perspective, 1.0, 0, true);
        assert_eq!(out.triangles, 12);
        assert_eq!(out.runs.len(), 2);
        assert_eq!((out.runs[0].level, out.runs[0].count), (0, 2));
        assert_eq!((out.runs[1].level, out.runs[1].count), (1, 2));
        assert!(out.runs.iter().all(|r| r.fading));
        let fades: Vec<_> = out.instances.iter().map(|i| (i.anchor[2], i.tint[3])).collect();
        assert_eq!(fades, [(3.0, 0.0), (0.0, 21.0), (0.0, -21.0), (-3.0, 0.0)]);
        for out in [
            trees(Lens::Perspective, 1.0, 8, true),
            trees(Lens::Parallel(10.0), 0.1, 0, true),
        ] {
            assert_eq!(out.instances.len(), 3);
            assert!(out.runs.iter().all(|run| !run.fading));
        }
    }

    #[test]
    fn tree_transitions_are_per_instance_and_complementary() {
        let out = trees(Lens::Perspective, 1.0, 0, false);
        assert_eq!(out.triangles, 12);
        assert_eq!(out.runs.len(), 2);
        assert!(out.runs.iter().all(|r| r.fading));
        let fades: Vec<_> = out.instances.iter().map(|i| (i.anchor[2], i.tint[3])).collect();
        assert_eq!(fades, [(3.0, 0.0), (0.0, 21.0), (0.0, -21.0), (-3.0, 0.0)]);
    }

    #[test]
    fn a_crowded_shadow_map_keeps_all_casting_trees_while_they_fit() {
        let lens = Lens::Parallel(10.0);
        for limit in [12, 10, 8, 6] {
            let out = trees(lens, 0.1, limit, false);
            // Three four-triangle crowns, each with a two-triangle alternative.
            assert_eq!(out.triangles, limit);
            assert_eq!(out.instances.len(), 3);
            assert!(out.runs.iter().all(|r| !r.fading));
            let mut roots: Vec<_> = out.instances.iter().map(|i| i.anchor[2] as i32).collect();
            roots.sort_unstable();
            assert_eq!(roots, [-3, 0, 3]);
            assert_eq!(out.runs, trees(lens, 0.1, limit, false).runs);
        }
        // Only the final ceiling can make a whole tree disappear.
        let short = trees(lens, 0.1, 5, false);
        assert_eq!(short.instances.len(), 2);
        assert_eq!(short.triangles, 4);
    }

    #[test]
    fn ceilings_and_shadow_views_keep_complete_trees() {
        let limited = trees(Lens::Perspective, 1.0, 8, false);
        assert_eq!(limited.triangles, 8);
        let shadows = trees(Lens::Parallel(10.0), 0.1, 0, false);
        assert_eq!(shadows.triangles, 12);
        for out in [limited, shadows] {
            assert_eq!(out.instances.len(), 3);
            assert!(out.runs.iter().all(|r| !r.fading));
            assert!(out.instances.iter().all(|i| i.tint[3] == 0.0));
        }
    }
}

#[cfg(test)]
mod ribbon_tests {
    use super::*;

    fn vertex(i: usize) -> RibbonVertex {
        RibbonVertex {
            position: [i as f32, 0.0, 0.0, 1.0],
            tangent: [0.0; 4],
            color: [0.0; 4],
            glow: [0.0; 4],
        }
    }

    /// The triangles of a ribbon along `count` vertices, as a strip.
    fn strip(count: u32) -> Vec<u32> {
        (0..count - 2).flat_map(|i| [i, i + 1, i + 2]).collect()
    }

    /// Adds meshes of `sizes` vertices to chunks of at most 10; returns every triangle as
    /// the x of its three corners, and the first indices of each chunk.
    fn chunked(sizes: &[usize]) -> (Vec<[u32; 3]>, Vec<Vec<u32>>) {
        let mut triangles = Vec::new();
        let mut chunks = Vec::new();
        let mut ribbons = Ribbons::new(10, |vertices: &[RibbonVertex], indices: &[u32]| {
            assert!(vertices.len() <= 10);
            for t in indices.as_chunks::<3>().0 {
                triangles.push([0, 1, 2].map(|c| vertices[t[c] as usize].position[0] as u32));
            }
            chunks.push(indices[..3].to_vec());
        });
        for &size in sizes {
            ribbons.add((0..size).map(vertex), &strip(size as u32));
        }
        ribbons.flush();
        drop(ribbons);
        (triangles, chunks)
    }

    #[test]
    fn curves_are_split_over_buffers_without_losing_a_triangle() {
        // Meshes that fit stay whole, each in a chunk with room for it.
        let (triangles, chunks) = chunked(&[6, 6, 6]);
        assert_eq!((triangles.len(), chunks.len()), (12, 3));
        assert_eq!(chunks[1], [0, 1, 2]);

        // A mesh larger than a chunk is cut between triangles; shared corners are repeated.
        let (triangles, chunks) = chunked(&[4, 25]);
        assert!(chunks.len() >= 3);
        let mut expected: Vec<[u32; 3]> = strip(4).as_chunks::<3>().0.to_vec();
        expected.extend_from_slice(strip(25).as_chunks::<3>().0);
        assert_eq!(triangles, expected);
    }
}
