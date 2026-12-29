//! Nodes that change the faces of a mesh: extrude, inset, bevel, subdivide,
//! fuse, decimate and clip.

// Loops here walk several parallel arrays by one index.
#![allow(clippy::needless_range_loop)]

use super::deform::keep_prims;
use crate::util::kit::{prim_normals, rebuild, triangulate_outline};
use std::collections::{BTreeMap, HashMap};
use wurld_core::{AttribClass, Geometry, PrimKind, Vec2, Vec3};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, Registry, ValueType};

/// Which polygons a node acts on: a primitive group, or all of them.
fn selection(c: &Cook, geo: &Geometry) -> Result<Vec<bool>, CookError> {
    let polygon = |i: usize| geo.prim_kind(i) == PrimKind::Polygon;
    match c.str("group") {
        "" => Ok((0..geo.num_prims()).map(polygon).collect()),
        name => {
            let group = geo
                .group(AttribClass::Prim, name)
                .ok_or_else(|| format!("there is no primitive group `{name}`"))?;
            Ok((0..geo.num_prims()).map(|i| group[i] != 0 && polygon(i)).collect())
        }
    }
}

const GROUP_DOC: &str = "Primitive group to act on. Empty means every face.";

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "extrude",
            "modify",
            "Pushes faces out along their normals and builds walls around them. Turns a flat shape into a solid.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::string("group", "").doc(GROUP_DOC))
        .param(
            ParamDef::float("distance", 0.5)
                .range(-10.0, 10.0)
                .doc("How far the faces move, in metres. Negative pushes in."),
        )
        .param(
            ParamDef::float("inset", 0.0)
                .range(0.0, 0.99)
                .doc("Shrinks each moved face towards its centre, from 0 to 1. Needs `individual`."),
        )
        .param(
            ParamDef::bool("individual", false)
                .doc("Extrude every face on its own rather than as one connected region."),
        )
        .param(
            ParamDef::bool("cap", true).doc("When the faces were an open sheet, keep them as the back of the solid."),
        )
        .cook(|c| {
            let geo = c.geometry("in")?;
            let selected = selection(c, &geo)?;
            Ok(extrude(
                &geo,
                &selected,
                c.f32("distance"),
                c.f32("inset").clamp(0.0, 0.99),
                c.bool("individual"),
                c.bool("cap"),
            )
            .into())
        }),
    );
    registry.add(
        NodeDef::new(
            "inset",
            "modify",
            "Puts a smaller face inside each face, with a border around it: panels, window frames, tiles.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::string("group", "").doc(GROUP_DOC))
        .param(
            ParamDef::float("amount", 0.2)
                .range(0.0, 0.99)
                .doc("How far the inner face shrinks towards the centre, from 0 to 1."),
        )
        .param(
            ParamDef::float("depth", 0.0)
                .range(-1.0, 1.0)
                .doc("Moves the inner face along its normal, in metres. Negative sinks it."),
        )
        .param(ParamDef::string("inner_group", "inset").doc("Group given to the inner faces, for a following node."))
        .cook(|c| {
            let geo = c.geometry("in")?;
            let selected = selection(c, &geo)?;
            let (amount, depth) = (c.f32("amount").clamp(0.0, 0.99), c.f32("depth"));
            let normals = prim_normals(&geo);
            let mut positions = geo.positions().to_vec();
            let (mut faces, mut from, mut inner) = (Vec::new(), Vec::new(), Vec::new());
            for prim in 0..geo.num_prims() {
                let f = geo.prim_points(prim);
                if geo.prim_kind(prim) != PrimKind::Polygon {
                    continue;
                }
                if !selected[prim] {
                    faces.push(f.to_vec());
                    from.push(prim as u32);
                    inner.push(0);
                    continue;
                }
                let centre = f.iter().map(|&i| positions[i as usize]).sum::<Vec3>() / f.len() as f32;
                let first = positions.len() as u32;
                for &i in f {
                    let p = positions[i as usize];
                    positions.push(p.lerp(centre, amount) + normals[prim] * depth);
                }
                let n = f.len() as u32;
                for i in 0..n {
                    let j = (i + 1) % n;
                    faces.push(vec![f[i as usize], f[j as usize], first + j, first + i]);
                    from.push(prim as u32);
                    inner.push(0);
                }
                faces.push((first..first + n).collect());
                from.push(prim as u32);
                inner.push(1);
            }
            let mut out = rebuild(&geo, positions, &faces, &from);
            if !c.str("inner_group").is_empty() {
                *out.group_mut(AttribClass::Prim, c.str("inner_group")) = inner;
            }
            Ok(out.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "bevel",
            "modify",
            "Cuts a flat strip along every sharp edge of a closed mesh. Follow with `normals` at a wide crease angle for a rounded look.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::float("width", 0.05).range(0.0, 1.0).doc("How far each face is cut back from the edge, in metres."))
        .param(ParamDef::float("angle", 30.0).range(0.0, 180.0).doc("Only edges that turn by more than this many degrees are cut."))
        .cook(|c| {
            let geo = c.geometry("in")?;
            Ok(bevel(&geo, c.f32("width").max(0.0), c.f32("angle")).into())
        }),
    );
    registry.add(
        NodeDef::new(
            "subdivide",
            "modify",
            "Splits every face into quads and rounds the mesh (Catmull-Clark). A box becomes a ball in a few steps.",
        )
        .input("in", ValueType::Geometry)
        .param(
            ParamDef::int("iterations", 1)
                .range(0.0, 5.0)
                .doc("Times to subdivide. Each multiplies the faces by about four."),
        )
        .param(ParamDef::bool("smooth", true).doc("Round the mesh. Off only splits the faces and keeps the shape."))
        .cook(|c| {
            let mut geo = (*c.geometry("in")?).clone();
            for _ in 0..c.usize("iterations").min(6) {
                geo = subdivide(&geo, c.bool("smooth"));
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new("fuse", "modify", "Welds points that sit at the same place, so faces share them. Needed before `bevel`, `subdivide` or `smooth` on flat-shaded parts.")
            .input("in", ValueType::Geometry)
            .param(ParamDef::float("distance", 0.001).range(0.00001, 1.0).doc("Points closer than this, in metres, become one."))
            .cook(|c| {
                let geo = c.geometry("in")?;
                Ok(cluster(&geo, c.f32("distance").max(1e-6), false).into())
            }),
    );
    registry.add(
        NodeDef::new("decimate", "modify", "Reduces a mesh by merging the points in each cell of a grid. Fast and robust; use it for distant levels of detail.")
            .input("in", ValueType::Geometry)
            .param(ParamDef::float("cell", 0.25).range(0.001, 100.0).doc("Size of the grid cells in metres. Details smaller than this disappear."))
            .cook(|c| {
                let geo = c.geometry("in")?;
                Ok(cluster(&geo, c.f32("cell").max(1e-6), true).into())
            }),
    );
    registry.add(
        NodeDef::new(
            "clip",
            "modify",
            "Cuts geometry with a plane and keeps the side the normal points to.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::vec3("origin", [0.0; 3]).doc("A position on the plane."))
        .param(ParamDef::vec3("normal", [0.0, 1.0, 0.0]).doc("The direction of the side to keep."))
        .param(ParamDef::bool("cap", false).doc("Close the cut with a flat face."))
        .cook(|c| {
            let geo = c.geometry("in")?;
            let normal = c.vec3("normal").normalize_or_zero();
            if normal == Vec3::ZERO {
                return Err("`normal` must not be zero".into());
            }
            Ok(clip(&geo, c.vec3("origin"), normal, c.bool("cap")).into())
        }),
    );
}

fn extrude(geo: &Geometry, selected: &[bool], distance: f32, inset: f32, individual: bool, cap: bool) -> Geometry {
    let normals = prim_normals(geo);
    let mut positions = geo.positions().to_vec();
    let (mut faces, mut from): (Vec<Vec<u32>>, Vec<u32>) = (Vec::new(), Vec::new());
    // Directed edges of the unselected faces, to tell open sheets from solids.
    let mut other_edges: HashMap<(u32, u32), ()> = HashMap::new();
    for prim in 0..geo.num_prims() {
        if geo.prim_kind(prim) != PrimKind::Polygon || selected[prim] {
            continue;
        }
        let f = geo.prim_points(prim);
        for i in 0..f.len() {
            other_edges.insert((f[i], f[(i + 1) % f.len()]), ());
        }
        faces.push(f.to_vec());
        from.push(prim as u32);
    }
    let mut open_sheet = true;
    let first_new = faces.len();
    if individual {
        for prim in (0..geo.num_prims()).filter(|&i| selected[i]) {
            let f = geo.prim_points(prim);
            let centre = f.iter().map(|&i| positions[i as usize]).sum::<Vec3>() / f.len() as f32;
            let first = positions.len() as u32;
            for &i in f {
                let p = positions[i as usize];
                positions.push(p.lerp(centre, inset) + normals[prim] * distance);
            }
            let n = f.len() as u32;
            for i in 0..n {
                let j = (i + 1) % n;
                open_sheet &= !other_edges.contains_key(&(f[j as usize], f[i as usize]));
                faces.push(vec![f[i as usize], f[j as usize], first + j, first + i]);
                from.push(prim as u32);
            }
            faces.push((first..first + n).collect());
            from.push(prim as u32);
        }
    } else {
        // One new point per point of the region, moved so every face around
        // it travels the full distance.
        let mut offset: BTreeMap<u32, (Vec3, Vec3)> = BTreeMap::new();
        let mut region_edges: HashMap<(u32, u32), ()> = HashMap::new();
        for prim in (0..geo.num_prims()).filter(|&i| selected[i]) {
            let f = geo.prim_points(prim);
            for i in 0..f.len() {
                let entry = offset.entry(f[i]).or_insert((Vec3::ZERO, normals[prim]));
                entry.0 += normals[prim];
                region_edges.insert((f[i], f[(i + 1) % f.len()]), ());
            }
        }
        let mut moved: HashMap<u32, u32> = HashMap::new();
        for (&point, &(sum, first_normal)) in &offset {
            let mean = sum.normalize_or(first_normal);
            let stretch = 1.0 / mean.dot(first_normal).max(0.25);
            moved.insert(point, positions.len() as u32);
            positions.push(positions[point as usize] + mean * (distance * stretch));
        }
        for prim in (0..geo.num_prims()).filter(|&i| selected[i]) {
            let f = geo.prim_points(prim);
            for i in 0..f.len() {
                let (a, b) = (f[i], f[(i + 1) % f.len()]);
                if !region_edges.contains_key(&(b, a)) {
                    open_sheet &= !other_edges.contains_key(&(b, a));
                    faces.push(vec![a, b, moved[&b], moved[&a]]);
                    from.push(prim as u32);
                }
            }
            faces.push(f.iter().map(|p| moved[p]).collect());
            from.push(prim as u32);
        }
    }
    if cap && open_sheet {
        if distance < 0.0 {
            // The solid lies behind the sheet: the walls and the moved faces
            // turn inside out, and the sheet itself stays as the front.
            for face in &mut faces[first_new..] {
                face.reverse();
            }
        }
        for prim in (0..geo.num_prims()).filter(|&i| selected[i]) {
            let mut back = geo.prim_points(prim).to_vec();
            if distance >= 0.0 {
                back.reverse();
            }
            faces.push(back);
            from.push(prim as u32);
        }
    }
    keep_prims(
        &rebuild(geo, positions, &faces, &from),
        &(0..faces.len() as u32).collect::<Vec<_>>(),
    )
}

/// For each directed edge `(a, b)`, the face that has it and the position of `a` in that face.
fn edge_table(geo: &Geometry) -> HashMap<(u32, u32), (u32, u32)> {
    let mut edges = HashMap::new();
    for prim in 0..geo.num_prims() {
        if geo.prim_kind(prim) != PrimKind::Polygon {
            continue;
        }
        let f = geo.prim_points(prim);
        for i in 0..f.len() {
            edges.insert((f[i], f[(i + 1) % f.len()]), (prim as u32, i as u32));
        }
    }
    edges
}

fn bevel(geo: &Geometry, width: f32, angle: f32) -> Geometry {
    if width <= 0.0 {
        return geo.clone();
    }
    let p = geo.positions();
    let normals = prim_normals(geo);
    let edges = edge_table(geo);
    let limit = wurld_core::math::cos(angle.clamp(0.0, 180.0).to_radians()) + 1e-5;
    // Is the edge leaving corner `i` of `prim` one to cut?
    let sharp = |prim: usize, a: u32, b: u32| match edges.get(&(b, a)) {
        Some(&(other, _)) => normals[prim].dot(normals[other as usize]) < limit,
        None => false,
    };
    let mut positions: Vec<Vec3> = Vec::new();
    let mut welded: HashMap<(u32, [i32; 3]), u32> = HashMap::new();
    // The cut-back corner of each (prim, corner).
    let mut corner_point: Vec<Vec<u32>> = Vec::with_capacity(geo.num_prims());
    let polygons: Vec<usize> = (0..geo.num_prims())
        .filter(|&i| geo.prim_kind(i) == PrimKind::Polygon)
        .collect();
    for prim in 0..geo.num_prims() {
        let f = geo.prim_points(prim);
        let n = f.len();
        let mut corners = Vec::with_capacity(n);
        if geo.prim_kind(prim) != PrimKind::Polygon {
            corner_point.push(corners);
            continue;
        }
        // Never cut back further than a third of the shortest edge.
        let shortest = (0..n)
            .map(|i| p[f[i] as usize].distance(p[f[(i + 1) % n] as usize]))
            .fold(f32::MAX, f32::min);
        let w = width.min(shortest * 0.33);
        for i in 0..n {
            let (prev, here, next) = (f[(i + n - 1) % n], f[i], f[(i + 1) % n]);
            let d0 = (p[here as usize] - p[prev as usize]).normalize_or_zero();
            let d1 = (p[next as usize] - p[here as usize]).normalize_or_zero();
            let (n0, n1) = (normals[prim].cross(d0), normals[prim].cross(d1));
            let w0 = if sharp(prim, prev, here) { w } else { 0.0 };
            let w1 = if sharp(prim, here, next) { w } else { 0.0 };
            // Solve for the shift that is w0 inside the incoming edge and w1 inside the outgoing one.
            let (n1u, n1v) = (n1.dot(d0), n1.dot(n0));
            let along = if n1u.abs() > 1e-4 { (w1 - w0 * n1v) / n1u } else { 0.0 };
            let moved = p[here as usize] + n0 * w0 + d0 * along.clamp(-4.0 * w, 4.0 * w);
            let key = (
                here,
                [
                    (moved.x * 1e5).round() as i32,
                    (moved.y * 1e5).round() as i32,
                    (moved.z * 1e5).round() as i32,
                ],
            );
            corners.push(*welded.entry(key).or_insert_with(|| {
                positions.push(moved);
                positions.len() as u32 - 1
            }));
        }
        corner_point.push(corners);
    }
    let (mut faces, mut from): (Vec<Vec<u32>>, Vec<u32>) = (Vec::new(), Vec::new());
    let mut emit = |mut face: Vec<u32>, prim: u32| {
        face.dedup();
        if face.len() > 1 && face[0] == face[face.len() - 1] {
            face.pop();
        }
        let mut distinct = face.clone();
        distinct.sort_unstable();
        distinct.dedup();
        if distinct.len() >= 3 && distinct.len() == face.len() {
            faces.push(face);
            from.push(prim);
        }
    };
    for &prim in &polygons {
        emit(corner_point[prim].clone(), prim as u32);
    }
    // A strip along each cut edge, made once from the face with the lower index.
    for &prim in &polygons {
        let f = geo.prim_points(prim);
        for i in 0..f.len() {
            let j = (i + 1) % f.len();
            if let Some(&(other, k)) = edges.get(&(f[j], f[i]))
                && (other as usize) > prim
            {
                let g = &corner_point[other as usize];
                let k = k as usize;
                // In the other face the edge runs from f[j] (corner k) to f[i] (corner k + 1).
                emit(
                    vec![corner_point[prim][j], corner_point[prim][i], g[(k + 1) % g.len()], g[k]],
                    prim as u32,
                );
            }
        }
    }
    // A small face at each corner, walking the faces around the point in order.
    let mut corner_of: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    for &prim in &polygons {
        for (i, &point) in geo.prim_points(prim).iter().enumerate() {
            corner_of.entry(point).or_insert((prim as u32, i as u32));
        }
    }
    for (&point, &(start_prim, start_corner)) in &corner_of {
        let mut ring = Vec::new();
        let (mut prim, mut corner) = (start_prim as usize, start_corner as usize);
        let mut closed = false;
        for _ in 0..64 {
            ring.push(corner_point[prim][corner]);
            let f = geo.prim_points(prim);
            let prev = f[(corner + f.len() - 1) % f.len()];
            // Anticlockwise around the point: the next face leaves the point along our incoming edge.
            match edges.get(&(point, prev)) {
                Some(&(next, k)) => {
                    prim = next as usize;
                    corner = k as usize;
                }
                None => break,
            }
            if prim == start_prim as usize {
                closed = true;
                break;
            }
        }
        if closed {
            emit(ring, start_prim);
        }
    }
    rebuild(geo, positions, &faces, &from)
}

fn subdivide(geo: &Geometry, smooth: bool) -> Geometry {
    let p = geo.positions();
    let polygons: Vec<usize> = (0..geo.num_prims())
        .filter(|&i| geo.prim_kind(i) == PrimKind::Polygon)
        .collect();
    let mut positions = p.to_vec();
    // Face points.
    let face_point: Vec<u32> = polygons
        .iter()
        .map(|&prim| {
            let f = geo.prim_points(prim);
            positions.push(f.iter().map(|&i| p[i as usize]).sum::<Vec3>() / f.len() as f32);
            positions.len() as u32 - 1
        })
        .collect();
    // Edges in order of first use, with the faces on each side.
    let mut edge_index: HashMap<(u32, u32), usize> = HashMap::new();
    let mut edge_list: Vec<((u32, u32), Vec<u32>)> = Vec::new();
    for (slot, &prim) in polygons.iter().enumerate() {
        let f = geo.prim_points(prim);
        for i in 0..f.len() {
            let (a, b) = (f[i], f[(i + 1) % f.len()]);
            let key = (a.min(b), a.max(b));
            let index = *edge_index.entry(key).or_insert_with(|| {
                edge_list.push((key, Vec::new()));
                edge_list.len() - 1
            });
            edge_list[index].1.push(face_point[slot]);
        }
    }
    let edge_point: Vec<u32> = edge_list
        .iter()
        .map(|((a, b), around)| {
            let middle = (p[*a as usize] + p[*b as usize]) * 0.5;
            let position = if smooth && around.len() == 2 {
                (middle * 2.0 + positions[around[0] as usize] + positions[around[1] as usize]) * 0.25
            } else {
                middle
            };
            positions.push(position);
            positions.len() as u32 - 1
        })
        .collect();
    if smooth {
        let n = p.len();
        let (mut faces_sum, mut faces_count) = (vec![Vec3::ZERO; n], vec![0u32; n]);
        let (mut edges_sum, mut edges_count) = (vec![Vec3::ZERO; n], vec![0u32; n]);
        let (mut border_sum, mut border_count) = (vec![Vec3::ZERO; n], vec![0u32; n]);
        for (slot, &prim) in polygons.iter().enumerate() {
            for &point in geo.prim_points(prim) {
                faces_sum[point as usize] += positions[face_point[slot] as usize];
                faces_count[point as usize] += 1;
            }
        }
        for ((a, b), around) in &edge_list {
            let middle = (p[*a as usize] + p[*b as usize]) * 0.5;
            for end in [*a as usize, *b as usize] {
                edges_sum[end] += middle;
                edges_count[end] += 1;
                if around.len() != 2 {
                    border_sum[end] += middle;
                    border_count[end] += 1;
                }
            }
        }
        for i in 0..n {
            if border_count[i] > 0 {
                // On an open edge, follow the boundary curve only.
                if border_count[i] == 2 {
                    positions[i] = p[i] * 0.5 + border_sum[i] * 0.25;
                }
            } else if faces_count[i] > 0 {
                let k = faces_count[i] as f32;
                let (q, r) = (faces_sum[i] / k, edges_sum[i] / edges_count[i] as f32);
                positions[i] = (q + r * 2.0 + p[i] * (k - 3.0)) / k;
            }
        }
    }
    let (mut faces, mut from) = (Vec::new(), Vec::new());
    for (slot, &prim) in polygons.iter().enumerate() {
        let f = geo.prim_points(prim);
        let n = f.len();
        let edge = |i: usize| {
            let (a, b) = (f[i], f[(i + 1) % n]);
            edge_point[edge_index[&(a.min(b), a.max(b))]]
        };
        for i in 0..n {
            faces.push(vec![f[i], edge(i), face_point[slot], edge((i + n - 1) % n)]);
            from.push(prim as u32);
        }
    }
    rebuild(geo, positions, &faces, &from)
}

/// Merges the points in each grid cell. With `average` the merged point is
/// the mean of the cell (decimate); otherwise the first point wins (fuse).
fn cluster(geo: &Geometry, cell: f32, average: bool) -> Geometry {
    let p = geo.positions();
    let mut cells: HashMap<[i32; 3], u32> = HashMap::new();
    let mut remap = Vec::with_capacity(p.len());
    let mut kept: Vec<u32> = Vec::new();
    let (mut sums, mut counts): (Vec<Vec3>, Vec<f32>) = (Vec::new(), Vec::new());
    for (i, q) in p.iter().enumerate() {
        let key = [
            (q.x / cell).round() as i32,
            (q.y / cell).round() as i32,
            (q.z / cell).round() as i32,
        ];
        let index = *cells.entry(key).or_insert_with(|| {
            kept.push(i as u32);
            sums.push(Vec3::ZERO);
            counts.push(0.0);
            kept.len() as u32 - 1
        });
        sums[index as usize] += *q;
        counts[index as usize] += 1.0;
        remap.push(index);
    }
    // Keep the attributes of the first point of each cell.
    let mut out = Geometry::new();
    *out.points_mut() = geo.points().gather(&kept);
    if average {
        for (i, q) in out.positions_mut().iter_mut().enumerate() {
            *q = sums[i] / counts[i];
        }
    }
    let (mut kept_prims, mut kept_vertices) = (Vec::new(), Vec::new());
    let mut seen: HashMap<Vec<u32>, ()> = HashMap::new();
    for prim in 0..geo.num_prims() {
        let kind = geo.prim_kind(prim);
        let range = geo.prim_vertices(prim);
        let mut face: Vec<(u32, u32)> = range
            .map(|v| (remap[geo.vertex_points()[v] as usize], v as u32))
            .collect();
        face.dedup_by_key(|(point, _)| *point);
        if kind == PrimKind::Polygon && face.len() > 1 && face[0].0 == face[face.len() - 1].0 {
            face.pop();
        }
        let mut distinct: Vec<u32> = face.iter().map(|(point, _)| *point).collect();
        distinct.sort_unstable();
        distinct.dedup();
        let least = if kind == PrimKind::Polygon { 3 } else { 2 };
        if distinct.len() < least || (kind == PrimKind::Polygon && distinct.len() != face.len()) {
            continue;
        }
        // Faces that collapse onto each other are kept once.
        if average && kind == PrimKind::Polygon && seen.insert(distinct, ()).is_some() {
            continue;
        }
        out.add_prim(kind, &face.iter().map(|(point, _)| *point).collect::<Vec<_>>());
        kept_prims.push(prim as u32);
        kept_vertices.extend(face.iter().map(|(_, vertex)| *vertex));
    }
    *out.attribs_mut(AttribClass::Vertex) = geo.attribs(AttribClass::Vertex).gather(&kept_vertices);
    *out.prims_mut() = geo.prims().gather(&kept_prims);
    *out.attribs_mut(AttribClass::Detail) = geo.attribs(AttribClass::Detail).clone();
    out.instances = geo.instances.clone();
    out.materials = geo.materials.clone();
    out
}

fn clip(geo: &Geometry, origin: Vec3, normal: Vec3, cap: bool) -> Geometry {
    let p = geo.positions();
    let side: Vec<f32> = p.iter().map(|q| (*q - origin).dot(normal)).collect();
    let mut positions = p.to_vec();
    let mut cuts: HashMap<(u32, u32), u32> = HashMap::new();
    let mut cut = |positions: &mut Vec<Vec3>, a: u32, b: u32| -> u32 {
        *cuts.entry((a.min(b), a.max(b))).or_insert_with(|| {
            let t = side[a as usize] / (side[a as usize] - side[b as usize]);
            positions.push(p[a as usize].lerp(p[b as usize], t));
            positions.len() as u32 - 1
        })
    };
    let (mut faces, mut from): (Vec<Vec<u32>>, Vec<u32>) = (Vec::new(), Vec::new());
    // Cut edges, from where a face comes back in to where it left: the cap runs along them.
    let mut seam: BTreeMap<u32, u32> = BTreeMap::new();
    let mut first_prim = 0;
    for prim in 0..geo.num_prims() {
        if geo.prim_kind(prim) != PrimKind::Polygon {
            continue;
        }
        let f = geo.prim_points(prim);
        let mut face = Vec::with_capacity(f.len() + 2);
        let (mut leave, mut enter) = (None, None);
        for i in 0..f.len() {
            let (a, b) = (f[i], f[(i + 1) % f.len()]);
            let (inside_a, inside_b) = (side[a as usize] >= 0.0, side[b as usize] >= 0.0);
            if inside_a {
                face.push(a);
            }
            if inside_a != inside_b {
                let point = cut(&mut positions, a, b);
                face.push(point);
                if inside_a {
                    leave = Some(point)
                } else {
                    enter = Some(point)
                }
            }
        }
        face.dedup();
        if face.len() >= 3 {
            faces.push(face);
            from.push(prim as u32);
            first_prim = prim as u32;
            if let (Some(leave), Some(enter)) = (leave, enter) {
                seam.insert(enter, leave);
            }
        }
    }
    if cap {
        let x = normal.any_orthonormal_vector();
        let y = normal.cross(x);
        while let Some((&start, _)) = seam.iter().next() {
            let mut ring = vec![start];
            let mut at = start;
            while let Some(next) = seam.remove(&at) {
                if next == start {
                    break;
                }
                ring.push(next);
                at = next;
            }
            if ring.len() >= 3 {
                let flat: Vec<Vec2> = ring
                    .iter()
                    .map(|&i| Vec2::new(positions[i as usize].dot(x), positions[i as usize].dot(y)))
                    .collect();
                for t in triangulate_outline(&flat) {
                    faces.push(t.map(|i| ring[i]).to_vec());
                    from.push(first_prim);
                }
            }
        }
    }
    keep_prims(
        &rebuild(geo, positions, &faces, &from),
        &(0..faces.len() as u32).collect::<Vec<_>>(),
    )
}

#[cfg(test)]
mod tests {
    use crate::source::tests::{is_closed, volume};
    use crate::testing::{cook_error, cook_geometry};
    use wurld_core::{AttribClass, Vec3};

    #[test]
    fn extrude_turns_a_shape_into_a_solid() {
        let solid = cook_geometry(
            r#"{ "shape": { "type": "polygon", "params": { "points": "0,0 2,0 2,1 1,1 1,2 0,2" } },
                 "out": { "type": "extrude", "inputs": { "in": "shape" }, "params": { "distance": 0.5 } } }"#,
        );
        assert!(is_closed(&solid));
        assert!((volume(&solid) - 1.5).abs() < 1e-4, "{}", volume(&solid));
        assert!((solid.bounds().max.z - 0.5).abs() < 1e-6);
        let back = cook_geometry(
            r#"{ "shape": { "type": "polygon", "params": { "points": "0,0 2,0 2,1 0,1" } },
                 "out": { "type": "extrude", "inputs": { "in": "shape" }, "params": { "distance": -0.5 } } }"#,
        );
        assert!(
            is_closed(&back) && (volume(&back) - 1.0).abs() < 1e-4,
            "{}",
            volume(&back)
        );
    }

    #[test]
    fn extrude_a_group_of_a_solid() {
        let graph = |params: &str| {
            format!(
                r#"{{ "box": {{ "type": "box", "params": {{ "divisions": 2 }} }},
                "top": {{ "type": "group", "inputs": {{ "in": "box" }}, "params": {{ "name": "top", "facing": [0, 1, 0] }} }},
                "out": {{ "type": "extrude", "inputs": {{ "in": "top" }}, "params": {params} }} }}"#
            )
        };
        let tower = cook_geometry(&graph(r#"{ "group": "top", "distance": 1 }"#));
        assert!(is_closed(&tower));
        assert!((volume(&tower) - 2.0).abs() < 1e-4);
        assert_eq!(tower.num_prims(), 24 + 8);
        let spikes = cook_geometry(&graph(
            r#"{ "group": "top", "distance": 1, "individual": true, "inset": 0.5 }"#,
        ));
        assert!(is_closed(&spikes));
        assert_eq!(spikes.num_prims(), 20 + 4 * 5);
        assert!(volume(&spikes) > 1.4 && volume(&spikes) < 1.7, "{}", volume(&spikes));
        assert!(cook_error(&graph(r#"{ "group": "lid" }"#)).contains("no primitive group"));
    }

    #[test]
    fn inset_makes_panels() {
        let geo = cook_geometry(
            r#"{ "box": { "type": "box", "params": { "size": [2, 2, 2] } },
                 "out": { "type": "inset", "inputs": { "in": "box" }, "params": { "amount": 0.5, "depth": -0.25 } } }"#,
        );
        assert_eq!(geo.num_prims(), 30);
        assert_eq!(geo.group(AttribClass::Prim, "inset").unwrap().iter().sum::<i32>(), 6);
        assert!(is_closed(&geo));
        assert!(volume(&geo) < 8.0 - 6.0 * 0.25, "the panels are sunk: {}", volume(&geo));
    }

    #[test]
    fn bevel_cuts_every_edge_and_corner_of_a_box() {
        let geo = cook_geometry(
            r#"{ "box": { "type": "box", "params": { "size": [2, 2, 2] } },
                 "out": { "type": "bevel", "inputs": { "in": "box" }, "params": { "width": 0.2 } } }"#,
        );
        assert_eq!(geo.num_prims(), 6 + 12 + 8);
        assert_eq!(geo.num_points(), 24);
        assert!(is_closed(&geo));
        let v = volume(&geo);
        assert!(v < 8.0 && v > 7.4, "{v}");
        assert_eq!(geo.bounds().size(), Vec3::splat(2.0));
        // Flat edges inside a subdivided face are left alone.
        let fine = cook_geometry(
            r#"{ "box": { "type": "box", "params": { "divisions": 2 } },
                 "out": { "type": "bevel", "inputs": { "in": "box" }, "params": { "width": 0.1 } } }"#,
        );
        assert!(is_closed(&fine));
        assert_eq!(fine.num_prims(), 24 + 24 + 8);
    }

    #[test]
    fn subdivide_rounds_a_box() {
        let graph = |n: u32, smooth: bool| {
            format!(
                r#"{{ "box": {{ "type": "box", "params": {{ "size": [2, 2, 2] }} }},
                "out": {{ "type": "subdivide", "inputs": {{ "in": "box" }}, "params": {{ "iterations": {n}, "smooth": {smooth} }} }} }}"#
            )
        };
        let ball = cook_geometry(&graph(3, true));
        assert_eq!(ball.num_prims(), 6 * 64);
        assert!(is_closed(&ball));
        let radii: Vec<f32> = ball.positions().iter().map(|p| p.length()).collect();
        let (lo, hi) = radii
            .iter()
            .fold((f32::MAX, 0.0f32), |(lo, hi), &r| (lo.min(r), hi.max(r)));
        assert!(hi / lo < 1.12 && hi < 1.3, "nearly a sphere: {lo}..{hi}");
        let flat = cook_geometry(&graph(2, false));
        assert!((volume(&flat) - 8.0).abs() < 1e-4);
        // An open sheet keeps its outline corners' edges on the boundary.
        let sheet = cook_geometry(
            r#"{ "g": { "type": "grid", "params": { "columns": 2, "rows": 2 } },
                 "out": { "type": "subdivide", "inputs": { "in": "g" } } }"#,
        );
        assert_eq!(sheet.num_prims(), 16);
        assert!(sheet.bounds().size().x <= 10.0 && sheet.bounds().size().x > 8.0);
    }

    #[test]
    fn fuse_and_decimate_merge_points() {
        let fused = cook_geometry(
            r#"{ "solid": { "type": "platonic", "params": { "kind": "cube" } },
                 "out": { "type": "fuse", "inputs": { "in": "solid" } } }"#,
        );
        assert_eq!((fused.num_points(), fused.num_prims()), (8, 6));
        let coarse = cook_geometry(
            r#"{ "ball": { "type": "sphere", "params": { "radius": 1, "columns": 48, "rows": 24 } },
                 "out": { "type": "decimate", "inputs": { "in": "ball" }, "params": { "cell": 0.5 } } }"#,
        );
        assert!(
            coarse.num_prims() < 300 && coarse.num_prims() > 40,
            "{}",
            coarse.num_prims()
        );
        assert!(volume(&coarse) > 2.5, "still a ball: {}", volume(&coarse));
    }

    #[test]
    fn clip_cuts_and_caps() {
        let graph = |cap: bool| {
            format!(
                r#"{{ "ball": {{ "type": "sphere", "params": {{ "radius": 1 }} }},
                "out": {{ "type": "clip", "inputs": {{ "in": "ball" }}, "params": {{ "origin": [0, 0.01, 0], "cap": {cap} }} }} }}"#
            )
        };
        let dome = cook_geometry(&graph(false));
        assert!(dome.bounds().min.y >= 0.0099 && !is_closed(&dome));
        let solid = cook_geometry(&graph(true));
        assert!(is_closed(&solid));
        assert!((volume(&solid) - 2.05).abs() < 0.1, "{}", volume(&solid));
    }
}
