//! Palms and ground plants: rosettes of fronds, grass tufts, reeds, flowers.

use super::foliage::{FrondParams, LeafShape, blade, frond, leaf_material};
use super::tree::mottled;
use crate::util::kit::{Mesh, named_by_content};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use wurld_core::material::PatternLayer;
use wurld_core::math::{cos, exp, pow, sin};
use wurld_core::{Geometry, Mat4, Material, Pattern, PatternSpace, Quat, Rng, Vec3, names};

const GOLDEN: f32 = 2.399_963;

#[derive(Clone, Debug)]
pub struct PalmParams {
    pub height: f32,
    pub trunk_radius: f32,
    pub lean: f32,
    /// Length of the smooth green sheath below the fronds, in metres. 0 for none.
    pub crownshaft: f32,
    pub fronds: usize,
    pub frond_length: f32,
    pub fan: bool,
    pub leaflets: usize,
    pub leaflet_length: f32,
    pub leaflet_width: f32,
    /// 0 is a stiff shuttlecock, 1 a weeping crown.
    pub droop: f32,
    /// 0 for palm fronds, 1 for fern fronds that taper from the base.
    pub taper: f32,
    pub trunk_color: Vec3,
    pub leaf_color: Vec3,
    pub leaf_color2: Vec3,
    pub lod: usize,
    pub seed: u32,
    pub prefix: String,
}

/// A palm, or with no height a rosette: a fern, a cycad, a grass tree's skirt.
pub fn palm(p: &PalmParams) -> Geometry {
    let mut rng = Rng::new(p.seed as u64 ^ 0x9a1f);
    let mut mesh = Mesh::new();
    let has_trunk = p.height > 0.05;
    let mut top = Vec3::ZERO;
    let mut top_direction = Vec3::Y;
    let trunk_material = Material {
        base_color: p.trunk_color,
        roughness: 0.85,
        pattern: Some(PatternLayer {
            // Leaf scars ring the trunk.
            pattern: Pattern::Bricks {
                size: Vec3::new(10.0, (p.trunk_radius * 0.9).max(0.03), 10.0),
                mortar: (p.trunk_radius * 0.14).max(0.006),
            },
            space: PatternSpace::Object,
            color: p.trunk_color * 0.55,
            roughness: 0.95,
            bump: -0.004,
        }),
        ..Default::default()
    };
    if has_trunk {
        mesh.define(&p.prefix, "trunk", trunk_material);
        mesh.group("trunk");
        let steps = if p.lod == 0 { 12 } else { 6 };
        let bearing = rng.f32() * TAU;
        let sway = Vec3::new(cos(bearing), 0.0, sin(bearing)) * (p.lean * p.height);
        let mut path = Vec::new();
        let mut radii = Vec::new();
        let mut flex = Vec::new();
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            // A lean that straightens towards the top, as palms right themselves.
            let y = -0.2 + (p.height + 0.2) * t;
            path.push(Vec3::new(0.0, y, 0.0) + sway * (t * t * (1.5 - 0.5 * t)));
            radii.push(p.trunk_radius * (0.8 + 0.5 * exp(-y.max(0.0) / (p.trunk_radius * 4.0)) + 0.06 * sin(t * 9.0)));
            flex.push(0.35 * t * t);
        }
        mesh.tube(&path, &radii, if p.lod == 0 { 10 } else { 6 }, true, Some(&flex));
        top = path[steps];
        top_direction = (path[steps] - path[steps - 1]).normalize();
        if p.crownshaft > 0.0 {
            mesh.define(
                &p.prefix,
                "crownshaft",
                mottled(p.leaf_color * Vec3::new(0.9, 1.0, 0.7), p.leaf_color * 0.6, 0.3),
            );
            mesh.group("crownshaft");
            let shaft_top = top + top_direction * p.crownshaft;
            let r = p.trunk_radius;
            let path = [
                top - top_direction * 0.02,
                top + top_direction * (p.crownshaft * 0.15),
                top + top_direction * (p.crownshaft * 0.6),
                shaft_top,
            ];
            mesh.tube(
                &path,
                &[r * 0.85, r * 1.15, r * 0.95, r * 0.5],
                if p.lod == 0 { 10 } else { 6 },
                true,
                Some(&[0.35, 0.36, 0.38, 0.4]),
            );
            top = shaft_top - top_direction * (p.crownshaft * 0.12);
        }
    }
    let mut geo = mesh.into_geometry();

    let leaf = named_by_content(&p.prefix, "leaf", leaf_material(p.leaf_color, 0.6));
    let stalk = named_by_content(
        &p.prefix,
        "stalk",
        mottled(p.leaf_color * Vec3::new(1.0, 0.95, 0.6), p.leaf_color * 0.7, 0.2),
    );
    // Three ages of frond: young and upright, spreading, old and hanging.
    // On the ground nothing can hang below the base, so a rosette stays more upright.
    let ages = if has_trunk {
        [(62.0, 55.0), (30.0, 70.0), (2.0, 60.0)]
    } else {
        [(72.0, 50.0), (52.0, 60.0), (30.0, 62.0)]
    };
    let prototypes: Vec<u32> = ages
        .iter()
        .enumerate()
        .map(|(i, &(rise, arch))| {
            let params = FrondParams {
                fan: p.fan,
                length: p.frond_length,
                rise: rise - 25.0 * p.droop * (i as f32 * 0.5),
                arch: arch + 55.0 * p.droop,
                leaflets: p.leaflets,
                leaflet_length: p.leaflet_length,
                leaflet_width: p.leaflet_width,
                leaflet_droop: (0.2 + 0.8 * p.droop).min(1.0),
                taper: p.taper,
                stalk: if p.fan { 0.5 } else { 0.12 },
                stalk_radius: (p.frond_length * 0.012).max(0.004),
                lod: p.lod,
                leaf_material: leaf.name.clone(),
                stalk_material: stalk.name.clone(),
            };
            let mut proto = frond(&params, p.seed as u64 * 17 + i as u64).into_geometry();
            if !has_trunk {
                // Fronds that reach the ground lie on it.
                proto.positions_mut().iter_mut().for_each(|q| q.y = q.y.max(0.01));
            }
            proto.materials.insert(leaf.name.clone(), Arc::new(leaf.clone()));
            proto.materials.insert(stalk.name.clone(), Arc::new(stalk.clone()));
            geo.instances.add_prototype(Arc::new(proto))
        })
        .collect();
    let count = p.fronds.max(1);
    let ratio = p.leaf_color2 / p.leaf_color.max(Vec3::splat(1e-3));
    let tilt = Quat::from_rotation_arc(Vec3::Y, top_direction);
    let (mut tints, mut ids, mut flexes) = (Vec::new(), Vec::new(), Vec::new());
    let spin = rng.f32() * TAU;
    geo.instances.extend((0..count).map(|i| {
        let age = (i as f32 + 0.5) / count as f32;
        let variant = ((age * 3.0) as usize).min(2);
        let yaw = Quat::from_rotation_y(spin + i as f32 * GOLDEN + rng.range(-0.15, 0.15));
        // Within an age class, older fronds sit a little lower.
        let nod = Quat::from_rotation_z(if has_trunk {
            -(age * 3.0 - variant as f32 - 0.5) * 0.3
        } else {
            0.0
        });
        tints.push(Vec3::ONE.lerp(ratio, rng.f32()));
        ids.push(i as i32);
        flexes.push(1.0f32);
        (
            prototypes[variant],
            Mat4::from_scale_rotation_translation(Vec3::splat(rng.range(0.85, 1.1)), tilt * yaw * nod, top),
        )
    }));
    geo.instances.attribs.set(names::CD, tints).expect("one tint per frond");
    geo.instances.attribs.set(names::ID, ids).expect("one id per frond");
    geo.instances.attribs.set("flex", flexes).expect("one weight per frond");
    geo
}

/// A strap of grass: a tapered strip that leans and arches over.
#[allow(clippy::too_many_arguments)]
fn strap(
    mesh: &mut Mesh,
    base: Vec3,
    out: Vec3,
    length: f32,
    width: f32,
    lean: f32,
    arch: f32,
    steps: usize,
    flex0: f32,
) {
    let out = out.normalize_or(Vec3::X);
    let side = Vec3::Y.cross(out).normalize_or(Vec3::Z);
    let mut previous: Option<(u32, u32)> = None;
    let mut position = base;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        // The pitch falls from upright, more steeply towards the tip.
        let pitch = lean + arch * t * t;
        let heading = Vec3::Y * cos(pitch) + out * sin(pitch);
        if i > 0 {
            position += heading * (length / steps as f32);
            position.y = position.y.max(base.y.min(0.0));
        }
        let flex = flex0 + (1.0 - flex0) * pow(t, 1.5);
        if i == steps {
            let tip = mesh.point_flex(position, flex);
            let (l, r) = previous.expect("a strap has at least one step");
            mesh.poly(&[l, r, tip]);
            break;
        }
        let half = width * 0.5 * (1.0 - 0.75 * t * t);
        let row = (
            mesh.point_flex(position - side * half, flex),
            mesh.point_flex(position + side * half, flex),
        );
        if let Some((l, r)) = previous {
            mesh.poly(&[l, r, row.1, row.0]);
        }
        previous = Some(row);
    }
}

#[derive(Clone, Debug)]
pub struct GrassParams {
    pub blades: usize,
    pub height: f32,
    pub width: f32,
    pub spread: f32,
    /// 0 stands straight, 1 arches right over.
    pub droop: f32,
    pub seed_heads: usize,
    pub color: Vec3,
    pub color2: Vec3,
    pub lod: usize,
    pub seed: u32,
    pub prefix: String,
}

/// A tuft of grass blades, optionally with seed stalks.
pub fn grass_tuft(p: &GrassParams) -> Geometry {
    let mut rng = Rng::new(p.seed as u64 ^ 0x6a55);
    let mut mesh = Mesh::new();
    mesh.define(&p.prefix, "blade", leaf_material(p.color, 0.2));
    mesh.group("blade");
    let (thin, widen, steps) = match p.lod {
        0 => (1.0, 1.0, 4),
        1 => (0.5, 1.6, 3),
        _ => (0.22, 2.6, 2),
    };
    let blades = ((p.blades as f32 * thin).ceil() as usize).max(3);
    let ratio = p.color2 / p.color.max(Vec3::splat(1e-3));
    for i in 0..blades {
        // Blades fill a disc, leaning outward more towards the rim.
        let r = (i as f32 + 0.5) / blades as f32;
        let turn = i as f32 * GOLDEN + rng.range(-0.4, 0.4);
        let out = Vec3::new(cos(turn), 0.0, sin(turn));
        let base = out * (p.spread * r.sqrt());
        let length = p.height * rng.range(0.55, 1.0) * (1.0 - 0.3 * r);
        let lean = (0.08 + 0.5 * r.sqrt() * (0.4 + p.droop)) * rng.range(0.6, 1.3);
        let arch = p.droop * rng.range(1.2, 2.6);
        mesh.tint(Vec3::ONE.lerp(ratio, rng.f32()));
        strap(
            &mut mesh,
            base,
            out,
            length,
            p.width * widen * rng.range(0.7, 1.2),
            lean,
            arch,
            steps,
            0.0,
        );
    }
    if p.seed_heads > 0 && p.lod < 2 {
        mesh.tint(Vec3::ONE);
        mesh.define(
            &p.prefix,
            "seed",
            mottled(Vec3::new(0.55, 0.45, 0.25), Vec3::new(0.35, 0.27, 0.14), 0.01),
        );
        mesh.group("seed");
        for i in 0..p.seed_heads {
            let turn = i as f32 * GOLDEN * 1.7 + rng.f32();
            let out = Vec3::new(cos(turn), 0.0, sin(turn));
            let length = p.height * rng.range(1.15, 1.5);
            let top = out * (p.spread * 0.3) + (Vec3::Y + out * rng.range(0.05, 0.3)).normalize() * length;
            let base = out * (p.spread * 0.3);
            let w = p.width * 0.35;
            mesh.tube(
                &[base, base.lerp(top, 0.5) + out * 0.02, top],
                &[w, w * 0.8, w * 0.5],
                3,
                false,
                Some(&[0.0, 0.5, 1.0]),
            );
            // A feathery head: short blades close along the top of the stalk.
            let head = (top - base).normalize();
            for k in 0..8 {
                let a = k as f32 * GOLDEN;
                let side = Quat::from_axis_angle(head, a) * head.any_orthonormal_vector();
                blade(
                    &mut mesh,
                    top - head * (length * 0.02 * k as f32),
                    head + side * 0.3,
                    side,
                    length * 0.05,
                    p.width * 0.9,
                    LeafShape::Lance,
                    0.3,
                    0.2,
                    1,
                    (1.0, 1.0),
                );
            }
        }
    }
    mesh.into_geometry()
}

#[derive(Clone, Debug)]
pub struct ReedParams {
    pub stems: usize,
    pub height: f32,
    pub spread: f32,
    /// `cattail`, `plume` or `none`.
    pub head: String,
    pub lean: f32,
    pub color: Vec3,
    pub color2: Vec3,
    pub head_color: Vec3,
    pub lod: usize,
    pub seed: u32,
    pub prefix: String,
}

/// A stand of reeds: round stems with long strap leaves and seed heads.
pub fn reed(p: &ReedParams) -> Geometry {
    let mut rng = Rng::new(p.seed as u64 ^ 0x4eed);
    let mut mesh = Mesh::new();
    let stem = mesh.define(&p.prefix, "stem", leaf_material(p.color, 0.3));
    let head = named_by_content(&p.prefix, "head", mottled(p.head_color, p.head_color * 0.6, 0.01));
    let ratio = p.color2 / p.color.max(Vec3::splat(1e-3));
    let stems = match p.lod {
        0 => p.stems,
        1 => (p.stems * 2).div_ceil(3),
        _ => p.stems.div_ceil(3),
    }
    .max(1);
    let sides = if p.lod == 0 { 5 } else { 3 };
    for i in 0..stems {
        let r = ((i as f32 + 0.5) / stems as f32).sqrt();
        let turn = i as f32 * GOLDEN + rng.range(-0.5, 0.5);
        let out = Vec3::new(cos(turn), 0.0, sin(turn));
        let base = out * (p.spread * r);
        let height = p.height * rng.range(0.7, 1.0);
        let lean = out * (p.lean * r * rng.range(0.4, 1.2))
            + Vec3::new(rng.range(-1.0, 1.0), 0.0, rng.range(-1.0, 1.0)) * (0.05 * p.lean);
        let radius = (height * 0.0045).max(0.003);
        let at = |t: f32| base + Vec3::Y * (height * t) + lean * (height * t * t);
        let path: Vec<Vec3> = (0..=4).map(|k| at(k as f32 / 4.0)).collect();
        mesh.material(&stem)
            .group("stem")
            .tint(Vec3::ONE.lerp(ratio, rng.f32()));
        mesh.tube(
            &path,
            &[radius, radius * 0.95, radius * 0.85, radius * 0.7, radius * 0.4],
            sides,
            false,
            Some(&[0.0, 0.1, 0.3, 0.6, 1.0]),
        );
        // Strap leaves sheath the lower stem and arch away.
        let leaves = if p.lod == 0 { 4 } else { 2 };
        for k in 0..leaves {
            let t = 0.08 + 0.5 * (k as f32 + rng.f32() * 0.5) / leaves as f32;
            let a = turn + k as f32 * PI * 0.9 + rng.range(-0.4, 0.4);
            let leaf_out = Vec3::new(cos(a), 0.0, sin(a));
            strap(
                &mut mesh,
                at(t),
                leaf_out,
                height * rng.range(0.45, 0.7),
                radius * 5.0 * if p.lod == 0 { 1.0 } else { 1.6 },
                0.25,
                rng.range(0.6, 1.5),
                if p.lod == 0 { 4 } else { 2 },
                0.1 + 0.3 * t,
            );
        }
        if p.head != "none" && (i % 3 != 2 || stems < 4) {
            mesh.material(&head.name).group("head").tint(Vec3::ONE);
            let (tip, below) = (at(1.0), at(0.82));
            let axis = (tip - below).normalize();
            if p.head == "cattail" {
                let from = at(0.8);
                let to = from + axis * (height * 0.11);
                mesh.current_flex = 0.7;
                mesh.cylinder(from, to, radius * 3.2, radius * 3.2, sides + 1, true);
                mesh.current_flex = 0.0;
            } else {
                // A drooping plume of fine sprays.
                for k in 0..7 {
                    let a = k as f32 * GOLDEN;
                    let side = Quat::from_axis_angle(axis, a) * axis.any_orthonormal_vector();
                    blade(
                        &mut mesh,
                        tip - axis * (height * 0.02 * k as f32),
                        axis * 0.8 + side * 0.5 - Vec3::Y * 0.25,
                        side,
                        height * 0.12,
                        radius * 9.0,
                        LeafShape::Lance,
                        0.2,
                        0.6,
                        1,
                        (0.9, 1.0),
                    );
                }
            }
        }
    }
    let mut geo = mesh.into_geometry();
    geo.materials.insert(head.name.clone(), Arc::new(head));
    geo
}

#[derive(Clone, Debug)]
pub struct FlowerParams {
    pub stems: usize,
    pub height: f32,
    pub spread: f32,
    /// `daisy`, `cup` or `spike`.
    pub kind: String,
    pub petals: usize,
    pub flower_size: f32,
    pub petal_color: Vec3,
    pub centre_color: Vec3,
    pub leaf_color: Vec3,
    pub lod: usize,
    pub seed: u32,
    pub prefix: String,
}

/// A clump of flowers on leafy stems.
pub fn flower(p: &FlowerParams) -> Geometry {
    let mut rng = Rng::new(p.seed as u64 ^ 0xf10e);
    let mut mesh = Mesh::new();
    let green = mesh.define(&p.prefix, "leaf", leaf_material(p.leaf_color, 0.3));
    let petal = mesh.define(
        &p.prefix,
        "petal",
        Material {
            base_color: p.petal_color,
            roughness: 0.55,
            subsurface: 0.5,
            subsurface_color: Vec3::ONE,
            double_sided: true,
            ..Default::default()
        },
    );
    let centre = mesh.define(
        &p.prefix,
        "centre",
        mottled(p.centre_color, p.centre_color * 0.5, 0.004),
    );
    let rows = if p.lod == 0 { 2 } else { 1 };
    for i in 0..p.stems.max(1) {
        let r = if p.stems > 1 {
            ((i as f32 + 0.5) / p.stems as f32).sqrt()
        } else {
            0.0
        };
        let turn = i as f32 * GOLDEN + rng.range(-0.5, 0.5);
        let out = Vec3::new(cos(turn), 0.0, sin(turn));
        let base = out * (p.spread * r);
        let height = p.height * rng.range(0.7, 1.0);
        let lean = out * (0.25 * r + 0.05) * height;
        let at = |t: f32| base + Vec3::Y * (height * t) + lean * (t * t);
        let radius = (height * 0.008).max(0.0015);
        mesh.material(&green).group("stem");
        mesh.tube(
            &[at(0.0), at(0.35), at(0.7), at(1.0)],
            &[radius, radius * 0.9, radius * 0.8, radius * 0.7],
            if p.lod == 0 { 4 } else { 3 },
            false,
            Some(&[0.0, 0.2, 0.55, 1.0]),
        );
        // Leaves low on the stem.
        for k in 0..if p.lod < 2 { 3 } else { 1 } {
            let a = turn + k as f32 * GOLDEN + rng.f32();
            let side = Vec3::new(cos(a), 0.0, sin(a));
            let t = 0.05 + 0.25 * k as f32 / 3.0;
            blade(
                &mut mesh,
                at(t),
                side + Vec3::Y * 0.7,
                Vec3::Y,
                height * 0.38,
                height * 0.09,
                LeafShape::Lance,
                0.3,
                0.9,
                rows,
                (0.2, 0.7),
            );
        }
        let top = at(1.0);
        let up = (at(1.0) - at(0.9)).normalize();
        let size = p.flower_size * rng.range(0.8, 1.1);
        mesh.current_flex = 1.0;
        match p.kind.as_str() {
            "spike" => {
                // Small florets up the top third of the stem.
                mesh.material(&petal).group("petal");
                let florets = if p.lod == 0 { 14 } else { 6 };
                for k in 0..florets {
                    let t = 0.62 + 0.38 * k as f32 / florets as f32;
                    let a = k as f32 * GOLDEN;
                    let side = Vec3::new(cos(a), 0.0, sin(a));
                    let s = size * (1.0 - 0.6 * (k as f32 / florets as f32));
                    blade(
                        &mut mesh,
                        at(t),
                        side + Vec3::Y * 0.5,
                        Vec3::Y,
                        s * 0.5,
                        s * 0.4,
                        LeafShape::Round,
                        0.5,
                        0.3,
                        1,
                        (1.0, 1.0),
                    );
                }
            }
            kind => {
                let cup = kind == "cup";
                mesh.material(&petal).group("petal");
                let x = up.any_orthonormal_vector();
                let face_tilt = if cup { Vec3::ZERO } else { out * 0.35 };
                let axis = (up + face_tilt).normalize();
                let x = (x - axis * x.dot(axis)).normalize();
                let y = axis.cross(x);
                for k in 0..p.petals.max(3) {
                    let a = k as f32 / p.petals.max(3) as f32 * TAU;
                    let side = x * cos(a) + y * sin(a);
                    let (along, curl, width) = if cup {
                        (side * 0.45 + axis, -0.9, size * 0.5)
                    } else {
                        (side + axis * 0.12, 0.35, size * PI / p.petals.max(3) as f32 * 0.9)
                    };
                    blade(
                        &mut mesh,
                        top + side * (size * 0.08),
                        along,
                        axis,
                        size * if cup { 0.6 } else { 0.5 },
                        width,
                        if cup { LeafShape::Ovate } else { LeafShape::Round },
                        0.2,
                        curl,
                        rows,
                        (1.0, 1.0),
                    );
                }
                mesh.material(&centre).group("centre");
                let r = size * if cup { 0.07 } else { 0.14 };
                mesh.ellipsoid(
                    top + axis * (r * 0.3),
                    Vec3::new(r, r * 0.6, r),
                    if p.lod == 0 { 8 } else { 5 },
                    if p.lod == 0 { 4 } else { 2 },
                );
            }
        }
        mesh.current_flex = 0.0;
    }
    mesh.into_geometry()
}
