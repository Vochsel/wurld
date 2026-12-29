//! Fit clothing and a captured swing to a Rocketbox figure before skinning.

use std::f32::consts::TAU;
use std::sync::Arc;
use wurld_anim::clip::map_poses;
use wurld_anim::pose::{nlerp, rest_pose, sample_track, set_world_rotation, world_transforms};
use wurld_anim::retarget::require_joint;
use wurld_anim::skin::{BONE_INDEX, BONE_WEIGHT};
use wurld_core::math::{cos, sin};
use wurld_core::{Clip, Geometry, Material, Quat, Skeleton, Vec3, Vec4, names};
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
        for row in 0..=2 {
            let t = row as f32 * 0.5;
            for i in 0..=16 {
                let u = (i as f32 - 8.0) / 8.0;
                let edge = u * u;
                let z = 0.52 * (1.0 - edge * 0.89).sqrt() + t * (0.275 - 0.14 * edge);
                let p = point(-u * (0.425 + 0.025 * t), 0.092 - 0.08 * edge - 0.029 * t, z);
                self.point(p, joint, hat * if row == 2 { 0.64 } else { 1.0 });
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
    out.points_mut().set(names::CD, colors)?;
    let mut trim = Trim::default();
    let style = c.str("headwear");
    if style != "none" {
        let height = (body.bounds().max.y - rest[head].y).clamp(0.18, 0.26);
        trim.headwear(head, rest[head], height, c.vec3("hat"), style == "visor");
    }
    trim.collar(neck, rest[neck], kit.shirt);
    let mut parts = trim.geo;
    parts.compute_normals();
    let n = parts.num_points();
    parts.points_mut().set(names::CD, trim.colors)?;
    parts.points_mut().set(BONE_INDEX, trim.joints)?;
    parts.points_mut().set(BONE_WEIGHT, vec![Vec4::X; n])?;
    let name = "golf/apparel";
    parts.prims_mut().set_constant_str(names::MATERIAL, name);
    parts.materials.insert(
        name.into(),
        Arc::new(Material {
            name: name.into(),
            base_color: Vec3::ONE,
            roughness: 0.85,
            double_sided: true,
            ..Default::default()
        }),
    );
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
    fn the_same_grip_fits_the_other_rocketbox_rigs_at_impact() {
        for model in ["female-adult-02", "sports-female-02", "business-male-01"] {
            let rig = wurld_anim::library::skeleton(&format!("rocketbox/{model}"), 1.0).unwrap();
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
                    "out": {{"type":"golf_apparel","inputs":{{"geometry":"body","skeleton":"rig"}},"params":{{"headwear":"{style}"}}}}
                }}"#
            ));
            let n = body.num_points();
            assert_eq!(&dressed.positions()[..n], body.positions());
            assert!((n + 1..n + 250).contains(&dressed.num_points()));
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
