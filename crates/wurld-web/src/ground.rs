//! What a viewer needs to walk about a scene and draw a map of it: the height
//! of the ground, what stands on it and where the water is, as grids seen from
//! above; the scene's routes sampled into poses; and where its subjects are.
//!
//! None of this cooks anything: it reads the scene on show.

use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use wurld_core::attr::AttribClass;
use wurld_core::math::Aabb;
use wurld_core::{Geometry, Mat4, PrimKind, Scene, Vec3, names};

/// Numbers before the grids in [`ground_map`]'s result.
pub const GROUND_HEADER: usize = 8;

/// A prototype placed at most this many times is part of the place itself (the
/// terrain, a building); placed more often it is an object standing on it.
const UNIQUE: usize = 4;

/// Grids over a scene's footprint, each `n` by `n`, rows from north (-Z) to
/// south, cells from west (-X) to east. The result is
/// `[n, min_x, min_z, size_x, size_z, 0, 0, 0]` and then three grids:
///
/// `window` is `[min_x, min_z, size_x, size_z]` for a part of the scene at a
/// finer grain; without it the grids cover everything.
///
/// - **height**: the ground in metres: the upward-facing faces of the place's
///   own meshes that fill their footprint (terrain), the highest where they
///   overlap; where there is none, the lowest face of anything else.
/// - **cover**: what stands in each cell: the height in metres of the tallest
///   instanced object there (a tree), or minus the height of a structure (a
///   mesh of the place itself, over two metres above the ground). 0 where the
///   ground is bare.
/// - **water**: the level of the water surface over the cell, or NaN. A
///   surface can run under its banks: there is water to see only where it is
///   above the ground.
pub fn ground_map(scene: &Scene, n: usize, window: Option<[f32; 4]>) -> Vec<f32> {
    let n = n.clamp(2, 2048);
    let mut sizes = BTreeMap::new();
    let grid = match window {
        Some([min_x, min_z, size_x, size_z]) if size_x > 0.0 && size_z > 0.0 => Grid {
            n,
            min_x,
            min_z,
            size_x,
            size_z,
        },
        _ => {
            let mut bounds = size_of(&scene.root, &mut sizes);
            for water in &scene.water {
                let b = water.surface.bounds();
                if !b.is_empty() {
                    bounds = bounds.union(&b);
                }
            }
            if bounds.is_empty() {
                bounds = Aabb {
                    min: Vec3::splat(-1.0),
                    max: Vec3::splat(1.0),
                };
            }
            Grid {
                n,
                min_x: bounds.min.x,
                min_z: bounds.min.z,
                size_x: (bounds.max.x - bounds.min.x).max(1e-3),
                size_z: (bounds.max.z - bounds.min.z).max(1e-3),
            }
        }
    };
    let mut height = vec![f32::NAN; n * n];
    let mut cover = vec![0.0f32; n * n];
    let mut water = vec![f32::NAN; n * n];

    // The place's own meshes, and the objects placed on it.
    let mut own = Vec::new();
    let mut objects = Vec::new();
    collect(&scene.root, Mat4::IDENTITY, 0, &mut own, &mut objects, &mut sizes);
    // Each of the place's own meshes is drawn from above by itself. One that
    // fills its footprint is land: where land overlaps, the highest is the
    // ground (a near terrain over a far one). Anything else (a block of
    // buildings, a bridge, a road laid on the land) is ground only where
    // there is no land under it, and stands on the map as a structure.
    let extent = grid.size_x * grid.size_z;
    let mut land = vec![f32::NAN; n * n];
    let mut low = vec![f32::NAN; n * n];
    let mut high = vec![f32::NAN; n * n];
    let mut layer = vec![f32::NAN; n * n];
    for (geometry, transform) in &own {
        let b = Aabb::from_points(geometry.positions()).transformed(transform);
        let Some((i0, i1, j0, j1)) = grid.span(&b) else {
            continue;
        };
        for j in j0..=j1 {
            layer[j * n + i0..=j * n + i1].fill(f32::NAN);
        }
        grid.raster(geometry, transform, true, &mut layer);
        let mut covered = 0usize;
        for j in j0..=j1 {
            covered += layer[j * n + i0..=j * n + i1].iter().filter(|h| !h.is_nan()).count();
        }
        let cells = (i1 - i0 + 1) * (j1 - j0 + 1);
        let footprint = (b.max.x - b.min.x) * (b.max.z - b.min.z);
        let is_land = covered as f32 > 0.6 * cells as f32 && footprint > 0.02 * extent;
        for j in j0..=j1 {
            for index in j * n + i0..=j * n + i1 {
                let h = layer[index];
                if h.is_nan() {
                    continue;
                }
                if is_land {
                    land[index] = if land[index].is_nan() { h } else { land[index].max(h) };
                } else {
                    low[index] = if low[index].is_nan() { h } else { low[index].min(h) };
                    high[index] = if high[index].is_nan() { h } else { high[index].max(h) };
                }
                layer[index] = f32::NAN;
            }
        }
    }
    for index in 0..n * n {
        height[index] = if land[index].is_nan() { low[index] } else { land[index] };
        let above = high[index] - height[index];
        if above > 2.0 {
            cover[index] = -above;
        }
    }
    for (b, transform) in &objects {
        let b = b.transformed(transform);
        let tall = b.max.y - b.min.y;
        if tall > 1.5 {
            let radius = 0.4 * (b.max.x - b.min.x).min(b.max.z - b.min.z);
            grid.stamp_disc(
                0.5 * (b.min.x + b.max.x),
                0.5 * (b.min.z + b.max.z),
                radius,
                tall,
                &mut cover,
            );
        }
    }
    for surface in &scene.water {
        let mut meshes = Vec::new();
        collect(
            &surface.surface,
            Mat4::IDENTITY,
            0,
            &mut meshes,
            &mut Vec::new(),
            &mut BTreeMap::new(),
        );
        for (geometry, transform) in &meshes {
            grid.raster(geometry, transform, false, &mut water);
        }
    }
    fill_holes(&mut height, n);

    let mut out = Vec::with_capacity(GROUND_HEADER + 3 * n * n);
    out.extend([
        n as f32,
        grid.min_x,
        grid.min_z,
        grid.size_x,
        grid.size_z,
        0.0,
        0.0,
        0.0,
    ]);
    out.extend(height);
    out.extend(cover);
    out.extend(water);
    out
}

/// Bounds of a geometry with everything instanced under it, kept by address so
/// a prototype shared by a million placements is measured once.
fn size_of(geometry: &Arc<Geometry>, sizes: &mut BTreeMap<usize, Aabb>) -> Aabb {
    let key = Arc::as_ptr(geometry) as usize;
    if let Some(known) = sizes.get(&key) {
        return *known;
    }
    let mut bounds = Aabb::from_points(geometry.positions());
    let instances = &geometry.instances;
    let prototypes: Vec<Aabb> = instances.prototypes().iter().map(|p| size_of(p, sizes)).collect();
    for (id, transform) in instances.prototype_ids().iter().zip(instances.transforms()) {
        bounds = bounds.union(&prototypes[*id as usize].transformed(transform));
    }
    sizes.insert(key, bounds);
    bounds
}

/// Walks the instance tree: a prototype placed a few times is entered and its
/// polygons listed in `own`; one placed many times is an object, listed with
/// each of its placements.
fn collect(
    geometry: &Arc<Geometry>,
    transform: Mat4,
    depth: usize,
    own: &mut Vec<(Arc<Geometry>, Mat4)>,
    objects: &mut Vec<(Aabb, Mat4)>,
    sizes: &mut BTreeMap<usize, Aabb>,
) {
    if geometry.num_prims() > 0 {
        own.push((geometry.clone(), transform));
    }
    let instances = &geometry.instances;
    if instances.is_empty() {
        return;
    }
    let mut placed = vec![0usize; instances.prototypes().len()];
    for id in instances.prototype_ids() {
        placed[*id as usize] += 1;
    }
    for (id, local) in instances.prototype_ids().iter().zip(instances.transforms()) {
        let prototype = &instances.prototypes()[*id as usize];
        let world = transform * *local;
        if placed[*id as usize] <= UNIQUE && depth < 6 {
            collect(prototype, world, depth + 1, own, objects, sizes);
        } else {
            let bounds = size_of(prototype, sizes);
            if !bounds.is_empty() {
                objects.push((bounds, world));
            }
        }
    }
}

struct Grid {
    n: usize,
    min_x: f32,
    min_z: f32,
    size_x: f32,
    size_z: f32,
}

impl Grid {
    /// Cell coordinates of a point: cell `i` has its centre at `i + 0.5`.
    fn cell(&self, x: f32, z: f32) -> (f32, f32) {
        let n = self.n as f32;
        ((x - self.min_x) / self.size_x * n, (z - self.min_z) / self.size_z * n)
    }

    fn index(&self, u: f32, v: f32) -> Option<usize> {
        let (i, j) = (u.floor(), v.floor());
        let n = self.n as f32;
        (i >= 0.0 && j >= 0.0 && i < n && j < n).then(|| j as usize * self.n + i as usize)
    }

    /// Writes the height of a mesh's polygons into the cells whose centres
    /// they cover, keeping the highest. `up` keeps only faces that look up.
    fn raster(&self, geometry: &Geometry, transform: &Mat4, up: bool, out: &mut [f32]) {
        let points: Vec<Vec3> = geometry
            .positions()
            .iter()
            .map(|p| transform.transform_point3(*p))
            .collect();
        for prim in 0..geometry.num_prims() {
            if geometry.prim_kind(prim) != PrimKind::Polygon {
                continue;
            }
            let ids = geometry.prim_points(prim);
            for k in 1..ids.len().saturating_sub(1) {
                let (a, b, c) = (
                    points[ids[0] as usize],
                    points[ids[k] as usize],
                    points[ids[k + 1] as usize],
                );
                let normal = (b - a).cross(c - a);
                // Either winding may face up; walls and overhangs are not ground.
                if up && normal.y.abs() < 0.2 * normal.length() {
                    continue;
                }
                self.triangle(a, b, c, out);
            }
        }
    }

    fn triangle(&self, a: Vec3, b: Vec3, c: Vec3, out: &mut [f32]) {
        let (au, av) = self.cell(a.x, a.z);
        let (bu, bv) = self.cell(b.x, b.z);
        let (cu, cv) = self.cell(c.x, c.z);
        let area = (bu - au) * (cv - av) - (cu - au) * (bv - av);
        let last = self.n as f32 - 1.0;
        let mut covered = false;
        if area.abs() > 1e-12 {
            let i0 = (au.min(bu).min(cu) - 0.5).ceil().max(0.0);
            let i1 = (au.max(bu).max(cu) - 0.5).floor().min(last);
            let j0 = (av.min(bv).min(cv) - 0.5).ceil().max(0.0);
            let j1 = (av.max(bv).max(cv) - 0.5).floor().min(last);
            let mut j = j0;
            while j <= j1 {
                let mut i = i0;
                while i <= i1 {
                    let (u, v) = (i + 0.5, j + 0.5);
                    let wb = ((u - au) * (cv - av) - (cu - au) * (v - av)) / area;
                    let wc = ((bu - au) * (v - av) - (u - au) * (bv - av)) / area;
                    let wa = 1.0 - wb - wc;
                    if wa >= -1e-4 && wb >= -1e-4 && wc >= -1e-4 {
                        let y = wa * a.y + wb * b.y + wc * c.y;
                        let slot = &mut out[j as usize * self.n + i as usize];
                        if slot.is_nan() || y > *slot {
                            *slot = y;
                        }
                        covered = true;
                    }
                    i += 1.0;
                }
                j += 1.0;
            }
        }
        // A triangle smaller than a cell still says how high its cell is.
        if !covered {
            let centre = (a + b + c) / 3.0;
            let (u, v) = self.cell(centre.x, centre.z);
            if let Some(index) = self.index(u, v) {
                if out[index].is_nan() {
                    out[index] = centre.y;
                }
            }
        }
    }

    fn stamp_disc(&self, x: f32, z: f32, radius: f32, value: f32, out: &mut [f32]) {
        let (u, v) = self.cell(x, z);
        let n = self.n as f32;
        let (ru, rv) = (radius / self.size_x * n, radius / self.size_z * n);
        let last = n - 1.0;
        let mut j = (v - rv - 0.5).ceil().max(0.0);
        let mut any = false;
        while j <= (v + rv - 0.5).floor().min(last) {
            let mut i = (u - ru - 0.5).ceil().max(0.0);
            while i <= (u + ru - 0.5).floor().min(last) {
                let (du, dv) = ((i + 0.5 - u) / ru.max(1e-6), (j + 0.5 - v) / rv.max(1e-6));
                if du * du + dv * dv <= 1.0 {
                    let slot = &mut out[j as usize * self.n + i as usize];
                    if *slot >= 0.0 {
                        *slot = slot.max(value);
                    }
                    any = true;
                }
                i += 1.0;
            }
            j += 1.0;
        }
        if !any {
            if let Some(index) = self.index(u, v) {
                if out[index] >= 0.0 {
                    out[index] = out[index].max(value);
                }
            }
        }
    }

    /// The cells whose centres a box covers: first and last column, first and last row.
    fn span(&self, bounds: &Aabb) -> Option<(usize, usize, usize, usize)> {
        if bounds.is_empty() {
            return None;
        }
        let (u0, v0) = self.cell(bounds.min.x, bounds.min.z);
        let (u1, v1) = self.cell(bounds.max.x, bounds.max.z);
        let last = self.n as f32 - 1.0;
        let (i0, i1) = ((u0 - 0.5).ceil().max(0.0), (u1 - 0.5).floor().min(last));
        let (j0, j1) = ((v0 - 0.5).ceil().max(0.0), (v1 - 0.5).floor().min(last));
        (i0 <= i1 && j0 <= j1).then_some((i0 as usize, i1 as usize, j0 as usize, j1 as usize))
    }
}

/// Gives every cell no polygon reached the mean of its neighbours that have a
/// height, working inwards from the edges of each hole.
fn fill_holes(height: &mut [f32], n: usize) {
    if height.iter().all(|h| h.is_nan()) {
        height.fill(0.0);
        return;
    }
    let mut open: Vec<usize> = (0..n * n).filter(|&i| height[i].is_nan()).collect();
    while !open.is_empty() {
        let mut found = Vec::new();
        for &index in &open {
            let (i, j) = (index % n, index / n);
            let (mut sum, mut count) = (0.0, 0.0);
            let mut look = |i: usize, j: usize| {
                let h = height[j * n + i];
                if !h.is_nan() {
                    sum += h;
                    count += 1.0;
                }
            };
            if i > 0 {
                look(i - 1, j);
            }
            if i + 1 < n {
                look(i + 1, j);
            }
            if j > 0 {
                look(i, j - 1);
            }
            if j + 1 < n {
                look(i, j + 1);
            }
            if count > 0.0 {
                found.push((index, sum / count));
            }
        }
        if found.is_empty() {
            break;
        }
        for &(index, value) in &found {
            height[index] = value;
        }
        open.retain(|&index| height[index].is_nan());
    }
}

/// A scene's routes sampled every `step` seconds: for each
/// `{name, duration, looped, step, poses}`, where `poses` is seven numbers a
/// sample (position, target, field of view) from the first key to the last.
pub fn routes_json(scene: &Scene, step: f32) -> Json {
    let step = step.clamp(1.0 / 120.0, 10.0);
    let routes: Vec<Json> = scene
        .routes
        .iter()
        .filter_map(|route| {
            let first = route.keys.first()?.time;
            let duration = route.duration() - first;
            let count = (duration / step).ceil().max(1.0) as usize;
            let mut poses = Vec::with_capacity(7 * (count + 1));
            for i in 0..=count {
                let time = first + (i as f32 * step).min(duration);
                let camera = wurld_anim::rail::sample_route(route, time)?;
                poses.extend(camera.position.to_array());
                poses.extend(camera.target.to_array());
                poses.push(camera.fov);
            }
            Some(json!({ "name": route.name, "duration": duration, "looped": route.looped, "step": step, "poses": poses }))
        })
        .collect();
    Json::Array(routes)
}

/// The subjects of a scene (what the `subject` node marked for cameras to
/// frame), each with the box round it now: `[{name, min, max}]`.
pub fn subjects_json(scene: &Scene) -> Json {
    let mut found = std::collections::BTreeSet::new();
    group_names(&scene.root, 0, &mut found);
    let subjects: Vec<Json> = found
        .into_iter()
        .filter_map(|name| {
            let bounds = wurld_anim::framing::subject_bounds(scene, &name)?;
            Some(json!({ "name": name, "min": bounds.min, "max": bounds.max }))
        })
        .collect();
    Json::Array(subjects)
}

fn group_names(geometry: &Geometry, depth: usize, out: &mut std::collections::BTreeSet<String>) {
    // `subject` marks everything in a geometry: all its points and all its
    // instances. A group of only some of a mesh's points is a selection made
    // while modelling (the bark, the kerb), not something to follow.
    let points = geometry.attribs(AttribClass::Point);
    for name in points.names() {
        let Some(group) = name.strip_prefix(names::GROUP_PREFIX) else {
            continue;
        };
        if points
            .get::<i32>(name)
            .is_some_and(|m| !m.is_empty() && m.iter().all(|v| *v != 0))
        {
            out.insert(group.to_owned());
        }
    }
    for name in geometry.instances.attribs.names() {
        if let Some(group) = name.strip_prefix(names::GROUP_PREFIX) {
            out.insert(group.to_owned());
        }
    }
    // Scenes pack their inputs, so a subject is usually a level or two down;
    // the inside of a tree is not worth the walk.
    if depth < 2 && geometry.instances.len() <= 64 {
        for prototype in geometry.instances.prototypes() {
            group_names(prototype, depth + 1, out);
        }
    }
}
