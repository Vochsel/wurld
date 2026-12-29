//! From heightfield to geometry and back: meshing the ground, and putting
//! points onto it.

use super::{gradient, heightfield, named_layers};
use crate::curve::shapes::{ear_clip, nearest_on_path, resample, shapes, xz};
use std::collections::HashMap;
use std::sync::Arc;
use wurld_core::{AttribClass, Field, Geometry, HeightField, Vec2, Vec3, names};
use wurld_graph::{Cook, CookResult, NodeDef, ParamDef, Registry, ValueType};

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "hf_mesh",
            "terrain",
            "Turns a heightfield into a ground mesh with a vertex at each cell centre, `N`, `uv`, and its layers as point attributes. `clipmap` keeps full detail near `centre` and halves it ring by ring, without cracks.",
        )
        .input("in", ValueType::HeightField)
        .param(ParamDef::int("step", 1).range(1.0, 64.0).doc("Cells per quad at full detail: 2 halves the mesh's resolution."))
        .param(ParamDef::choice("lod", &["uniform", "clipmap"]).doc("`uniform` meshes every cell alike. `clipmap` is fine near `centre` and coarser outwards."))
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("The middle of the detailed area of a clipmap (x and z are read)."))
        .param(ParamDef::float("inner", 200.0).range(1.0, 10000.0).doc("Half the width of the full-detail square of a clipmap, in metres. Each ring beyond is twice as wide and half as fine."))
        .param(ParamDef::int("levels", 4).range(1.0, 8.0).doc("Number of detail levels of a clipmap, the last covering the rest of the grid."))
        .param(ParamDef::string("layers", "*").doc("Layers to copy to point attributes of the same name: `*` for all, or names separated by spaces. Empty copies none."))
        .cook(mesh),
    );
    registry.add(
        NodeDef::new(
            "hf_project",
            "terrain",
            "Puts points on the ground: sets each point's height from a heightfield, and can copy the ground's normal and layers to point attributes.",
        )
        .input("points", ValueType::Geometry)
        .input("terrain", ValueType::HeightField)
        .param(ParamDef::choice("mode", &["snap", "offset"]).doc("`snap` puts points on the ground. `offset` keeps each point's y as its height above the ground."))
        .param(ParamDef::float("offset", 0.0).range(-100.0, 100.0).doc("Metres added to every height."))
        .param(ParamDef::bool("normal", false).doc("Write the ground's normal to `N`."))
        .param(ParamDef::string("layers", "").doc("Layers to sample into point attributes of the same name: `*` for all but `height`, or names separated by spaces. `height` gives the ground's height."))
        .param(ParamDef::choice("sample", &["cubic", "linear"]).doc("`cubic` is smooth; `linear` meets the facets of a ground mesh exactly."))
        .cook(|c| {
            let mut geo = (*c.geometry("points")?).clone();
            let terrain = heightfield(c, "terrain")?;
            let height = terrain.height();
            let (offset, keep, linear) = (c.f32("offset"), c.str("mode") == "offset", c.str("sample") == "linear");
            let read = |field: &Field, p: Vec3| if linear { field.linear(p.x, p.z) } else { field.cubic(p.x, p.z) };
            for p in geo.positions_mut() {
                p.y = read(height, *p) + offset + if keep { p.y } else { 0.0 };
            }
            let positions = geo.positions().to_vec();
            if c.bool("normal") {
                let normals = positions.iter().map(|p| height.normal(p.x, p.z)).collect::<Vec<_>>();
                geo.points_mut().set(names::N, normals)?;
            }
            for (name, field) in named_layers(&terrain, c.str("layers"))? {
                let values = positions.iter().map(|p| field.linear(p.x, p.z)).collect::<Vec<f32>>();
                geo.points_mut().set(name, values)?;
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "hf_drape",
            "terrain",
            "Lays shapes on the ground as their own fine mesh: outlines are filled and open curves become ribbons, cut every `spacing` metres and lifted `offset` above the heightfield. The edge follows the curve, not the grid, so sand, greens, roads and paths get crisp edges and their own material. Points carry `inside` (metres from the edge), `uv` (across and along a ribbon, x and z of an outline, in metres) and `N`.",
        )
        .input("shapes", ValueType::Geometry)
        .input("terrain", ValueType::HeightField)
        .param(ParamDef::float("spacing", 1.0).range(0.05, 50.0).doc("Longest edge of the mesh in metres. Match the heightfield's cell so it hugs the ground."))
        .param(ParamDef::float("offset", 0.03).range(-5.0, 5.0).doc("Height above the ground in metres, so the mesh does not fight the ground under it."))
        .param(ParamDef::float("half_width", 1.0).range(0.01, 100.0).doc("Half the width of the ribbon along open curves, in metres. A curve's `width` attribute gives the full width instead."))
        .param(ParamDef::float("grow", 0.0).range(-20.0, 20.0).doc("Widens ribbons by this many metres on each side; negative narrows."))
        .param(ParamDef::float("crown", 0.0).range(-2.0, 2.0).doc("Extra height in the middle of a shape, falling to none at its edge over `crown_width`: a cambered road, or a hollow when negative."))
        .param(ParamDef::float("crown_width", 1.0).range(0.01, 100.0).doc("Distance from the edge over which `crown` is reached, in metres."))
        .cook(drape),
    );
}

/// A square of vertex indices, inclusive: `x0..=x1` by `z0..=z1`. Empty when a side is not positive.
#[derive(Clone, Copy)]
struct Square {
    x0: i64,
    x1: i64,
    z0: i64,
    z1: i64,
}

impl Square {
    fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.z0 >= self.z1
    }

    fn holds(&self, xa: i64, xb: i64, za: i64, zb: i64) -> bool {
        !self.is_empty() && xa >= self.x0 && xb <= self.x1 && za >= self.z0 && zb <= self.z1
    }
}

fn mesh(c: &mut Cook) -> CookResult {
    let terrain: Arc<HeightField> = heightfield(c, "in")?;
    let grid = terrain.grid();
    let height = terrain.height();
    let step = c.usize("step").max(1) as i64;
    let levels = if c.str("lod") == "clipmap" {
        c.usize("levels").clamp(1, 12)
    } else {
        1
    };
    let coarsest = step << (levels - 1);
    // Vertices are cell centres. The mesh ends at the last multiple of the
    // coarsest step, so every quad is whole.
    let (w, h) = (
        (grid.nx as i64 - 1) / coarsest * coarsest,
        (grid.nz as i64 - 1) / coarsest * coarsest,
    );
    if w <= 0 || h <= 0 {
        return Err(format!(
            "a {} by {} heightfield is too small to mesh with quads of {coarsest} cells",
            grid.nx, grid.nz
        )
        .into());
    }
    let whole = Square {
        x0: 0,
        x1: w,
        z0: 0,
        z1: h,
    };
    let centre = (Vec2::new(c.vec3("centre").x, c.vec3("centre").z) - grid.min) / grid.cell - 0.5;
    // Keep each ring at least two of its own quads wide, so neighbours differ by one level.
    let inner = (c.f32("inner") / grid.cell).max(2.0 * step as f32);
    let squares: Vec<Square> = (0..levels)
        .map(|k| {
            if k == levels - 1 {
                return whole;
            }
            let (reach, align) = (inner * (1u32 << k) as f32, (step << (k + 1)) as f32);
            let lo = |v: f32, max: i64| (((v - reach) / align).floor() * align).clamp(0.0, max as f32) as i64;
            let hi = |v: f32, max: i64| (((v + reach) / align).ceil() * align).clamp(0.0, max as f32) as i64;
            Square {
                x0: lo(centre.x, w),
                x1: hi(centre.x, w),
                z0: lo(centre.y, h),
                z1: hi(centre.y, h),
            }
        })
        .collect();

    let mut geo = Geometry::new();
    // The point of each grid vertex, made on first use.
    let mut lookup = vec![u32::MAX; ((w + 1) * (h + 1)) as usize];
    let mut cells: Vec<(u32, u32)> = Vec::new();
    let mut vertex = |x: i64, z: i64, cells: &mut Vec<(u32, u32)>| {
        let slot = &mut lookup[(z * (w + 1) + x) as usize];
        if *slot == u32::MAX {
            *slot = cells.len() as u32;
            cells.push((x as u32, z as u32));
        }
        *slot
    };
    if levels == 1 {
        // A uniform mesh numbers its points row by row, like the grid.
        for z in (0..=h).step_by(step as usize) {
            for x in (0..=w).step_by(step as usize) {
                vertex(x, z, &mut cells);
            }
        }
    }
    let mut prims: Vec<Vec<u32>> = Vec::new();
    for (k, square) in squares.iter().enumerate() {
        if square.is_empty() {
            continue;
        }
        let s = step << k;
        let finer = (k > 0).then(|| squares[k - 1]).filter(|f| !f.is_empty());
        let mut za = square.z0;
        while za < square.z1 {
            let zb = za + s;
            let mut xa = square.x0;
            while xa < square.x1 {
                let xb = xa + s;
                if finer.is_some_and(|f| f.holds(xa, xb, za, zb)) {
                    xa = xb;
                    continue;
                }
                // Sides that touch the finer level need its extra vertex.
                let (xm, zm) = (xa + s / 2, za + s / 2);
                let [west, south, east, north] = match finer {
                    Some(f) => [
                        xa == f.x1 && za >= f.z0 && zb <= f.z1,
                        zb == f.z0 && xa >= f.x0 && xb <= f.x1,
                        xb == f.x0 && za >= f.z0 && zb <= f.z1,
                        za == f.z1 && xa >= f.x0 && xb <= f.x1,
                    ],
                    None => [false; 4],
                };
                // Anticlockwise seen from above: north-west, south-west, south-east, north-east.
                let mut rim = Vec::with_capacity(8);
                for (corner, split, middle) in [
                    ((xa, za), west, (xa, zm)),
                    ((xa, zb), south, (xm, zb)),
                    ((xb, zb), east, (xb, zm)),
                    ((xb, za), north, (xm, za)),
                ] {
                    rim.push(vertex(corner.0, corner.1, &mut cells));
                    if split {
                        rim.push(vertex(middle.0, middle.1, &mut cells));
                    }
                }
                if rim.len() == 4 {
                    prims.push(rim);
                } else {
                    let hub = vertex(xm, zm, &mut cells);
                    for i in 0..rim.len() {
                        prims.push(vec![hub, rim[i], rim[(i + 1) % rim.len()]]);
                    }
                }
                xa = xb;
            }
            za = zb;
        }
    }

    geo.add_points(cells.iter().map(|&(i, j)| {
        let p = grid.centre(i, j);
        Vec3::new(p.x, height.at(i as i32, j as i32), p.y)
    }));
    for prim in &prims {
        geo.add_polygon(prim);
    }
    let normals = cells
        .iter()
        .map(|&(i, j)| {
            let g = gradient(height, i as i32, j as i32);
            Vec3::new(-g.x, 1.0, -g.y).normalize()
        })
        .collect::<Vec<_>>();
    geo.points_mut().set(names::N, normals)?;
    let uvs = cells
        .iter()
        .map(|&(i, j)| {
            Vec2::new(
                i as f32 / (grid.nx - 1).max(1) as f32,
                j as f32 / (grid.nz - 1).max(1) as f32,
            )
        })
        .collect::<Vec<_>>();
    geo.attribs_mut(AttribClass::Point).set(names::UV, uvs)?;
    for (name, field) in named_layers(&terrain, c.str("layers"))? {
        if matches!(name, "P" | "N" | "uv") {
            continue;
        }
        let values = cells
            .iter()
            .map(|&(i, j)| field.at(i as i32, j as i32))
            .collect::<Vec<f32>>();
        geo.points_mut().set(name, values)?;
    }
    Ok(geo.into())
}

/// Greatest height of the ground above a ribbon triangle. Both meshes are
/// piecewise planar, so a maximum is at a vertex of either mesh or where
/// their edges cross. Work in cell coordinates, with elevation in z.
fn penetration(height: &Field, triangle: [Vec3; 3]) -> f32 {
    let grid = height.grid();
    let [a, b, c] = triangle.map(|p| ((xz(p) - grid.min) / grid.cell - 0.5).extend(p.y));
    let (nx, nz) = (grid.nx as i32, grid.nz as i32);
    let gap = |p: Vec3| {
        // hf_mesh splits a full-resolution quad from NW to SE.
        let (i, j) = (p.x.floor() as i32, p.y.floor() as i32);
        let (u, v) = (p.x - i as f32, p.y - j as f32);
        let side = if u > v {
            height.at(i + 1, j)
        } else {
            height.at(i, j + 1)
        };
        height.at(i, j) * (1.0 - u.max(v)) + side * (u - v).abs() + height.at(i + 1, j + 1) * u.min(v) - p.z
    };
    let mut peak = gap(a).max(gap(b)).max(gap(c));
    for (p, q) in [(a, b), (b, c), (c, a)] {
        for (s, t, low, high) in [
            (p.x, q.x, 0, nx - 1),
            (p.y, q.y, 0, nz - 1),
            (p.x - p.y, q.x - q.y, 1 - nz, nx - 1),
        ] {
            let start = (s.min(t).floor() as i32).saturating_add(1).max(low);
            let end = (s.max(t).ceil() as i32).min(high + 1);
            for k in start..end {
                peak = peak.max(gap(p.lerp(q, (k as f32 - s) / (t - s))));
            }
        }
    }
    // Grid vertices strictly inside the triangle can also be local peaks.
    let (ab, ac) = ((b - a).truncate(), (c - a).truncate());
    let area = ab.perp_dot(ac);
    if area.abs() > 1e-10 {
        let lo = a.min(b).min(c).ceil().as_ivec3();
        let hi = a.max(b).max(c).floor().as_ivec3();
        for j in lo.y.max(0)..=hi.y.min(nz - 1) {
            for i in lo.x.max(0)..=hi.x.min(nx - 1) {
                let ap = Vec2::new(i as f32, j as f32) - a.truncate();
                let (u, v) = (ap.perp_dot(ac) / area, ab.perp_dot(ap) / area);
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                    peak = peak.max(height.at(i, j) - (a.z + u * (b.z - a.z) + v * (c.z - a.z)));
                }
            }
        }
    }
    peak
}

fn drape(c: &mut Cook) -> CookResult {
    let input = c.geometry("shapes")?;
    let terrain: Arc<HeightField> = heightfield(c, "terrain")?;
    let height = terrain.height();
    let spacing = c.f32("spacing").max(0.05);
    let (offset, grow) = (c.f32("offset"), c.f32("grow"));
    let (crown, crown_width) = (c.f32("crown"), c.f32("crown_width").max(1e-3));
    let mut flat: Vec<Vec2> = Vec::new();
    let mut inside: Vec<f32> = Vec::new();
    let mut uvs: Vec<Vec2> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut ribbons = Vec::new();
    for shape in shapes(&input) {
        let first = flat.len() as u32;
        if shape.closed {
            let outline = shape.flat();
            if outline.len() < 3 {
                continue;
            }
            // Bisect the longest edge of each triangle until it is short enough.
            // Midpoints are shared by edge, so neighbours of one size meet exactly.
            let mut local = outline.clone();
            let mut midpoints: HashMap<(u32, u32), u32> = HashMap::new();
            let mut work = ear_clip(&outline);
            while let Some([a, b, d]) = work.pop() {
                let corners = [a, b, d];
                let (mut longest, mut at) = (0.0f32, 0);
                for k in 0..3 {
                    let l = local[corners[k] as usize].distance(local[corners[(k + 1) % 3] as usize]);
                    if l > longest {
                        (longest, at) = (l, k);
                    }
                }
                if longest <= spacing {
                    triangles.push([first + a, first + b, first + d]);
                    continue;
                }
                let (p, q, r) = (corners[at], corners[(at + 1) % 3], corners[(at + 2) % 3]);
                let mid = *midpoints.entry((p.min(q), p.max(q))).or_insert_with(|| {
                    local.push((local[p as usize] + local[q as usize]) * 0.5);
                    local.len() as u32 - 1
                });
                work.push([p, mid, r]);
                work.push([mid, q, r]);
            }
            for &p in &local {
                inside.push(nearest_on_path(&outline, true, p).0);
                uvs.push(p);
            }
            flat.extend(local);
        } else {
            let half = (shape.width.map_or(c.f32("half_width"), |w| w * 0.5) + grow).max(0.01);
            let line = resample(&shape.points, false, spacing);
            if line.len() < 2 {
                continue;
            }
            let across = ((2.0 * half / spacing).ceil() as usize).max(1);
            let mut along = 0.0;
            for (i, &p) in line.iter().enumerate() {
                let (before, after) = (line[i.saturating_sub(1)], line[(i + 1).min(line.len() - 1)]);
                let tangent = (xz(after) - xz(before)).normalize_or_zero();
                // To the right of travel on the ground plane.
                let right = Vec2::new(-tangent.y, tangent.x);
                if i > 0 {
                    along += xz(p).distance(xz(line[i - 1]));
                }
                for k in 0..=across {
                    let t = k as f32 / across as f32 * 2.0 - 1.0;
                    flat.push(xz(p) + right * (t * half));
                    inside.push((1.0 - t.abs()) * half);
                    uvs.push(Vec2::new(t * half, along));
                }
            }
            let row = across as u32 + 1;
            let start = triangles.len();
            for i in 0..line.len() as u32 - 1 {
                for k in 0..across as u32 {
                    let (a, b) = (first + i * row + k, first + i * row + k + 1);
                    let (d, e) = (a + row, b + row);
                    triangles.push([a, d, b]);
                    triangles.push([b, d, e]);
                }
            }
            if offset > 0.0 && crown >= 0.0 {
                ribbons.push(start..triangles.len());
            }
        }
    }
    let mut geo = Geometry::new();
    geo.add_points(flat.iter().zip(&inside).map(|(p, &d)| {
        let lift = crown * wurld_core::math::smoothstep(0.0, crown_width, d);
        Vec3::new(p.x, height.linear(p.x, p.y) + offset + lift, p.y)
    }));
    if !ribbons.is_empty() {
        // Reserve a quarter of the lift between samples. Share each
        // correction across neighbours without adding any triangles.
        let mut raise = vec![0.0f32; flat.len()];
        for range in ribbons {
            for &tri in &triangles[range] {
                let points = tri.map(|i| geo.positions()[i as usize]);
                let correction = penetration(height, points) + offset * 0.25;
                for i in tri {
                    raise[i as usize] = raise[i as usize].max(correction);
                }
            }
        }
        for (p, dy) in geo.positions_mut().iter_mut().zip(raise) {
            p.y += dy;
        }
    }
    for [a, b, d] in triangles {
        // Face up whichever way the outline or the ribbon was drawn.
        let (pa, pb, pd) = (flat[a as usize], flat[b as usize], flat[d as usize]);
        if (pb - pa).perp_dot(pd - pa) > 0.0 {
            geo.add_polygon(&[a, d, b]);
        } else {
            geo.add_polygon(&[a, b, d]);
        }
    }
    let normals = flat.iter().map(|p| height.normal(p.x, p.y)).collect::<Vec<_>>();
    geo.points_mut().set(names::N, normals)?;
    geo.points_mut().set(names::UV, uvs)?;
    geo.points_mut().set("inside", inside)?;
    Ok(geo.into())
}
