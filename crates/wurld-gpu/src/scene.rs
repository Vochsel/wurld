//! The GPU copy of a [`Scene`]: meshes keyed by the identity of their
//! geometry, instances grouped by mesh, materials, water, particles and ribbons.

use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use wurld_core::material::Fibre;
use wurld_core::math::{exp, ln};
use wurld_core::{
    Aabb, AttribClass, Environment, Geometry, Light, Mat4, Material, Pattern, PatternSpace, PrimKind, Scene, Vec3,
    Vec4, names,
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

/// An instance: the first three rows of its transform, and a tint.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, PartialEq)]
pub(crate) struct InstanceRaw {
    pub rows: [[f32; 4]; 3],
    pub tint: [f32; 4],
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

fn material_uniform(material: &Material) -> MaterialUniform {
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
    _keep: Arc<Geometry>,
    pub buffers: Option<(wgpu::Buffer, wgpu::Buffer)>,
    pub parts: Vec<Part>,
    pub centre: Vec3,
    pub radius: f32,
    pub triangles: u32,
    sprites: Vec<LocalSprite>,
    ribbon_vertices: Vec<RibbonVertex>,
    ribbon_indices: Vec<u32>,
    last_used: u64,
}

/// A mesh part with its material resolved.
pub(crate) struct DrawPart {
    pub indices: Range<u32>,
    /// Byte offset of the material in the material buffer.
    pub material_offset: u32,
    pub double_sided: bool,
}

/// A run of neighbouring instances in a draw's buffer, culled as one. Inside
/// a chunk the instances are in random order, so drawing the first few is a
/// fair thinning of the whole chunk.
#[derive(Clone, Copy)]
pub(crate) struct Chunk {
    pub first: u32,
    pub count: u32,
    /// Bounding sphere of the chunk's instances: centre and radius.
    pub sphere: Vec4,
    /// Radius of the largest instance in the chunk.
    pub instance_radius: f32,
}

/// All instances of one mesh, in a buffer of their own that is kept between
/// scenes for as long as the instances stay the same.
pub(crate) struct MeshDraw {
    pub mesh: usize,
    pub parts: Vec<DrawPart>,
    pub triangles: u32,
    pub buffer: wgpu::Buffer,
    pub chunks: Vec<Chunk>,
    pub count: u32,
    /// Hash of the instances the buffer was built from.
    hash: u64,
}

pub(crate) struct GpuWater {
    pub vertex: wgpu::Buffer,
    pub index: wgpu::Buffer,
    pub count: u32,
    pub bind_group: wgpu::BindGroup,
}

/// What the last [`GpuScene::set`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UploadStats {
    pub meshes: usize,
    pub meshes_uploaded: usize,
    pub instances: usize,
    /// Placements in the scene before thinning to the budget.
    pub placed: u64,
    pub materials: usize,
    pub materials_uploaded: bool,
    /// Instance buffers written; the rest were reused.
    pub instance_buffers_uploaded: usize,
}

pub(crate) struct GpuScene {
    meshes: HashMap<usize, GpuMesh>,
    generation: u64,
    pub draws: Vec<MeshDraw>,
    pub bounds: Aabb,
    material_stride: u32,
    material_data: Vec<u8>,
    material_buffer: wgpu::Buffer,
    pub material_bind_group: wgpu::BindGroup,
    pub water: Vec<GpuWater>,
    pub sprites: Option<(wgpu::Buffer, u32)>,
    pub ribbons: Option<(wgpu::Buffer, wgpu::Buffer, u32)>,
    pub environment: Environment,
    pub lights: Vec<Light>,
    /// Changes whenever the instances do, so views know to cull again.
    pub instance_version: u64,
    pub stats: UploadStats,
}

fn material_bind_group(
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
    pub fn new(device: &wgpu::Device, material_layout: &wgpu::BindGroupLayout) -> Self {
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
            generation: 0,
            draws: Vec::new(),
            bounds: Aabb::EMPTY,
            material_stride: stride,
            material_data: Vec::new(),
            material_buffer,
            material_bind_group,
            water: Vec::new(),
            sprites: None,
            ribbons: None,
            environment: Environment::default(),
            lights: Vec::new(),
            instance_version: 0,
            stats: UploadStats::default(),
        }
    }

    pub fn mesh(&self, key: usize) -> &GpuMesh {
        &self.meshes[&key]
    }

    pub fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material_layout: &wgpu::BindGroupLayout,
        water_layout: &wgpu::BindGroupLayout,
        scene: &Scene,
        instance_budget: usize,
    ) {
        self.generation += 1;
        self.environment = scene.environment;
        self.lights = scene.lights.clone();
        let mut stats = UploadStats::default();

        // Materials: slot 0 is the default, then the scene's in name order.
        let stride = self.material_stride as usize;
        let mut slots: HashMap<&str, (u32, bool)> = HashMap::new();
        let mut data = vec![0u8; stride * (scene.materials.len() + 1)];
        let default = Material::default();
        let all = std::iter::once(("", &default)).chain(scene.materials.iter().map(|(k, v)| (k.as_str(), &**v)));
        for (slot, (name, material)) in all.enumerate() {
            let bytes = material_uniform(material);
            data[slot * stride..slot * stride + size_of::<MaterialUniform>()]
                .copy_from_slice(bytemuck::bytes_of(&bytes));
            slots.insert(name, ((slot * stride) as u32, material.double_sided));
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
        stats.placed = flat.placed;
        let mut keys = Vec::with_capacity(flat.meshes.len());
        for geometry in &flat.meshes {
            let key = Arc::as_ptr(geometry) as usize;
            let generation = self.generation;
            let mesh = self.meshes.entry(key).or_insert_with(|| {
                stats.meshes_uploaded += 1;
                upload_mesh(device, geometry)
            });
            mesh.last_used = generation;
            keys.push(key);
        }
        self.meshes.retain(|_, mesh| mesh.last_used == self.generation);
        stats.meshes = self.meshes.len();

        // Instances, grouped by mesh. A draw whose instances are the same
        // as last time keeps its buffer.
        let mut order: Vec<u32> = (0..flat.instances.len() as u32).collect();
        order.sort_by_key(|&i| flat.instances[i as usize].mesh);
        let mut old: HashMap<usize, MeshDraw> = self.draws.drain(..).map(|d| (d.mesh, d)).collect();
        let mut draws: Vec<MeshDraw> = Vec::new();
        let mut bounds = Aabb::EMPTY;
        let mut sprites: Vec<SpriteRaw> = Vec::new();
        let mut ribbon_vertices: Vec<RibbonVertex> = Vec::new();
        let mut ribbon_indices: Vec<u32> = Vec::new();
        let mut changed = false;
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
            if !mesh.sprites.is_empty() || !mesh.ribbon_indices.is_empty() {
                for &i in run {
                    let instance = &flat.instances[i as usize];
                    add_curves_and_points(
                        mesh,
                        &instance.transform,
                        max_scale(&instance.transform),
                        instance.tint,
                        &mut sprites,
                        &mut ribbon_vertices,
                        &mut ribbon_indices,
                    );
                }
            }
            if mesh.buffers.is_none() {
                continue;
            }
            let (raw, chunks) = build_chunks(mesh, run, &flat.instances, limit);
            for chunk in &chunks {
                let (c, r) = (chunk.sphere.truncate(), chunk.sphere.w);
                bounds.add(c - Vec3::splat(r));
                bounds.add(c + Vec3::splat(r));
            }
            stats.instances += raw.len();
            let bytes: &[u8] = bytemuck::cast_slice(&raw);
            let mut hasher = wurld_core::StableHasher::new();
            hasher.bytes(bytes);
            let hash = hasher.finish();
            let buffer = match old.remove(&key) {
                Some(previous) if previous.hash == hash && previous.count as usize == raw.len() => previous.buffer,
                _ => {
                    changed = true;
                    stats.instance_buffers_uploaded += 1;
                    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("instances"),
                        contents: bytes,
                        usage: wgpu::BufferUsages::VERTEX,
                    })
                }
            };
            let parts = mesh
                .parts
                .iter()
                .map(|part| {
                    let (material_offset, double_sided) =
                        slots.get(part.material.as_str()).copied().unwrap_or((0, false));
                    DrawPart {
                        indices: part.indices.clone(),
                        material_offset,
                        double_sided,
                    }
                })
                .collect();
            draws.push(MeshDraw {
                mesh: key,
                parts,
                triangles: mesh.triangles,
                buffer,
                chunks,
                count: raw.len() as u32,
                hash,
            });
        }
        if changed || !old.is_empty() {
            self.instance_version += 1;
        }
        self.draws = draws;

        self.sprites = (!sprites.is_empty()).then(|| {
            for s in &sprites {
                let (c, r) = (Vec3::new(s.centre[0], s.centre[1], s.centre[2]), s.centre[3]);
                bounds.add(c - Vec3::splat(r));
                bounds.add(c + Vec3::splat(r));
            }
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("sprites"),
                contents: bytemuck::cast_slice(&sprites),
                usage: wgpu::BufferUsages::VERTEX,
            });
            (buffer, sprites.len() as u32)
        });
        self.ribbons = (!ribbon_indices.is_empty()).then(|| {
            let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ribbon vertices"),
                contents: bytemuck::cast_slice(&ribbon_vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ribbon indices"),
                contents: bytemuck::cast_slice(&ribbon_indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            (vertex, index, ribbon_indices.len() as u32)
        });

        self.water = scene
            .water
            .iter()
            .filter_map(|water| {
                let mesh = water.surface.realize().ok()?.tri_mesh();
                if mesh.indices.is_empty() {
                    return None;
                }
                for p in &mesh.positions {
                    bounds.add(*p);
                }
                let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("water vertices"),
                    contents: bytemuck::cast_slice(&mesh.positions.iter().map(|p| p.to_array()).collect::<Vec<_>>()),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                let index = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("water indices"),
                    contents: bytemuck::cast_slice(&mesh.indices),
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
                    count: mesh.indices.len() as u32 * 3,
                    bind_group,
                })
            })
            .collect();
        self.bounds = bounds;
        self.stats = stats;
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

/// Packs the instances of one mesh for the GPU: sorted along a space-filling
/// curve over the ground and cut into chunks of neighbours, each in random
/// order inside. At most `limit` instances are kept, thinned evenly.
fn build_chunks(
    mesh: &GpuMesh,
    run: &[u32],
    instances: &[wurld_core::FlatInstance],
    limit: usize,
) -> (Vec<InstanceRaw>, Vec<Chunk>) {
    struct Item {
        key: u64,
        index: u32,
        centre: Vec3,
        radius: f32,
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
            }
        })
        .collect();
    let extent = Aabb::from_points(items.iter().map(|i| &i.centre));
    let size = extent.size().max(Vec3::splat(1e-3));
    // About 128 chunks a draw, so a few hundred tests cull millions of instances.
    let chunk_size = (items.len() / 128).next_power_of_two().clamp(8, 4096);
    for (n, item) in items.iter_mut().enumerate() {
        let u = ((item.centre.x - extent.min.x) / size.x * 65535.0) as u32;
        let v = ((item.centre.z - extent.min.z) / size.z * 65535.0) as u32;
        let morton = (spread_bits(u) | (spread_bits(v) << 1)) as u64;
        item.key = (morton << 32) | n as u64;
    }
    items.sort_unstable_by_key(|i| i.key);
    let keep = (limit as f64 / items.len().max(1) as f64).min(1.0);
    let mut raw = Vec::with_capacity(((items.len() as f64 * keep) as usize).min(items.len()) + 1);
    let mut chunks = Vec::with_capacity(items.len() / chunk_size + 1);
    for (c, chunk) in items.chunks_mut(chunk_size).enumerate() {
        // A random order inside the chunk, the same on every cook.
        chunk.sort_unstable_by_key(|i| wurld_core::hash::mix32(i.index ^ (c as u32).wrapping_mul(0x9E37_79B9)));
        let kept = &chunk[..((chunk.len() as f64 * keep).ceil() as usize).clamp(1, chunk.len())];
        let centre = kept.iter().map(|i| i.centre).sum::<Vec3>() / kept.len() as f32;
        let (mut radius, mut largest) = (0.0f32, 0.0f32);
        let first = raw.len() as u32;
        for item in kept {
            radius = radius.max(item.centre.distance(centre) + item.radius);
            largest = largest.max(item.radius);
            let instance = &instances[item.index as usize];
            let t = instance.transform.transpose();
            raw.push(InstanceRaw {
                rows: [t.x_axis.to_array(), t.y_axis.to_array(), t.z_axis.to_array()],
                tint: [instance.tint.x, instance.tint.y, instance.tint.z, instance.id as f32],
            });
        }
        chunks.push(Chunk {
            first,
            count: kept.len() as u32,
            sphere: centre.extend(radius),
            instance_radius: largest,
        });
    }
    (raw, chunks)
}

fn upload_mesh(device: &wgpu::Device, geometry: &Arc<Geometry>) -> GpuMesh {
    let mesh = geometry.tri_mesh();
    // Sort triangles by material so each material is one draw.
    let mut order: Vec<u32> = (0..mesh.indices.len() as u32).collect();
    order.sort_by_key(|&t| mesh.tri_material[t as usize]);
    let mut indices: Vec<u32> = Vec::with_capacity(order.len() * 3);
    let mut parts: Vec<Part> = Vec::new();
    let mut current = u32::MAX;
    for &t in &order {
        let material = mesh.tri_material[t as usize];
        if material != current {
            current = material;
            parts.push(Part {
                indices: indices.len() as u32..indices.len() as u32,
                material: mesh.materials[material as usize].clone(),
            });
        }
        indices.extend_from_slice(&mesh.indices[t as usize]);
        parts.last_mut().expect("a part was just pushed").indices.end = indices.len() as u32;
    }
    let vertices: Vec<Vertex> = (0..mesh.positions.len())
        .map(|i| Vertex {
            position: mesh.positions[i].to_array(),
            normal: mesh.normals[i].to_array(),
            color: mesh.colors.as_ref().map_or([1.0; 3], |c| c[i].to_array()),
        })
        .collect();
    let bounds = Aabb::from_points(&mesh.positions);
    let centre = if bounds.is_empty() { Vec3::ZERO } else { bounds.centre() };
    let radius = mesh
        .positions
        .iter()
        .map(|p| p.distance_squared(centre))
        .fold(0.0, f32::max)
        .sqrt();
    let buffers = (!indices.is_empty()).then(|| {
        (
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh indices"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
        )
    });
    let (sprites, ribbon_vertices, ribbon_indices) = curves_and_points(geometry);
    GpuMesh {
        _keep: geometry.clone(),
        buffers,
        parts,
        centre,
        radius,
        triangles: indices.len() as u32 / 3,
        sprites,
        ribbon_vertices,
        ribbon_indices,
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

/// Bare points with `pscale` become particles, by the same rule as the path tracer; polylines become ribbons.
fn curves_and_points(geometry: &Geometry) -> (Vec<LocalSprite>, Vec<RibbonVertex>, Vec<u32>) {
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
    let mut indices = Vec::new();
    for prim in 0..geometry.num_prims() {
        let line = geometry.prim_points(prim);
        if geometry.prim_kind(prim) != PrimKind::Polyline || line.len() < 2 {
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
        let base = vertices.len() as u32;
        for (i, &point) in line.iter().enumerate() {
            let p = point as usize;
            let before = positions[line[i.saturating_sub(1)] as usize];
            let after = positions[line[(i + 1).min(line.len() - 1)] as usize];
            let tangent = (after - before).normalize_or_zero();
            let half = 0.5 * widths.map_or_else(|| scales.map_or(0.02, |s| s[p] * 2.0), |w| w[p]);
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
            if i > 0 {
                let v = base + i as u32 * 2;
                indices.extend_from_slice(&[v - 2, v - 1, v, v, v - 1, v + 1]);
            }
        }
    }
    let _ = AttribClass::Point;
    (sprites, vertices, indices)
}

fn add_curves_and_points(
    mesh: &GpuMesh,
    m: &Mat4,
    scale: f32,
    tint: Vec3,
    sprites: &mut Vec<SpriteRaw>,
    ribbon_vertices: &mut Vec<RibbonVertex>,
    ribbon_indices: &mut Vec<u32>,
) {
    sprites.extend(mesh.sprites.iter().map(|s| SpriteRaw {
        centre: m.transform_point3(s.position).extend(s.radius * scale).to_array(),
        color: (s.color * tint.extend(1.0)).to_array(),
        glow: s.glow.extend(0.0).to_array(),
    }));
    let base = ribbon_vertices.len() as u32;
    ribbon_vertices.extend(mesh.ribbon_vertices.iter().map(|v| {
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
    }));
    ribbon_indices.extend(mesh.ribbon_indices.iter().map(|i| i + base));
}
