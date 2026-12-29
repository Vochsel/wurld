//! Leaves as real geometry: single blades, sprays of leaves on a twig, and
//! fronds. Trees and palms instance these, so a crown of fifty thousand
//! leaves stores a few hundred.

use crate::util::kit::Mesh;
use std::f32::consts::{PI, TAU};
use wurld_core::math::{cos, pow, sin};
use wurld_core::{Material, Quat, Rng, Vec3};

/// The outline of a leaf blade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeafShape {
    /// Egg-shaped, widest below the middle: most broadleaf trees.
    Ovate,
    /// Long and narrow, like eucalypts and willows.
    Lance,
    /// Broad with a drawn-out tip, like figs and rainforest trees.
    Glossy,
    /// Nearly round.
    Round,
    /// A thin strip of even width: conifer needles.
    Needle,
}

impl LeafShape {
    pub const NAMES: [&'static str; 5] = ["ovate", "lance", "glossy", "round", "needle"];

    pub fn from_name(name: &str) -> Self {
        match name {
            "lance" => Self::Lance,
            "glossy" => Self::Glossy,
            "round" => Self::Round,
            "needle" => Self::Needle,
            _ => Self::Ovate,
        }
    }

    /// Half-width of the blade at `t` along it, from 0 at the stalk to 1 at
    /// the tip, as a fraction of the full width.
    fn half_width(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        0.5 * match self {
            Self::Ovate => pow(sin(PI * pow(t, 0.65)), 0.9),
            Self::Lance => pow(sin(PI * pow(t, 0.5)), 1.4),
            Self::Glossy => pow(sin(PI * pow(t, 0.75)), 0.7) * (1.0 - 0.35 * t * t),
            Self::Round => pow(sin(PI * t), 0.5),
            Self::Needle => (1.0 - t * t * t).min(t * 12.0).max(0.0),
        }
    }
}

/// Adds one leaf blade. `along` is the direction from stalk to tip and `face`
/// the side its upper surface looks to. `fold` creases it along the midrib
/// and `curl` bends the tip back, both in radians. `rows` is the number of
/// cross sections between stalk and tip: 1 gives a flat diamond.
#[allow(clippy::too_many_arguments)]
pub fn blade(
    mesh: &mut Mesh,
    base: Vec3,
    along: Vec3,
    face: Vec3,
    length: f32,
    width: f32,
    shape: LeafShape,
    fold: f32,
    curl: f32,
    rows: usize,
    flex: (f32, f32),
) {
    let along = along.normalize_or(Vec3::Y);
    let side = along.cross(face).normalize_or(along.any_orthonormal_vector());
    let face = side.cross(along);
    let rows = rows.max(1);
    let stations: Vec<f32> = match rows {
        1 => vec![0.4],
        2 => vec![0.3, 0.7],
        _ => (1..=rows).map(|i| i as f32 / (rows + 1) as f32).collect(),
    };
    // The midrib curls back along its length.
    let spine = |t: f32| base + (along * cos(curl * t) - face * sin(curl * t)) * (length * t);
    let weight = |t: f32| flex.0 + (flex.1 - flex.0) * t;
    let stalk = mesh.point_flex(base, weight(0.0));
    let mut previous: Option<[u32; 3]> = None;
    for &t in &stations {
        let half = shape.half_width(t) * width;
        let centre = spine(t);
        let lift = face * (sin(fold) * half);
        let out = side * (cos(fold) * half);
        let row = [
            mesh.point_flex(centre - out + lift, weight(t)),
            mesh.point_flex(centre, weight(t)),
            mesh.point_flex(centre + out + lift, weight(t)),
        ];
        match previous {
            None => {
                mesh.poly(&[stalk, row[2], row[1]]);
                mesh.poly(&[stalk, row[1], row[0]]);
            }
            Some(p) => {
                mesh.poly(&[p[1], p[2], row[2], row[1]]);
                mesh.poly(&[p[0], p[1], row[1], row[0]]);
            }
        }
        previous = Some(row);
    }
    let tip = mesh.point_flex(spine(1.0), weight(1.0));
    let p = previous.expect("there is at least one row");
    mesh.poly(&[p[1], p[2], tip]);
    mesh.poly(&[p[0], p[1], tip]);
}

/// What a spray of leaves looks like.
#[derive(Clone, Debug)]
pub struct SprayParams {
    pub shape: LeafShape,
    /// Length of the main twig in metres.
    pub length: f32,
    /// Leaves on the main twig and on each side twig.
    pub leaves: usize,
    /// Side twigs off the main one.
    pub side_twigs: usize,
    pub leaf_length: f32,
    pub leaf_width: f32,
    /// Angle between a leaf and its twig, in degrees.
    pub leaf_angle: f32,
    /// 0 holds leaves out, 1 lets them hang straight down.
    pub droop: f32,
    pub twig_radius: f32,
    pub lod: usize,
    pub leaf_material: String,
    pub twig_material: String,
}

/// A twig along +Y carrying leaves, with side twigs. Points carry `flex`
/// rising from 0.6 at the base to 1 at the leaf tips.
pub fn spray(params: &SprayParams, seed: u64) -> Mesh {
    let mut mesh = Mesh::new();
    let mut rng = Rng::new(seed);
    let rows = match params.lod {
        0 => 2,
        _ => 1,
    };
    // Fewer, larger leaves at lower detail keep the same cover.
    let (thin, grow) = match params.lod {
        0 => (1.0, 1.0),
        1 => (0.55, 1.35),
        _ => (0.3, 1.9),
    };
    let leaves = ((params.leaves as f32 * thin).ceil() as usize).max(2);
    let side_twigs = (params.side_twigs as f32 * if params.lod == 0 { 1.0 } else { 0.6 }).round() as usize;
    let needle = params.shape == LeafShape::Needle;
    let twig = |mesh: &mut Mesh, rng: &mut Rng, start: Vec3, direction: Vec3, length: f32, leaves: usize| {
        // A gentle arc, so sprays do not look like rulers.
        let bend_axis = direction.any_orthonormal_vector();
        let bend = Quat::from_axis_angle(direction, rng.f32() * TAU) * bend_axis;
        let arc = rng.range(0.1, 0.45);
        let at = |t: f32| start + (direction + bend * (arc * t)).normalize() * (length * t);
        if params.lod == 0 && params.twig_radius > 0.0 {
            mesh.material(&params.twig_material);
            let path: Vec<Vec3> = (0..=3).map(|i| at(i as f32 / 3.0)).collect();
            let radii = [1.0, 0.8, 0.6, 0.35].map(|r| r * params.twig_radius);
            mesh.tube(&path, &radii, 3, false, Some(&[0.6, 0.7, 0.8, 0.9]));
        }
        mesh.material(&params.leaf_material);
        let spin = rng.f32() * TAU;
        for i in 0..leaves {
            let t = if leaves == 1 {
                1.0
            } else {
                0.18 + 0.82 * i as f32 / (leaves - 1) as f32
            };
            let terminal = i + 1 == leaves;
            let tangent = (at((t + 0.05).min(1.0)) - at((t - 0.05).max(0.0))).normalize_or(direction);
            // Leaves spiral round the twig; needles go all round it.
            let turn = spin + i as f32 * if needle { 2.4 } else { 2.2 } + rng.range(-0.3, 0.3);
            let out = Quat::from_axis_angle(tangent, turn) * tangent.any_orthonormal_vector();
            let angle = if terminal {
                0.15
            } else {
                (params.leaf_angle + rng.range(-12.0, 12.0)).to_radians()
            };
            let mut along = (tangent * cos(angle) + out * sin(angle)).normalize();
            along = (along + Vec3::NEG_Y * (params.droop * 1.6)).normalize_or(Vec3::NEG_Y);
            // The upper face looks up and a little outward.
            let face = (Vec3::Y + out * 0.3 - along * along.y).normalize_or(out);
            let size = grow * rng.range(0.75, 1.15) * (0.7 + 0.3 * sin(PI * t.min(0.9)));
            blade(
                mesh,
                at(t),
                along,
                face,
                params.leaf_length * size,
                params.leaf_width * size,
                params.shape,
                if needle { 0.0 } else { 0.35 },
                if needle { 0.0 } else { rng.range(0.1, 0.5) },
                rows,
                (0.85, 1.0),
            );
        }
    };
    twig(&mut mesh, &mut rng, Vec3::ZERO, Vec3::Y, params.length, leaves);
    for i in 0..side_twigs {
        let t = 0.15 + 0.6 * (i as f32 + rng.f32() * 0.6) / side_twigs.max(1) as f32;
        let turn = i as f32 * 2.4 + rng.f32();
        let out = Vec3::new(cos(turn), 0.0, sin(turn));
        let direction = (Vec3::Y * 0.75 + out).normalize();
        let length = params.length * (0.75 - 0.4 * t) * rng.range(0.8, 1.1);
        let count = ((leaves as f32) * (0.8 - 0.3 * t)).ceil() as usize;
        twig(
            &mut mesh,
            &mut rng,
            Vec3::Y * (params.length * t),
            direction,
            length,
            count.max(2),
        );
    }
    mesh
}

/// A leaf material: thin, two-sided, letting light through.
pub fn leaf_material(color: Vec3, gloss: f32) -> Material {
    Material {
        base_color: color,
        roughness: (0.62 - 0.35 * gloss).clamp(0.05, 1.0),
        subsurface: 0.45,
        subsurface_color: Vec3::new(0.75, 1.0, 0.35),
        double_sided: true,
        ..Default::default()
    }
}

/// What a frond looks like.
#[derive(Clone, Debug)]
pub struct FrondParams {
    /// `true` for a fan on a stalk, `false` for leaflets along a midrib.
    pub fan: bool,
    pub length: f32,
    /// Degrees above the horizon the frond sets out at.
    pub rise: f32,
    /// Degrees the frond arches down by its tip.
    pub arch: f32,
    /// Leaflets on each side, or blades in a fan.
    pub leaflets: usize,
    /// Longest leaflet as a fraction of the frond's length.
    pub leaflet_length: f32,
    pub leaflet_width: f32,
    /// 0 holds leaflets flat, 1 lets them hang.
    pub leaflet_droop: f32,
    /// 0 keeps leaflets the same length to the tip (palms), 1 tapers them from the base (ferns).
    pub taper: f32,
    /// Fraction of the length that is bare stalk.
    pub stalk: f32,
    pub stalk_radius: f32,
    pub lod: usize,
    pub leaf_material: String,
    pub stalk_material: String,
}

/// A frond that starts at the origin and heads towards +X, rising and then
/// arching over. `flex` runs from 0.2 at the base to 1 at the tip.
pub fn frond(params: &FrondParams, seed: u64) -> Mesh {
    let mut mesh = Mesh::new();
    let mut rng = Rng::new(seed);
    let steps = match params.lod {
        0 => 10,
        1 => 6,
        _ => 4,
    };
    let (rise, arch) = (params.rise.to_radians(), params.arch.to_radians());
    // Integrate the midrib: the pitch falls from `rise` by `arch`, faster towards the tip.
    let mut path = vec![Vec3::ZERO];
    let mut pitches = vec![rise];
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let pitch = rise - arch * t * t;
        let last = path[path.len() - 1];
        path.push(last + Vec3::new(cos(pitch), sin(pitch), 0.0) * (params.length / steps as f32));
        pitches.push(rise - arch * ((i + 1) as f32 / steps as f32) * ((i + 1) as f32 / steps as f32));
    }
    let at = |t: f32| -> (Vec3, f32) {
        let f = t.clamp(0.0, 1.0) * steps as f32;
        let i = (f.floor() as usize).min(steps - 1);
        (
            path[i].lerp(path[i + 1], f - i as f32),
            pitches[i] + (pitches[i + 1] - pitches[i]) * (f - i as f32),
        )
    };
    let flex_at = |t: f32| 0.2 + 0.8 * t;
    let stalk_end = if params.fan { params.stalk.clamp(0.2, 0.9) } else { 1.0 };
    if params.stalk_radius > 0.0 {
        mesh.material(&params.stalk_material);
        let n = if params.fan { (steps / 2).max(2) } else { steps };
        let rib: Vec<Vec3> = (0..=n).map(|i| at(stalk_end * i as f32 / n as f32).0).collect();
        let radii: Vec<f32> = (0..=n)
            .map(|i| params.stalk_radius * (1.0 - 0.75 * i as f32 / n as f32))
            .collect();
        let flex: Vec<f32> = (0..=n).map(|i| flex_at(stalk_end * i as f32 / n as f32)).collect();
        mesh.tube(&rib, &radii, if params.lod == 0 { 5 } else { 3 }, false, Some(&flex));
    }
    mesh.material(&params.leaf_material);
    let thin = match params.lod {
        0 => 1.0,
        1 => 0.6,
        _ => 0.35,
    };
    let count = ((params.leaflets as f32 * thin).ceil() as usize).max(3);
    let widen = 1.0 / thin.sqrt();
    let rows = if params.lod == 0 { 2 } else { 1 };
    if params.fan {
        // Blades radiate from the end of the stalk in a pleated fan.
        let (hub, pitch) = at(stalk_end);
        let forward = Vec3::new(cos(pitch), sin(pitch), 0.0);
        let up = Vec3::new(-sin(pitch), cos(pitch), 0.0);
        let radius = params.length * (1.0 - stalk_end).max(0.1);
        let spread = 150.0f32.to_radians();
        for i in 0..count {
            let u = i as f32 / (count - 1) as f32 * 2.0 - 1.0;
            let angle = u * spread * 0.5;
            let along = (forward * cos(angle) + Vec3::Z * sin(angle)).normalize();
            let sag = params.leaflet_droop * (0.25 + 0.75 * u.abs());
            let along = (along - Vec3::Y * sag).normalize();
            let length = radius * (1.0 - 0.25 * u * u) * rng.range(0.92, 1.05);
            blade(
                &mut mesh,
                hub,
                along,
                up,
                length,
                (length * spread / count as f32 * 0.8).max(params.leaflet_width) * widen.min(1.3),
                LeafShape::Lance,
                0.5,
                0.5 * params.leaflet_droop,
                rows,
                (flex_at(stalk_end), 1.0),
            );
        }
        return mesh;
    }
    let start = params.stalk.clamp(0.0, 0.8);
    for i in 0..count {
        let u = (i as f32 + 0.5) / count as f32;
        let t = start + (1.0 - start) * u;
        let (centre, pitch) = at(t);
        let forward = Vec3::new(cos(pitch), sin(pitch), 0.0);
        let up = Vec3::new(-sin(pitch), cos(pitch), 0.0);
        // Palms keep their leaflets long and round off at both ends; ferns taper from the base.
        let palm = pow(sin(PI * (0.08 + 0.9 * u)), 0.6);
        let fern = (1.0 - u) * (0.35 + 0.65 * (u * 6.0).min(1.0));
        let length =
            params.length * params.leaflet_length * (palm + (fern - palm) * params.taper) * rng.range(0.9, 1.08);
        for side in [-1.0f32, 1.0] {
            let sweep = (55.0 + 25.0 * u + rng.range(-5.0, 5.0)).to_radians();
            let mut along = forward * cos(sweep) + Vec3::Z * (side * sin(sweep));
            along += up * 0.25 * (1.0 - params.leaflet_droop) - Vec3::Y * (params.leaflet_droop * 0.9);
            blade(
                &mut mesh,
                centre,
                along,
                up,
                length,
                params.leaflet_width * widen,
                LeafShape::Lance,
                0.25,
                0.6 * params.leaflet_droop + 0.15,
                rows,
                (flex_at(t), (flex_at(t) + 0.3).min(1.0)),
            );
        }
    }
    // A leaflet at the tip closes the frond.
    let (tip, pitch) = at(1.0);
    blade(
        &mut mesh,
        tip,
        Vec3::new(cos(pitch), sin(pitch) - 0.2, 0.0),
        Vec3::new(-sin(pitch), cos(pitch), 0.0),
        params.length * params.leaflet_length * (0.6 - 0.35 * params.taper),
        params.leaflet_width * widen,
        LeafShape::Lance,
        0.25,
        0.3,
        rows,
        (1.0, 1.0),
    );
    mesh
}
