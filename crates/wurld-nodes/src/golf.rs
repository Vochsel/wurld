//! Fit clothing and a captured swing to a Rocketbox figure before skinning.

use std::f32::consts::TAU;
use std::sync::Arc;
use wurld_anim::clip::map_poses;
use wurld_anim::pose::{nlerp, rest_pose, sample_track, set_world_rotation, world_transforms};
use wurld_anim::retarget::require_joint;
use wurld_anim::skin::{BONE_INDEX, BONE_WEIGHT};
use wurld_core::math::{cos, sin, smoothstep};
use wurld_core::{Clip, Geometry, Material, Quat, Skeleton, Vec2, Vec3, Vec4, names};
use wurld_graph::{Cook, CookResult, NodeDef, ParamDef, Registry, ValueType};

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "golf_grip",
            "clip",
            "Fit both Rocketbox hands to the recorded Club track of a CMU golf swing. Keeps the elbow bends and the original club trajectory.",
        )
        .input("clip", ValueType::Clip)
        .input("skeleton", ValueType::Skeleton)
        .output(ValueType::Clip)
        .cook(|c| {
            let clip = c.get::<Arc<Clip>>("clip")?;
            // A separate ClubHead track marks a two-handed capture already
            // fitted to this rig. Solving again would move both palms and
            // straighten the elbows independently of the recorded shaft.
            if clip.tracks.iter().any(|t| t.joint == "ClubHead") {
                return Ok(clip.into());
            }
            let skeleton = c.get::<Arc<Skeleton>>("skeleton")?;
            Ok(fit_grip(&clip, &skeleton)?.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "golf_apparel",
            "rig",
            "Fit a polo collar and golf headwear to a Rocketbox character before skinning. Recolour the original garments while retaining the baked shading.",
        )
        .input("geometry", ValueType::Geometry)
        .input("skeleton", ValueType::Skeleton)
        .param(ParamDef::color("shirt", [0.065, 0.23, 0.33]).doc("Polo fabric, in linear colour."))
        .param(ParamDef::color("bottom", [0.39, 0.32, 0.22]).doc("Colour of the shorts, skirt or trousers."))
        .param(ParamDef::choice("headwear", &["cap", "visor", "none"]).doc("A fitted golf cap, an open visor, or no headwear."))
        .param(ParamDef::color("hat", [0.78, 0.77, 0.7]).doc("Colour of the crown and peak."))
        .param(ParamDef::bool("glove", false).doc("Wear a pale glove on the left hand."))
        .cook(dress),
    );
}

// Centre of a 24 mm grip enclosed by the curled fingers, in wrist space.
const PALM: Vec3 = Vec3::new(0.082, 0.028, 0.0);

fn fit_grip(clip: &Clip, skeleton: &Skeleton) -> Result<Clip, String> {
    let club = clip
        .tracks
        .iter()
        .find(|t| t.joint == "Club")
        .ok_or("golf_grip needs a Club track")?;
    let arm = |side: &str| -> Result<_, String> {
        let joint = |name| require_joint(skeleton, &format!("{side} {name}"));
        Ok((
            joint("Clavicle")?,
            joint("UpperArm")?,
            joint("Hand")?,
            [joint("Finger1")?, joint("Finger2")?],
            [joint("Finger11")?, joint("Finger21")?],
        ))
    };
    let hands = [(arm("L")?, -0.045), (arm("R")?, 0.045)];
    // Fit once at capture rate. map_poses copies non-skeletal tracks,
    // including Club, so joint_attach still sees the exact original keys.
    let fps = club.times.len().saturating_sub(1) as f32 / clip.duration.max(1e-4);
    Ok(map_poses(clip, skeleton, fps, |pose, time| {
        let (p, mut q) = world_transforms(skeleton, pose);
        let shaft = sample_track(club, time, Default::default());
        let turn = |a: Vec3, b: Vec3| Quat::from_rotation_arc(a.normalize_or(Vec3::X), b.normalize_or(Vec3::X));
        for &((clavicle, shoulder, wrist, knuckles, tips), along) in &hands {
            let target = shaft.translation + shaft.rotation * Vec3::Y * along;
            let palm = q[wrist] * PALM;
            let close = nlerp(Quat::IDENTITY, turn(palm, target - p[wrist]), 0.65);
            let grip = p[wrist] + close * palm;
            let hand = close * q[wrist];
            set_world_rotation(skeleton, pose, &mut q, wrist, hand);

            // The leading arm is already fully extended during the downswing.
            // Let the shoulder roll forward to make up the missing reach,
            // then aim the whole arm without changing the recorded elbow bend.
            let bone = p[shoulder] - p[clavicle];
            let reach = target - p[shoulder];
            let limit = 0.56 * bone.length();
            let extra = (reach.length() - grip.distance(p[shoulder])).clamp(-limit, limit);
            let roll = turn(bone, bone + reach.normalize_or_zero() * extra);
            let moved = p[clavicle] + roll * bone;
            let aim = turn(grip - p[shoulder], target - moved);
            let clav = roll * q[clavicle];
            let upper = aim * q[shoulder];
            set_world_rotation(skeleton, pose, &mut q, clavicle, clav);
            set_world_rotation(skeleton, pose, &mut q, shoulder, upper);

            // CMU has no articulated finger capture. Close the two finger
            // chains around the grip, leaving the opposing thumb free.
            for (pair, bend) in [(knuckles, 0.94), (tips, 1.15)] {
                for joint in pair {
                    pose.local[joint].rotation *= Quat::from_rotation_z(bend);
                }
            }
        }
    }))
}

struct Kit {
    shirt: Vec3,
    bottom: Vec3,
    glove: bool,
}

impl Kit {
    fn dye(&self, bone: &str, p: Vec3, original: Vec3, waist: f32, neck: Vec3) -> Vec3 {
        // The casual figures have different sleeve and trouser lengths.
        // Warm skin at hems and the neckline must stay outside the fabric.
        let warm = original.x > 1.45 * original.y;
        let light = original.y.max(0.0).sqrt();
        let shade = 0.64 + 0.64 * light;
        let white = Vec3::new(0.81, 0.8, 0.75);
        if matches!(bone, "Head" | "Neck") {
            return original;
        }
        if bone.ends_with("Hand") || bone.contains("Finger") {
            return if self.glove && bone.starts_with("L ") {
                white * shade
            } else {
                original
            };
        }
        if bone.ends_with("Foot") || bone.contains("Toe") {
            // Some ankle vertices follow the foot.
            // Keep the captured lace shading above a narrow rubber sole.
            if warm && p.y > 0.09 {
                return original;
            }
            if p.y < 0.013 {
                return Vec3::new(0.029, 0.034, 0.041) * shade;
            }
            let upper = if p.y > 0.034 && (p.z < -0.05 || p.y > 0.091) {
                // A contrasting heel counter and cushioned collar.
                Vec3::new(0.052, 0.062, 0.074) + self.shirt * 0.29
            } else {
                white
            };
            return upper * (0.17 + 1.08 * light);
        }
        if warm && (bone.ends_with("Calf") || bone.ends_with("Forearm")) {
            return original;
        }
        if p.y < waist {
            return self.bottom * (0.69 + 0.87 * light);
        }
        // Leave hair draped behind the shoulders, bare arms and the
        // inside of the collar alone. The torso keeps the model's folds.
        if p.z < neck.z - 0.09 && p.y > neck.y - 0.14 || warm && (bone.ends_with("UpperArm") || p.y > neck.y - 0.075) {
            return original;
        }
        self.shirt * shade
    }

    // The short-sleeved Rocketbox golfer has separate panels in his UV atlas.
    // Follow the cut of the fabric, including the overlapping shirt tails and
    // shorts. At the cuffs the original brown ribbing is close to skin colour.
    fn polo(&self, body: &Geometry, original: &[Vec3], colors: &mut [Vec3], out: &mut Geometry) {
        let Some(uv) = body.points().get::<Vec2>(names::UV) else {
            return;
        };
        let Some(normals) = out.points_mut().get_mut::<Vec3>(names::N) else {
            return;
        };
        let mut fitted = Vec::new();
        for (i, &p) in body.positions().iter().enumerate() {
            let Vec2 { x: u, y: v } = uv[i];
            let side = p.x.signum();
            let leg_or_arm = u < 0.20 || (0.47..0.67).contains(&u);
            let light = original[i].y.max(0.0).sqrt();
            let n = &mut normals[i];
            if leg_or_arm && (0.44..0.61).contains(&v) && p.y > 1.2 {
                // Round the sleeve about the raised upper arm. Keep the
                // shoulder seam and the inside of the turned cuff intact.
                let r = (p.x.abs() + p.y - 1.638) * 0.5;
                let radial = Vec3::new(side * r, r, p.z + 0.022).normalize_or(*n);
                let blend = smoothstep(0.48, 0.55, v) * smoothstep(0.607, 0.591, v);
                *n = n.lerp(radial, 0.45 * blend).normalize_or(*n);
                let cap = smoothstep(0.195, 0.239, p.x.abs()) * smoothstep(1.315, 1.445, p.y);
                if cap > 0.0 {
                    fitted.push((i, p - Vec3::new(side * 0.008, 0.003, 0.0) * cap));
                }
                // The cuff doubles back onto the arm at the last row.
                // Keep a lit lip against the shadow inside the sleeve.
                let cuff = if v > 0.584 {
                    (0.64 + 0.65 * light) * (1.0 - 0.55 * smoothstep(0.596, 0.605, v))
                } else {
                    0.25 + light
                };
                colors[i] = self.shirt * cuff;
            } else if leg_or_arm && v < 0.25 && (0.44..0.99).contains(&p.y) {
                // The hem folds back inside the shorts. A shallow diagonal
                // crease runs up from the inside of the knee to the pocket.
                let hem = if v > 0.233 {
                    0.44
                } else if v > 0.226 {
                    0.80
                } else {
                    1.0
                };
                let crease = sin(38.0 * p.y - 19.0 * p.x.abs() + 5.0 * p.z);
                let pull = smoothstep(0.47, 0.54, p.y) * smoothstep(0.94, 0.82, p.y);
                let round = Vec3::new(p.x - side * 0.107, 0.0, p.z - 0.012).normalize_or(*n);
                let knee = smoothstep(0.65, 0.50, p.y) * smoothstep(0.233, 0.228, v);
                *n = (n.lerp(round, 0.35 * knee) + Vec3::Y * (0.18 * pull * crease)).normalize_or(*n);
                // Lift the hanging fabric a centimetre clear of the knee.
                // Keep the edge sewn to the leg at the back of the fold.
                let lift = smoothstep(0.58, 0.471, p.y) * smoothstep(0.247, 0.236, v);
                if lift > 0.0 {
                    let tuck = Vec3::new((side * 0.107 - p.x) * 0.085, 0.011, (0.012 - p.z) * 0.053);
                    fitted.push((i, p + tuck * lift));
                }
                // The shirt hangs over the waistband down to y = 0.89.
                // Its near-contact shadow is finer than the sun shadow map.
                let waist = 1.0 - 0.36 * smoothstep(0.805, 0.90, p.y);
                colors[i] = self.bottom * ((0.31 + 1.15 * light) * hem * waist * (1.0 + 0.13 * pull * crease));
            } else if (0.22..0.44).contains(&u) && (0.88..1.58).contains(&p.y) {
                // Small folds collect at the waist. They live in the rest
                // mesh so the skinning moves them with the fabric.
                let gather = smoothstep(1.25, 1.03, p.y) * smoothstep(0.89, 0.98, p.y);
                let phase = 42.0 * (p.y - 1.0) + 9.0 * p.x - 6.0 * p.z;
                // A fold's deepest recess is a quarter turn from its steepest slope.
                *n = (*n + Vec3::Y * (0.31 * gather * cos(phase))).normalize_or(*n);
                let underarm =
                    smoothstep(0.08, 0.17, p.x.abs()) * smoothstep(1.26, 1.35, p.y) * smoothstep(1.43, 1.37, p.y);
                let shade = 1.0 - 0.24 * underarm - 0.17 * gather * sin(phase);
                colors[i] = self.shirt * ((0.24 + light) * shade);
            } else if (0.04..0.103).contains(&p.y) && (0.026..0.115).contains(&p.z) {
                // Shadow on the tongue between the raised eyelets.
                let tongue = if side > 0.0 { 0.467 } else { 0.20 };
                colors[i] *= 1.0 - 0.62 * smoothstep(0.018, 0.006, (u - tongue).abs());
            }
        }
        let points = out.positions_mut();
        for (i, p) in fitted {
            points[i] = p;
        }
    }
}

#[derive(Default)]
struct Trim {
    geo: Geometry,
    colors: Vec<Vec3>,
    joints: Vec<Vec4>,
}

impl Trim {
    fn point(&mut self, p: Vec3, joint: usize, color: Vec3) -> u32 {
        self.colors.push(color);
        self.joints.push(Vec4::new(joint as f32, 0.0, 0.0, 0.0));
        self.geo.add_point(p)
    }

    // Stitch two successive rows. Rows wind from +Z towards +X.
    fn stitch(&mut self, start: u32, n: u32, closed: bool) {
        for i in 0..if closed { n } else { n - 1 } {
            let a = start + i;
            let b = start + (i + 1) % n;
            self.geo.add_polygon(&[a, b, b + n, a + n]);
        }
    }

    fn headwear(&mut self, joint: usize, head: Vec3, height: f32, hat: Vec3, visor: bool) {
        let base = head + Vec3::Y * (height * 0.54);
        let point = |x, y, z| base + height * Vec3::new(x, y, z);
        // The band inclines from the nape towards the brow. The visor
        // leaves the top open for tied hair.
        let profile = [
            (0.0, 1.0),
            (0.13, 1.01),
            (0.26, 0.95),
            (0.4, 0.81),
            (0.49, 0.53),
            (0.54, 0.24),
        ];
        let n = 24;
        for (row, &(y, radius)) in profile.iter().take(if visor { 2 } else { 6 }).enumerate() {
            for i in 0..n {
                let a = TAU * i as f32 / n as f32;
                // Six panels pinched a few millimetres at their seams.
                let seam = !visor && row > 0 && i % 4 == 0;
                let radius = if seam { radius * 0.982 } else { radius };
                let p = point(
                    0.45 * sin(a) * radius,
                    y + 0.046 * cos(a) * radius,
                    0.55 * cos(a) * radius,
                );
                self.point(p, joint, hat * if row == 0 || seam { 0.68 } else { 1.0 });
            }
            if row > 0 {
                self.stitch(self.geo.num_points() as u32 - 2 * n, n, true);
            }
        }
        if !visor {
            let top = self.point(point(0.0, 0.55, 0.0), joint, hat * 0.76);
            for i in 0..n {
                self.geo.add_polygon(&[top - n + i, top - n + (i + 1) % n, top]);
            }
            // Cloth-covered crown button.
            for i in 0..8 {
                let a = TAU * i as f32 / 8.0;
                self.point(point(0.047 * sin(a), 0.541, 0.047 * cos(a)), joint, hat * 0.62);
            }
            let tip = self.point(point(0.0, 0.582, 0.0), joint, hat);
            for i in 0..8 {
                self.geo.add_polygon(&[tip - 8 + i, tip - 8 + (i + 1) % 8, tip]);
            }
        }
        // A curved peak, downturned at the sides and deeper in the middle.
        for (row, shade) in [0.72, 1.0, 0.62].into_iter().enumerate() {
            let t = row as f32 * 0.5;
            for i in 0..=16 {
                let u = (i as f32 - 8.0) / 8.0;
                let edge = u * u;
                let z = 0.52 * (1.0 - edge * 0.89).sqrt() + t * (0.31 - 0.155 * edge);
                let p = point(-u * (0.425 + 0.025 * t), 0.086 - 0.093 * edge - 0.038 * t, z);
                self.point(p, joint, hat * shade);
            }
            if row > 0 {
                self.stitch(self.geo.num_points() as u32 - 34, 17, false);
            }
        }
    }

    fn collar(&mut self, joint: usize, neck: Vec3, shirt: Vec3) {
        for row in 0..2 {
            let t = row as f32;
            for i in 0..=18 {
                let a = 0.23 + (TAU - 0.46) * i as f32 / 18.0;
                let tip = if i == 1 || i == 17 { 0.036 } else { 0.0 };
                let p = Vec3::new(
                    sin(a) * (0.108 - 0.036 * t),
                    0.027 * t - (0.034 + tip) * (1.0 - t),
                    cos(a) * (0.112 - 0.043 * t) + 0.015,
                );
                self.point(neck + p, joint, shirt * (0.74 + 0.35 * t));
            }
        }
        self.stitch(self.geo.num_points() as u32 - 38, 19, false);
    }

    // Four bars across the shoe tongue, fitted in the figure's rest space.
    // The ends tuck into the eyelets, leaving the middle slightly raised.
    fn laces(&mut self, foot: usize, side: f32) {
        for row in 0..4 {
            let slope = if row % 2 == 0 { 0.002 } else { -0.002 };
            for edge in [-0.0028, 0.0028] {
                for u in [side, 0.0, -side] {
                    let t = row as f32 / 3.0 + (edge + slope * u) / 0.046;
                    let dip = 0.0085 * (u * u + (1.0 - t) * u.max(0.0)) + 0.002 * u;
                    let p = Vec3::new(
                        side * (0.142 + 0.011 * t + 0.022 * u),
                        0.096 - 0.0335 * t - dip,
                        0.044 + 0.046 * t - 0.005 * u,
                    );
                    self.point(p, foot, Vec3::new(0.79, 0.78, 0.72) * (1.0 - 0.52 * u.abs()));
                }
            }
            self.stitch(self.geo.num_points() as u32 - 6, 3, false);
        }
    }
}

fn dress(c: &mut Cook) -> CookResult {
    let body = c.geometry("geometry")?;
    let skeleton = c.get::<Arc<Skeleton>>("skeleton")?;
    let (rest, _) = world_transforms(&skeleton, &rest_pose(&skeleton));
    let head = require_joint(&skeleton, "Head")?;
    let neck = require_joint(&skeleton, "Neck")?;
    let waist = rest[require_joint(&skeleton, "Pelvis")?].y + 0.042;
    let binding = "golf_apparel needs a bound character with bone indices, weights and point colours";
    let indices = body.points().get::<Vec4>(BONE_INDEX).ok_or(binding)?;
    let weights = body.points().get::<Vec4>(BONE_WEIGHT).ok_or(binding)?;
    let original = body.points().get::<Vec3>(names::CD).ok_or(binding)?;
    let kit = Kit {
        shirt: c.vec3("shirt"),
        bottom: c.vec3("bottom"),
        glove: c.bool("glove"),
    };
    let mut colors = Vec::with_capacity(body.num_points());
    for (i, &p) in body.positions().iter().enumerate() {
        let slot = weights[i].max_position();
        let bone = skeleton.joints.get(indices[i][slot] as usize).ok_or(binding)?;
        colors.push(kit.dye(&bone.name, p, original[i], waist, rest[neck]));
    }
    let mut out = (*body).clone();
    let short_sleeves = body.materials.contains_key("character/rocketbox/male-adult-01");
    if short_sleeves {
        kit.polo(&body, original, &mut colors, &mut out);
    }
    out.points_mut().set(names::CD, colors)?;
    let mut trim = Trim::default();
    let style = c.str("headwear");
    if style != "none" {
        let height = (body.bounds().max.y - rest[head].y).clamp(0.18, 0.26);
        trim.headwear(head, rest[head], height, c.vec3("hat"), style == "visor");
    }
    trim.collar(neck, rest[neck], kit.shirt);
    if short_sleeves && body.num_points() > 4000 {
        trim.laces(require_joint(&skeleton, "L Foot")?, 1.0);
        trim.laces(require_joint(&skeleton, "R Foot")?, -1.0);
    }
    let mut parts = trim.geo;
    parts.compute_normals();
    let n = parts.num_points();
    parts.points_mut().set(names::CD, trim.colors)?;
    parts.points_mut().set(BONE_INDEX, trim.joints)?;
    parts.points_mut().set(BONE_WEIGHT, vec![Vec4::X; n])?;
    let name = "golf/apparel";
    parts.prims_mut().set_constant_str(names::MATERIAL, name);
    let fabric = Arc::new(Material {
        base_color: Vec3::splat(0.70),
        roughness: 0.86,
        sheen: 0.045,
        sheen_roughness: 0.66,
        double_sided: true,
        ..Material::named(name)
    });
    wurld_anim::pack::shade_rocketbox(&mut out, original, fabric.clone());
    parts.materials.insert(name.into(), fabric);
    out.merge(&parts)?;
    Ok(out.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{cook_error, cook_geometry};
    use wurld_anim::pose::sample_clip;
    use wurld_anim::skin::{SkinMethod, skin_with};
    use wurld_core::Mat4;

    #[test]
    fn fairway_strokes_keep_the_grip_and_square_the_face_at_contact() {
        for (player, take, hit, reach, height) in [
            ("fairway/01", "cmu/fairway/drive", 188, 0.906, 0.05991),
            ("fairway/03", "cmu/fairway/putt", 140, 0.64, 0.01344),
        ] {
            let rig = wurld_anim::library::skeleton(player, 1.0).unwrap();
            let clip = wurld_anim::library::clip(take, 1.0).unwrap();
            let track = |name: &str| clip.tracks.iter().find(|t| t.joint == name).unwrap();
            let face = track("ClubHead");
            assert!(face.translations[hit].distance(Vec3::new(0.0, height, reach)) < 0.001);
            assert!(face.rotations[hit].w.abs() > 0.99999);
            assert!(face.translations[hit - 1].x < 0.0 && face.translations[hit + 1].x > 0.0);
            let hands = ["L Hand", "R Hand"].map(|name| rig.joint_index(name).unwrap());
            for &time in &face.times {
                let shaft = sample_track(track("Club"), time, Default::default());
                let (p, q) = world_transforms(&rig, &sample_clip(&clip, &rig, time));
                for wrist in hands {
                    let palm = p[wrist] + q[wrist] * Vec3::new(0.082, 0.025, 0.0);
                    let gap = (palm - shaft.translation).cross(shaft.rotation * Vec3::Y).length();
                    assert!(gap < 0.001, "{take} at {time} s, hand off shaft by {gap} m");
                }
            }
        }
    }

    #[test]
    fn palms_follow_the_recorded_shaft_without_folding_the_arms() {
        let rig = wurld_anim::library::skeleton("rocketbox/male-adult-01", 1.0).unwrap();
        let joint = |name| rig.joint_index(name).unwrap();
        let hands = [joint("L Hand"), joint("R Hand")];
        let elbows = [joint("L Forearm"), joint("R Forearm")];
        for (id, contact) in [("cmu/golf/drive", 2.767), ("cmu/golf/putt", 2.067)] {
            let original = wurld_anim::library::clip(id, 1.0).unwrap();
            let fitted = fit_grip(&original, &rig).unwrap();
            let club = original.tracks.iter().find(|t| t.joint == "Club").unwrap();
            assert_eq!(fitted.tracks.iter().find(|t| t.joint == "Club"), Some(club));
            assert_eq!(fitted.duration, original.duration);
            assert!(!fitted.looped);
            for t in club.times.iter().copied().chain([contact]) {
                let shaft = sample_track(club, t, Default::default());
                let pose = sample_clip(&fitted, &rig, t);
                let capture = sample_clip(&original, &rig, t);
                let (p, q) = world_transforms(&rig, &pose);
                assert!(p[hands[0]].distance(p[hands[1]]) > 0.06);
                assert!(p[elbows[0]].distance(p[elbows[1]]) > 0.2);
                for (wrist, elbow) in hands.into_iter().zip(elbows) {
                    let alignment = pose.local[elbow].rotation.dot(capture.local[elbow].rotation);
                    assert!(alignment.abs() > 0.9999);
                    let palm = p[wrist] + q[wrist] * PALM;
                    let offset = (palm - shaft.translation).cross(shaft.rotation * Vec3::Y).length();
                    let tolerance = if t == contact { 0.004 } else { 0.022 };
                    assert!(offset < tolerance, "{id} at {t} s: palm {offset} m from shaft");
                }
            }
        }
    }

    #[test]
    fn the_same_grip_fits_the_other_rigs_at_impact() {
        for model in [
            "rocketbox/female-adult-02",
            "rocketbox/sports-female-02",
            "rocketbox/business-male-01",
            "fairway/01",
            "fairway/03",
        ] {
            let rig = wurld_anim::library::skeleton(model, 1.0).unwrap();
            for (id, t) in [("cmu/golf/drive", 2.767), ("cmu/golf/putt", 2.067)] {
                let source = wurld_anim::library::clip(id, 1.0).unwrap();
                let fitted = fit_grip(&source, &rig).unwrap();
                let shaft = sample_track(
                    source.tracks.iter().find(|t| t.joint == "Club").unwrap(),
                    t,
                    Default::default(),
                );
                let (p, q) = world_transforms(&rig, &sample_clip(&fitted, &rig, t));
                for side in ["L Hand", "R Hand"] {
                    let wrist = rig.joint_index(side).unwrap();
                    let palm = p[wrist] + q[wrist] * PALM;
                    let offset = (palm - shaft.translation).cross(shaft.rotation * Vec3::Y).length();
                    assert!(offset < 0.018, "{model} {id} {side}: palm {offset} m from shaft");
                }
            }
        }
    }

    #[test]
    fn outfit_preserves_the_face_and_the_peak_follows_the_head() {
        for (model, style) in [
            ("male-adult-01", "cap"),
            ("female-adult-02", "visor"),
            ("sports-female-02", "visor"),
        ] {
            let id = format!("rocketbox/{model}");
            let original = wurld_anim::library::character(&id).unwrap();
            let body = original.geometry(0);
            let dressed = cook_geometry(&format!(
                r#"{{
                    "body": {{"type":"character_load","params":{{"id":"{id}"}}}},
                    "rig": {{"type":"skeleton_load","params":{{"id":"{id}"}}}},
                    "out": {{"type":"golf_apparel","inputs":{{"geometry":"body","skeleton":"rig"}},"params":{{"headwear":"{style}","glove":true}}}}
                }}"#
            ));
            let n = body.num_points();
            for (i, &p) in body.positions().iter().enumerate() {
                let delta = p.distance(dressed.positions()[i]);
                if delta != 0.0 {
                    assert_eq!(model, "male-adult-01");
                    assert!(delta < 0.014);
                    assert!((0.44..0.58).contains(&p.y) || (1.315..1.49).contains(&p.y));
                }
            }
            assert!((n + 1..n + 300).contains(&dressed.num_points()));
            let face = original.skeleton.joint_index("Head").unwrap() as f32;
            let indices = dressed.points().get::<Vec4>(BONE_INDEX).unwrap();
            let weights = dressed.points().get::<Vec4>(BONE_WEIGHT).unwrap();
            let before = body.points().get::<Vec3>(names::CD).unwrap();
            let after = dressed.points().get::<Vec3>(names::CD).unwrap();
            assert_ne!(before, &after[..n]);
            for i in 0..n {
                if indices[i][weights[i].max_position()] == face {
                    assert_eq!(after[i], before[i]);
                }
            }
            assert_eq!(indices[n].x, face);
            assert_eq!(weights[n], Vec4::X);
            let materials = dressed.prims().strings(names::MATERIAL).unwrap();
            let mut runs: Vec<_> = materials.iter().collect();
            runs.dedup();
            assert_eq!(runs, ["rocketbox/skin", "golf/apparel"]);
            for (joint, expected) in [
                ("Head", "rocketbox/skin"),
                ("R Hand", "rocketbox/skin"),
                ("L Hand", "golf/apparel"),
            ] {
                let bone = original.skeleton.joint_index(joint).unwrap() as f32;
                let mut count = 0;
                for i in 0..body.num_prims() {
                    if dressed.prim_points(i).iter().all(|&point| {
                        let p = point as usize;
                        indices[p][weights[p].max_position()] == bone
                    }) {
                        assert_eq!(materials.get(i), expected);
                        count += 1;
                    }
                }
                assert!(count > 0);
            }
            let mut pose = rest_pose(&original.skeleton);
            pose.local[face as usize].translation.y += 0.1;
            let posed = skin_with(
                &dressed,
                &original.skeleton,
                &pose,
                SkinMethod::DualQuaternion,
                &Mat4::IDENTITY,
            )
            .unwrap();
            assert!((posed.positions()[n].distance(dressed.positions()[n]) - 0.1).abs() < 1e-4);
            assert!(posed.positions().iter().all(|p| p.is_finite()));
        }
    }

    #[test]
    fn overlapping_hems_keep_their_colours_and_laces_follow_their_own_foot() {
        let model = wurld_anim::library::character("rocketbox/male-adult-01").unwrap();
        let body = model.geometry(0);
        let dressed = cook_geometry(
            r#"{
                "body": {"type":"character_load","params":{"id":"rocketbox/male-adult-01"}},
                "rig": {"type":"skeleton_load","params":{"id":"rocketbox/male-adult-01"}},
                "out": {"type":"golf_apparel","inputs":{"geometry":"body","skeleton":"rig"},
                        "params":{"shirt":[1,0,0],"bottom":[0,0,1],"headwear":"none"}}
            }"#,
        );
        let colors = dressed.points().get::<Vec3>(names::CD).unwrap();
        let probe = |at: Vec3| {
            let index = body.positions().iter().position(|p| p.distance(at) < 0.001).unwrap();
            colors[index].normalize()
        };
        // The shirt front hangs lower than the waistband of the shorts.
        assert!(probe(Vec3::new(0.0, 0.890, 0.167)).distance(Vec3::X) < 1e-5);
        assert!(probe(Vec3::new(0.147, 0.961, 0.103)).distance(Vec3::Z) < 1e-5);
        // UV seams have two copies of the same point. Fitting either panel
        // must leave them together, including where cloth meets skin.
        let mut seams = std::collections::BTreeMap::new();
        for (&p, &q) in body.positions().iter().zip(dressed.positions()) {
            let key = p.to_array().map(f32::to_bits);
            if let Some(other) = seams.insert(key, q) {
                assert_eq!(other, q);
            }
        }
        let mut pose = rest_pose(&model.skeleton);
        let left = model.skeleton.joint_index("L Foot").unwrap();
        pose.local[left].translation.y += 0.05;
        let posed = skin_with(
            &dressed,
            &model.skeleton,
            &pose,
            SkinMethod::DualQuaternion,
            &Mat4::IDENTITY,
        )
        .unwrap();
        let mut laces = [0; 2];
        for i in body.num_points()..dressed.num_points() {
            let p = dressed.positions()[i];
            if p.y > 0.15 {
                continue;
            }
            let is_left = p.x > 0.0;
            laces[usize::from(is_left)] += 1;
            let expected = if is_left { 0.05 } else { 0.0 };
            assert!((posed.positions()[i].distance(p) - expected).abs() < 1e-4);
        }
        assert_eq!(laces, [24, 24]);
    }

    #[test]
    fn refuses_unbound_meshes() {
        let error = cook_error(
            r#"{
                "box": {"type": "box"},
                "rig": {"type":"skeleton_load","params":{"id":"rocketbox/male-adult-01"}},
                "out": {"type":"golf_apparel","inputs":{"geometry":"box","skeleton":"rig"}}
            }"#,
        );
        assert!(error.contains("bound character"));
    }
}
