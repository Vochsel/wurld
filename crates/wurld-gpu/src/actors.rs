//! A small stream of moving, opaque polygons. Keeping this separate from the
//! static scene preserves its forest selections, terrain buffers and baked fields.
//! Positions, indices and transforms are staged together for all actors. This
//! also avoids one allocation on the device per joint, material or pose.
use crate::GpuError;
use crate::cull::{frustum_planes, in_view};
use crate::scene::{InstanceRaw, MaterialUniform, Vertex, material_bind_group, material_uniform, vertices_and_indices};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Weak};
use wurld_core::{Aabb, AttribClass, Geometry, Mat4, Material, PrimKind, Vec3, names};

struct Part {
    indices: Range<u32>,
    offset: u32,
}

struct Placement {
    parts: Range<usize>,
    bounds: Aabb,
}

struct PackedMesh {
    source: Arc<Geometry>,
    parts: Range<usize>,
    vertices: Range<usize>,
    bounds: Aabb,
}

// Only the point stream changes on a skinned mesh. Split corners and primitive
// colours have to go through the general triangulator instead.
fn direct(geo: &Geometry) -> bool {
    let corners = geo.attribs(AttribClass::Vertex);
    geo.points().get::<Vec3>(names::N).is_some()
        && !corners.has(names::N)
        && !corners.has(names::CD)
        && (geo.points().get::<Vec3>(names::CD).is_some() || !geo.prims().has(names::CD))
}

fn points(geo: &Geometry) -> impl Iterator<Item = Vertex> + '_ {
    let normals = geo.points().get::<Vec3>(names::N).unwrap();
    let colours = geo.points().get::<Vec3>(names::CD);
    geo.positions().iter().enumerate().map(move |(i, p)| Vertex {
        position: p.to_array(),
        normal: normals[i].to_array(),
        color: colours.map_or([1.0; 3], |t| t[i].to_array()),
    })
}

impl PackedMesh {
    fn can_keep(&self, mesh: &Arc<Geometry>) -> bool {
        Arc::ptr_eq(&self.source, mesh)
            || (direct(&self.source)
                && direct(mesh)
                && self.source.prims().strings(names::MATERIAL) == mesh.prims().strings(names::MATERIAL)
                && same_topology(&self.source, mesh))
    }
}

// Merging a moving prop into its skinned owner allocates new connectivity on
// every pose. Check the actual faces before rebuilding the whole stream.
fn same_topology(a: &Geometry, b: &Geometry) -> bool {
    a.shares_topology(b)
        || (a.num_points() == b.num_points()
            && a.num_prims() == b.num_prims()
            && a.vertex_points() == b.vertex_points()
            && (0..a.num_prims())
                .all(|i| a.prim_kind(i) == b.prim_kind(i) && a.prim_vertices(i).end == b.prim_vertices(i).end))
}

#[derive(Default)]
struct Batch {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    instances: Vec<InstanceRaw>,
    parts: Vec<Part>,
    placements: Vec<Placement>,
    meshes: Vec<PackedMesh>,
}

impl Batch {
    fn mesh(&mut self, geo: &Geometry, slots: &HashMap<&str, u32>) {
        let base = self.vertices.len() as u32;
        let offset = |name: &str| slots.get(name).copied().unwrap_or(0);
        if direct(geo) {
            self.vertices.extend(points(geo));
            let materials = geo.prims().strings(names::MATERIAL);
            let mut last = None;
            for prim in 0..geo.num_prims() {
                if geo.prim_kind(prim) != PrimKind::Polygon {
                    continue;
                }
                let points = geo.prim_points(prim);
                if points.len() < 3 {
                    continue;
                }
                let name = materials.map_or("", |m| m.get(prim));
                if last != Some(name) {
                    self.parts.push(Part {
                        indices: self.indices.len() as u32..self.indices.len() as u32,
                        offset: offset(name),
                    });
                    last = Some(name);
                }
                for tri in points.windows(3) {
                    self.indices
                        .extend_from_slice(&[base + points[0], base + tri[1], base + tri[2]]);
                }
                self.parts.last_mut().unwrap().indices.end = self.indices.len() as u32;
            }
        } else {
            // Preserve split normals, primitive colours and missing-normal behaviour.
            let (vertices, indices, parts) = vertices_and_indices(&geo.tri_mesh(), None);
            let first = self.indices.len() as u32;
            self.vertices.extend(vertices);
            self.indices.extend(indices.into_iter().map(|i| i + base));
            self.parts.extend(parts.into_iter().map(|part| Part {
                indices: (first + part.indices.start)..(first + part.indices.end),
                offset: offset(&part.material),
            }));
        }
    }

    /// Returns whether to upload the indices, the vertex range and whether to upload the placements.
    fn fill(&mut self, geometry: &Arc<Geometry>, slots: &HashMap<&str, u32>) -> (bool, Range<usize>, bool) {
        self.placements.clear();
        let flat = geometry.flatten();
        let reuse =
            self.meshes.len() == flat.meshes.len() && self.meshes.iter().zip(&flat.meshes).all(|(p, m)| p.can_keep(m));
        let mut dirty = 0..0;
        if reuse {
            for (packed, mesh) in self.meshes.iter_mut().zip(flat.meshes) {
                if Arc::ptr_eq(&packed.source, &mesh) {
                    continue;
                }
                let range = packed.vertices.clone();
                if dirty.is_empty() {
                    dirty.start = range.start;
                }
                dirty.end = range.end;
                for (dst, src) in self.vertices[range].iter_mut().zip(points(&mesh)) {
                    *dst = src;
                }
                packed.bounds = Aabb::from_points(mesh.positions());
                packed.source = mesh;
            }
        } else {
            self.indices.clear();
            self.vertices.clear();
            self.parts.clear();
            self.meshes.clear();
            for mesh in flat.meshes {
                let first = self.parts.len();
                let start = self.vertices.len();
                self.mesh(&mesh, slots);
                self.meshes.push(PackedMesh {
                    parts: first..self.parts.len(),
                    vertices: start..self.vertices.len(),
                    bounds: Aabb::from_points(mesh.positions()),
                    source: mesh,
                });
            }
            dirty.end = self.vertices.len();
        }
        let mut moved = false;
        for at in &flat.instances {
            let mesh = &self.meshes[at.mesh as usize];
            if mesh.parts.is_empty() {
                continue;
            }
            let instance = InstanceRaw {
                rows: [0, 1, 2].map(|i| at.transform.row(i).to_array()),
                tint: at.tint.extend(0.0).to_array(),
                anchor: [0.0; 4],
                detail: [0.0; 2],
            };
            // Animated poses can change their bounds while the transform and
            // tint at this slot stay exactly as they are on the device.
            if let Some(previous) = self.instances.get_mut(self.placements.len()) {
                moved |= *previous != instance;
                *previous = instance;
            } else {
                moved = true;
                self.instances.push(instance);
            }
            self.placements.push(Placement {
                parts: mesh.parts.clone(),
                bounds: mesh.bounds.transformed(&at.transform),
            });
        }
        self.instances.truncate(self.placements.len());
        (!reuse, dirty, moved)
    }
}

struct Stream {
    buffer: wgpu::Buffer,
    usage: wgpu::BufferUsages,
}

impl Stream {
    fn new(device: &wgpu::Device, usage: wgpu::BufferUsages, size: u64) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("moving meshes"),
            size,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { buffer, usage }
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, data: &[u8]) -> bool {
        let grow = data.len() as u64 > self.buffer.size();
        if grow {
            *self = Self::new(device, self.usage, (data.len() as u64).next_power_of_two());
        }
        if !data.is_empty() {
            queue.write_buffer(&self.buffer, 0, data);
        }
        grow
    }
}

/// Drawn with the same lighting and shadows as any other opaque object.
pub(crate) struct Actors {
    // Cached graph results keep their Arc identity. A weak reference avoids
    // retaining a previous pose or confusing a recycled address with this one.
    source: Weak<Geometry>,
    batch: Batch,
    vertices: Stream,
    indices: Stream,
    instances: Stream,
    materials: Stream,
    material_data: Vec<u8>,
    material_names: Vec<String>,
    group: wgpu::BindGroup,
}

impl Actors {
    pub fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        let materials = Stream::new(device, wgpu::BufferUsages::UNIFORM, 4096);
        let group = material_bind_group(device, layout, &materials.buffer);
        Self {
            source: Weak::new(),
            batch: Batch::default(),
            vertices: Stream::new(device, wgpu::BufferUsages::VERTEX, 4096),
            indices: Stream::new(device, wgpu::BufferUsages::INDEX, 4096),
            instances: Stream::new(device, wgpu::BufferUsages::VERTEX, 4096),
            materials,
            material_data: Vec::new(),
            material_names: Vec::new(),
            group,
        }
    }

    pub fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        root: &Arc<Geometry>,
        instance_budget: usize,
    ) -> Result<bool, GpuError> {
        if self.source.as_ptr() == Arc::as_ptr(root) {
            return Ok(false);
        }
        if root.census().placements() > instance_budget as u64 {
            return Err(GpuError::Device("moving meshes exceed the instance budget".into()));
        }
        let materials = root.collect_materials().map_err(|e| GpuError::Device(e.to_string()))?;
        let stride =
            size_of::<MaterialUniform>().next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as usize);
        let mut data = vec![0_u8; (materials.len() + 1) * stride];
        let default = Material::default();
        let all = std::iter::once(("", &default)).chain(materials.iter().map(|(k, v)| (k.as_str(), &**v)));
        let mut slots = HashMap::new();
        for (i, (name, material)) in all.enumerate() {
            let start = i * stride;
            slots.insert(name, start as u32);
            data[start..start + size_of::<MaterialUniform>()]
                .copy_from_slice(bytemuck::bytes_of(&material_uniform(material)));
        }
        if data != self.material_data {
            if self.materials.upload(device, queue, &data) {
                self.group = material_bind_group(device, layout, &self.materials.buffer);
            }
            self.material_data = data;
        }
        if !self.material_names.iter().eq(materials.keys()) {
            self.batch.meshes.clear();
            self.material_names = materials.keys().cloned().collect();
        }
        let (rebuilt, dirty, moved) = self.batch.fill(root, &slots);
        if rebuilt {
            self.vertices
                .upload(device, queue, bytemuck::cast_slice(&self.batch.vertices));
            self.indices
                .upload(device, queue, bytemuck::cast_slice(&self.batch.indices));
        } else if !dirty.is_empty() {
            let offset = (dirty.start * size_of::<Vertex>()) as u64;
            queue.write_buffer(
                &self.vertices.buffer,
                offset,
                bytemuck::cast_slice(&self.batch.vertices[dirty]),
            );
        }
        if moved {
            self.instances
                .upload(device, queue, bytemuck::cast_slice(&self.batch.instances));
        }
        self.source = Arc::downgrade(root);
        Ok(true)
    }

    /// Returns visible placements, draw calls and triangles. Off-screen actors can
    /// still cast shadows and appear in the creek, so cull per pass.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, matrix: Mat4, shadow: bool) -> (usize, usize, usize) {
        let planes = frustum_planes(&matrix);
        let stride = size_of::<InstanceRaw>() as u64;
        let (mut visible, mut calls, mut triangles) = (0, 0, 0);
        pass.set_vertex_buffer(0, self.vertices.buffer.slice(..));
        pass.set_index_buffer(self.indices.buffer.slice(..), wgpu::IndexFormat::Uint32);
        for (i, item) in self.batch.placements.iter().enumerate() {
            if !in_view(&planes, &item.bounds) {
                continue;
            }
            visible += 1;
            let first = i as u64 * stride;
            pass.set_vertex_buffer(1, self.instances.buffer.slice(first..first + stride));
            let parts = &self.batch.parts[item.parts.clone()];
            // The shadow pass has no material changes. Adjacent submeshes
            // occupy a single contiguous range in the shared index buffer.
            if shadow {
                let range = parts[0].indices.start..parts.last().unwrap().indices.end;
                triangles += range.len() / 3;
                pass.draw_indexed(range, 0, 0..1);
                calls += 1;
                continue;
            }
            for part in parts {
                pass.set_bind_group(1, &self.group, &[part.offset]);
                pass.draw_indexed(part.indices.clone(), 0, 0..1);
                triangles += part.indices.len() / 3;
                calls += 1;
            }
        }
        (visible, calls, triangles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prop_merged_again_keeps_indices_but_face_edits_do_not() {
        let pose = |lift: f32| {
            let mut body = Geometry::from_points(vec![Vec3::ZERO, Vec3::Z, Vec3::X]);
            body.add_polygon(&[0, 1, 2]);
            body.compute_normals();
            let mut prop = body.clone();
            prop.transform(&Mat4::from_translation(Vec3::Y * lift));
            body.merge(&prop).unwrap();
            Arc::new(body)
        };
        let mut scene = Batch::default();
        let slots = HashMap::new();
        let (first, second) = (pose(0.1), pose(0.4));
        assert!(!first.shares_topology(&second));
        assert_eq!(scene.fill(&first, &slots), (true, 0..6, true));
        assert_eq!(scene.fill(&second, &slots), (false, 0..6, false));
        assert_eq!(scene.indices, [0, 1, 2, 3, 4, 5]);
        assert_eq!(scene.vertices[3].position[1], 0.4);

        // Matching corner counts and point indices alone can hide a new
        // boundary between primitives, or a change from a face to a curve.
        let split = |at, kind| {
            let mut geo = Geometry::from_points(vec![Vec3::ZERO; 7]);
            let ids = [0, 1, 2, 3, 4, 5, 6];
            geo.add_prim(kind, &ids[..at]);
            geo.add_polygon(&ids[at..]);
            geo
        };
        let original = split(3, PrimKind::Polygon);
        assert!(!same_topology(&original, &split(4, PrimKind::Polygon)));
        assert!(!same_topology(&original, &split(3, PrimKind::Polyline)));
    }

    #[test]
    fn moving_or_recolouring_a_placement_only_uploads_instances() {
        let mut mesh = Geometry::from_points(vec![Vec3::ZERO, Vec3::Z, Vec3::X]);
        mesh.add_polygon(&[0, 1, 2]);
        let mesh = Arc::new(mesh);
        let place = |x: f32, tint: Vec3| {
            let mut geo = Geometry::packed(mesh.clone(), Mat4::from_translation(Vec3::X * x));
            geo.instances.attribs.set(names::CD, vec![tint]).unwrap();
            Arc::new(geo)
        };
        let mut scene = Batch::default();
        let slots = HashMap::new();
        scene.fill(&place(0.0, Vec3::ONE), &slots);
        assert_eq!(scene.fill(&place(0.0, Vec3::ONE), &slots), (false, 0..0, false));
        assert_eq!(scene.fill(&place(2.0, Vec3::ONE), &slots), (false, 0..0, true));
        assert_eq!(scene.placements[0].bounds.min.x, 2.0);
        assert_eq!(scene.fill(&place(2.0, Vec3::Y), &slots), (false, 0..0, true));
        assert_eq!(scene.instances[0].tint, [0.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn a_new_pose_keeps_connectivity_but_material_and_topology_edits_repack() {
        let mut mesh = Geometry::from_points(vec![Vec3::ZERO, Vec3::Z, Vec3::X]);
        mesh.add_polygon(&[0, 1, 2]);
        mesh.points_mut().set(names::N, vec![Vec3::Y; 3]).unwrap();
        mesh.prims_mut().set_constant_str(names::MATERIAL, "shirt");
        let slots = HashMap::from([("shirt", 256), ("coat", 512)]);
        let mut scene = Batch::default();
        let mut pose = Arc::new(mesh);
        assert_eq!(scene.fill(&pose, &slots), (true, 0..3, true));
        assert_eq!(scene.fill(&pose, &slots), (false, 0..0, false));
        Arc::make_mut(&mut pose).positions_mut()[1].y += 2.0;
        assert_eq!(scene.fill(&pose, &slots), (false, 0..3, false));
        assert_eq!(scene.vertices[1].position[1], 2.0);
        assert_eq!(scene.placements[0].bounds.size().y, 2.0);
        assert_eq!(scene.parts[0].offset, 256);
        Arc::make_mut(&mut pose)
            .prims_mut()
            .set_constant_str(names::MATERIAL, "coat");
        assert_eq!(scene.fill(&pose, &slots), (true, 0..3, false));
        assert_eq!(scene.parts[0].offset, 512);
        Arc::make_mut(&mut pose).add_polygon(&[2, 1, 0]);
        assert_eq!(scene.fill(&pose, &slots), (true, 0..3, false));
        assert_eq!(scene.indices, [0, 1, 2, 2, 1, 0]);
    }
}
