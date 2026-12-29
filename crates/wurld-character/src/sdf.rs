//! Signed distance sculpting: the primitives a character is modelled from,
//! and a mesher that turns a distance function into an even quad mesh.
//!
//! Distances are negative inside. The blends are the quadratic smooth minimum,
//! so a sculpt stays close to a true distance and the mesher can skip space.

use std::collections::HashMap;
use wurld_core::{Aabb, Geometry, Vec2, Vec3};

/// Joins two shapes with a fillet about `k` wide.
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k.max(1e-6);
    a.min(b) - h * h * k * 0.25
}

/// Intersects two shapes with a rounded edge about `k` wide.
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

pub fn sphere(p: Vec3, centre: Vec3, radius: f32) -> f32 {
    (p - centre).length() - radius
}

/// An ellipsoid. Not an exact distance, but its gradient is close to 1 near the surface.
pub fn ellipsoid(p: Vec3, centre: Vec3, radii: Vec3) -> f32 {
    let q = p - centre;
    let k0 = (q / radii).length();
    let k1 = (q / (radii * radii)).length();
    if k1 < 1e-6 {
        -radii.min_element()
    } else {
        k0 * (k0 - 1.0) / k1
    }
}

/// A capsule whose radius runs from `ra` at `a` to `rb` at `b`.
pub fn cone(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (pa - ba * h).length() - (ra + (rb - ra) * h)
}

/// A tube along a chain of points, each with a radius, with filleted joints.
pub fn chain(p: Vec3, points: &[(Vec3, f32)], k: f32) -> f32 {
    points
        .windows(2)
        .fold(f32::MAX, |d, w| smin(d, cone(p, w[0].0, w[1].0, w[0].1, w[1].1), k))
}

/// A box with rounded edges.
pub fn round_box(p: Vec3, centre: Vec3, half: Vec3, round: f32) -> f32 {
    let q = (p - centre).abs() - half + round;
    q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - round
}

/// A ring in the plane across `axis`.
pub fn torus(p: Vec3, centre: Vec3, axis: Vec3, radius: f32, tube: f32) -> f32 {
    let q = p - centre;
    let h = q.dot(axis);
    Vec2::new((q - axis * h).length() - radius, h).length() - tube
}

/// The gradient of a distance function by central differences.
pub fn gradient(f: &impl Fn(Vec3) -> f32, p: Vec3, e: f32) -> Vec3 {
    let d = |v: Vec3| f(p + v) - f(p - v);
    Vec3::new(d(Vec3::X * e), d(Vec3::Y * e), d(Vec3::Z * e)) / (2.0 * e)
}

/// Maps `f` over `0..n`, on every core with the `parallel` feature. The
/// result is in index order either way.
pub fn par_map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync + Send) -> Vec<T> {
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        (0..n).into_par_iter().map(f).collect()
    }
    #[cfg(not(feature = "parallel"))]
    (0..n).map(f).collect()
}

const BLOCK: i32 = 12;

type Cell = [i32; 3];

/// Meshes the zero surface of `f` inside `bounds` as quads about `cell` wide.
///
/// Uses surface nets, then slides the points along the surface to even out the
/// quads and puts each one back exactly on it. The result has `P` and `N`.
pub fn mesh(f: &(impl Fn(Vec3) -> f32 + Sync), bounds: Aabb, cell: f32) -> Geometry {
    let size = (bounds.size() / cell).ceil();
    let blocks = [size.x, size.y, size.z].map(|s| (s as i32 + BLOCK - 1).max(BLOCK) / BLOCK);
    let count = (blocks[0] * blocks[1] * blocks[2]) as usize;
    let at = |c: Cell| bounds.min + Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) * cell;
    let half = BLOCK as f32 * cell * 0.5;

    // Blocks near the surface, each with its cell points and crossed edges.
    let parts = par_map(count, |b| {
        let b = b as i32;
        let block = [b % blocks[0], b / blocks[0] % blocks[1], b / (blocks[0] * blocks[1])];
        let base = block.map(|v| v * BLOCK);
        let mut points: Vec<(Cell, Vec3)> = Vec::new();
        let mut edges: Vec<(Cell, usize, bool)> = Vec::new();
        // 1.732 reaches the corners; the rest allows for blends that are not exact distances.
        if f(at(base) + Vec3::splat(half)).abs() > half * 1.732 * 1.5 {
            return (points, edges);
        }
        let n = BLOCK + 1;
        let index = |x: i32, y: i32, z: i32| ((z * n + y) * n + x) as usize;
        // The same test on small parts of the block: only corners by the surface need their own distance.
        const PART: i32 = 2;
        let mut d = vec![0.0f32; (n * n * n) as usize];
        let mut known = vec![false; d.len()];
        let near = PART as f32 * cell * 0.5;
        for part in 0..(BLOCK / PART).pow(3) {
            let k = BLOCK / PART;
            let low = [part % k, part / k % k, part / (k * k)].map(|v| v * PART);
            let middle = f(at([base[0] + low[0], base[1] + low[1], base[2] + low[2]]) + Vec3::splat(near));
            let far = middle.abs() > near * 1.732 * 1.5;
            for corner in 0..(PART + 1).pow(3) {
                let m = PART + 1;
                let c = [corner % m, corner / m % m, corner / (m * m)];
                let (x, y, z) = (low[0] + c[0], low[1] + c[1], low[2] + c[2]);
                let i = index(x, y, z);
                if !known[i] {
                    known[i] = !far;
                    d[i] = if far {
                        middle
                    } else {
                        f(at([base[0] + x, base[1] + y, base[2] + z]))
                    };
                }
            }
        }
        for z in 0..BLOCK {
            for y in 0..BLOCK {
                for x in 0..BLOCK {
                    let corner = |i: i32| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32);
                    let v: [f32; 8] = std::array::from_fn(|i| {
                        let i = i as i32;
                        d[index(x + (i & 1), y + (i >> 1 & 1), z + (i >> 2))]
                    });
                    let inside = v.iter().filter(|d| **d < 0.0).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    let cell_at = [base[0] + x, base[1] + y, base[2] + z];
                    let (mut sum, mut hits) = (Vec3::ZERO, 0.0);
                    for a in 0..8usize {
                        for axis in 0..3 {
                            let b = a | 1 << axis;
                            if b != a && (v[a] < 0.0) != (v[b] < 0.0) {
                                let t = v[a] / (v[a] - v[b]);
                                sum += corner(a as i32).lerp(corner(b as i32), t);
                                hits += 1.0;
                            }
                        }
                    }
                    points.push((cell_at, at(cell_at) + sum / hits * cell));
                    for axis in 0..3 {
                        if (v[0] < 0.0) != (v[1 << axis] < 0.0) {
                            edges.push((cell_at, axis, v[0] < 0.0));
                        }
                    }
                }
            }
        }
        (points, edges)
    });

    let mut ids: HashMap<Cell, u32> = HashMap::new();
    let mut positions = Vec::new();
    for (points, _) in &parts {
        for (c, p) in points {
            ids.insert(*c, positions.len() as u32);
            positions.push(*p);
        }
    }
    let mut quads: Vec<[u32; 4]> = Vec::new();
    for (_, edges) in &parts {
        for &(c, axis, solid) in edges {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let id = |du: i32, dv: i32| {
                let mut c = c;
                c[u] -= du;
                c[v] -= dv;
                ids.get(&c).copied()
            };
            if let (Some(a), Some(b), Some(c), Some(d)) = (id(1, 1), id(0, 1), id(0, 0), id(1, 0)) {
                quads.push(if solid { [a, b, c, d] } else { [d, c, b, a] });
            }
        }
    }

    // Even out the quads: move towards the neighbours' mean, then back on the surface.
    let e = cell * 0.25;
    let settle = |mut p: Vec3, steps: usize| {
        for _ in 0..steps {
            let g = gradient(f, p, e);
            p -= g * (f(p) / g.length_squared().max(0.05)).clamp(-cell, cell);
        }
        p
    };
    for _ in 0..3 {
        let mut sum = vec![(Vec3::ZERO, 0.0f32); positions.len()];
        for q in &quads {
            for i in 0..4 {
                let (a, b) = (q[i] as usize, q[(i + 1) % 4] as usize);
                sum[a].0 += positions[b];
                sum[a].1 += 1.0;
                sum[b].0 += positions[a];
                sum[b].1 += 1.0;
            }
        }
        positions = par_map(positions.len(), |i| {
            let (s, n) = sum[i];
            settle(
                if n > 0.0 {
                    positions[i].lerp(s / n, 0.5)
                } else {
                    positions[i]
                },
                1,
            )
        });
    }
    let normals = par_map(positions.len(), |i| gradient(f, positions[i], e).normalize_or(Vec3::Y));

    let mut geo = Geometry::from_points(positions);
    for q in &quads {
        geo.add_polygon(q);
    }
    geo.points_mut().set("N", normals).expect("one normal per point");
    geo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_meshed_sphere_is_closed_and_on_the_surface() {
        let f = |p: Vec3| sphere(p, Vec3::ZERO, 1.0);
        let geo = mesh(&f, Aabb::new(Vec3::splat(-1.2), Vec3::splat(1.2)), 0.07);
        geo.validate().unwrap();
        assert!(geo.positions().iter().all(|p| (p.length() - 1.0).abs() < 1e-3));
        // A closed quad mesh of a sphere: V - E + F = 2 with E = 2F.
        assert_eq!(geo.num_points() as i64 - geo.num_prims() as i64, 2);
        for i in 0..geo.num_prims() {
            let c = geo.positions()[geo.prim_points(i)[0] as usize];
            assert!(geo.prim_area_normal(i).dot(c) > 0.0, "face {i} points inwards");
        }
    }
}
