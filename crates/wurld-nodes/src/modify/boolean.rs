//! Booleans through signed distance: both meshes become distance grids, the
//! grids are combined, and the result is meshed again with surface nets.
//! Robust for any closed input, at the price of rounding features smaller
//! than a voxel.

use std::sync::Arc;
use wurld_core::{Aabb, Geometry, Vec3, names};
use wurld_graph::{CookError, NodeDef, ParamDef, Registry, ValueType};

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "boolean",
            "modify",
            "Unites, intersects or subtracts closed meshes through a voxel grid, optionally blending them smoothly. With only `a` wired it remeshes.",
        )
        .input("a", ValueType::Geometry)
        .optional_input("b", ValueType::Geometry)
        .param(ParamDef::choice("operation", &["union", "intersect", "subtract"]).doc("`subtract` removes `b` from `a`."))
        .param(ParamDef::float("voxel", 0.05).range(0.005, 1.0).doc("Size of the grid cells in metres. Smaller is sharper and slower."))
        .param(ParamDef::float("smooth", 0.0).range(0.0, 2.0).doc("Blend radius in metres: the two shapes melt into each other over this distance."))
        .param(ParamDef::float("grow", 0.0).range(-1.0, 1.0).doc("Moves the final surface out (or in, if negative) by this many metres."))
        .cook(|c| {
            let a = Arc::new(c.geometry("a")?.realize()?);
            let b = match c.opt::<Arc<Geometry>>("b")? {
                Some(b) => Some(Arc::new(b.realize()?)),
                None => None,
            };
            let (voxel, smooth, grow) = (c.f32("voxel").max(1e-4), c.f32("smooth").max(0.0), c.f32("grow"));
            let operation = c.str("operation");
            let mut bounds = Aabb::from_points(a.positions());
            if let Some(b) = &b {
                bounds = bounds.union(&Aabb::from_points(b.positions()));
            }
            if bounds.is_empty() {
                return Err("input `a` has no points".into());
            }
            let band = (smooth + grow.abs()).max(voxel * 3.0) + voxel;
            let grid = Grid::around(&bounds, band + voxel, voxel)?;
            let mut field = mesh_distance(&a, &grid, band);
            if let Some(b) = &b {
                let other = mesh_distance(b, &grid, band);
                for (d, e) in field.iter_mut().zip(other) {
                    *d = match operation {
                        "intersect" => -smooth_min(-*d, -e, smooth),
                        "subtract" => -smooth_min(-*d, e, smooth),
                        _ => smooth_min(*d, e, smooth),
                    };
                }
            }
            if grow != 0.0 {
                field.iter_mut().for_each(|d| *d -= grow);
            }
            let mut out = surface_nets(&field, &grid);
            // Carry the look of `a`.
            out.materials = a.materials.clone();
            if let Some(b) = &b {
                for (name, material) in &b.materials {
                    out.materials.entry(name.clone()).or_insert_with(|| material.clone());
                }
            }
            if let Some(material) = a.prims().strings(names::MATERIAL).filter(|m| !m.is_empty()) {
                out.prims_mut().set_constant_str(names::MATERIAL, material.get(0));
            }
            Ok(out.into())
        }),
    );
}

/// Polynomial smooth minimum: the plain minimum when `k` is 0.
fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    if k <= 1e-6 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

struct Grid {
    min: Vec3,
    voxel: f32,
    dims: [usize; 3],
}

impl Grid {
    fn around(bounds: &Aabb, padding: f32, voxel: f32) -> Result<Self, CookError> {
        let min = bounds.min - Vec3::splat(padding);
        let size = bounds.size() + Vec3::splat(2.0 * padding);
        let dims = [0, 1, 2].map(|k| (size[k] / voxel).ceil() as usize + 2);
        let cells = dims[0] * dims[1] * dims[2];
        if cells > 24_000_000 {
            return Err(format!(
                "the grid would have {} million cells; use a larger `voxel` (the shape is {:.1} m across)",
                cells / 1_000_000,
                size.max_element()
            )
            .into());
        }
        Ok(Self { min, voxel, dims })
    }

    fn index(&self, i: usize, j: usize, k: usize) -> usize {
        (k * self.dims[1] + j) * self.dims[0] + i
    }

    fn position(&self, i: usize, j: usize, k: usize) -> Vec3 {
        self.min + Vec3::new(i as f32, j as f32, k as f32) * self.voxel
    }
}

/// Signed distance to a closed mesh at every grid sample, exact within
/// `band` metres of the surface and clamped to `band` beyond. Negative inside.
fn mesh_distance(geo: &Geometry, grid: &Grid, band: f32) -> Vec<f32> {
    let mesh = geo.tri_mesh();
    let [nx, ny, nz] = grid.dims;
    let mut distance = vec![band; nx * ny * nz];
    // Crossings of the row through each (j, k) along X, to count parity.
    let mut crossings: Vec<Vec<f32>> = vec![Vec::new(); ny * nz];
    // Rays are nudged off the samples so they never run exactly along an edge.
    let nudge = Vec3::new(0.0, 0.000_371, 0.000_593) * grid.voxel;
    let cell = |v: f32, lo: f32| ((v - lo) / grid.voxel).floor() as isize;
    for t in &mesh.indices {
        let (a, b, c) = (
            mesh.positions[t[0] as usize],
            mesh.positions[t[1] as usize],
            mesh.positions[t[2] as usize],
        );
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        // Unsigned distance in the band around the triangle.
        let range = |k: usize, n: usize| {
            let first = (cell(lo[k] - band, grid.min[k])).clamp(0, n as isize - 1) as usize;
            let last = (cell(hi[k] + band, grid.min[k]) + 1).clamp(0, n as isize - 1) as usize;
            first..=last
        };
        for k in range(2, nz) {
            for j in range(1, ny) {
                for i in range(0, nx) {
                    let d = point_triangle_distance(grid.position(i, j, k), a, b, c);
                    let slot = &mut distance[grid.index(i, j, k)];
                    if d < *slot {
                        *slot = d;
                    }
                }
            }
        }
        // Where rows along X pass through the triangle.
        let n = (b - a).cross(c - a);
        if n.x.abs() < 1e-12 {
            continue;
        }
        let rows = |k: usize, n: usize| {
            let first = (cell(lo[k], grid.min[k])).clamp(0, n as isize - 1) as usize;
            let last = (cell(hi[k], grid.min[k]) + 1).clamp(0, n as isize - 1) as usize;
            first..=last
        };
        for k in rows(2, nz) {
            for j in rows(1, ny) {
                let p = grid.position(0, j, k) + nudge;
                let edge = |u: Vec3, v: Vec3| (v.y - u.y) * (p.z - u.z) - (v.z - u.z) * (p.y - u.y);
                let (e0, e1, e2) = (edge(a, b), edge(b, c), edge(c, a));
                if (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0) {
                    // Solve the plane for x at (p.y, p.z).
                    let x = a.x - (n.y * (p.y - a.y) + n.z * (p.z - a.z)) / n.x;
                    crossings[k * ny + j].push(x);
                }
            }
        }
    }
    for k in 0..nz {
        for j in 0..ny {
            let row = &mut crossings[k * ny + j];
            if row.is_empty() {
                continue;
            }
            row.sort_by(f32::total_cmp);
            let mut passed = 0;
            for i in 0..nx {
                let x = grid.min.x + i as f32 * grid.voxel;
                while passed < row.len() && row[passed] < x {
                    passed += 1;
                }
                if passed % 2 == 1 {
                    let slot = &mut distance[grid.index(i, j, k)];
                    *slot = -*slot;
                }
            }
        }
    }
    distance
}

/// Distance from `p` to the triangle `abc` (Ericson, Real-Time Collision Detection).
fn point_triangle_distance(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.length();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return bp.length();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (ap - ab * (d1 / (d1 - d3))).length();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return cp.length();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (ap - ac * (d2 / (d2 - d6))).length();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (bp - (c - b) * w).length();
    }
    let denominator = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denominator, vc * denominator);
    (ap - ab * v - ac * w).length()
}

/// Meshes the zero level of a distance grid: one point per cell the surface
/// passes through, one quad per grid edge that crosses it.
fn surface_nets(field: &[f32], grid: &Grid) -> Geometry {
    let [nx, ny, nz] = grid.dims;
    let mut cell_point = vec![u32::MAX; nx * ny * nz];
    let mut positions = Vec::new();
    const CORNERS: [[usize; 3]; 8] = [
        [0, 0, 0],
        [1, 0, 0],
        [0, 1, 0],
        [1, 1, 0],
        [0, 0, 1],
        [1, 0, 1],
        [0, 1, 1],
        [1, 1, 1],
    ];
    const EDGES: [[usize; 2]; 12] = [
        [0, 1],
        [2, 3],
        [4, 5],
        [6, 7],
        [0, 2],
        [1, 3],
        [4, 6],
        [5, 7],
        [0, 4],
        [1, 5],
        [2, 6],
        [3, 7],
    ];
    for k in 0..nz - 1 {
        for j in 0..ny - 1 {
            for i in 0..nx - 1 {
                let d = CORNERS.map(|[a, b, c]| field[grid.index(i + a, j + b, k + c)]);
                let inside = d.iter().filter(|v| **v < 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for [a, b] in EDGES {
                    if (d[a] < 0.0) != (d[b] < 0.0) {
                        let t = d[a] / (d[a] - d[b]);
                        let (pa, pb) = (CORNERS[a], CORNERS[b]);
                        let (pa, pb) = (
                            Vec3::new(pa[0] as f32, pa[1] as f32, pa[2] as f32),
                            Vec3::new(pb[0] as f32, pb[1] as f32, pb[2] as f32),
                        );
                        sum += pa.lerp(pb, t);
                        count += 1.0;
                    }
                }
                cell_point[grid.index(i, j, k)] = positions.len() as u32;
                positions.push(grid.position(i, j, k) + sum / count * grid.voxel);
            }
        }
    }
    let mut geo = Geometry::from_points(positions);
    let mut quad = |cells: [usize; 4], flip: bool| {
        let mut q = cells.map(|c| cell_point[c]);
        if q.contains(&u32::MAX) {
            return;
        }
        if flip {
            q.reverse();
        }
        geo.add_polygon(&q);
    };
    for k in 1..nz - 1 {
        for j in 1..ny - 1 {
            for i in 1..nx - 1 {
                let here = field[grid.index(i, j, k)] < 0.0;
                // Along X: the four cells around the edge, anticlockwise seen from +X.
                if here != (field[grid.index(i + 1, j, k)] < 0.0) {
                    quad(
                        [
                            grid.index(i, j - 1, k - 1),
                            grid.index(i, j, k - 1),
                            grid.index(i, j, k),
                            grid.index(i, j - 1, k),
                        ],
                        !here,
                    );
                }
                if here != (field[grid.index(i, j + 1, k)] < 0.0) {
                    quad(
                        [
                            grid.index(i - 1, j, k - 1),
                            grid.index(i - 1, j, k),
                            grid.index(i, j, k),
                            grid.index(i, j, k - 1),
                        ],
                        !here,
                    );
                }
                if here != (field[grid.index(i, j, k + 1)] < 0.0) {
                    quad(
                        [
                            grid.index(i - 1, j - 1, k),
                            grid.index(i, j - 1, k),
                            grid.index(i, j, k),
                            grid.index(i - 1, j, k),
                        ],
                        !here,
                    );
                }
            }
        }
    }
    geo
}

#[cfg(test)]
mod tests {
    use crate::source::tests::{is_closed, volume};
    use crate::testing::{cook_error, cook_geometry};

    fn graph(params: &str) -> String {
        format!(
            r#"{{ "a": {{ "type": "box", "params": {{ "size": [2, 2, 2] }} }},
                 "b": {{ "type": "sphere", "params": {{ "radius": 1, "centre": [1, 0, 0] }} }},
                 "out": {{ "type": "boolean", "inputs": {{ "a": "a", "b": "b" }}, "params": {params} }} }}"#
        )
    }

    #[test]
    fn booleans_have_the_right_volume() {
        let half_ball = 2.0 / 3.0 * std::f32::consts::PI;
        for (operation, expected) in [
            ("union", 8.0 + half_ball),
            ("intersect", half_ball),
            ("subtract", 8.0 - half_ball),
        ] {
            let geo = cook_geometry(&graph(&format!(r#"{{ "operation": "{operation}", "voxel": 0.08 }}"#)));
            assert!(is_closed(&geo), "{operation}");
            let v = volume(&geo);
            assert!((v - expected).abs() < expected * 0.06, "{operation}: {v} vs {expected}");
        }
    }

    #[test]
    fn smooth_union_fills_the_seam_and_remesh_keeps_the_shape() {
        let sharp = cook_geometry(&graph(r#"{ "voxel": 0.1 }"#));
        let blended = cook_geometry(&graph(r#"{ "voxel": 0.1, "smooth": 0.4 }"#));
        assert!(volume(&blended) > volume(&sharp) + 0.05);
        let alone = cook_geometry(
            r#"{ "a": { "type": "sphere", "params": { "radius": 1 } },
                 "m": { "type": "material", "params": { "name": "clay" } },
                 "painted": { "type": "material_assign", "inputs": { "in": "a", "material": "m" } },
                 "out": { "type": "boolean", "inputs": { "a": "painted" }, "params": { "voxel": 0.1, "grow": 0.2 } } }"#,
        );
        assert!(is_closed(&alone));
        assert!((alone.bounds().max.y - 1.2).abs() < 0.06, "{:?}", alone.bounds());
        assert_eq!(alone.prims().strings("material").unwrap().get(0), "clay");
        assert!(alone.materials.contains_key("clay"));
        assert!(cook_error(&graph(r#"{ "voxel": 0.005 }"#)).contains("larger `voxel`"));
    }
}
