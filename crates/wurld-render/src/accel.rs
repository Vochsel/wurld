//! The scene as ray-traceable structures. Every distinct `Geometry` becomes
//! one [`Object`] with its own trees over triangles, curve segments, spheres
//! and child instances, so nested instancing costs memory once per prototype
//! however many times it is placed.

use crate::bvh::{Bvh, inverse_direction};
use crate::sampler::combine;
use glam::{Affine3A, Mat3, Quat};
use std::collections::HashMap;
use std::sync::Arc;
use wurld_core::{Aabb, AttribClass, Geometry, PrimKind, Vec2, Vec3, names};

pub const MAX_DEPTH: usize = 8;
/// Marks a triangle without an instance id of its own.
pub const NO_ID: i32 = i32::MIN;
/// A prototype of at most this many triangles may be copied into the mesh of what holds it.
const BAKE_PROTOTYPE: usize = 4096;
/// The most triangles one mesh may reach by baking instances into it.
const BAKE_OBJECT: usize = 2_500_000;

/// Triangles of one geometry.
pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Option<Vec<Vec2>>,
    pub colors: Option<Vec<Vec3>>,
    /// Metres per second per vertex, when the geometry has `v` and motion blur is on.
    pub velocities: Option<Vec<Vec3>>,
    /// Where each vertex was before the mesh was deformed (`rest`) or an instance was baked in,
    /// which patterns follow.
    pub rest: Option<Vec<Vec3>>,
    /// The instance `id` of each triangle that came from a baked instance ([`NO_ID`] otherwise).
    pub ids: Option<Vec<i32>>,
    pub indices: Vec<[u32; 3]>,
    /// Scene material index per triangle.
    pub materials: Vec<u32>,
    pub bvh: Bvh,
    /// Some triangle has a material with coverage below 1.
    pub cutout: bool,
    /// The triangles that light walks about under, and a tree over just those.
    pub solid: Vec<u32>,
    pub solid_bvh: Bvh,
}

impl Mesh {
    /// Where a ray crosses a triangle: the distance and the weights of its last two corners.
    #[inline]
    fn cross(&self, tri: u32, o: Vec3, d: Vec3, t_min: f32, t_max: f32, time: f32) -> Option<(f32, f32, f32)> {
        let [i0, i1, i2] = self.indices[tri as usize];
        let (mut p0, mut p1, mut p2) = (
            self.positions[i0 as usize],
            self.positions[i1 as usize],
            self.positions[i2 as usize],
        );
        if let Some(v) = &self.velocities {
            p0 += v[i0 as usize] * time;
            p1 += v[i1 as usize] * time;
            p2 += v[i2 as usize] * time;
        }
        let (e1, e2) = (p1 - p0, p2 - p0);
        let pv = d.cross(e2);
        // Triangles overlap by a hair, so a ray along a shared edge cannot slip between them.
        const EDGE: f32 = 2e-6;
        let det = e1.dot(pv);
        if det.abs() < 1e-30 {
            return None;
        }
        let inv_det = 1.0 / det;
        let tv = o - p0;
        let u = tv.dot(pv) * inv_det;
        if !(-EDGE..=1.0 + EDGE).contains(&u) {
            return None;
        }
        let qv = tv.cross(e1);
        let v = d.dot(qv) * inv_det;
        if v < -EDGE || u + v > 1.0 + EDGE {
            return None;
        }
        let t = e2.dot(qv) * inv_det;
        (t > t_min && t < t_max).then_some((t, u, v))
    }
}

/// One piece of a curve: a cone with round ends.
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub a: Vec3,
    pub b: Vec3,
    pub ra: f32,
    pub rb: f32,
    pub color: Vec3,
    pub material: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Sphere {
    pub centre: Vec3,
    pub radius: f32,
    pub velocity: Vec3,
    pub color: Vec3,
}

#[derive(Clone)]
pub struct Child {
    pub object: u32,
    /// Which instance of its geometry this was, before any were dropped or moved up a level.
    pub index: u32,
    pub to_local: Affine3A,
    pub to_parent: Affine3A,
    pub tint: Option<Vec3>,
    pub id: Option<i32>,
    /// Metres per second in the parent's space.
    pub velocity: Vec3,
    /// Radians per second about `pivot`, in the parent's space.
    pub spin: Vec3,
    /// The instance's origin in the parent's space.
    pub pivot: Vec3,
}

impl Child {
    fn moving(&self) -> bool {
        self.velocity != Vec3::ZERO || self.spin != Vec3::ZERO
    }

    /// The transform that carries the instance from where it is at the frame time to where it is `time` seconds on.
    fn motion(&self, time: f32) -> Affine3A {
        let rotation = Quat::from_scaled_axis(self.spin * time);
        Affine3A::from_translation(self.pivot + self.velocity * time)
            * Affine3A::from_quat(rotation)
            * Affine3A::from_translation(-self.pivot)
    }

    /// The parent's ray in the instance's space at `time`.
    #[inline]
    fn localise(&self, o: Vec3, d: Vec3, time: f32) -> (Vec3, Vec3) {
        if !self.moving() || time == 0.0 {
            return (self.to_local.transform_point3(o), self.to_local.transform_vector3(d));
        }
        let mut o = o - self.velocity * time;
        let mut d = d;
        if self.spin != Vec3::ZERO {
            let back = Quat::from_scaled_axis(self.spin * -time);
            o = self.pivot + back * (o - self.pivot);
            d = back * d;
        }
        (self.to_local.transform_point3(o), self.to_local.transform_vector3(d))
    }
}

/// The box of everything `b` sweeps while it moves by `velocity` and turns by `spin` about `pivot` for `shutter` seconds.
fn swept(b: Aabb, velocity: Vec3, spin: Vec3, pivot: Vec3, shutter: f32) -> Aabb {
    if shutter <= 0.0 || (velocity == Vec3::ZERO && spin == Vec3::ZERO) {
        return b;
    }
    if spin == Vec3::ZERO {
        let shift = velocity * shutter;
        return Aabb::new(b.min + shift.min(Vec3::ZERO), b.max + shift.max(Vec3::ZERO));
    }
    // Boxes at a few moments, grown by how far an arc bulges beyond its chord between them.
    let angle = spin.length() * shutter;
    let steps = ((angle / 0.3).ceil() as usize).clamp(1, 32);
    let reach = (0..8)
        .map(|i| {
            let corner = Vec3::new(
                if i & 1 == 0 { b.min.x } else { b.max.x },
                if i & 2 == 0 { b.min.y } else { b.max.y },
                if i & 4 == 0 { b.min.z } else { b.max.z },
            );
            corner.distance(pivot)
        })
        .fold(0.0f32, f32::max);
    let bulge = reach * (1.0 - wurld_core::math::cos(angle / steps as f32 * 0.5)) + reach * 1e-4;
    let mut out = b;
    for i in 1..=steps {
        let t = shutter * i as f32 / steps as f32;
        let moved = Affine3A::from_translation(pivot + velocity * t)
            * Affine3A::from_quat(Quat::from_scaled_axis(spin * t))
            * Affine3A::from_translation(-pivot);
        out = out.union(&b.transformed(&wurld_core::Mat4::from(moved)));
    }
    Aabb::new(out.min - Vec3::splat(bulge), out.max + Vec3::splat(bulge))
}

#[derive(Default)]
pub struct Object {
    pub mesh: Option<Mesh>,
    pub segments: Vec<Segment>,
    /// Metres per second at both ends of each segment, when the curves move.
    pub segment_velocities: Vec<[Vec3; 2]>,
    pub segment_bvh: Bvh,
    pub spheres: Vec<Sphere>,
    pub sphere_bvh: Bvh,
    pub sphere_material: u32,
    pub children: Vec<Child>,
    pub child_bvh: Bvh,
    pub bounds: Aabb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    Triangle,
    Segment,
    Sphere,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f32,
    pub object: u32,
    pub kind: HitKind,
    pub prim: u32,
    pub u: f32,
    pub v: f32,
    /// Normal in the object's space, for curves and spheres.
    pub normal: Vec3,
    /// The child index taken at each level from the root.
    pub chain: [u32; MAX_DEPTH],
    pub depth: u8,
}

impl Hit {
    pub fn none(t_max: f32) -> Self {
        Self {
            t: t_max,
            object: u32::MAX,
            kind: HitKind::Triangle,
            prim: 0,
            u: 0.0,
            v: 0.0,
            normal: Vec3::Y,
            chain: [0; MAX_DEPTH],
            depth: 0,
        }
    }

    pub fn found(&self) -> bool {
        self.object != u32::MAX
    }
}

/// What the shading code needs to know about a hit.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub position: Vec3,
    /// Where rays leaving the surface should start: the hit point lifted onto the smooth
    /// surface the vertex normals describe, so coarse meshes do not show facets in shadow.
    pub smooth_position: Vec3,
    pub object_position: Vec3,
    /// Geometric and shading normals in world space, as built (not flipped).
    pub geometric_normal: Vec3,
    pub normal: Vec3,
    #[allow(dead_code)] // for image textures, which are not drawn yet
    pub uv: Vec2,
    /// `Cd` of the geometry times the tints of the instances above it.
    pub color: Vec3,
    pub material: u32,
    /// The `id` of the innermost instance that has one. Otherwise 0 for geometry in the root
    /// and 1 + its index for anything inside a top-level instance.
    pub id: i32,
    /// World velocity in metres per second.
    pub velocity: Vec3,
    /// Object-to-world rotation and scale, for bump mapping in object space.
    pub to_world: Mat3,
    /// Along the curve and its radius in world space, when a curve was hit.
    pub curve: Option<(Vec3, f32)>,
}

pub struct Accel {
    pub objects: Vec<Object>,
    /// Coverage of each material, for cut-outs during traversal.
    pub alphas: Vec<f32>,
    /// Coverage of each material as shadow rays see it.
    pub shadow_alphas: Vec<f32>,
    pub triangles: usize,
    pub instances: usize,
}

/// Triangles being gathered for one object: its own and those of instances baked into it.
#[derive(Default)]
struct Soup {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Option<Vec<Vec2>>,
    colors: Option<Vec<Vec3>>,
    velocities: Option<Vec<Vec3>>,
    rest: Option<Vec<Vec3>>,
    ids: Option<Vec<i32>>,
    indices: Vec<[u32; 3]>,
    materials: Vec<u32>,
}

/// Makes `column` exist and reach `len`, filling what was missing with `fill`.
fn column<T: Clone>(column: &mut Option<Vec<T>>, len: usize, fill: T) -> &mut Vec<T> {
    let column = column.get_or_insert_with(Vec::new);
    column.resize(len, fill);
    column
}

impl Soup {
    /// Adds a placed copy of `mesh`. `motion` is the instance's velocity, spin and pivot.
    fn append(
        &mut self,
        mesh: &Mesh,
        to_parent: &Affine3A,
        tint: Option<Vec3>,
        id: Option<i32>,
        motion: (Vec3, Vec3, Vec3),
        patterned: &[bool],
    ) {
        let (first, first_triangle) = (self.positions.len(), self.indices.len());
        let linear = Mat3::from(to_parent.matrix3);
        let normal_matrix = linear.inverse().transpose();
        self.positions
            .extend(mesh.positions.iter().map(|&p| to_parent.transform_point3(p)));
        self.normals
            .extend(mesh.normals.iter().map(|&n| (normal_matrix * n).normalize_or(Vec3::Y)));
        let count = self.positions.len();
        if mesh.uvs.is_some() || self.uvs.is_some() {
            let uvs = column(&mut self.uvs, first, Vec2::ZERO);
            match &mesh.uvs {
                Some(own) => uvs.extend_from_slice(own),
                None => uvs.resize(count, Vec2::ZERO),
            }
        }
        if mesh.colors.is_some() || tint.is_some() || self.colors.is_some() {
            let tint = tint.unwrap_or(Vec3::ONE);
            let colors = column(&mut self.colors, first, Vec3::ONE);
            match &mesh.colors {
                Some(own) => colors.extend(own.iter().map(|&c| c * tint)),
                None => colors.resize(count, tint),
            }
        }
        let (velocity, spin, pivot) = motion;
        let moving = velocity != Vec3::ZERO || spin != Vec3::ZERO;
        if mesh.velocities.is_some() || moving || self.velocities.is_some() {
            let positions = &self.positions;
            let velocities = column(&mut self.velocities, first, Vec3::ZERO);
            velocities.extend((first..count).map(|i| {
                let own = mesh.velocities.as_ref().map_or(Vec3::ZERO, |v| linear * v[i - first]);
                // Over a shutter, a turning leaf is close enough to one moving straight.
                own + velocity + spin.cross(positions[i] - pivot)
            }));
        }
        if mesh.rest.is_some() || self.rest.is_some() || mesh.materials.iter().any(|&m| patterned[m as usize]) {
            let rest = match &mut self.rest {
                Some(rest) => rest,
                // Until now every position was its own rest position.
                None => self.rest.insert(self.positions[..first].to_vec()),
            };
            rest.extend_from_slice(mesh.rest.as_ref().unwrap_or(&mesh.positions));
        }
        self.indices.extend(
            mesh.indices
                .iter()
                .map(|t| [t[0] + first as u32, t[1] + first as u32, t[2] + first as u32]),
        );
        self.materials.extend_from_slice(&mesh.materials);
        if mesh.ids.is_some() || id.is_some() || self.ids.is_some() {
            let ids = column(&mut self.ids, first_triangle, NO_ID);
            match (&mesh.ids, id) {
                // The innermost id wins.
                (Some(own), outer) => {
                    ids.extend(own.iter().map(|&i| if i == NO_ID { outer.unwrap_or(NO_ID) } else { i }))
                }
                (None, outer) => ids.resize(self.indices.len(), outer.unwrap_or(NO_ID)),
            }
        }
    }
}

struct Builder<'a> {
    objects: Vec<Object>,
    seen: HashMap<*const Geometry, u32>,
    material_ids: &'a HashMap<String, u32>,
    alphas: &'a [f32],
    shadow_alphas: &'a [f32],
    /// Materials that light walks about under.
    solids: &'a [bool],
    /// Seconds before and after the frame time that the shutter is open; 0 turns motion off.
    shutter: f32,
    /// Materials whose pattern reads the object-space position.
    patterned: &'a [bool],
    /// Triangles that may still be made by baking instances into meshes.
    bake_budget: usize,
    triangles: usize,
    instances: usize,
}

impl Builder<'_> {
    fn material(&self, name: &str) -> u32 {
        self.material_ids.get(name).copied().unwrap_or(0)
    }

    fn object(&mut self, geo: &Arc<Geometry>) -> u32 {
        if let Some(&index) = self.seen.get(&Arc::as_ptr(geo)) {
            return index;
        }
        let mut object = Object::default();
        let mut bounds = Aabb::default();
        let pad = |b: Aabb, v: Vec3, shutter: f32| swept(b, v, Vec3::ZERO, Vec3::ZERO, shutter);

        // Child prototypes first: small ones may be baked into this object's mesh.
        let instances = &geo.instances;
        let prototypes: Vec<u32> = instances.prototypes().iter().map(|p| self.object(p)).collect();
        let simple = |o: &Object| {
            o.children.is_empty()
                && o.segments.is_empty()
                && o.spheres.is_empty()
                && o.mesh.as_ref().is_some_and(|m| m.indices.len() <= BAKE_PROTOTYPE)
        };
        let baked_triangles: usize = instances
            .prototype_ids()
            .iter()
            .map(|&p| &self.objects[prototypes[p as usize] as usize])
            .filter(|o| simple(o))
            .map(|o| o.mesh.as_ref().map_or(0, |m| m.indices.len()))
            .sum();

        // Triangles.
        let has_polygons = (0..geo.num_prims()).any(|p| geo.prim_kind(p) == PrimKind::Polygon);
        let mut soup = Soup::default();
        if has_polygons {
            let tri = geo.tri_mesh();
            soup.velocities = (self.shutter > 0.0 && geo.points().has(names::V)).then(|| {
                // The same topology with `v` in place of `P` gives velocities per mesh vertex.
                let mut moved = (**geo).clone();
                let v = geo.points().get::<Vec3>(names::V).expect("checked").to_vec();
                *moved.positions_mut() = v;
                moved.tri_mesh().positions
            });
            let rest = geo.points().get::<Vec3>("rest").map(|rest| {
                let mut before = (**geo).clone();
                *before.positions_mut() = rest.to_vec();
                before.tri_mesh().positions
            });
            let ids: Vec<u32> = tri.materials.iter().map(|name| self.material(name)).collect();
            soup.materials = tri.tri_material.iter().map(|&m| ids[m as usize]).collect();
            soup.positions = tri.positions;
            soup.normals = tri.normals;
            soup.uvs = tri.uvs;
            soup.colors = tri.colors;
            soup.indices = tri.indices;
            soup.rest = rest;
            self.triangles += soup.indices.len();
        }
        let own_triangles = soup.indices.len();
        let bake = baked_triangles > 0
            && own_triangles + baked_triangles <= BAKE_OBJECT
            && baked_triangles <= self.bake_budget;
        if bake {
            self.bake_budget -= baked_triangles;
        }
        // Curves: polylines with a `width` (diameter in metres) on their points.
        let points = geo.points();
        let colors = points.get::<Vec3>(names::CD);
        if let Some(widths) = points.get::<f32>("width") {
            let prim_materials = geo.prims().strings(names::MATERIAL);
            let prim_colors = geo.prims().get::<Vec3>(names::CD);
            let positions = geo.positions();
            let velocities = points.get::<Vec3>(names::V).filter(|_| self.shutter > 0.0);
            for prim in 0..geo.num_prims() {
                if geo.prim_kind(prim) != PrimKind::Polyline {
                    continue;
                }
                let material = prim_materials.map_or(0, |m| self.material(m.get(prim)));
                for pair in geo.prim_points(prim).windows(2) {
                    let (i, j) = (pair[0] as usize, pair[1] as usize);
                    let color = match (colors, prim_colors) {
                        (Some(c), _) => (c[i] + c[j]) * 0.5,
                        (_, Some(c)) => c[prim],
                        _ => Vec3::ONE,
                    };
                    object.segments.push(Segment {
                        a: positions[i],
                        b: positions[j],
                        ra: (widths[i] * 0.5).max(1e-5),
                        rb: (widths[j] * 0.5).max(1e-5),
                        color,
                        material,
                    });
                    if let Some(v) = velocities {
                        object.segment_velocities.push([v[i], v[j]]);
                    }
                }
            }
            let boxes: Vec<Aabb> = object
                .segments
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let [va, vb] = object.segment_velocities.get(i).copied().unwrap_or_default();
                    let a = Aabb::new(s.a - Vec3::splat(s.ra), s.a + Vec3::splat(s.ra));
                    let b = Aabb::new(s.b - Vec3::splat(s.rb), s.b + Vec3::splat(s.rb));
                    pad(a, va, self.shutter).union(&pad(b, vb, self.shutter))
                })
                .collect();
            object.segment_bvh = Bvh::build(&boxes);
            if !boxes.is_empty() {
                bounds = bounds.union(&object.segment_bvh.bounds());
            }
        }

        // Points: a geometry of bare points with `pscale` (radius in metres) is drawn as spheres.
        if geo.num_prims() == 0
            && geo.num_points() > 0
            && let Some(radii) = points.get::<f32>(names::PSCALE)
        {
            let velocities = points.get::<Vec3>(names::V).filter(|_| self.shutter > 0.0);
            object.spheres = geo
                .positions()
                .iter()
                .enumerate()
                .map(|(i, &centre)| Sphere {
                    centre,
                    radius: radii[i].abs().max(1e-5),
                    velocity: velocities.map_or(Vec3::ZERO, |v| v[i]),
                    color: colors.map_or(Vec3::ONE, |c| c[i]),
                })
                .collect();
            let boxes: Vec<Aabb> = object
                .spheres
                .iter()
                .map(|s| {
                    pad(
                        Aabb::new(s.centre - Vec3::splat(s.radius), s.centre + Vec3::splat(s.radius)),
                        s.velocity,
                        self.shutter,
                    )
                })
                .collect();
            object.sphere_bvh = Bvh::build(&boxes);
            bounds = bounds.union(&object.sphere_bvh.bounds());
            object.sphere_material = geo
                .attribs(AttribClass::Detail)
                .strings(names::MATERIAL)
                .map_or(0, |m| self.material(m.get(0)));
        }

        // Child instances: baked into the mesh, or kept as leaves of their own tree.
        if !instances.is_empty() {
            let tints = instances.attribs.get::<Vec3>(names::CD);
            let ids = instances.attribs.get::<i32>(names::ID);
            let velocities = instances.attribs.get::<Vec3>(names::V).filter(|_| self.shutter > 0.0);
            let spins = instances.attribs.get::<Vec3>(names::W).filter(|_| self.shutter > 0.0);
            let mut boxes = Vec::new();
            let mut uses = vec![0u32; prototypes.len()];
            for &prototype in instances.prototype_ids() {
                uses[prototype as usize] += 1;
            }
            for (i, (&prototype, transform)) in instances.prototype_ids().iter().zip(instances.transforms()).enumerate()
            {
                let child = prototypes[prototype as usize];
                let child_bounds = self.objects[child as usize].bounds;
                let to_parent = Affine3A::from_mat4(*transform);
                if child_bounds.is_empty() || to_parent.matrix3.determinant().abs() < 1e-20 {
                    continue;
                }
                let velocity = velocities.map_or(Vec3::ZERO, |v| v[i]);
                let spin = spins.map_or(Vec3::ZERO, |w| w[i]);
                let pivot = Vec3::from(to_parent.translation);
                if bake && simple(&self.objects[child as usize]) {
                    let mesh = self.objects[child as usize]
                        .mesh
                        .as_ref()
                        .expect("simple objects have a mesh");
                    soup.append(
                        mesh,
                        &to_parent,
                        tints.map(|t| t[i]),
                        ids.map(|ids| ids[i]),
                        (velocity, spin, pivot),
                        self.patterned,
                    );
                    continue;
                }
                // A still instance of something that only holds instances (a scatter of trees
                // beside a scatter of grass) gives its instances to this level: one tree over
                // all of them is searched far faster than several that overlap.
                let inner = &self.objects[child as usize];
                if uses[prototype as usize] == 1
                    && velocity == Vec3::ZERO
                    && spin == Vec3::ZERO
                    && inner.mesh.is_none()
                    && inner.segments.is_empty()
                    && inner.spheres.is_empty()
                    && (to_parent == Affine3A::IDENTITY || inner.children.iter().all(|c| !c.moving()))
                {
                    for grandchild in &inner.children {
                        let placed = to_parent * grandchild.to_parent;
                        if placed.matrix3.determinant().abs() < 1e-20 {
                            continue;
                        }
                        let bounds = self.objects[grandchild.object as usize]
                            .bounds
                            .transformed(&wurld_core::Mat4::from(placed));
                        boxes.push(swept(
                            bounds,
                            grandchild.velocity,
                            grandchild.spin,
                            grandchild.pivot,
                            self.shutter,
                        ));
                        object.children.push(Child {
                            object: grandchild.object,
                            index: i as u32,
                            to_local: placed.inverse(),
                            to_parent: placed,
                            tint: match (tints.map(|t| t[i]), grandchild.tint) {
                                (Some(a), Some(b)) => Some(a * b),
                                (a, b) => a.or(b),
                            },
                            id: grandchild.id.or(ids.map(|ids| ids[i])),
                            ..grandchild.clone()
                        });
                    }
                    continue;
                }
                boxes.push(swept(
                    child_bounds.transformed(transform),
                    velocity,
                    spin,
                    pivot,
                    self.shutter,
                ));
                object.children.push(Child {
                    object: child,
                    index: i as u32,
                    to_local: to_parent.inverse(),
                    to_parent,
                    tint: tints.map(|t| t[i]),
                    id: ids.map(|ids| ids[i]),
                    velocity,
                    spin,
                    pivot,
                });
            }
            self.instances += object.children.len();
            object.child_bvh = Bvh::build(&boxes);
            if !boxes.is_empty() {
                bounds = bounds.union(&object.child_bvh.bounds());
            }
        }

        if !soup.indices.is_empty() {
            let shutter = self.shutter;
            let boxes: Vec<Aabb> = soup
                .indices
                .iter()
                .map(|t| {
                    let mut b = Aabb::from_points(t.iter().map(|&i| &soup.positions[i as usize]));
                    if let Some(v) = &soup.velocities {
                        for &i in t {
                            let p = soup.positions[i as usize] + v[i as usize] * shutter;
                            b = b.union(&Aabb::new(p, p));
                        }
                    }
                    b
                })
                .collect();
            let bvh = Bvh::build(&boxes);
            bounds = bounds.union(&bvh.bounds());
            let solid: Vec<u32> = (0..soup.materials.len() as u32)
                .filter(|&t| self.solids[soup.materials[t as usize] as usize])
                .collect();
            let solid_boxes: Vec<Aabb> = solid.iter().map(|&t| boxes[t as usize]).collect();
            let cutout = soup
                .materials
                .iter()
                .any(|&m| self.alphas[m as usize] < 1.0 || self.shadow_alphas[m as usize] < 1.0);
            object.mesh = Some(Mesh {
                cutout,
                positions: soup.positions,
                normals: soup.normals,
                uvs: soup.uvs,
                colors: soup.colors,
                velocities: soup.velocities,
                rest: soup.rest,
                ids: soup.ids,
                indices: soup.indices,
                materials: soup.materials,
                bvh,
                solid,
                solid_bvh: Bvh::build(&solid_boxes),
            });
        }

        object.bounds = bounds;
        self.objects.push(object);
        let index = self.objects.len() as u32 - 1;
        self.seen.insert(Arc::as_ptr(geo), index);
        index
    }
}

/// The ray in one object's space. `d` is not normalised below the root, so
/// `t` means the same at every level.
#[derive(Clone, Copy)]
struct Local {
    o: Vec3,
    d: Vec3,
}

impl Accel {
    /// Builds structures for each root geometry and returns the object index of each.
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        roots: &[Arc<Geometry>],
        material_ids: &HashMap<String, u32>,
        alphas: &[f32],
        shadow_alphas: &[f32],
        patterned: &[bool],
        solids: &[bool],
        shutter: f32,
        bake_budget: usize,
    ) -> (Self, Vec<u32>) {
        let mut builder = Builder {
            objects: Vec::new(),
            seen: HashMap::new(),
            material_ids,
            alphas,
            shadow_alphas,
            solids,
            shutter,
            patterned,
            bake_budget,
            triangles: 0,
            instances: 0,
        };
        let indices = roots.iter().map(|root| builder.object(root)).collect();
        (
            Self {
                objects: builder.objects,
                alphas: alphas.to_vec(),
                shadow_alphas: shadow_alphas.to_vec(),
                triangles: builder.triangles,
                instances: builder.instances,
            },
            indices,
        )
    }

    /// The nearest hit of `root` along the ray before `hit.t`. With `any`,
    /// stops at the first hit found. `time` is seconds from the frame time and
    /// `seed` decides cut-outs.
    #[allow(clippy::too_many_arguments)]
    pub fn intersect(
        &self,
        root: u32,
        o: Vec3,
        d: Vec3,
        t_min: f32,
        time: f32,
        seed: u32,
        any: bool,
        hit: &mut Hit,
    ) -> bool {
        let mut chain = [0u32; MAX_DEPTH];
        self.visit(root, Local { o, d }, t_min, time, seed, any, hit, &mut chain, 0)
    }

    #[allow(clippy::too_many_arguments)]
    fn visit(
        &self,
        index: u32,
        ray: Local,
        t_min: f32,
        time: f32,
        seed: u32,
        any: bool,
        hit: &mut Hit,
        chain: &mut [u32; MAX_DEPTH],
        depth: usize,
    ) -> bool {
        let object = &self.objects[index as usize];
        let inv = inverse_direction(ray.d);
        let mut found = false;
        let mut t_max = hit.t;

        if let Some(mesh) = &object.mesh {
            let stop = mesh.bvh.traverse(ray.o, inv, t_min, &mut t_max, |tri, t_max| {
                let Some((t, u, v)) = mesh.cross(tri, ray.o, ray.d, t_min, *t_max, time) else {
                    return false;
                };
                if mesh.cutout {
                    let material = mesh.materials[tri as usize] as usize;
                    let alpha = if any {
                        self.shadow_alphas[material]
                    } else {
                        self.alphas[material]
                    };
                    if alpha < 1.0 && wurld_core::hash::unit_f32(combine(combine(seed, tri), index)) >= alpha {
                        return false;
                    }
                }
                *t_max = t;
                *hit = Hit {
                    t,
                    object: index,
                    kind: HitKind::Triangle,
                    prim: tri,
                    u,
                    v,
                    normal: Vec3::ZERO,
                    chain: *chain,
                    depth: depth as u8,
                };
                found = true;
                any
            });
            if stop {
                return true;
            }
        }

        if !object.segments.is_empty() || !object.spheres.is_empty() {
            // These tests want a unit direction.
            let scale = ray.d.length();
            let rd = ray.d / scale;
            object.segment_bvh.traverse(ray.o, inv, t_min, &mut t_max, |i, t_max| {
                let s = &object.segments[i as usize];
                let (mut a, mut b) = (s.a, s.b);
                if let Some([va, vb]) = object.segment_velocities.get(i as usize) {
                    a += *va * time;
                    b += *vb * time;
                }
                if let Some((t, normal)) = round_cone(ray.o, rd, a, b, s.ra, s.rb) {
                    let t = t / scale;
                    if t > t_min && t < *t_max {
                        *t_max = t;
                        *hit = Hit {
                            t,
                            object: index,
                            kind: HitKind::Segment,
                            prim: i,
                            u: 0.0,
                            v: 0.0,
                            normal,
                            chain: *chain,
                            depth: depth as u8,
                        };
                        found = true;
                        return any;
                    }
                }
                false
            });
            if any && found {
                return true;
            }
            object.sphere_bvh.traverse(ray.o, inv, t_min, &mut t_max, |i, t_max| {
                let s = &object.spheres[i as usize];
                let oc = ray.o - (s.centre + s.velocity * time);
                let b = oc.dot(rd);
                let h = b * b - (oc.length_squared() - s.radius * s.radius);
                if h < 0.0 {
                    return false;
                }
                let h = h.sqrt();
                // The far side counts when the ray starts inside.
                let mut t = -b - h;
                if t / scale <= t_min {
                    t = -b + h;
                }
                let tl = t / scale;
                if tl > t_min && tl < *t_max {
                    *t_max = tl;
                    *hit = Hit {
                        t: tl,
                        object: index,
                        kind: HitKind::Sphere,
                        prim: i,
                        u: 0.0,
                        v: 0.0,
                        normal: (oc + rd * t) / s.radius,
                        chain: *chain,
                        depth: depth as u8,
                    };
                    found = true;
                    return any;
                }
                false
            });
            if any && found {
                return true;
            }
        }

        if !object.children.is_empty() && depth < MAX_DEPTH {
            let stop = object.child_bvh.traverse(ray.o, inv, t_min, &mut t_max, |i, t_max| {
                let child = &object.children[i as usize];
                let (o, d) = child.localise(ray.o, ray.d, time);
                let local = Local { o, d };
                chain[depth] = i;
                if self.visit(child.object, local, t_min, time, seed, any, hit, chain, depth + 1) {
                    found = true;
                    *t_max = hit.t;
                    return any;
                }
                false
            });
            if stop {
                return true;
            }
        }
        found
    }

    /// Where a ray that starts under the surface of a solid comes out: the nearest
    /// triangle of the same material in the same placement as `from`.
    #[allow(clippy::too_many_arguments)]
    pub fn inside(&self, root: u32, from: &Hit, material: u32, o: Vec3, d: Vec3, t_max: f32, time: f32) -> Option<Hit> {
        let mut object = &self.objects[root as usize];
        let (mut o, mut d) = (o, d);
        for &index in &from.chain[..from.depth as usize] {
            let child = &object.children[index as usize];
            o = child.to_local.transform_point3(o - child.velocity * time);
            d = child.to_local.transform_vector3(d);
            object = &self.objects[child.object as usize];
        }
        let mesh = object.mesh.as_ref()?;
        let mut limit = t_max;
        let mut found = None;
        mesh.solid_bvh
            .traverse(o, inverse_direction(d), 0.0, &mut limit, |i, t_max| {
                let tri = mesh.solid[i as usize];
                if mesh.materials[tri as usize] == material
                    && let Some((t, u, v)) = mesh.cross(tri, o, d, 0.0, *t_max, time)
                {
                    *t_max = t;
                    found = Some(Hit {
                        t,
                        prim: tri,
                        u,
                        v,
                        ..*from
                    });
                }
                false
            });
        found
    }

    /// Everything about a hit in world space. `d` is the world ray direction.
    pub fn surface(&self, root: u32, hit: &Hit, o: Vec3, d: Vec3, time: f32) -> Surface {
        let mut to_world = Affine3A::IDENTITY;
        let mut tint = Vec3::ONE;
        // Without an `id` attribute, things are told apart by which top-level instance they are in.
        let mut id = if hit.depth > 0 {
            1 + self.objects[root as usize].children[hit.chain[0] as usize].index as i32
        } else {
            0
        };
        let mut velocity = Vec3::ZERO;
        let mut object = &self.objects[root as usize];
        for level in 0..hit.depth as usize {
            let child = &object.children[hit.chain[level] as usize];
            // A child's motion is in its parent's space.
            if child.moving() {
                let mut own = child.velocity;
                if child.spin != Vec3::ZERO {
                    let p = to_world.inverse().transform_point3(o + d * hit.t);
                    own += child.spin.cross(p - (child.pivot + child.velocity * time));
                }
                velocity += to_world.transform_vector3(own);
                to_world *= child.motion(time);
            }
            to_world *= child.to_parent;
            if let Some(t) = child.tint {
                tint *= t;
            }
            if let Some(i) = child.id {
                id = i;
            }
            object = &self.objects[child.object as usize];
        }
        debug_assert!(std::ptr::eq(object, &self.objects[hit.object as usize]));
        let linear = Mat3::from(to_world.matrix3);
        let normal_matrix = linear.inverse().transpose();
        let position = o + d * hit.t;
        let world_normal = |n: Vec3| (normal_matrix * n).normalize_or(Vec3::Y);
        match hit.kind {
            HitKind::Triangle => {
                let mesh = object.mesh.as_ref().expect("a triangle hit has a mesh");
                let [i0, i1, i2] = mesh.indices[hit.prim as usize];
                let (i0, i1, i2) = (i0 as usize, i1 as usize, i2 as usize);
                let w = 1.0 - hit.u - hit.v;
                let mix3 = |a: Vec3, b: Vec3, c: Vec3| a * w + b * hit.u + c * hit.v;
                let (mut p0, mut p1, mut p2) = (mesh.positions[i0], mesh.positions[i1], mesh.positions[i2]);
                if let Some(v) = &mesh.velocities {
                    velocity += linear * mix3(v[i0], v[i1], v[i2]);
                    p0 += v[i0] * time;
                    p1 += v[i1] * time;
                    p2 += v[i2] * time;
                }
                let geometric = world_normal((p1 - p0).cross(p2 - p0));
                let shading = world_normal(mix3(mesh.normals[i0], mesh.normals[i1], mesh.normals[i2]));
                // Hanika 2021: push the point onto each vertex's tangent plane, then blend.
                let local = mix3(p0, p1, p2);
                let lift = |p: Vec3, n: Vec3| {
                    let to = local - p;
                    to - n * to.dot(n).min(0.0)
                };
                let lifted = mix3(
                    lift(p0, mesh.normals[i0]),
                    lift(p1, mesh.normals[i1]),
                    lift(p2, mesh.normals[i2]),
                );
                Surface {
                    position,
                    smooth_position: position + linear * lifted,
                    object_position: {
                        let p = mesh.rest.as_ref().unwrap_or(&mesh.positions);
                        mix3(p[i0], p[i1], p[i2])
                    },
                    geometric_normal: geometric,
                    // A shading normal on the wrong side of the face (bad input) falls back to the face.
                    normal: if shading.dot(geometric) > 0.0 {
                        shading
                    } else {
                        geometric
                    },
                    uv: mesh.uvs.as_ref().map_or(Vec2::new(hit.u, hit.v), |uv| {
                        uv[i0] * w + uv[i1] * hit.u + uv[i2] * hit.v
                    }),
                    color: tint * mesh.colors.as_ref().map_or(Vec3::ONE, |c| mix3(c[i0], c[i1], c[i2])),
                    material: mesh.materials[hit.prim as usize],
                    id: match &mesh.ids {
                        Some(ids) if ids[hit.prim as usize] != NO_ID => ids[hit.prim as usize],
                        _ => id,
                    },
                    velocity,
                    to_world: linear,
                    curve: None,
                }
            }
            HitKind::Segment | HitKind::Sphere => {
                let normal = world_normal(hit.normal);
                let mut curve = None;
                let (color, material, own) = if hit.kind == HitKind::Segment {
                    let s = &object.segments[hit.prim as usize];
                    let [va, vb] = object
                        .segment_velocities
                        .get(hit.prim as usize)
                        .copied()
                        .unwrap_or_default();
                    let axis = s.b + vb * time - s.a - va * time;
                    let along = linear * axis;
                    let stretch = along.length() / axis.length().max(1e-12);
                    curve = Some((along.normalize_or(Vec3::Y), 0.5 * (s.ra + s.rb) * stretch));
                    (s.color, s.material, (va + vb) * 0.5)
                } else {
                    let s = &object.spheres[hit.prim as usize];
                    (s.color, object.sphere_material, s.velocity)
                };
                Surface {
                    position,
                    smooth_position: position,
                    object_position: to_world.inverse().transform_point3(position),
                    geometric_normal: normal,
                    normal,
                    uv: Vec2::ZERO,
                    color: tint * color,
                    material,
                    id,
                    velocity: velocity + linear * own,
                    to_world: linear,
                    curve,
                }
            }
        }
    }
}

/// Ray against a cone with rounded ends (after Inigo Quilez). `rd` is unit.
/// Returns the distance and the unit normal.
fn round_cone(ro: Vec3, rd: Vec3, pa: Vec3, pb: Vec3, ra: f32, rb: f32) -> Option<(f32, Vec3)> {
    let ba = pb - pa;
    let oa = ro - pa;
    let ob = ro - pb;
    let rr = ra - rb;
    let m0 = ba.dot(ba);
    let m1 = ba.dot(oa);
    let m2 = ba.dot(rd);
    let m3 = rd.dot(oa);
    let m5 = oa.dot(oa);
    let m6 = ob.dot(rd);
    let m7 = ob.dot(ob);
    let d2 = m0 - rr * rr;
    if d2 > 0.0 {
        let k2 = d2 - m2 * m2;
        let k1 = d2 * m3 - m1 * m2 + m2 * rr * ra;
        let k0 = d2 * m5 - m1 * m1 + m1 * rr * ra * 2.0 - m0 * ra * ra;
        let h = k1 * k1 - k0 * k2;
        if h < 0.0 {
            return None;
        }
        if k2.abs() > 1e-12 {
            let t = (-h.sqrt() - k1) / k2;
            let y = m1 - ra * rr + t * m2;
            if y > 0.0 && y < d2 {
                return Some((t, (d2 * (oa + t * rd) - ba * y).normalize_or(Vec3::Y)));
            }
        }
    }
    let h1 = m3 * m3 - m5 + ra * ra;
    let h2 = m6 * m6 - m7 + rb * rb;
    let mut best: Option<(f32, Vec3)> = None;
    if h1 > 0.0 {
        let t = -m3 - h1.sqrt();
        best = Some((t, (oa + t * rd) / ra));
    }
    if h2 > 0.0 {
        let t = -m6 - h2.sqrt();
        if best.is_none_or(|(tb, _)| t < tb) {
            best = Some((t, (ob + t * rd) / rb));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Mat4;
    use wurld_core::math::{cos, sin};

    fn build(geo: Geometry) -> (Accel, u32) {
        let (accel, roots) = Accel::build(
            &[Arc::new(geo)],
            &HashMap::new(),
            &[1.0],
            &[1.0],
            &[false],
            &[false],
            0.0,
            0,
        );
        (accel, roots[0])
    }

    fn quad() -> Geometry {
        let mut geo = Geometry::new();
        geo.add_points([
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(-1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, -1.0),
        ]);
        geo.add_polygon(&[0, 1, 2, 3]);
        geo
    }

    #[test]
    fn hits_nested_instances_at_the_right_distance() {
        // A quad, placed in a prototype at height 2 and twice the size; that prototype placed twice.
        let quad = Arc::new(quad());
        let mut middle = Geometry::new();
        let id = middle.instances.add_prototype(quad);
        middle.instances.push(
            id,
            Mat4::from_translation(Vec3::Y * 2.0) * Mat4::from_scale(Vec3::splat(2.0)),
        );
        let middle = Arc::new(middle);
        let mut world = Geometry::new();
        let id = world.instances.add_prototype(middle);
        world.instances.push(id, Mat4::IDENTITY);
        world
            .instances
            .push(id, Mat4::from_translation(Vec3::new(10.0, 1.0, 0.0)));
        world.instances.attribs.set(names::ID, vec![7, 9]).unwrap();
        world
            .instances
            .attribs
            .set(names::CD, vec![Vec3::ONE, Vec3::X])
            .unwrap();
        let (accel, root) = build(world);
        assert_eq!((accel.objects.len(), accel.instances, accel.triangles), (3, 3, 2));

        let mut hit = Hit::none(f32::MAX);
        let (o, d) = (Vec3::new(1.5, 10.0, 1.5), Vec3::NEG_Y);
        assert!(accel.intersect(root, o, d, 0.0, 0.0, 0, false, &mut hit));
        assert!((hit.t - 8.0).abs() < 1e-5);
        let s = accel.surface(root, &hit, o, d, 0.0);
        assert_eq!((s.id, s.color), (7, Vec3::ONE));
        assert!((s.normal - Vec3::Y).length() < 1e-5);
        assert!((s.object_position - Vec3::new(0.75, 0.0, 0.75)).length() < 1e-5);

        let mut hit = Hit::none(f32::MAX);
        let o = Vec3::new(11.0, 10.0, 0.0);
        assert!(accel.intersect(root, o, d, 0.0, 0.0, 0, false, &mut hit));
        assert!((hit.t - 7.0).abs() < 1e-5);
        assert_eq!(accel.surface(root, &hit, o, d, 0.0).color, Vec3::X);

        let mut hit = Hit::none(f32::MAX);
        assert!(!accel.intersect(root, Vec3::new(4.0, 10.0, 0.0), d, 0.0, 0.0, 0, false, &mut hit));
        let mut hit = Hit::none(5.0);
        assert!(!accel.intersect(root, o, d, 0.0, 0.0, 0, true, &mut hit), "too far");
    }

    #[test]
    fn spheres_and_curves_match_their_formulas() {
        let mut points = Geometry::from_points(vec![Vec3::new(0.0, 0.0, -5.0)]);
        points.points_mut().set(names::PSCALE, vec![1.5f32]).unwrap();
        let (accel, root) = build(points);
        let mut hit = Hit::none(f32::MAX);
        assert!(accel.intersect(root, Vec3::ZERO, Vec3::NEG_Z, 0.0, 0.0, 0, false, &mut hit));
        assert!((hit.t - 3.5).abs() < 1e-5);
        assert!((hit.normal - Vec3::Z).length() < 1e-5);
        // Off axis: t = b - sqrt(r² - d²).
        let d = Vec3::new(0.2, 0.0, -1.0).normalize();
        let mut hit = Hit::none(f32::MAX);
        assert!(accel.intersect(root, Vec3::ZERO, d, 0.0, 0.0, 0, false, &mut hit));
        let b = Vec3::new(0.0, 0.0, -5.0).dot(d);
        let expect = b - (1.5f32 * 1.5 - (25.0 - b * b)).sqrt();
        assert!((hit.t - expect).abs() < 1e-4);

        let mut curve = Geometry::new();
        curve.add_points([Vec3::new(-2.0, 0.0, -4.0), Vec3::new(2.0, 0.0, -4.0)]);
        curve.add_polyline(&[0, 1]);
        curve.points_mut().set("width", vec![1.0f32, 1.0]).unwrap();
        let (accel, root) = build(curve);
        let mut hit = Hit::none(f32::MAX);
        assert!(accel.intersect(root, Vec3::ZERO, Vec3::NEG_Z, 0.0, 0.0, 0, false, &mut hit));
        assert!((hit.t - 3.5).abs() < 1e-4, "{}", hit.t);
        assert!((hit.normal - Vec3::Z).length() < 1e-4);
        // The round end.
        let mut hit = Hit::none(f32::MAX);
        assert!(accel.intersect(
            root,
            Vec3::new(2.3, 0.0, 0.0),
            Vec3::NEG_Z,
            0.0,
            0.0,
            0,
            false,
            &mut hit
        ));
        assert!((hit.t - (4.0 - 0.4)).abs() < 1e-4, "{}", hit.t);
        let mut hit = Hit::none(f32::MAX);
        assert!(!accel.intersect(
            root,
            Vec3::new(2.6, 0.0, 0.0),
            Vec3::NEG_Z,
            0.0,
            0.0,
            0,
            false,
            &mut hit
        ));
    }

    #[test]
    fn spinning_and_nested_instances_are_where_their_motion_puts_them() {
        // A blade: a quad two metres out from the hub, in a rotor that spins about Y, in a
        // carriage that drives along X.
        let mut rotor = Geometry::new();
        let blade = rotor.instances.add_prototype(Arc::new(quad()));
        rotor.instances.push(blade, Mat4::from_translation(Vec3::X * 3.0));
        let mut carriage = Geometry::new();
        let id = carriage.instances.add_prototype(Arc::new(rotor));
        carriage.instances.push(id, Mat4::from_translation(Vec3::Y * 1.0));
        carriage
            .instances
            .attribs
            .set(names::W, vec![Vec3::Y * std::f32::consts::FRAC_PI_2])
            .unwrap();
        let mut world = Geometry::new();
        let id = world.instances.add_prototype(Arc::new(carriage));
        world.instances.push(id, Mat4::IDENTITY);
        world.instances.attribs.set(names::V, vec![Vec3::X * 4.0]).unwrap();
        for budget in [0, 1000] {
            let (accel, roots) = Accel::build(
                &[Arc::new(world.clone())],
                &HashMap::new(),
                &[1.0],
                &[1.0],
                &[false],
                &[false],
                1.0,
                budget,
            );
            let down = |x: f32, z: f32, time: f32| {
                let mut hit = Hit::none(f32::MAX);
                let o = Vec3::new(x, 5.0, z);
                accel
                    .intersect(roots[0], o, Vec3::NEG_Y, 0.0, time, 0, false, &mut hit)
                    .then(|| (hit.t, accel.surface(roots[0], &hit, o, Vec3::NEG_Y, time)))
            };
            // At the start the blade is at x = 3; a quarter turn about Y a second later puts it
            // at z = -3, and the carriage has driven 4 m.
            let (t, s) = down(3.0, 0.0, 0.0).expect("the blade at the start");
            assert!((t - 4.0).abs() < 1e-4);
            assert!((s.normal - Vec3::Y).length() < 1e-4);
            // A twentieth of a second on it has swung 4.5 degrees and been carried 0.2 m.
            let angle = std::f32::consts::FRAC_PI_2 * 0.05;
            let at = Vec3::new(0.2 + 3.0 * cos(angle), 0.0, -3.0 * sin(angle));
            let (_, s) = down(at.x, at.z, 0.05).expect("the blade a moment later");
            let expect = Vec3::X * 4.0 + (Vec3::Y * std::f32::consts::FRAC_PI_2).cross(at - Vec3::X * 0.2);
            assert!((s.velocity - expect).length() < 0.4, "{} vs {expect}", s.velocity);
            assert!(down(at.x + 1.3, at.z, 0.05).is_none());
            if budget > 0 {
                // Baked into one mesh, the blade moves straight instead of turning, which is
                // only meant for the small angles of a shutter.
                assert_eq!(accel.instances, 0);
                continue;
            }
            // A quarter turn about Y, a second later, puts the blade at z = -3, 4 m along.
            assert!(down(3.0, 0.0, 1.0).is_none());
            assert!(down(4.0, -3.0, 1.0).is_some());
            // Half way: an eighth of a turn, 2 m along.
            let r = 3.0 * std::f32::consts::FRAC_1_SQRT_2;
            let (_, s) = down(2.0 + r, -r, 0.5).expect("the blade half way");
            // It is carried along X and swings towards -Z around the hub.
            let expect = Vec3::X * 4.0 + (Vec3::Y * std::f32::consts::FRAC_PI_2).cross(Vec3::new(r, 0.0, -r));
            assert!((s.velocity - expect).length() < 1e-3, "{} vs {expect}", s.velocity);
            assert!(down(2.0 - r, r, 0.5).is_none());
        }
    }

    #[test]
    fn baked_instances_trace_like_instances() {
        // A cloud of small tilted quads with tints, ids and motion, in a prototype placed twice.
        let leaf = Arc::new(quad());
        let mut spray = Geometry::new();
        let id = spray.instances.add_prototype(leaf);
        let mut rng = wurld_core::Rng::new(5);
        let (mut tints, mut ids, mut v, mut w) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for i in 0..200 {
            let at = Vec3::new(rng.range(-5.0, 5.0), rng.range(0.0, 6.0), rng.range(-5.0, 5.0));
            let turn = wurld_core::Quat::from_euler(
                glam::EulerRot::XYZ,
                rng.range(-1.0, 1.0),
                rng.range(-3.0, 3.0),
                rng.range(-1.0, 1.0),
            );
            spray
                .instances
                .push(id, Mat4::from_scale_rotation_translation(Vec3::splat(0.4), turn, at));
            tints.push(Vec3::new(rng.f32(), rng.f32(), rng.f32()));
            ids.push(100 + i);
            v.push(Vec3::new(rng.range(-1.0, 1.0), 0.0, rng.range(-1.0, 1.0)));
            w.push(Vec3::new(rng.range(-2.0, 2.0), rng.range(-2.0, 2.0), 0.0));
        }
        spray.instances.attribs.set(names::CD, tints).unwrap();
        spray.instances.attribs.set(names::ID, ids).unwrap();
        spray.instances.attribs.set(names::V, v).unwrap();
        spray.instances.attribs.set(names::W, w).unwrap();
        let mut world = Geometry::new();
        let id = world.instances.add_prototype(Arc::new(spray));
        world.instances.push(id, Mat4::IDENTITY);
        world.instances.push(id, Mat4::from_translation(Vec3::X * 20.0));
        let build = |shutter: f32, budget: usize| {
            Accel::build(
                &[Arc::new(world.clone())],
                &HashMap::new(),
                &[1.0],
                &[1.0],
                &[false],
                &[false],
                shutter,
                budget,
            )
        };
        let ((plain, plain_root), (baked, baked_root), (loose, loose_root)) =
            (build(0.02, 0), build(0.02, 1_000_000), build(0.2, 0));
        assert_eq!((plain.instances, baked.instances), (202, 0));
        let mut found = 0;
        for i in 0..4000 {
            let o = Vec3::new(rng.range(-6.0, 26.0), 12.0, rng.range(-6.0, 6.0));
            let d = Vec3::new(rng.range(-0.4, 0.4), -1.0, rng.range(-0.4, 0.4)).normalize();
            // At the frame time the two are the same picture; during the shutter a baked leaf
            // moves straight where an instanced one turns, which over 0.02 s is very close.
            let time = if i % 2 == 0 { 0.0 } else { rng.range(0.0, 0.02) };
            let (mut a, mut b, mut c) = (Hit::none(f32::MAX), Hit::none(f32::MAX), Hit::none(f32::MAX));
            let hit_a = plain.intersect(plain_root[0], o, d, 0.0, time, 0, false, &mut a);
            let hit_b = baked.intersect(baked_root[0], o, d, 0.0, time, 0, false, &mut b);
            let hit_c = loose.intersect(loose_root[0], o, d, 0.0, time, 0, false, &mut c);
            // Boxes ten times looser than the motion needs find nothing more: the tight ones are safe.
            assert_eq!((hit_a, a.t), (hit_c, c.t));
            if time == 0.0 {
                assert_eq!(hit_a, hit_b);
            }
            if hit_a && hit_b && (a.t - b.t).abs() < 0.01 {
                found += 1;
                let (sa, sb) = (
                    plain.surface(plain_root[0], &a, o, d, time),
                    baked.surface(baked_root[0], &b, o, d, time),
                );
                assert_eq!(sa.id, sb.id);
                assert!((sa.color - sb.color).length() < 1e-4);
                assert!((sa.normal - sb.normal).length() < 0.05);
                assert!(
                    (sa.velocity - sb.velocity).length() < 0.05,
                    "{} vs {}",
                    sa.velocity,
                    sb.velocity
                );
            }
        }
        assert!(found > 300, "{found}");
    }

    #[test]
    fn moving_instances_follow_time() {
        let mut world = Geometry::new();
        let id = world.instances.add_prototype(Arc::new(quad()));
        world.instances.push(id, Mat4::IDENTITY);
        world.instances.attribs.set(names::V, vec![Vec3::X * 10.0]).unwrap();
        let (accel, roots) = Accel::build(
            &[Arc::new(world)],
            &HashMap::new(),
            &[1.0],
            &[1.0],
            &[false],
            &[false],
            0.5,
            0,
        );
        let o = Vec3::new(4.0, 5.0, 0.0);
        let mut hit = Hit::none(f32::MAX);
        assert!(!accel.intersect(roots[0], o, Vec3::NEG_Y, 0.0, 0.0, 0, false, &mut hit));
        assert!(accel.intersect(roots[0], o, Vec3::NEG_Y, 0.0, 0.4, 0, false, &mut hit));
        assert_eq!(
            accel.surface(roots[0], &hit, o, Vec3::NEG_Y, 0.4).velocity,
            Vec3::X * 10.0
        );
    }
}
