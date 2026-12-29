//! Things that run along a line or climb: fences, railings, stairs, stone
//! walls and arched bridges.

use super::parts::{glass_material, metal, wall_material};
use crate::util::kit::Mesh;
use wurld_core::material::PatternLayer;
use wurld_core::math::{atan2, cos, sin};
use wurld_core::{Geometry, Material, NoiseSpec, Pattern, PatternSpace, PrimKind, Rng, Vec2, Vec3};

/// The path a fence or railing follows: the first polyline of `curve`, or a
/// straight run of `length` along X centred on the origin.
pub fn path_of(curve: Option<&Geometry>, length: f32) -> Result<Vec<Vec3>, String> {
    match curve {
        None => Ok(vec![
            Vec3::new(-length * 0.5, 0.0, 0.0),
            Vec3::new(length * 0.5, 0.0, 0.0),
        ]),
        Some(geo) => {
            let prim = (0..geo.num_prims())
                .find(|&i| geo.prim_kind(i) == PrimKind::Polyline)
                .ok_or("input `curve` has no polyline")?;
            Ok(geo
                .prim_points(prim)
                .iter()
                .map(|&i| geo.positions()[i as usize])
                .collect())
        }
    }
}

/// Points along a path about `spacing` apart (measured on plan). Both ends
/// and every corner sharper than about 20 degrees get a point, and the runs
/// between them are divided evenly.
pub fn stations(path: &[Vec3], spacing: f32) -> Vec<Vec3> {
    let flat = |a: Vec3, b: Vec3| ((b.x - a.x) * (b.x - a.x) + (b.z - a.z) * (b.z - a.z)).sqrt();
    let mut out = vec![path[0]];
    let mut start = 0;
    for i in 1..path.len() {
        let corner = i + 1 == path.len() || {
            let (a, b) = (path[i] - path[i - 1], path[i + 1] - path[i]);
            let (a, b) = (
                Vec3::new(a.x, 0.0, a.z).normalize_or_zero(),
                Vec3::new(b.x, 0.0, b.z).normalize_or_zero(),
            );
            a.dot(b) < 0.94
        };
        if !corner {
            continue;
        }
        // Divide the run from `start` to `i` evenly.
        let run = &path[start..=i];
        let total: f32 = run.windows(2).map(|w| flat(w[0], w[1])).sum();
        let count = ((total / spacing.max(0.05)).round() as usize).max(1);
        let step = total / count as f32;
        let (mut walked, mut next, mut placed) = (0.0, step, 1);
        for w in run.windows(2) {
            let length = flat(w[0], w[1]);
            while placed < count && next <= walked + length + 1e-4 {
                out.push(w[0].lerp(w[1], ((next - walked) / length.max(1e-6)).clamp(0.0, 1.0)));
                next += step;
                placed += 1;
            }
            walked += length;
        }
        out.push(path[i]);
        start = i;
    }
    out
}

fn weathered(color: Vec3) -> Material {
    Material {
        base_color: color,
        roughness: 0.85,
        pattern: Some(PatternLayer {
            pattern: Pattern::Grain {
                scale: 0.02,
                stretch: 14.0,
                seed: 5,
            },
            space: PatternSpace::Object,
            color: color * 0.6,
            roughness: 0.95,
            bump: -0.001,
        }),
        ..Default::default()
    }
}

pub const FENCE_STYLES: [&str; 4] = ["post_rail", "picket", "paling", "wire"];

#[derive(Clone, Debug)]
pub struct FenceSpec {
    pub style: String,
    pub height: f32,
    pub spacing: f32,
    pub rails: usize,
    pub color: Vec3,
    pub seed: u32,
    pub prefix: String,
}

pub fn fence(mesh: &mut Mesh, path: &[Vec3], spec: &FenceSpec) {
    let mut rng = Rng::new(spec.seed as u64 ^ 0xfe9ce);
    let posts = stations(path, spec.spacing);
    let h = spec.height;
    let wire = spec.style == "wire";
    let timber = mesh.define(&spec.prefix, "timber", weathered(spec.color));
    let shade = |mesh: &mut Mesh, rng: &mut Rng| {
        mesh.tint(Vec3::splat(rng.range(0.78, 1.12)));
    };
    // Posts: a little taller than the top rail, and slightly out of true.
    mesh.group("post");
    let post = if wire { 0.09 } else { 0.11 };
    let post_top = match spec.style.as_str() {
        "picket" | "paling" => h * 0.96,
        _ => h + 0.08,
    };
    for &p in &posts {
        shade(mesh, &mut rng);
        let lean = Vec3::new(rng.range(-0.012, 0.012), 0.0, rng.range(-0.012, 0.012)) * post_top;
        if wire {
            mesh.cylinder(
                p - Vec3::Y * 0.05,
                p + Vec3::Y * post_top + lean,
                post * 0.5,
                post * 0.42,
                7,
                true,
            );
        } else {
            mesh.beam(p - Vec3::Y * 0.05, p + Vec3::Y * post_top + lean, post, post, Vec3::X);
        }
    }
    for pair in posts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let along = (b - a).normalize_or(Vec3::X);
        let out = along.cross(Vec3::Y).normalize_or(Vec3::Z);
        let run = a.distance(b);
        match spec.style.as_str() {
            "wire" => {
                mesh.define(&spec.prefix, "wire", metal());
                mesh.group("wire").tint(Vec3::ONE);
                for i in 0..spec.rails.max(1) {
                    let y = h * (0.25 + 0.75 * i as f32 / spec.rails.max(1) as f32);
                    mesh.beam(a + Vec3::Y * y, b + Vec3::Y * y, 0.006, 0.006, Vec3::Y);
                }
                mesh.material(&timber);
            }
            "picket" | "paling" => {
                mesh.group("rail");
                let face = out * (post * 0.5 + 0.02);
                for y in [h * 0.25, h * 0.75] {
                    shade(mesh, &mut rng);
                    mesh.beam(a + Vec3::Y * y + face, b + Vec3::Y * y + face, 0.04, 0.07, Vec3::Y);
                }
                mesh.group("board");
                let picket = spec.style == "picket";
                let (board, gap) = if picket { (0.07, 0.055) } else { (0.1, 0.004) };
                let count = ((run / (board + gap)).floor() as usize).max(1);
                let front = out * (post * 0.5 + 0.05);
                for i in 0..count {
                    shade(mesh, &mut rng);
                    let at = a.lerp(b, (i as f32 + 0.5) / count as f32) + front;
                    let top = h * if picket { 0.94 } else { rng.range(0.985, 1.0) };
                    let body = if picket { top - board * 0.6 } else { top };
                    mesh.beam(at + Vec3::Y * 0.04, at + Vec3::Y * body, board, 0.019, out);
                    if picket {
                        // A pointed top.
                        let (l, r) = (at - along * (board * 0.5), at + along * (board * 0.5));
                        let (f, k) = (out * 0.0095, Vec3::Y * body);
                        let tip = at + Vec3::Y * top;
                        mesh.tri_p(l + k + f, r + k + f, tip + f);
                        mesh.tri_p(r + k - f, l + k - f, tip - f);
                        mesh.quad_p(r + k + f, r + k - f, tip - f, tip + f);
                        mesh.quad_p(l + k - f, l + k + f, tip + f, tip - f);
                    }
                }
            }
            _ => {
                mesh.group("rail");
                let rails = spec.rails.max(1);
                for i in 0..rails {
                    shade(mesh, &mut rng);
                    let y = if rails == 1 {
                        h * 0.85
                    } else {
                        h * (0.42 + 0.5 * i as f32 / (rails - 1) as f32)
                    };
                    let sag = Vec3::Y * rng.range(-0.012, 0.012);
                    mesh.beam(
                        a + Vec3::Y * y - along * 0.03,
                        b + Vec3::Y * y + along * 0.03 + sag,
                        0.045,
                        0.11,
                        Vec3::Y,
                    );
                }
            }
        }
    }
    mesh.tint(Vec3::ONE);
}

pub const RAILING_STYLES: [&str; 4] = ["bars", "rails", "glass", "cable"];

#[derive(Clone, Debug)]
pub struct RailingSpec {
    pub style: String,
    pub height: f32,
    pub spacing: f32,
    pub rails: usize,
    pub color: Vec3,
    pub metallic: bool,
    pub prefix: String,
}

pub fn railing(mesh: &mut Mesh, path: &[Vec3], spec: &RailingSpec) {
    let posts = stations(path, spec.spacing);
    let h = spec.height;
    let material = Material {
        base_color: spec.color,
        roughness: if spec.metallic { 0.35 } else { 0.5 },
        metallic: if spec.metallic { 1.0 } else { 0.0 },
        ..Default::default()
    };
    let frame = mesh.define(&spec.prefix, "railing", material);
    mesh.group("post");
    for &p in &posts {
        mesh.beam(p, p + Vec3::Y * h, 0.045, 0.045, Vec3::X);
    }
    for pair in posts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        mesh.material(&frame).group("handrail");
        let along = (b - a).normalize_or(Vec3::X);
        mesh.beam(
            a + Vec3::Y * h - along * 0.03,
            b + Vec3::Y * h + along * 0.03,
            0.065,
            0.04,
            Vec3::Y,
        );
        mesh.group("infill");
        match spec.style.as_str() {
            "rails" | "cable" => {
                let size = if spec.style == "cable" { 0.008 } else { 0.03 };
                for i in 0..spec.rails.max(1) {
                    let y = h * (i as f32 + 1.0) / (spec.rails.max(1) as f32 + 1.0);
                    mesh.beam(a + Vec3::Y * y, b + Vec3::Y * y, size, size, Vec3::Y);
                }
            }
            "glass" => {
                mesh.define(
                    &spec.prefix,
                    "glass",
                    Material {
                        base_color: Vec3::new(0.8, 0.9, 0.9),
                        transmission: 0.85,
                        roughness: 0.03,
                        ior: 1.5,
                        ..glass_material()
                    },
                );
                let inset = along * 0.06;
                mesh.beam(
                    a + inset + Vec3::Y * (h * 0.52),
                    b - inset + Vec3::Y * (h * 0.52),
                    0.012,
                    h * 0.82,
                    Vec3::Y,
                );
            }
            _ => {
                mesh.beam(a + Vec3::Y * 0.1, b + Vec3::Y * 0.1, 0.03, 0.03, Vec3::Y);
                let run = a.distance(b);
                let count = ((run / 0.11).round() as usize).max(1);
                for i in 1..count {
                    let at = a.lerp(b, i as f32 / count as f32);
                    mesh.beam(at + Vec3::Y * 0.1, at + Vec3::Y * h, 0.014, 0.014, Vec3::X);
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct StairSpec {
    pub steps: usize,
    pub width: f32,
    pub rise: f32,
    pub going: f32,
    pub open: bool,
    /// `none`, `left`, `right` or `both`.
    pub rails: String,
    pub finish: String,
    pub color: Vec3,
    pub prefix: String,
}

/// Stairs that start at the origin and climb towards -Z.
pub fn stairs(mesh: &mut Mesh, spec: &StairSpec) {
    let (n, w, r, g) = (spec.steps.max(1), spec.width * 0.5, spec.rise, spec.going);
    mesh.define(&spec.prefix, "stair", wall_material(&spec.finish, spec.color));
    mesh.group("tread");
    for i in 0..n {
        let (z0, z1, top) = (-(i as f32) * g, -(i as f32 + 1.0) * g, (i as f32 + 1.0) * r);
        if spec.open {
            mesh.cuboid(Vec3::new(-w, top - 0.045, z1), Vec3::new(w, top, z0 + 0.025));
        } else {
            mesh.cuboid(Vec3::new(-w, 0.0, z1), Vec3::new(w, top, z0));
        }
    }
    if spec.open {
        mesh.group("stringer");
        let (bottom, top) = (
            Vec3::new(0.0, -0.02, 0.1),
            Vec3::new(0.0, n as f32 * r - 0.02, -(n as f32) * g + 0.1),
        );
        for side in [-1.0, 1.0] {
            let x = Vec3::X * (side * (w - 0.02));
            mesh.beam(
                bottom + x + Vec3::Y * (r * 0.5 - 0.1),
                top + x + Vec3::Y * (r * 0.5 - 0.1),
                0.045,
                0.24,
                Vec3::Y,
            );
        }
    }
    if spec.rails != "none" {
        let rail = RailingSpec {
            style: "bars".to_owned(),
            height: 0.95,
            spacing: (n as f32 * g).max(0.5),
            rails: 0,
            color: Vec3::splat(0.05),
            metallic: true,
            prefix: spec.prefix.clone(),
        };
        for (side, wanted) in [
            (-1.0, spec.rails == "left" || spec.rails == "both"),
            (1.0, spec.rails == "right" || spec.rails == "both"),
        ] {
            if wanted {
                let x = side * (w - 0.04);
                let path = [
                    Vec3::new(x, r, -g * 0.5),
                    Vec3::new(x, n as f32 * r, -(n as f32 - 0.5) * g),
                ];
                railing(mesh, &path, &rail);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct MasonrySpec {
    pub length: f32,
    pub height: f32,
    pub thickness: f32,
    pub course: f32,
    pub stone_length: f32,
    pub roughness: f32,
    pub coping: bool,
    pub color: Vec3,
    pub seed: u32,
    pub prefix: String,
}

fn stone_material(color: Vec3) -> Material {
    Material {
        base_color: color,
        roughness: 0.93,
        pattern: Some(PatternLayer {
            pattern: Pattern::Noise {
                noise: NoiseSpec {
                    frequency: 7.0,
                    octaves: 4,
                    ..Default::default()
                },
            },
            space: PatternSpace::Object,
            color: color * 0.62,
            roughness: 0.98,
            bump: 0.004,
        }),
        ..Default::default()
    }
}

/// A wall of separate stones laid in courses, from x = -length/2 to
/// length/2, standing on y = 0.
pub fn masonry(mesh: &mut Mesh, spec: &MasonrySpec) {
    let mut rng = Rng::new(spec.seed as u64 ^ 0x570e);
    mesh.define(&spec.prefix, "stone", stone_material(spec.color));
    mesh.group("stone");
    let courses = ((spec.height / spec.course.max(0.03)).round() as usize).max(1);
    let course = spec.height / courses as f32;
    let (x0, x1, half) = (-spec.length * 0.5, spec.length * 0.5, spec.thickness * 0.5);
    let gap = 0.006 + 0.012 * spec.roughness;
    for j in 0..courses {
        let y = j as f32 * course;
        // Break the joints from course to course.
        let mut x = x0
            - if j % 2 == 1 {
                spec.stone_length * rng.range(0.35, 0.65)
            } else {
                0.0
            };
        while x < x1 - 1e-3 {
            let length = spec.stone_length * rng.range(1.0 - 0.45 * spec.roughness, 1.0 + 0.45 * spec.roughness);
            let (a, mut b) = (x.max(x0), (x + length).min(x1));
            // Do not leave a sliver at the end.
            if x1 - b < spec.stone_length * 0.3 {
                b = x1;
            }
            x = b;
            if b - a < 0.02 {
                continue;
            }
            let bulge = spec.roughness * 0.03;
            let (front, back) = (half + rng.range(-bulge, bulge), half + rng.range(-bulge, bulge));
            let top = y + course - gap + rng.range(-1.0, 1.0) * spec.roughness * 0.012;
            mesh.tint(Vec3::splat(rng.range(0.72, 1.12)) * Vec3::new(1.0, rng.range(0.96, 1.02), rng.range(0.9, 1.0)));
            mesh.cuboid(Vec3::new(a + gap * 0.5, y, -back), Vec3::new(b - gap * 0.5, top, front));
        }
    }
    if spec.coping {
        mesh.group("coping");
        let mut x = x0;
        while x < x1 - 1e-3 {
            let mut b = (x + spec.stone_length * rng.range(1.2, 1.8)).min(x1);
            if x1 - b < spec.stone_length * 0.4 {
                b = x1;
            }
            mesh.tint(Vec3::splat(rng.range(0.8, 1.1)));
            mesh.cuboid(
                Vec3::new(x + gap * 0.5, spec.height, -half - 0.04),
                Vec3::new(b - gap * 0.5, spec.height + course * 0.45, half + 0.04),
            );
            x = b;
        }
    }
    mesh.tint(Vec3::ONE);
}

#[derive(Clone, Debug)]
pub struct BridgeSpec {
    pub span: f32,
    pub rise: f32,
    pub width: f32,
    pub arches: usize,
    pub pier: f32,
    pub abutment: f32,
    /// Height of the arch's springing above the ground or water.
    pub springing: f32,
    /// Thickness of fill and road over the crown of the arch.
    pub deck: f32,
    pub parapet: f32,
    pub color: Vec3,
    pub road_color: Vec3,
    pub seed: u32,
    pub prefix: String,
}

/// Trim a stone to a joint or the edge of an opening. Adjacent stones
/// share the cut before their edges are chipped back.
fn trim_stone(polygon: &[Vec2], distance: impl Fn(Vec2) -> f32) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(polygon.len() + 1);
    let Some(mut a) = polygon.last().copied() else {
        return out;
    };
    let mut da = distance(a);
    for &b in polygon {
        let db = distance(b);
        if da * db < 0.0 {
            out.push(a.lerp(b, da / (da - db)));
        }
        if db >= 0.0 {
            out.push(b);
        }
        (a, da) = (b, db);
    }
    out
}

/// Position and outward direction of a vertical bed of mortar. The inside
/// of a parapet points towards the road, the outside towards the water.
#[derive(Clone, Copy)]
struct Facing {
    z: f32,
    side: f32,
    base: f32,
}

/// Split face, chipped bevel and a short return into the mortar bed.
/// The same winding in XY is used on both sides of the bridge.
fn bridge_stone(mesh: &mut Mesh, rng: &mut Rng, face: &[Vec2], plane: Facing, proud: f32) {
    if face.len() < 3 {
        return;
    }
    let centre = face.iter().copied().sum::<Vec2>() / face.len() as f32;
    // Pale grey granite with occasional iron-stained pieces, and a darker
    // green cast on stones in the splash zone.
    let warmth = if rng.f32() < 0.14 {
        rng.range(0.12, 0.29)
    } else {
        rng.range(-0.13, 0.07)
    };
    let damp = (1.0 - (centre.y + plane.base) / 0.65).clamp(0.0, 1.0);
    let tint = Vec3::new(1.0 + warmth, 1.0, 1.0 - warmth * 1.4)
        * rng.range(0.62, 1.32)
        * Vec3::ONE.lerp(Vec3::new(0.38, 0.48, 0.36), damp);
    let point = |p: Vec2, depth: f32| Vec3::new(p.x, p.y + plane.base, plane.z + plane.side * depth);
    let crown = point(centre, proud + rng.range(0.001, 0.006));
    let tilt = Vec2::new(rng.range(-0.056, 0.056), rng.range(-0.056, 0.056));
    let mut rim = Vec::with_capacity(2 * face.len());
    let mut bevel = |edge: Vec2, rng: &mut Rng| {
        let scale = edge.distance(centre).max(0.075);
        let lip = edge.lerp(centre, rng.range(0.002, 0.005) / scale);
        let front = edge.lerp(centre, rng.range(0.008, 0.019) / scale);
        let height = proud + (edge - centre).dot(tilt).clamp(-0.005, 0.005) + rng.range(-0.002, 0.002);
        rim.push([point(lip, -0.003), point(lip, height - 0.006), point(front, height)]);
    };
    for (i, &p) in face.iter().enumerate() {
        let prev = face[(i + face.len() - 1) % face.len()];
        let next = face[(i + 1) % face.len()];
        for q in [prev, next] {
            bevel(p.lerp(q, rng.range(0.012, 0.235)), rng);
        }
        // Some longer edges break inward where a flake split off.
        if p.distance_squared(next) > 0.14 * 0.14 && rng.f32() < 0.4 {
            let chip = p.lerp(next, rng.range(0.34, 0.66));
            bevel(chip.lerp(centre, rng.range(0.03, 0.16)), rng);
        }
    }
    if plane.side < 0.0 {
        rim.reverse();
    }
    for (i, a) in rim.iter().enumerate() {
        let b = rim[(i + 1) % rim.len()];
        mesh.tint(tint * 0.65).quad_p(a[0], b[0], b[1], a[1]);
        mesh.tint(tint * 0.85).quad_p(a[1], b[1], b[2], a[2]);
        mesh.tint(tint * rng.range(0.95, 1.04)).tri_p(crown, a[2], b[2]);
    }
}

/// Jitter one seed per cell, then bisect neighbouring pairs to fit polygonal
/// rubble. Only the two nearest rows and columns can meet a cell. Limit the
/// grid as a whole so a long viaduct does not grow millions of small stones.
fn rubble(mesh: &mut Mesh, rng: &mut Rng, size: Vec2, pitch: f32, plane: Facing, opening: impl Fn(Vec2) -> f32) {
    let cols = ((size.x / (1.4 * pitch)).round() as usize).clamp(1, 88);
    let rows = ((size.y / pitch).round() as usize).clamp(1, 16);
    let spacing = size / Vec2::new(cols as f32, rows as f32);
    let seeds: Vec<_> = (0..rows * cols)
        .map(|i| {
            Vec2::new(
                (i % cols) as f32 + rng.range(0.18, 0.82),
                (i / cols) as f32 + rng.range(0.18, 0.82),
            )
        })
        .collect();
    for (i, &p) in seeds.iter().enumerate() {
        let (x, y) = (i % cols, i / cols);
        let mut cell = vec![
            Vec2::ZERO,
            Vec2::X * cols as f32,
            Vec2::new(cols as f32, rows as f32),
            Vec2::Y * rows as f32,
        ];
        for row in y.saturating_sub(2)..=(y + 2).min(rows - 1) {
            for col in x.saturating_sub(2)..=(x + 2).min(cols - 1) {
                let other = seeds[row * cols + col];
                if other != p {
                    let mid = (p + other) * 0.5;
                    let towards = p - other;
                    if cell.iter().any(|&v| (v - mid).dot(towards) < 0.0) {
                        cell = trim_stone(&cell, |v| (v - mid).dot(towards));
                    }
                }
            }
        }
        for pt in &mut cell {
            *pt = *pt * spacing - Vec2::X * (size.x * 0.5);
        }
        let stone = trim_stone(&cell, &opening);
        let proud = rng.range(0.014, 0.025);
        bridge_stone(mesh, rng, &stone, plane, proud);
    }
}

/// A stone arch bridge along X, centred on the origin, standing on y = 0.
/// The road meets `springing + rise + deck` at the crown.
pub fn arch_bridge(mesh: &mut Mesh, spec: &BridgeSpec) {
    let first = mesh.p.len();
    let mut rng = Rng::new(spec.seed as u64 ^ 0xb21d);
    let arches = spec.arches.max(1);
    let (span, rise) = (spec.span.max(0.5), spec.rise.clamp(0.05, spec.span * 0.5));
    let total = arches as f32 * span + (arches - 1) as f32 * spec.pier + 2.0 * spec.abutment;
    let (x0, hz) = (-total * 0.5, spec.width * 0.5);
    let top = spec.springing + rise + spec.deck;
    let radius = (span * span * 0.25 + rise * rise) / (2.0 * rise);
    let half_angle = atan2(span * 0.5, radius - rise);
    let segments = 16;
    let footbridge = arches == 1 && spec.width <= 3.5 && spec.parapet > 0.0 && spec.parapet <= 0.4;
    let depth = (span * 0.07).clamp(0.22, 0.6).min(spec.deck * 0.78);
    let fieldstone = |color: Vec3| {
        let mut mat = stone_material(color * 1.22);
        if let Some(layer) = &mut mat.pattern {
            layer.color = color * Vec3::new(0.42, 0.38, 0.34);
            layer.bump = 0.008;
        }
        mat
    };
    let ring = mesh.define(&spec.prefix, "voussoir", fieldstone(spec.color * 1.04));
    let stone = mesh.define(&spec.prefix, "masonry", fieldstone(spec.color));
    let wall = mesh.define(&spec.prefix, "mortar", stone_material(spec.color * 0.68));
    let face = |mesh: &mut Mesh, a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
        // The same quad on the front (+Z) and, mirrored, on the back.
        let z = Vec3::Z * hz;
        mesh.quad_p(a + z, b + z, c + z, d + z);
        mesh.quad_p(b - z, a - z, d - z, c - z);
    };
    mesh.group("spandrel");
    // Abutments and piers: solid from the ground to the road.
    let solid = |mesh: &mut Mesh, from: f32, to: f32| {
        face(
            mesh,
            Vec3::new(from, 0.0, 0.0),
            Vec3::new(to, 0.0, 0.0),
            Vec3::new(to, top, 0.0),
            Vec3::new(from, top, 0.0),
        );
    };
    solid(mesh, x0, x0 + spec.abutment);
    solid(mesh, -x0 - spec.abutment, -x0);
    mesh.quad_p(
        Vec3::new(x0, 0.0, -hz),
        Vec3::new(x0, 0.0, hz),
        Vec3::new(x0, top, hz),
        Vec3::new(x0, top, -hz),
    );
    mesh.quad_p(
        Vec3::new(-x0, 0.0, hz),
        Vec3::new(-x0, 0.0, -hz),
        Vec3::new(-x0, top, -hz),
        Vec3::new(-x0, top, hz),
    );
    for arch in 0..arches {
        mesh.material(&wall).group("spandrel").tint(Vec3::ONE);
        let left = x0 + spec.abutment + arch as f32 * (span + spec.pier);
        let centre = Vec3::new(left + span * 0.5, spec.springing + rise - radius, 0.0);
        if arch + 1 < arches {
            solid(mesh, left + span, left + span + spec.pier);
        }
        let on_arc = |t: f32, r: f32| {
            let angle = -half_angle + 2.0 * half_angle * t;
            centre + Vec3::new(sin(angle), cos(angle), 0.0) * r
        };
        for i in 0..segments {
            let (a, b) = (
                on_arc(i as f32 / segments as f32, radius),
                on_arc((i + 1) as f32 / segments as f32, radius),
            );
            face(mesh, a, b, Vec3::new(b.x, top, 0.0), Vec3::new(a.x, top, 0.0));
            // The barrel of the arch, seen from below.
            mesh.quad_p(a + Vec3::Z * hz, a - Vec3::Z * hz, b - Vec3::Z * hz, b + Vec3::Z * hz);
        }
        // The sides of the opening below the springing.
        if spec.springing > 0.0 {
            let s = spec.springing;
            mesh.quad_p(
                Vec3::new(left, 0.0, hz),
                Vec3::new(left, 0.0, -hz),
                Vec3::new(left, s, -hz),
                Vec3::new(left, s, hz),
            );
            let right = left + span;
            mesh.quad_p(
                Vec3::new(right, 0.0, -hz),
                Vec3::new(right, 0.0, hz),
                Vec3::new(right, s, hz),
                Vec3::new(right, s, -hz),
            );
        }
        // The ring of wedge stones round the arch, proud of the wall, with a keystone.
        mesh.material(&ring).group("voussoir");
        let target = if footbridge { 0.26 } else { (depth * 0.8).max(0.25) };
        let count = (((2.0 * half_angle * radius) / target).round() as usize).clamp(5, 65) | 1;
        let mut t0 = 0.0;
        for i in 0..count {
            let key = i == count / 2;
            let t1 = if i + 1 == count {
                1.0
            } else {
                (i as f32 + 1.0 + rng.range(-0.20, 0.20)) / count as f32
            };
            // The key is slightly taller and further forward than its neighbours.
            let outer = radius + depth * if key { 1.16 } else { rng.range(0.86, 1.11) };
            let face = [
                on_arc(t0, radius - 0.012).truncate(),
                on_arc(t1, radius - 0.012).truncate(),
                on_arc(t1, outer).truncate(),
                on_arc(t0, outer).truncate(),
            ];
            for side in [1.0, -1.0] {
                let proud = if key { 0.057 } else { rng.range(0.037, 0.048) };
                let plane = Facing {
                    z: side * hz,
                    side,
                    base: 0.0,
                };
                bridge_stone(mesh, &mut rng, &face, plane, proud);
            }
            t0 = t1;
        }
    }
    // Dress both faces down to the water. Clip the stonework just behind
    // the raised ring so no stones hang in the opening between the piers.
    let pitch = if footbridge {
        0.21
    } else {
        (span * 0.047).clamp(0.32, 0.8)
    };
    let opening = |p: Vec2| {
        let stride = span + spec.pier;
        let first = x0 + spec.abutment + span * 0.5;
        let arch = ((p.x - first) / stride).round().clamp(0.0, (arches - 1) as f32);
        let dx = (p.x - first - arch * stride).abs();
        let dy = (p.y - (spec.springing + rise - radius)).max(0.0);
        let arch = (dx * dx + dy * dy).sqrt() - radius - depth * 0.84;
        arch.max(dx - span * 0.5)
    };
    let pt = if footbridge { 0.21f32 } else { 0.32 }.min(hz * 0.4);
    let sections = if footbridge { 32 } else { 1 };
    let position = |i: usize| x0 + total * (i as f32 / sections as f32);
    for side in [1.0f32, -1.0] {
        let (zi, zo) = (side * (hz - pt), side * hz);
        mesh.material(&stone).group("spandrel");
        let outer = Facing { z: zo, side, base: 0.0 };
        rubble(
            mesh,
            &mut rng,
            Vec2::new(total, top + spec.parapet),
            pitch,
            outer,
            opening,
        );
        mesh.tint(Vec3::ONE);
        if !footbridge {
            mesh.material(&ring).group("string_course");
            mesh.cuboid(
                Vec3::new(x0, top - 0.12, zo.min(zo + side * 0.045)),
                Vec3::new(-x0, top, zo.max(zo + side * 0.045)),
            );
        }
        if spec.parapet <= 0.0 {
            continue;
        }
        mesh.material(&wall).group("parapet");
        let cap = top + spec.parapet;
        for i in 0..sections {
            mesh.cuboid(
                Vec3::new(position(i), top, zi.min(zo)),
                Vec3::new(position(i + 1), cap, zi.max(zo)),
            );
        }
        // The inside of each kerb is faced too, visible from the deck.
        mesh.material(&stone);
        let inside = Facing {
            z: zi,
            side: -side,
            base: top,
        };
        rubble(mesh, &mut rng, Vec2::new(total, spec.parapet), pitch, inside, |_| 1.0);
        mesh.material(&ring).group("coping");
        let mut x = x0;
        while x < -x0 - 1e-3 {
            let length = if footbridge {
                rng.range(0.22, 0.43)
            } else {
                rng.range(0.55, 0.95)
            };
            let mut b = (x + length).min(-x0);
            if -x0 - b < length * 0.4 {
                b = -x0;
            }
            let overhang = rng.range(0.043, 0.058);
            let thick = if footbridge { 0.065 } else { 0.12 };
            mesh.tint(Vec3::splat(rng.range(0.74, 1.16)));
            mesh.cuboid(
                Vec3::new(x + 0.004, cap - 0.004, zi.min(zo) - overhang),
                Vec3::new(b - 0.004, cap + thick + rng.range(-0.009, 0.009), zi.max(zo) + overhang),
            );
            x = b;
        }
        if !footbridge {
            mesh.tint(Vec3::ONE);
            for end in [x0, -x0 - pt - 0.12] {
                mesh.cuboid(
                    Vec3::new(end, top, zi.min(zo) - 0.065),
                    Vec3::new(end + pt + 0.12, cap + 0.3, zi.max(zo) + 0.065),
                );
            }
        }
    }
    mesh.tint(Vec3::ONE);
    mesh.define(
        &spec.prefix,
        "road",
        Material {
            roughness: 0.95,
            ..wall_material("concrete", spec.road_color)
        },
    );
    mesh.group("road");
    let inner = if spec.parapet > 0.0 { hz - pt } else { hz };
    for i in 0..sections {
        mesh.quad_p(
            Vec3::new(position(i), top, inner),
            Vec3::new(position(i + 1), top, inner),
            Vec3::new(position(i + 1), top, -inner),
            Vec3::new(position(i), top, -inner),
        );
    }
    // Narrow single spans with low kerbs are footbridges. The deck
    // descends to the banks while the crown and footings stay in place.
    if footbridge {
        let drop = (rise * 0.62).min(total * 0.065);
        for p in &mut mesh.p[first..] {
            let u = p.x / x0;
            p.y -= drop * u * u * (p.y / top).min(1.0);
        }
    }
}
