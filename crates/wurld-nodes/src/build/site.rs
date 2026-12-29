//! Things that run along a line or climb: fences, railings, stairs, stone
//! walls and arched bridges.

use super::parts::{glass_material, metal, wall_material};
use crate::util::kit::Mesh;
use wurld_core::material::PatternLayer;
use wurld_core::math::{atan2, cos, sin};
use wurld_core::{Geometry, Material, NoiseSpec, Pattern, PatternSpace, PrimKind, Rng, Vec3};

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

/// A stone arch bridge along X, centred on the origin, standing on y = 0.
/// The road is at `springing + rise + deck`.
pub fn arch_bridge(mesh: &mut Mesh, spec: &BridgeSpec) {
    let mut rng = Rng::new(spec.seed as u64 ^ 0xb21d);
    let arches = spec.arches.max(1);
    let (span, rise) = (spec.span.max(0.5), spec.rise.clamp(0.05, spec.span * 0.5));
    let total = arches as f32 * span + (arches - 1) as f32 * spec.pier + 2.0 * spec.abutment;
    let (x0, hz) = (-total * 0.5, spec.width * 0.5);
    let top = spec.springing + rise + spec.deck;
    let radius = (span * span * 0.25 + rise * rise) / (2.0 * rise);
    let half_angle = atan2(span * 0.5, radius - rise);
    let segments = 16;
    let wall = mesh.define(
        &spec.prefix,
        "masonry",
        Material {
            roughness: 0.93,
            ..wall_material("stone", spec.color)
        },
    );
    let ring = crate::util::kit::named_by_content(&spec.prefix, "voussoir", stone_material(spec.color * 1.12));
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
        let left = x0 + spec.abutment + arch as f32 * (span + spec.pier);
        let centre = Vec3::new(left + span * 0.5, spec.springing + rise - radius, 0.0);
        if arch + 1 < arches {
            solid(mesh, left + span, left + span + spec.pier);
        }
        let on_arc = |t: f32, r: f32| {
            let angle = -half_angle + 2.0 * half_angle * t;
            centre + Vec3::new(sin(angle), cos(angle), 0.0) * r
        };
        mesh.material(&wall).group("spandrel").tint(Vec3::ONE);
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
        mesh.material(&ring.name).group("voussoir");
        let depth = (span * 0.07).clamp(0.22, 0.6);
        let count = (((2.0 * half_angle * radius) / (depth * 0.75)).round() as usize).max(5) | 1;
        for i in 0..count {
            let key = i == count / 2;
            let (t0, t1) = (i as f32 / count as f32, (i + 1) as f32 / count as f32);
            let (inner, outer) = (
                radius - 0.01,
                radius + depth * if key { 1.35 } else { rng.range(0.92, 1.05) },
            );
            let proud = if key { 0.07 } else { 0.035 };
            mesh.tint(Vec3::splat(rng.range(0.8, 1.1)));
            for side in [1.0f32, -1.0] {
                let (z0, z1) = (Vec3::Z * (side * (hz - 0.1)), Vec3::Z * (side * (hz + proud)));
                let (a, b, c, d) = (
                    on_arc(t0, inner),
                    on_arc(t1, inner),
                    on_arc(t1, outer),
                    on_arc(t0, outer),
                );
                let mut quad = |p: [Vec3; 4]| {
                    if side > 0.0 {
                        mesh.quad_p(p[0], p[1], p[2], p[3]);
                    } else {
                        mesh.quad_p(p[3], p[2], p[1], p[0]);
                    }
                };
                quad([a + z1, b + z1, c + z1, d + z1]);
                quad([d + z1, c + z1, c + z0, d + z0]);
                quad([a + z0, a + z1, d + z1, d + z0]);
                quad([b + z1, b + z0, c + z0, c + z1]);
                quad([a + z0, b + z0, b + z1, a + z1]);
            }
        }
    }
    mesh.tint(Vec3::ONE);
    // A string course at road level, then the parapets with their coping.
    mesh.material(&ring.name).group("string_course");
    for side in [1.0f32, -1.0] {
        let z = side * hz;
        mesh.cuboid(
            Vec3::new(x0, top - 0.14, z.min(z + side * 0.06)),
            Vec3::new(-x0, top, z.max(z + side * 0.06)),
        );
    }
    let pt = 0.32f32.min(hz * 0.4);
    if spec.parapet > 0.0 {
        for side in [1.0f32, -1.0] {
            mesh.material(&wall).group("parapet");
            let (zi, zo) = (side * (hz - pt), side * hz);
            mesh.cuboid(
                Vec3::new(x0, top, zi.min(zo)),
                Vec3::new(-x0, top + spec.parapet, zi.max(zo)),
            );
            mesh.material(&ring.name).group("coping");
            let mut x = x0;
            while x < -x0 - 1e-3 {
                let mut b = (x + rng.range(0.7, 1.1)).min(-x0);
                if -x0 - b < 0.35 {
                    b = -x0;
                }
                mesh.tint(Vec3::splat(rng.range(0.82, 1.08)));
                mesh.cuboid(
                    Vec3::new(x + 0.005, top + spec.parapet, zi.min(zo) - 0.04),
                    Vec3::new(b - 0.005, top + spec.parapet + 0.12, zi.max(zo) + 0.04),
                );
                x = b;
            }
            // End pillars.
            mesh.tint(Vec3::ONE);
            for end in [x0, -x0 - pt - 0.12] {
                mesh.cuboid(
                    Vec3::new(end, top, zi.min(zo) - 0.06),
                    Vec3::new(end + pt + 0.12, top + spec.parapet + 0.3, zi.max(zo) + 0.06),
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
    mesh.quad_p(
        Vec3::new(x0, top, inner),
        Vec3::new(-x0, top, inner),
        Vec3::new(-x0, top, -inner),
        Vec3::new(x0, top, -inner),
    );
}
