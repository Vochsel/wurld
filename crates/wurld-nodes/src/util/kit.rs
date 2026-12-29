//! Shared tools for nodes that build meshes: a mesh builder, sweeps,
//! triangulation of concave outlines, crease normals and small parsers.
//! Nothing here is a node.

use std::collections::BTreeMap;
use std::sync::Arc;
use wurld_core::math::{cos, sin};
use wurld_core::{AttribClass, Geometry, Mat4, Material, PrimKind, StableHasher, StrColumn, Vec2, Vec3, names};

/// Collects points and polygons with a current material, group and tint,
/// then becomes a [`Geometry`] in one go. Faces made with the `*_p` helpers
/// get their own points, so they shade flat without any normals attribute;
/// sweeps share points around the section, so they shade smooth.
#[derive(Default)]
pub struct Mesh {
    pub p: Vec<Vec3>,
    flex: Vec<f32>,
    uses_flex: bool,
    indices: Vec<u32>,
    counts: Vec<u32>,
    prim_material: Vec<u16>,
    prim_group: Vec<u16>,
    prim_tint: Vec<Vec3>,
    uses_tint: bool,
    materials: Vec<String>,
    groups: Vec<String>,
    material: u16,
    group: u16,
    tint: Vec3,
    /// Wind-weight given to points added from now on.
    pub current_flex: f32,
    definitions: BTreeMap<String, Arc<Material>>,
}

impl Mesh {
    pub fn new() -> Self {
        Self {
            materials: vec![String::new()],
            groups: vec![String::new()],
            tint: Vec3::ONE,
            ..Default::default()
        }
    }

    /// Faces added from now on use this material name.
    pub fn material(&mut self, name: &str) -> &mut Self {
        self.material = intern(&mut self.materials, name);
        self
    }

    /// Registers a material under a name that includes a hash of its
    /// settings, makes it current and returns the name. Two nodes that make
    /// different materials for the same part can then never collide.
    pub fn define(&mut self, prefix: &str, part: &str, material: Material) -> String {
        let material = named_by_content(prefix, part, material);
        let name = material.name.clone();
        self.definitions.insert(name.clone(), Arc::new(material));
        self.material(&name);
        name
    }

    /// Like [`Mesh::define`], named for call sites that re-select a part.
    pub fn material_of(&mut self, part: &str, prefix: &str, material: &Material) -> &mut Self {
        self.define(prefix, part, material.clone());
        self
    }

    /// Faces added from now on belong to this primitive group. Empty for none.
    pub fn group(&mut self, name: &str) -> &mut Self {
        self.group = intern(&mut self.groups, name);
        self
    }

    /// Faces added from now on carry this `Cd`.
    pub fn tint(&mut self, tint: Vec3) -> &mut Self {
        self.tint = tint;
        if tint != Vec3::ONE {
            self.uses_tint = true;
        }
        self
    }

    pub fn point(&mut self, p: Vec3) -> u32 {
        self.p.push(p);
        self.flex.push(self.current_flex);
        if self.current_flex != 0.0 {
            self.uses_flex = true;
        }
        self.p.len() as u32 - 1
    }

    /// A point with its own wind-weight.
    pub fn point_flex(&mut self, p: Vec3, flex: f32) -> u32 {
        let keep = self.current_flex;
        self.current_flex = flex;
        let i = self.point(p);
        self.current_flex = keep;
        i
    }

    pub fn poly(&mut self, points: &[u32]) {
        debug_assert!(points.len() >= 3);
        self.indices.extend_from_slice(points);
        self.counts.push(points.len() as u32);
        self.prim_material.push(self.material);
        self.prim_group.push(self.group);
        self.prim_tint.push(self.tint);
    }

    pub fn num_prims(&self) -> usize {
        self.counts.len()
    }

    /// A polygon over new points, so it shades flat.
    pub fn poly_p(&mut self, points: &[Vec3]) {
        let first = self.p.len() as u32;
        for &p in points {
            self.point(p);
        }
        let ids: Vec<u32> = (first..first + points.len() as u32).collect();
        self.poly(&ids);
    }

    pub fn quad_p(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
        self.poly_p(&[a, b, c, d]);
    }

    pub fn tri_p(&mut self, a: Vec3, b: Vec3, c: Vec3) {
        self.poly_p(&[a, b, c]);
    }

    /// An axis-aligned box with flat faces.
    pub fn cuboid(&mut self, min: Vec3, max: Vec3) {
        let centre = (min + max) * 0.5;
        self.cuboid_m(&Mat4::from_scale_rotation_translation(
            max - min,
            wurld_core::Quat::IDENTITY,
            centre,
        ));
    }

    /// The unit cube centred on the origin, transformed by `m`, with flat faces.
    pub fn cuboid_m(&mut self, m: &Mat4) {
        let corner = |x: f32, y: f32, z: f32| m.transform_point3(Vec3::new(x, y, z) * 0.5);
        let flip = m.determinant() < 0.0;
        let faces = [
            [(1., -1., 1.), (1., -1., -1.), (1., 1., -1.), (1., 1., 1.)],
            [(-1., -1., -1.), (-1., -1., 1.), (-1., 1., 1.), (-1., 1., -1.)],
            [(-1., 1., 1.), (1., 1., 1.), (1., 1., -1.), (-1., 1., -1.)],
            [(-1., -1., -1.), (1., -1., -1.), (1., -1., 1.), (-1., -1., 1.)],
            [(-1., -1., 1.), (1., -1., 1.), (1., 1., 1.), (-1., 1., 1.)],
            [(1., -1., -1.), (-1., -1., -1.), (-1., 1., -1.), (1., 1., -1.)],
        ];
        for face in faces {
            let mut q = face.map(|(x, y, z)| corner(x, y, z));
            if flip {
                q.reverse();
            }
            self.poly_p(&q);
        }
    }

    /// A box from `a` to `b` along its length, `width` across and `height`
    /// up, with `up` choosing the roll. For rails, beams and planks.
    pub fn beam(&mut self, a: Vec3, b: Vec3, width: f32, height: f32, up: Vec3) {
        let axis = b - a;
        let length = axis.length();
        if length < 1e-6 {
            return;
        }
        let z = axis / length;
        let x = up.cross(z).normalize_or(z.any_orthonormal_vector());
        let y = z.cross(x);
        let m = Mat4::from_cols(
            (x * width).extend(0.0),
            (y * height).extend(0.0),
            (z * length).extend(0.0),
            ((a + b) * 0.5).extend(1.0),
        );
        self.cuboid_m(&m);
    }

    /// A cylinder or cone frustum from `a` to `b`. The side shades smooth, caps flat.
    pub fn cylinder(&mut self, a: Vec3, b: Vec3, ra: f32, rb: f32, sides: usize, caps: bool) {
        let axis = (b - a).normalize_or(Vec3::Y);
        let x = axis.any_orthonormal_vector();
        let y = axis.cross(x);
        let sides = sides.max(3);
        let ring = |centre: Vec3, r: f32| -> Vec<Vec3> {
            (0..sides)
                .map(|i| {
                    let t = i as f32 / sides as f32 * std::f32::consts::TAU;
                    centre + (x * cos(t) + y * sin(t)) * r
                })
                .collect()
        };
        let (bottom, top) = (ring(a, ra), ring(b, rb));
        let first = self.p.len() as u32;
        let n = sides as u32;
        if ra > 1e-6 {
            bottom.iter().for_each(|&p| {
                self.point(p);
            });
        } else {
            self.point(a);
        }
        let top_first = self.p.len() as u32;
        if rb > 1e-6 {
            top.iter().for_each(|&p| {
                self.point(p);
            });
        } else {
            self.point(b);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            match (ra > 1e-6, rb > 1e-6) {
                (true, true) => self.poly(&[first + i, first + j, top_first + j, top_first + i]),
                (true, false) => self.poly(&[first + i, first + j, top_first]),
                (false, true) => self.poly(&[first, top_first + j, top_first + i]),
                (false, false) => {}
            }
        }
        if caps {
            if ra > 1e-6 {
                let mut cap = bottom;
                cap.reverse();
                self.poly_p(&cap);
            }
            if rb > 1e-6 {
                self.poly_p(&top);
            }
        }
    }

    /// A tube along a path with a radius per path point. Returns nothing if
    /// the path is shorter than two points. `flex` gives the wind-weight at
    /// each path point, if any.
    pub fn tube(&mut self, path: &[Vec3], radii: &[f32], sides: usize, cap_end: bool, flex: Option<&[f32]>) {
        if path.len() < 2 {
            return;
        }
        let sides = sides.max(3);
        let frames = transport_frames(path);
        let first = self.p.len() as u32;
        for (i, (&centre, &(x, y))) in path.iter().zip(&frames).enumerate() {
            let f = flex.map_or(self.current_flex, |f| f[i]);
            for s in 0..sides {
                let t = s as f32 / sides as f32 * std::f32::consts::TAU;
                self.point_flex(centre + (x * cos(t) + y * sin(t)) * radii[i], f);
            }
        }
        let n = sides as u32;
        for i in 0..path.len() as u32 - 1 {
            for s in 0..n {
                let (a, b) = (first + i * n + s, first + i * n + (s + 1) % n);
                self.poly(&[a, b, b + n, a + n]);
            }
        }
        if cap_end {
            let last = first + (path.len() as u32 - 1) * n;
            let ids: Vec<u32> = (last..last + n).collect();
            let cap: Vec<Vec3> = ids.iter().map(|&i| self.p[i as usize]).collect();
            let f = flex.map_or(self.current_flex, |f| f[path.len() - 1]);
            let keep = std::mem::replace(&mut self.current_flex, f);
            self.poly_p(&cap);
            self.current_flex = keep;
        }
    }

    /// A UV sphere, or an ellipsoid with `radii`.
    pub fn ellipsoid(&mut self, centre: Vec3, radii: Vec3, columns: usize, rows: usize) {
        let (columns, rows) = (columns.max(3), rows.max(2));
        let first = self.p.len() as u32;
        self.point(centre + Vec3::Y * radii.y);
        for j in 1..rows {
            let phi = j as f32 / rows as f32 * std::f32::consts::PI;
            for i in 0..columns {
                let theta = i as f32 / columns as f32 * std::f32::consts::TAU;
                self.point(centre + radii * Vec3::new(sin(phi) * cos(theta), cos(phi), -sin(phi) * sin(theta)));
            }
        }
        let bottom = self.point(centre - Vec3::Y * radii.y);
        let n = columns as u32;
        let at = |j: u32, i: u32| first + 1 + (j - 1) * n + i % n;
        for i in 0..n {
            self.poly(&[first, at(1, i), at(1, i + 1)]);
            for j in 1..rows as u32 - 1 {
                self.poly(&[at(j, i), at(j + 1, i), at(j + 1, i + 1), at(j, i + 1)]);
            }
            self.poly(&[at(rows as u32 - 1, i), bottom, at(rows as u32 - 1, i + 1)]);
        }
    }

    /// Appends another builder's faces, transformed.
    pub fn append(&mut self, other: &Mesh, m: &Mat4) {
        let offset = self.p.len() as u32;
        self.p.extend(other.p.iter().map(|&p| m.transform_point3(p)));
        self.flex.extend_from_slice(&other.flex);
        self.uses_flex |= other.uses_flex;
        self.uses_tint |= other.uses_tint;
        let flip = m.determinant() < 0.0;
        let mut start = 0usize;
        for (prim, &count) in other.counts.iter().enumerate() {
            let face = &other.indices[start..start + count as usize];
            if flip {
                self.indices.extend(face.iter().rev().map(|i| i + offset));
            } else {
                self.indices.extend(face.iter().map(|i| i + offset));
            }
            start += count as usize;
            self.counts.push(count);
            let material = intern(
                &mut self.materials,
                &other.materials[other.prim_material[prim] as usize],
            );
            let group = intern(&mut self.groups, &other.groups[other.prim_group[prim] as usize]);
            self.prim_material.push(material);
            self.prim_group.push(group);
            self.prim_tint.push(other.prim_tint[prim]);
        }
        for (name, material) in &other.definitions {
            self.definitions.insert(name.clone(), material.clone());
        }
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    pub fn into_geometry(self) -> Geometry {
        let mut geo = Geometry::from_points(self.p);
        if self.uses_flex {
            geo.points_mut().set("flex", self.flex).expect("one weight per point");
        }
        let mut start = 0usize;
        for &count in &self.counts {
            geo.add_prim(PrimKind::Polygon, &self.indices[start..start + count as usize]);
            start += count as usize;
        }
        if self.materials.len() > 1 {
            let column: StrColumn = self
                .prim_material
                .iter()
                .map(|&m| self.materials[m as usize].as_str())
                .collect();
            geo.prims_mut()
                .insert(names::MATERIAL, column.into_column())
                .expect("one material per primitive");
        }
        for (index, name) in self.groups.iter().enumerate().skip(1) {
            let members: Vec<i32> = self.prim_group.iter().map(|&g| (g as usize == index) as i32).collect();
            *geo.group_mut(AttribClass::Prim, name) = members;
        }
        if self.uses_tint {
            geo.prims_mut()
                .set(names::CD, self.prim_tint)
                .expect("one tint per primitive");
        }
        geo.materials = self.definitions;
        geo
    }
}

fn intern(table: &mut Vec<String>, name: &str) -> u16 {
    match table.iter().position(|n| n == name) {
        Some(i) => i as u16,
        None => {
            table.push(name.to_owned());
            table.len() as u16 - 1
        }
    }
}

/// Names a material `prefix/part-xxxxxx`, where the suffix is a hash of its
/// settings. Material names are global in a scene, so a node that derives a
/// material from its parameters must put the varying part in the name.
pub fn named_by_content(prefix: &str, part: &str, mut material: Material) -> Material {
    material.name = String::new();
    let json = serde_json_lite(&material);
    let hash = StableHasher::new().str(&json).finish();
    material.name = format!("{prefix}/{part}-{:06x}", hash & 0xff_ffff);
    material
}

/// A stable text form of a material, for hashing. `Debug` of floats is the
/// shortest text that round-trips, so it is the same on every platform.
fn serde_json_lite(material: &Material) -> String {
    format!("{material:?}")
}

/// A pair of unit vectors across the path at every point, carried along
/// without twisting (parallel transport).
pub fn transport_frames(path: &[Vec3]) -> Vec<(Vec3, Vec3)> {
    let tangent = |i: usize| {
        let a = path[i.saturating_sub(1)];
        let b = path[(i + 1).min(path.len() - 1)];
        (b - a).normalize_or(Vec3::Y)
    };
    let mut t = tangent(0);
    let mut x = t.any_orthonormal_vector();
    let mut frames = Vec::with_capacity(path.len());
    for i in 0..path.len() {
        let next = tangent(i);
        let turn = wurld_core::Quat::from_rotation_arc(t, next);
        x = (turn * x).normalize_or(next.any_orthonormal_vector());
        // Remove drift so the frame stays square to the path.
        x = (x - next * x.dot(next)).normalize_or(next.any_orthonormal_vector());
        t = next;
        frames.push((x, t.cross(x)));
    }
    frames
}

/// Triangles of a simple 2D outline by ear clipping. Works for concave
/// outlines of either winding; the triangles keep the outline's winding.
pub fn triangulate_outline(outline: &[Vec2]) -> Vec<[usize; 3]> {
    let n = outline.len();
    if n < 3 {
        return Vec::new();
    }
    let area: f32 = (0..n).map(|i| outline[i].perp_dot(outline[(i + 1) % n])).sum();
    let sign = if area < 0.0 { -1.0 } else { 1.0 };
    let mut ring: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    let cross = |a: usize, b: usize, c: usize| (outline[b] - outline[a]).perp_dot(outline[c] - outline[a]) * sign;
    while ring.len() > 3 {
        let m = ring.len();
        let mut best: Option<(usize, f32)> = None;
        for i in 0..m {
            let (a, b, c) = (ring[(i + m - 1) % m], ring[i], ring[(i + 1) % m]);
            let turn = cross(a, b, c);
            if turn <= 1e-12 {
                continue;
            }
            let blocked = ring.iter().any(|&p| {
                p != a
                    && p != b
                    && p != c
                    && outline[p] != outline[a]
                    && outline[p] != outline[b]
                    && outline[p] != outline[c]
                    && cross(a, b, p) >= 0.0
                    && cross(b, c, p) >= 0.0
                    && cross(c, a, p) >= 0.0
            });
            if !blocked {
                // Prefer the fattest ear: it gives better triangles.
                let (ab, bc, ca) = (
                    outline[a].distance(outline[b]),
                    outline[b].distance(outline[c]),
                    outline[c].distance(outline[a]),
                );
                let quality = turn / (ab * ab + bc * bc + ca * ca).max(1e-12);
                if best.is_none_or(|(_, q)| quality > q) {
                    best = Some((i, quality));
                }
            }
        }
        // A degenerate outline has no ear: clip any corner so the loop ends.
        let i = best.map_or(0, |(i, _)| i);
        let (a, b, c) = (ring[(i + m - 1) % m], ring[i], ring[(i + 1) % m]);
        if cross(a, b, c).abs() > 1e-12 {
            out.push([a, b, c]);
        }
        ring.remove(i);
    }
    if cross(ring[0], ring[1], ring[2]).abs() > 1e-12 {
        out.push([ring[0], ring[1], ring[2]]);
    }
    out
}

/// True if the outline turns the same way at every corner.
pub fn is_convex(outline: &[Vec2]) -> bool {
    let n = outline.len();
    let mut sign = 0.0f32;
    for i in 0..n {
        let turn = (outline[(i + 1) % n] - outline[i]).perp_dot(outline[(i + 2) % n] - outline[(i + 1) % n]);
        if turn.abs() > 1e-9 {
            if sign != 0.0 && turn.signum() != sign {
                return false;
            }
            sign = turn.signum();
        }
    }
    true
}

/// Numbers from text such as `0,0 1,0.5; 2 3`. Commas, semicolons and spaces
/// all separate.
pub fn parse_numbers(text: &str) -> Result<Vec<f32>, String> {
    text.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<f32>().map_err(|_| format!("`{s}` is not a number")))
        .collect()
}

/// Rows of numbers: rows are separated by `;`, numbers by commas or spaces.
pub fn parse_rows(text: &str) -> Result<Vec<Vec<f32>>, String> {
    text.split(';')
        .filter(|row| !row.trim().is_empty())
        .map(parse_numbers)
        .collect()
}

/// Pairs of numbers from text such as `0,0 1,0 1,2`.
pub fn parse_pairs(text: &str) -> Result<Vec<Vec2>, String> {
    let numbers = parse_numbers(text)?;
    if numbers.len() % 2 != 0 {
        return Err(format!("expected pairs of numbers, got {} numbers", numbers.len()));
    }
    Ok(numbers.chunks(2).map(|c| Vec2::new(c[0], c[1])).collect())
}

/// Unit normal of each primitive (zero for polylines and degenerate faces).
pub fn prim_normals(geo: &Geometry) -> Vec<Vec3> {
    (0..geo.num_prims())
        .map(|prim| match geo.prim_kind(prim) {
            PrimKind::Polygon => geo.prim_area_normal(prim).normalize_or_zero(),
            PrimKind::Polyline => Vec3::ZERO,
        })
        .collect()
}

/// Centroid of each primitive's points.
pub fn prim_centres(geo: &Geometry) -> Vec<Vec3> {
    let p = geo.positions();
    (0..geo.num_prims())
        .map(|prim| {
            let points = geo.prim_points(prim);
            points.iter().map(|&i| p[i as usize]).sum::<Vec3>() / points.len().max(1) as f32
        })
        .collect()
}

/// Writes the vertex attribute `N`: at each corner, the area-weighted
/// average of the faces around that point that are within `angle` degrees of
/// the corner's own face. 0 gives flat shading, 180 fully smooth.
pub fn crease_normals(geo: &mut Geometry, angle: f32) {
    let limit = cos(angle.clamp(0.0, 180.0).to_radians()) - 1e-4;
    let area: Vec<Vec3> = (0..geo.num_prims())
        .map(|prim| match geo.prim_kind(prim) {
            PrimKind::Polygon => geo.prim_area_normal(prim),
            PrimKind::Polyline => Vec3::ZERO,
        })
        .collect();
    let unit: Vec<Vec3> = area.iter().map(|n| n.normalize_or_zero()).collect();
    // The primitives around each point, as a compact adjacency table.
    let mut starts = vec![0u32; geo.num_points() + 1];
    for &point in geo.vertex_points() {
        starts[point as usize + 1] += 1;
    }
    for i in 0..geo.num_points() {
        starts[i + 1] += starts[i];
    }
    let mut fill = starts.clone();
    let mut around = vec![0u32; geo.num_vertices()];
    for prim in 0..geo.num_prims() {
        for &point in geo.prim_points(prim) {
            around[fill[point as usize] as usize] = prim as u32;
            fill[point as usize] += 1;
        }
    }
    let mut normals = vec![Vec3::Y; geo.num_vertices()];
    for prim in 0..geo.num_prims() {
        for vertex in geo.prim_vertices(prim) {
            let point = geo.vertex_points()[vertex] as usize;
            let mut sum = Vec3::ZERO;
            for &other in &around[starts[point] as usize..starts[point + 1] as usize] {
                if other as usize == prim || unit[other as usize].dot(unit[prim]) >= limit {
                    sum += area[other as usize];
                }
            }
            normals[vertex] = sum.normalize_or(unit[prim].normalize_or(Vec3::Y));
        }
    }
    geo.points_mut().remove(names::N);
    geo.attribs_mut(AttribClass::Vertex)
        .set(names::N, normals)
        .expect("one normal per vertex");
}

/// After points moved: recompute whichever normals the geometry carries.
pub fn refresh_normals(geo: &mut Geometry) {
    if geo.attribs(AttribClass::Vertex).has(names::N) {
        let angle = geo
            .attribs(AttribClass::Detail)
            .get::<f32>("crease_angle")
            .map_or(40.0, |a| a[0]);
        crease_normals(geo, angle);
    } else if geo.points().has(names::N) {
        geo.compute_normals();
    }
}

/// A new geometry with only the chosen primitives and points of `geo`, in
/// the given order, with every attribute, material and instance carried over.
/// `points` lists old point indices; primitives that use a dropped point are
/// dropped too.
pub fn subset(geo: &Geometry, prims: &[u32], points: &[u32]) -> Geometry {
    let mut remap = vec![u32::MAX; geo.num_points()];
    for (new, &old) in points.iter().enumerate() {
        remap[old as usize] = new as u32;
    }
    let mut out = Geometry::new();
    *out.points_mut() = geo.points().gather(points);
    let (mut kept_prims, mut kept_vertices) = (Vec::new(), Vec::new());
    let mut face = Vec::new();
    for &prim in prims {
        let old = geo.prim_points(prim as usize);
        if old.iter().any(|&p| remap[p as usize] == u32::MAX) {
            continue;
        }
        face.clear();
        face.extend(old.iter().map(|&p| remap[p as usize]));
        out.add_prim(geo.prim_kind(prim as usize), &face);
        kept_prims.push(prim);
        kept_vertices.extend(geo.prim_vertices(prim as usize).map(|v| v as u32));
    }
    *out.attribs_mut(AttribClass::Vertex) = geo.attribs(AttribClass::Vertex).gather(&kept_vertices);
    *out.prims_mut() = geo.prims().gather(&kept_prims);
    *out.attribs_mut(AttribClass::Detail) = geo.attribs(AttribClass::Detail).clone();
    out.instances = geo.instances.clone();
    out.materials = geo.materials.clone();
    out
}

/// A new geometry with new points and faces, where each face copies the
/// primitive attributes of a source primitive of `geo`. Point and vertex
/// attributes other than `P` are not carried.
pub fn rebuild(geo: &Geometry, positions: Vec<Vec3>, faces: &[Vec<u32>], from_prim: &[u32]) -> Geometry {
    let mut out = Geometry::from_points(positions);
    for face in faces {
        out.add_polygon(face);
    }
    *out.prims_mut() = geo.prims().gather(from_prim);
    *out.attribs_mut(AttribClass::Detail) = geo.attribs(AttribClass::Detail).clone();
    out.instances = geo.instances.clone();
    out.materials = geo.materials.clone();
    out
}

/// Linear colour from `#rrggbb` sRGB text, for palettes written as hex.
pub fn srgb(r: u8, g: u8, b: u8) -> Vec3 {
    let f = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            wurld_core::math::pow((c + 0.055) / 1.055, 2.4)
        }
    };
    Vec3::new(f(r), f(g), f(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ear_clipping_handles_concave_outlines() {
        // An L shape, anticlockwise, then clockwise.
        let l = [(0., 0.), (2., 0.), (2., 1.), (1., 1.), (1., 2.), (0., 2.)].map(|(x, y)| Vec2::new(x, y));
        assert!(!is_convex(&l));
        for outline in [l.to_vec(), l.iter().rev().copied().collect::<Vec<_>>()] {
            let triangles = triangulate_outline(&outline);
            assert_eq!(triangles.len(), 4);
            let area: f32 = triangles
                .iter()
                .map(|t| (outline[t[1]] - outline[t[0]]).perp_dot(outline[t[2]] - outline[t[0]]) * 0.5)
                .sum();
            assert!((area.abs() - 3.0).abs() < 1e-5, "{area}");
            // Every triangle keeps the outline's winding.
            assert!(triangles.iter().all(|t| {
                ((outline[t[1]] - outline[t[0]]).perp_dot(outline[t[2]] - outline[t[0]]) > 0.0) == (area > 0.0)
            }));
        }
        assert!(is_convex(&[Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y]));
    }

    #[test]
    fn builder_makes_valid_flat_and_smooth_parts() {
        let mut mesh = Mesh::new();
        mesh.material("a").group("box").cuboid(Vec3::ZERO, Vec3::ONE);
        mesh.material("b")
            .group("pipe")
            .cylinder(Vec3::ZERO, Vec3::Y * 2.0, 0.5, 0.25, 8, true);
        mesh.tube(
            &[Vec3::ZERO, Vec3::X, Vec3::new(2.0, 1.0, 0.0)],
            &[0.2, 0.2, 0.1],
            6,
            true,
            None,
        );
        let geo = mesh.into_geometry();
        geo.validate().unwrap();
        assert_eq!(geo.num_prims(), 6 + 8 + 2 + 12 + 1);
        assert_eq!(geo.group(AttribClass::Prim, "box").unwrap().iter().sum::<i32>(), 6);
        assert_eq!(geo.prims().strings("material").unwrap().get(7), "b");
        // The cube's faces point outward.
        for prim in 0..6 {
            let on_face = geo.positions()[geo.prim_points(prim)[0] as usize];
            assert!(geo.prim_area_normal(prim).dot(on_face - Vec3::splat(0.5)) > 0.0);
        }
    }

    #[test]
    fn crease_normals_split_sharp_edges_only() {
        let mut geo = Geometry::new();
        geo.add_points([
            Vec3::ZERO,
            Vec3::X,
            Vec3::new(1.0, 0.0, -1.0),
            Vec3::NEG_Z,
            Vec3::Y,
            Vec3::new(1.0, 1.0, 0.0),
        ]);
        geo.add_polygon(&[0, 1, 2, 3]);
        geo.add_polygon(&[0, 4, 5, 1]);
        crease_normals(&mut geo, 30.0);
        let n = geo.attribs(AttribClass::Vertex).get::<Vec3>("N").unwrap().to_vec();
        assert!(
            (n[0] - Vec3::Y).length() < 1e-5 && (n[4] - Vec3::NEG_Z).length() < 1e-5,
            "{n:?}"
        );
        crease_normals(&mut geo, 120.0);
        let n = geo.attribs(AttribClass::Vertex).get::<Vec3>("N").unwrap();
        assert!((n[0] - Vec3::new(0.0, 1.0, -1.0).normalize()).length() < 1e-5);
    }

    #[test]
    fn parsers_accept_loose_separators() {
        assert_eq!(parse_numbers("0, 1;2  3.5").unwrap(), [0.0, 1.0, 2.0, 3.5]);
        assert_eq!(parse_rows("0 1; 2,3;").unwrap(), [vec![0.0, 1.0], vec![2.0, 3.0]]);
        assert!(parse_pairs("1 2 3").is_err());
        assert!(parse_numbers("1 x").unwrap_err().contains("`x`"));
        let m = named_by_content("wall", "brick", Material::default());
        assert!(m.name.starts_with("wall/brick-") && m.name.len() == "wall/brick-".len() + 6);
        assert_ne!(
            m.name,
            named_by_content(
                "wall",
                "brick",
                Material {
                    roughness: 0.1,
                    ..Default::default()
                }
            )
            .name
        );
    }
}
