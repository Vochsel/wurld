//! Houdini-style geometry: points, primitives that index them through
//! vertices, attributes on each class, and packed instances of other geometry.

use crate::attr::{AttribClass, AttribError, AttribSet};
use crate::material::Material;
use crate::math::{Aabb, Mat3, Mat4, Vec3};
use crate::names;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrimKind {
    /// A closed face. Vertices run anticlockwise seen from the front.
    Polygon,
    /// An open curve through its vertices.
    Polyline,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GeometryError {
    #[error(transparent)]
    Attrib(#[from] AttribError),
    #[error("{class:?} attributes hold {got} elements, expected {expected}")]
    Count {
        class: AttribClass,
        got: usize,
        expected: usize,
    },
    #[error("the point attribute `P` is missing or is not vec3")]
    NoPositions,
    #[error("point {0} has a position that is not finite")]
    NotFinite(usize),
    #[error("vertex {vertex} refers to point {point}, but there are {points} points")]
    PointIndex { vertex: usize, point: u32, points: usize },
    #[error("primitive {prim} has {vertices} vertices, which is too few for a {kind:?}")]
    TooFewVertices {
        prim: usize,
        kind: PrimKind,
        vertices: usize,
    },
    #[error("the primitive vertex ranges are not a partition of the vertices")]
    PrimRanges,
    #[error("instance {instance} refers to prototype {prototype}, but there are {prototypes}")]
    PrototypeIndex {
        instance: usize,
        prototype: u32,
        prototypes: usize,
    },
    #[error("instances hold {got} {what}, expected {expected}")]
    InstanceCount {
        what: &'static str,
        got: usize,
        expected: usize,
    },
    #[error("material `{0}` is defined twice with different settings")]
    MaterialConflict(String),
    #[error("in prototype {index}: {error}")]
    Prototype { index: usize, error: Box<GeometryError> },
}

/// Packed instances: shared prototypes placed many times. A forest of 100,000
/// trees stores a few tree geometries and 100,000 transforms.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Instances {
    prototypes: Vec<Arc<Geometry>>,
    prototype_ids: Arc<Vec<u32>>,
    transforms: Arc<Vec<Mat4>>,
    /// Per-instance attributes, such as `Cd` (tint), `id` and `variant`.
    pub attribs: AttribSet,
}

impl Instances {
    pub fn len(&self) -> usize {
        self.transforms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.transforms.is_empty()
    }

    pub fn prototypes(&self) -> &[Arc<Geometry>] {
        &self.prototypes
    }

    /// The prototype index of each instance.
    pub fn prototype_ids(&self) -> &[u32] {
        &self.prototype_ids
    }

    /// The local-to-parent transform of each instance.
    pub fn transforms(&self) -> &[Mat4] {
        &self.transforms
    }

    /// Registers a prototype and returns its index. The same `Arc` is only stored once.
    pub fn add_prototype(&mut self, geometry: Arc<Geometry>) -> u32 {
        match self.prototypes.iter().position(|p| Arc::ptr_eq(p, &geometry)) {
            Some(i) => i as u32,
            None => {
                self.prototypes.push(geometry);
                self.prototypes.len() as u32 - 1
            }
        }
    }

    pub fn push(&mut self, prototype: u32, transform: Mat4) {
        Arc::make_mut(&mut self.prototype_ids).push(prototype);
        Arc::make_mut(&mut self.transforms).push(transform);
        self.attribs.resize(self.transforms.len());
    }

    /// Adds many instances at once.
    pub fn extend(&mut self, items: impl IntoIterator<Item = (u32, Mat4)>) {
        let ids = Arc::make_mut(&mut self.prototype_ids);
        let transforms = Arc::make_mut(&mut self.transforms);
        for (id, transform) in items {
            ids.push(id);
            transforms.push(transform);
        }
        self.attribs.resize(transforms.len());
    }

    fn append(&mut self, other: &Instances) -> Result<(), AttribError> {
        if other.is_empty() {
            return Ok(());
        }
        let mut attribs = self.attribs.clone();
        attribs.append(&other.attribs)?;
        self.attribs = attribs;
        let remap: Vec<u32> = other.prototypes.iter().map(|p| self.add_prototype(p.clone())).collect();
        Arc::make_mut(&mut self.prototype_ids).extend(other.prototype_ids.iter().map(|&i| remap[i as usize]));
        Arc::make_mut(&mut self.transforms).extend_from_slice(&other.transforms);
        Ok(())
    }
}

/// One mesh placed in the world, from [`Geometry::flatten`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatInstance {
    /// Index into [`FlatScene::meshes`].
    pub mesh: u32,
    pub transform: Mat4,
    /// Product of the `Cd` of every instance level above the mesh.
    pub tint: Vec3,
    /// The `id` of the innermost instance that has one, or -1.
    pub id: i32,
}

/// Nested instancing resolved to two levels: distinct meshes and where they go.
/// Only the points and primitives of each mesh count; its own instances
/// appear as further entries.
#[derive(Clone, Debug, Default)]
pub struct FlatScene {
    pub meshes: Vec<Arc<Geometry>>,
    pub instances: Vec<FlatInstance>,
}

/// What [`Geometry::flatten`] would produce, counted without building it:
/// the distinct meshes and how many times each is placed. A forest of a
/// million trees with ten thousand leaves each is counted in the time it
/// takes to read one tree.
#[derive(Clone, Debug, Default)]
pub struct Census {
    /// Each distinct mesh with its number of placements.
    pub meshes: Vec<(Arc<Geometry>, u64)>,
}

impl Census {
    /// Placements of all meshes: the length `flatten().instances` would have.
    pub fn placements(&self) -> u64 {
        self.meshes.iter().fold(0, |sum, (_, n)| sum.saturating_add(*n))
    }

    /// Primitives after instancing.
    pub fn prims(&self) -> u64 {
        self.meshes.iter().fold(0, |sum, (mesh, n)| {
            sum.saturating_add(n.saturating_mul(mesh.num_prims() as u64))
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeoStats {
    pub points: usize,
    pub vertices: usize,
    pub prims: usize,
    /// Instances directly in this geometry.
    pub instances: usize,
    pub prototypes: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    points: AttribSet,
    vertices: AttribSet,
    prims: AttribSet,
    detail: AttribSet,
    /// The point of each vertex.
    vertex_points: Arc<Vec<u32>>,
    /// The first vertex of each primitive, then the vertex count.
    prim_starts: Arc<Vec<u32>>,
    prim_kinds: Arc<Vec<PrimKind>>,
    pub instances: Instances,
    /// Materials used by the `material` primitive attribute, by name. They
    /// travel with the geometry so an asset is self-contained.
    pub materials: BTreeMap<String, Arc<Material>>,
}

impl Default for Geometry {
    fn default() -> Self {
        let mut points = AttribSet::default();
        points
            .set(names::P, Vec::<Vec3>::new())
            .expect("an empty column fits an empty set");
        Self {
            points,
            vertices: AttribSet::default(),
            prims: AttribSet::default(),
            detail: AttribSet::with_len(1),
            vertex_points: Arc::default(),
            prim_starts: Arc::new(vec![0]),
            prim_kinds: Arc::default(),
            instances: Instances::default(),
            materials: BTreeMap::new(),
        }
    }
}

impl Geometry {
    pub fn new() -> Self {
        Self::default()
    }

    /// A geometry of loose points.
    pub fn from_points(positions: Vec<Vec3>) -> Self {
        let mut geo = Self::new();
        geo.points = AttribSet::with_len(positions.len());
        geo.points.set(names::P, positions).expect("one position per point");
        geo
    }

    /// A geometry that is a single packed instance of `prototype`.
    pub fn packed(prototype: Arc<Geometry>, transform: Mat4) -> Self {
        let mut geo = Self::new();
        let id = geo.instances.add_prototype(prototype);
        geo.instances.push(id, transform);
        geo
    }

    pub fn num_points(&self) -> usize {
        self.points.len()
    }

    pub fn num_vertices(&self) -> usize {
        self.vertex_points.len()
    }

    pub fn num_prims(&self) -> usize {
        self.prim_kinds.len()
    }

    /// True when two poses still share their original connectivity. Editing a
    /// point attribute (including position) preserves this, adding or rewiring
    /// a face breaks it. Separately built meshes can match without sharing.
    pub fn shares_topology(&self, other: &Self) -> bool {
        self.num_points() == other.num_points()
            && Arc::ptr_eq(&self.vertex_points, &other.vertex_points)
            && Arc::ptr_eq(&self.prim_starts, &other.prim_starts)
            && Arc::ptr_eq(&self.prim_kinds, &other.prim_kinds)
    }

    pub fn stats(&self) -> GeoStats {
        GeoStats {
            points: self.num_points(),
            vertices: self.num_vertices(),
            prims: self.num_prims(),
            instances: self.instances.len(),
            prototypes: self.instances.prototypes.len(),
        }
    }

    /// True if there are no points, primitives or instances.
    pub fn is_empty(&self) -> bool {
        self.num_points() == 0 && self.instances.is_empty()
    }

    pub fn attribs(&self, class: AttribClass) -> &AttribSet {
        match class {
            AttribClass::Point => &self.points,
            AttribClass::Vertex => &self.vertices,
            AttribClass::Prim => &self.prims,
            AttribClass::Detail => &self.detail,
        }
    }

    /// Mutable attributes. Add, change and remove columns freely, but do not
    /// resize the set or remove `P`: use the methods of `Geometry` to add elements.
    pub fn attribs_mut(&mut self, class: AttribClass) -> &mut AttribSet {
        match class {
            AttribClass::Point => &mut self.points,
            AttribClass::Vertex => &mut self.vertices,
            AttribClass::Prim => &mut self.prims,
            AttribClass::Detail => &mut self.detail,
        }
    }

    pub fn points(&self) -> &AttribSet {
        &self.points
    }

    pub fn points_mut(&mut self) -> &mut AttribSet {
        &mut self.points
    }

    pub fn prims(&self) -> &AttribSet {
        &self.prims
    }

    pub fn prims_mut(&mut self) -> &mut AttribSet {
        &mut self.prims
    }

    pub fn positions(&self) -> &[Vec3] {
        self.points.get(names::P).expect("geometry always has P")
    }

    pub fn positions_mut(&mut self) -> &mut Vec<Vec3> {
        self.points.get_mut(names::P).expect("geometry always has P")
    }

    pub fn add_point(&mut self, position: Vec3) -> u32 {
        self.add_points([position])
    }

    /// Adds points and returns the index of the first.
    pub fn add_points(&mut self, positions: impl IntoIterator<Item = Vec3>) -> u32 {
        let first = self.num_points();
        let p = self.positions_mut();
        p.extend(positions);
        let len = p.len();
        // Grow the other columns; P already has the new length.
        self.points.resize(len);
        first as u32
    }

    /// Adds a closed face over existing points and returns its index.
    pub fn add_polygon(&mut self, points: &[u32]) -> u32 {
        self.add_prim(PrimKind::Polygon, points)
    }

    /// Adds an open curve over existing points and returns its index.
    pub fn add_polyline(&mut self, points: &[u32]) -> u32 {
        self.add_prim(PrimKind::Polyline, points)
    }

    pub fn add_prim(&mut self, kind: PrimKind, points: &[u32]) -> u32 {
        let vertex_points = Arc::make_mut(&mut self.vertex_points);
        vertex_points.extend_from_slice(points);
        let end = vertex_points.len();
        Arc::make_mut(&mut self.prim_starts).push(end as u32);
        Arc::make_mut(&mut self.prim_kinds).push(kind);
        self.vertices.resize(end);
        self.prims.resize(self.prim_kinds.len());
        self.prim_kinds.len() as u32 - 1
    }

    pub fn prim_kind(&self, prim: usize) -> PrimKind {
        self.prim_kinds[prim]
    }

    /// The vertex indices of a primitive, for reading vertex attributes.
    pub fn prim_vertices(&self, prim: usize) -> Range<usize> {
        self.prim_starts[prim] as usize..self.prim_starts[prim + 1] as usize
    }

    /// The point indices of a primitive, in order.
    pub fn prim_points(&self, prim: usize) -> &[u32] {
        &self.vertex_points[self.prim_vertices(prim)]
    }

    /// The point index of each vertex.
    pub fn vertex_points(&self) -> &[u32] {
        &self.vertex_points
    }

    /// Group membership (0 or 1 per element), stored as the attribute `group:<name>`.
    pub fn group(&self, class: AttribClass, name: &str) -> Option<&[i32]> {
        self.attribs(class).get(&format!("{}{name}", names::GROUP_PREFIX))
    }

    /// Mutable group membership, creating an empty group if needed.
    pub fn group_mut(&mut self, class: AttribClass, name: &str) -> &mut Vec<i32> {
        self.attribs_mut(class)
            .ensure(&format!("{}{name}", names::GROUP_PREFIX), 0)
    }

    /// Appends another geometry: its points, primitives, instances and
    /// materials. Detail attributes of `self` win. Nothing changes on error.
    pub fn merge(&mut self, other: &Geometry) -> Result<(), GeometryError> {
        let conflict = other
            .materials
            .iter()
            .find(|(name, m)| self.materials.get(*name).is_some_and(|ours| ours != *m));
        if let Some((name, _)) = conflict {
            return Err(GeometryError::MaterialConflict(name.clone()));
        }
        let (mut points, mut vertices, mut prims) = (self.points.clone(), self.vertices.clone(), self.prims.clone());
        points.append(&other.points)?;
        vertices.append(&other.vertices)?;
        prims.append(&other.prims)?;
        self.instances.append(&other.instances)?;

        let point_offset = self.num_points() as u32;
        let vertex_offset = self.num_vertices() as u32;
        (self.points, self.vertices, self.prims) = (points, vertices, prims);
        Arc::make_mut(&mut self.vertex_points).extend(other.vertex_points.iter().map(|p| p + point_offset));
        Arc::make_mut(&mut self.prim_starts).extend(other.prim_starts[1..].iter().map(|s| s + vertex_offset));
        Arc::make_mut(&mut self.prim_kinds).extend_from_slice(&other.prim_kinds);
        for (name, column) in other.detail.columns() {
            if !self.detail.has(name) {
                self.detail.insert(name, column.clone())?;
            }
        }
        self.materials
            .extend(other.materials.iter().map(|(k, v)| (k.clone(), v.clone())));
        Ok(())
    }

    /// Transforms points, normals and instances in place.
    pub fn transform(&mut self, m: &Mat4) {
        if *m == Mat4::IDENTITY {
            return;
        }
        for p in self.positions_mut() {
            *p = m.transform_point3(*p);
        }
        let normal_matrix = Mat3::from_mat4(*m).inverse().transpose();
        for attribs in [&mut self.points, &mut self.vertices] {
            if let Some(normals) = attribs.get_mut::<Vec3>(names::N) {
                for n in normals {
                    *n = (normal_matrix * *n).normalize_or_zero();
                }
            }
        }
        if !self.instances.is_empty() {
            for t in Arc::make_mut(&mut self.instances.transforms) {
                *t = *m * *t;
            }
        }
    }

    /// The box around all points and instances.
    pub fn bounds(&self) -> Aabb {
        let mut bounds = Aabb::from_points(self.positions());
        let prototype_bounds: Vec<Aabb> = self.instances.prototypes.iter().map(|p| p.bounds()).collect();
        for (id, transform) in self
            .instances
            .prototype_ids
            .iter()
            .zip(self.instances.transforms.iter())
        {
            bounds = bounds.union(&prototype_bounds[*id as usize].transformed(transform));
        }
        bounds
    }

    /// The area-weighted normal of a polygon (Newell's method), not normalised.
    /// Its length is twice the area.
    pub fn prim_area_normal(&self, prim: usize) -> Vec3 {
        let p = self.positions();
        let points = self.prim_points(prim);
        let mut n = Vec3::ZERO;
        for (i, &a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            n += p[a as usize].cross(p[b as usize]);
        }
        n
    }

    /// Sets the point attribute `N` to smooth normals: the area-weighted
    /// average of the polygons around each point.
    pub fn compute_normals(&mut self) {
        let mut normals = vec![Vec3::ZERO; self.num_points()];
        for prim in 0..self.num_prims() {
            if self.prim_kinds[prim] == PrimKind::Polygon {
                let n = self.prim_area_normal(prim);
                for &point in self.prim_points(prim) {
                    normals[point as usize] += n;
                }
            }
        }
        for n in &mut normals {
            *n = n.normalize_or(Vec3::Y);
        }
        self.points.set(names::N, normals).expect("one normal per point");
    }

    /// Splits polygons with more than three vertices into triangle fans.
    /// Attributes follow their elements. Polygons must be convex.
    pub fn triangulate(&mut self) {
        if (0..self.num_prims()).all(|i| self.prim_kinds[i] != PrimKind::Polygon || self.prim_vertices(i).len() <= 3) {
            return;
        }
        let (mut from_vertex, mut from_prim) = (Vec::new(), Vec::new());
        let (mut starts, mut kinds) = (vec![0u32], Vec::new());
        for prim in 0..self.num_prims() {
            let range = self.prim_vertices(prim);
            let kind = self.prim_kinds[prim];
            let mut emit = |vertices: &[usize]| {
                from_vertex.extend(vertices.iter().map(|&v| v as u32));
                starts.push(from_vertex.len() as u32);
                kinds.push(kind);
                from_prim.push(prim as u32);
            };
            if kind == PrimKind::Polygon && range.len() > 3 {
                for i in 1..range.len() - 1 {
                    emit(&[range.start, range.start + i, range.start + i + 1]);
                }
            } else {
                emit(&range.collect::<Vec<_>>());
            }
        }
        self.vertex_points = Arc::new(from_vertex.iter().map(|&v| self.vertex_points[v as usize]).collect());
        self.vertices = self.vertices.gather(&from_vertex);
        self.prims = self.prims.gather(&from_prim);
        self.prim_starts = Arc::new(starts);
        self.prim_kinds = Arc::new(kinds);
    }

    /// Resolves nested instancing into distinct meshes and their placements.
    pub fn flatten(self: &Arc<Self>) -> FlatScene {
        fn visit(
            geo: &Arc<Geometry>,
            transform: Mat4,
            tint: Vec3,
            id: i32,
            seen: &mut HashMap<*const Geometry, u32>,
            out: &mut FlatScene,
        ) {
            if geo.num_points() > 0 {
                let mesh = *seen.entry(Arc::as_ptr(geo)).or_insert_with(|| {
                    out.meshes.push(geo.clone());
                    out.meshes.len() as u32 - 1
                });
                out.instances.push(FlatInstance {
                    mesh,
                    transform,
                    tint,
                    id,
                });
            }
            let instances = &geo.instances;
            let tints = instances.attribs.get::<Vec3>(names::CD);
            let ids = instances.attribs.get::<i32>(names::ID);
            for i in 0..instances.len() {
                visit(
                    &instances.prototypes[instances.prototype_ids[i] as usize],
                    transform * instances.transforms[i],
                    tints.map_or(tint, |t| tint * t[i]),
                    ids.map_or(id, |ids| ids[i]),
                    seen,
                    out,
                );
            }
        }
        let mut out = FlatScene::default();
        visit(self, Mat4::IDENTITY, Vec3::ONE, -1, &mut HashMap::new(), &mut out);
        out
    }

    /// Counts what [`Geometry::flatten`] would produce without building it.
    /// Shared prototypes are visited once, so the cost does not grow with the
    /// number of placements.
    pub fn census(self: &Arc<Self>) -> Census {
        type Counts = Arc<Vec<(usize, u64)>>;
        fn visit(
            geo: &Arc<Geometry>,
            meshes: &mut Vec<Arc<Geometry>>,
            index: &mut HashMap<*const Geometry, usize>,
            memo: &mut HashMap<*const Geometry, Counts>,
        ) -> Counts {
            let key = Arc::as_ptr(geo);
            if let Some(known) = memo.get(&key) {
                return known.clone();
            }
            let mut counts: BTreeMap<usize, u64> = BTreeMap::new();
            if geo.num_points() > 0 {
                let mesh = *index.entry(key).or_insert_with(|| {
                    meshes.push(geo.clone());
                    meshes.len() - 1
                });
                counts.insert(mesh, 1);
            }
            let mut uses = vec![0u64; geo.instances.prototypes.len()];
            for id in geo.instances.prototype_ids.iter() {
                uses[*id as usize] += 1;
            }
            for (prototype, uses) in geo.instances.prototypes.iter().zip(uses) {
                if uses == 0 {
                    continue;
                }
                for (mesh, n) in visit(prototype, meshes, index, memo).iter() {
                    let total = counts.entry(*mesh).or_default();
                    *total = total.saturating_add(uses.saturating_mul(*n));
                }
            }
            let counts: Counts = Arc::new(counts.into_iter().collect());
            memo.insert(key, counts.clone());
            counts
        }
        let mut meshes = Vec::new();
        let counts = visit(self, &mut meshes, &mut HashMap::new(), &mut HashMap::new());
        let mut placed = vec![0; meshes.len()];
        for (mesh, n) in counts.iter() {
            placed[*mesh] = *n;
        }
        Census {
            meshes: meshes.into_iter().zip(placed).collect(),
        }
    }

    /// Bakes every instance into real points and primitives. Use for export
    /// and tests; renderers should use [`Geometry::flatten`].
    pub fn realize(self: &Arc<Self>) -> Result<Geometry, GeometryError> {
        let flat = self.flatten();
        let mut out = Geometry::new();
        for instance in &flat.instances {
            let mut part = (*flat.meshes[instance.mesh as usize]).clone();
            part.instances = Instances::default();
            part.transform(&instance.transform);
            if instance.tint != Vec3::ONE {
                for c in part.points.ensure(names::CD, Vec3::ONE) {
                    *c *= instance.tint;
                }
            }
            out.merge(&part)?;
        }
        Ok(out)
    }

    /// Every material reachable from this geometry, including through instances.
    pub fn collect_materials(&self) -> Result<BTreeMap<String, Arc<Material>>, GeometryError> {
        fn visit(geo: &Geometry, out: &mut BTreeMap<String, Arc<Material>>) -> Result<(), GeometryError> {
            for (name, material) in &geo.materials {
                match out.get(name) {
                    Some(existing) if existing != material => {
                        return Err(GeometryError::MaterialConflict(name.clone()));
                    }
                    Some(_) => {}
                    None => {
                        out.insert(name.clone(), material.clone());
                    }
                }
            }
            geo.instances.prototypes.iter().try_for_each(|p| visit(p, out))
        }
        let mut out = BTreeMap::new();
        visit(self, &mut out)?;
        Ok(out)
    }

    /// Checks every structural invariant, here and in each prototype.
    pub fn validate(&self) -> Result<(), GeometryError> {
        let count = |class, got: usize, expected: usize| {
            if got == expected {
                Ok(())
            } else {
                Err(GeometryError::Count { class, got, expected })
            }
        };
        count(AttribClass::Vertex, self.vertices.len(), self.vertex_points.len())?;
        count(AttribClass::Prim, self.prims.len(), self.prim_kinds.len())?;
        count(AttribClass::Detail, self.detail.len(), 1)?;
        for attribs in [
            &self.points,
            &self.vertices,
            &self.prims,
            &self.detail,
            &self.instances.attribs,
        ] {
            attribs.validate()?;
        }
        let positions = self.points.get::<Vec3>(names::P).ok_or(GeometryError::NoPositions)?;
        if let Some(i) = positions.iter().position(|p| !p.is_finite()) {
            return Err(GeometryError::NotFinite(i));
        }
        if let Some((vertex, &point)) = self
            .vertex_points
            .iter()
            .enumerate()
            .find(|(_, p)| **p as usize >= positions.len())
        {
            return Err(GeometryError::PointIndex {
                vertex,
                point,
                points: positions.len(),
            });
        }
        let starts = &self.prim_starts;
        if starts.len() != self.prim_kinds.len() + 1
            || starts[0] != 0
            || *starts.last().expect("starts is never empty") as usize != self.vertex_points.len()
            || starts.windows(2).any(|w| w[0] > w[1])
        {
            return Err(GeometryError::PrimRanges);
        }
        for (prim, &kind) in self.prim_kinds.iter().enumerate() {
            let vertices = self.prim_vertices(prim).len();
            let least = if kind == PrimKind::Polygon { 3 } else { 2 };
            if vertices < least {
                return Err(GeometryError::TooFewVertices { prim, kind, vertices });
            }
        }
        let instances = &self.instances;
        for (what, got) in [
            ("prototype ids", instances.prototype_ids.len()),
            ("attribute rows", instances.attribs.len()),
        ] {
            if got != instances.transforms.len() {
                return Err(GeometryError::InstanceCount {
                    what,
                    got,
                    expected: instances.transforms.len(),
                });
            }
        }
        if let Some((instance, &prototype)) = instances
            .prototype_ids
            .iter()
            .enumerate()
            .find(|(_, p)| **p as usize >= instances.prototypes.len())
        {
            return Err(GeometryError::PrototypeIndex {
                instance,
                prototype,
                prototypes: instances.prototypes.len(),
            });
        }
        for (index, prototype) in instances.prototypes.iter().enumerate() {
            prototype.validate().map_err(|error| GeometryError::Prototype {
                index,
                error: Box::new(error),
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attr::Column;

    pub(crate) fn quad(size: f32) -> Geometry {
        let mut geo = Geometry::new();
        let first = geo.add_points([
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, size),
            Vec3::new(size, 0.0, size),
            Vec3::new(size, 0.0, 0.0),
        ]);
        geo.add_polygon(&[first, first + 1, first + 2, first + 3]);
        geo
    }

    #[test]
    fn build_merge_validate() {
        let mut a = quad(1.0);
        a.prims_mut().set_constant_str(names::MATERIAL, "grass");
        let mut b = quad(2.0);
        b.transform(&Mat4::from_translation(Vec3::X * 5.0));
        let line = b.add_polyline(&[0, 2]);
        assert_eq!(line, 1);
        a.merge(&b).unwrap();
        a.validate().unwrap();
        assert_eq!(
            a.stats(),
            GeoStats {
                points: 8,
                vertices: 10,
                prims: 3,
                instances: 0,
                prototypes: 0
            }
        );
        assert_eq!(a.prim_points(1), [4, 5, 6, 7]);
        assert_eq!(a.prim_points(2), [4, 6]);
        assert_eq!(a.prim_kind(2), PrimKind::Polyline);
        assert_eq!(
            a.prims().strings(names::MATERIAL).unwrap().iter().collect::<Vec<_>>(),
            ["grass", "", ""]
        );
        assert_eq!(a.bounds(), Aabb::new(Vec3::ZERO, Vec3::new(7.0, 0.0, 2.0)));
    }

    #[test]
    fn clones_share_columns_until_written() {
        let a = quad(1.0);
        let mut b = a.clone();
        assert_eq!(a.positions().as_ptr(), b.positions().as_ptr());
        b.positions_mut()[0].y = 3.0;
        assert_eq!(a.positions()[0].y, 0.0);
    }

    #[test]
    fn normals_face_up_and_follow_transforms() {
        let mut geo = quad(1.0);
        geo.compute_normals();
        assert_eq!(geo.points().get::<Vec3>(names::N).unwrap(), [Vec3::Y; 4]);
        geo.transform(&Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2));
        let n = geo.points().get::<Vec3>(names::N).unwrap()[0];
        assert!((n - Vec3::Z).length() < 1e-5, "{n}");
        geo.transform(&Mat4::from_scale(Vec3::new(1.0, 5.0, 0.2)));
        assert!((geo.points().get::<Vec3>(names::N).unwrap()[0].length() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn triangulate_keeps_attributes() {
        let mut geo = quad(1.0);
        geo.prims_mut().set_constant_str(names::MATERIAL, "stone");
        geo.attribs_mut(AttribClass::Vertex)
            .set("corner", vec![0, 1, 2, 3])
            .unwrap();
        geo.add_polyline(&[0, 1]);
        geo.triangulate();
        geo.validate().unwrap();
        assert_eq!(geo.num_prims(), 3);
        assert_eq!(geo.prim_points(1), [0, 2, 3]);
        assert_eq!(
            geo.attribs(AttribClass::Vertex).get::<i32>("corner").unwrap()[..6],
            [0, 1, 2, 0, 2, 3]
        );
        assert_eq!(geo.prims().strings(names::MATERIAL).unwrap().get(1), "stone");
        assert_eq!(geo.prim_kind(2), PrimKind::Polyline);
    }

    #[test]
    fn instances_are_cheap_and_flatten() {
        let tree = Arc::new(quad(1.0));
        let mut forest = Geometry::new();
        let id = forest.instances.add_prototype(tree.clone());
        assert_eq!(forest.instances.add_prototype(tree.clone()), id);
        forest
            .instances
            .extend((0..1000).map(|i| (id, Mat4::from_translation(Vec3::X * i as f32))));
        forest
            .instances
            .attribs
            .set(names::CD, vec![Vec3::splat(0.5); 1000])
            .unwrap();
        forest.validate().unwrap();
        assert_eq!(forest.bounds().max.x, 1000.0);

        // Two forests inside a world: still one mesh.
        let forest = Arc::new(forest);
        let mut world = quad(50.0);
        let id = world.instances.add_prototype(forest);
        world.instances.push(id, Mat4::IDENTITY);
        world.instances.push(id, Mat4::from_translation(Vec3::Z * 100.0));
        let world = Arc::new(world);
        let flat = world.flatten();
        assert_eq!(flat.meshes.len(), 2);
        assert_eq!(flat.instances.len(), 2001);
        assert_eq!(flat.instances[2000].tint, Vec3::splat(0.5));
        assert_eq!(
            flat.instances[2000].transform.w_axis.truncate(),
            Vec3::new(999.0, 0.0, 100.0)
        );

        let real = world.realize().unwrap();
        real.validate().unwrap();
        assert_eq!(real.num_prims(), 2001);
        assert_eq!(real.bounds(), world.bounds());
    }

    #[test]
    fn census_counts_what_flatten_builds() {
        let leaf = Arc::new(quad(0.1));
        let mut tree = quad(1.0);
        let id = tree.instances.add_prototype(leaf.clone());
        tree.instances.extend((0..50).map(|_| (id, Mat4::IDENTITY)));
        let tree = Arc::new(tree);
        let mut forest = Geometry::new();
        let id = forest.instances.add_prototype(tree.clone());
        forest.instances.extend((0..300).map(|_| (id, Mat4::IDENTITY)));
        // A prototype that nothing places is not counted.
        forest.instances.add_prototype(Arc::new(quad(7.0)));
        let forest = Arc::new(forest);

        let census = forest.census();
        let flat = forest.flatten();
        assert_eq!(census.meshes.len(), flat.meshes.len());
        assert_eq!(census.placements(), flat.instances.len() as u64);
        assert_eq!(census.prims(), 300 + 300 * 50);
        for (mesh, placed) in &census.meshes {
            let index = flat.meshes.iter().position(|m| Arc::ptr_eq(m, mesh)).unwrap();
            let built = flat.instances.iter().filter(|i| i.mesh as usize == index).count();
            assert_eq!(*placed, built as u64);
        }
        assert_eq!(Arc::new(Geometry::new()).census().placements(), 0);
    }

    #[test]
    fn validation_names_the_problem() {
        let mut geo = quad(1.0);
        geo.positions_mut()[2].x = f32::NAN;
        assert_eq!(geo.validate(), Err(GeometryError::NotFinite(2)));
        let mut geo = quad(1.0);
        geo.add_polygon(&[0, 9, 1]);
        assert!(matches!(
            geo.validate(),
            Err(GeometryError::PointIndex { point: 9, .. })
        ));
        let mut geo = quad(1.0);
        geo.add_polygon(&[0, 1]);
        assert!(matches!(
            geo.validate(),
            Err(GeometryError::TooFewVertices { prim: 1, .. })
        ));
        let mut geo = quad(1.0);
        geo.points_mut().resize(2);
        assert!(geo.validate().is_err());
    }

    #[test]
    fn merge_rejects_conflicts_without_changes() {
        let mut a = quad(1.0);
        a.points_mut().set("heat", vec![1.0f32; 4]).unwrap();
        let mut b = quad(1.0);
        b.points_mut()
            .insert("heat", Column::new(crate::AttribType::I32, 4))
            .unwrap();
        let before = a.clone();
        assert!(a.merge(&b).is_err());
        assert_eq!(a, before);
    }

    #[test]
    fn groups_are_attributes() {
        let mut geo = quad(1.0);
        geo.group_mut(AttribClass::Point, "edge")[1] = 1;
        assert_eq!(geo.group(AttribClass::Point, "edge").unwrap(), [0, 1, 0, 0]);
        assert!(geo.points().has("group:edge"));
        assert!(geo.group(AttribClass::Prim, "edge").is_none());
    }
}
