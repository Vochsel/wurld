//! Moving a clip from one skeleton to another.
//!
//! Skeletons from different sources name their joints differently, so joints
//! are matched by *role*: `hips`, `spine`, `spine1`, `spine2`, `neck`,
//! `head`, and with an `l_` or `r_` prefix `clavicle`, `upper_arm`,
//! `forearm`, `hand`, `thigh`, `calf`, `foot` and `toe`. The procedural
//! humanoid uses the roles as its joint names.

use crate::clip::bake;
use crate::pose::{sample_clip, world_transforms};
use std::collections::BTreeMap;
use wurld_core::{Clip, Pose, Quat, Skeleton, Vec3};

const SIDED: &[(&str, &[&str])] = &[
    ("thigh", &["thigh", "upleg", "upperleg", "hip"]),
    ("calf", &["calf", "leg", "lowerleg", "shin", "knee"]),
    ("foot", &["foot", "ankle"]),
    ("toe", &["toe", "toe0", "toebase", "toes"]),
    ("clavicle", &["clavicle", "shoulder", "collar"]),
    ("upper_arm", &["upperarm", "arm", "uparm"]),
    ("forearm", &["forearm", "lowerarm", "elbow"]),
    ("hand", &["hand", "wrist"]),
];

const CENTRE: &[(&str, &[&str])] = &[
    ("hips", &["hips", "pelvis", "hip", "root"]),
    ("spine", &["spine", "lowerback", "abdomen", "waist"]),
    ("spine1", &["spine1", "chest"]),
    ("spine2", &["spine2", "upperchest", "chest2", "thorax", "spine3"]),
    ("neck", &["neck", "neck1"]),
    ("head", &["head"]),
];

const ROLES: &[&str] = &[
    "hips",
    "spine",
    "spine1",
    "spine2",
    "neck",
    "head",
    "l_thigh",
    "l_calf",
    "l_foot",
    "l_toe",
    "l_clavicle",
    "l_upper_arm",
    "l_forearm",
    "l_hand",
    "r_thigh",
    "r_calf",
    "r_foot",
    "r_toe",
    "r_clavicle",
    "r_upper_arm",
    "r_forearm",
    "r_hand",
];

fn sided(core: &str, left: bool) -> Option<&'static str> {
    let (base, _) = SIDED.iter().find(|(_, names)| names.contains(&core))?;
    let name = format!("{}_{base}", if left { "l" } else { "r" });
    ROLES.iter().copied().find(|r| *r == name)
}

/// The role a joint name stands for, if it is one of the main body joints.
/// Understands 3ds Max Biped (`L Thigh`), Mixamo and HumanIK (`LeftUpLeg`,
/// `mixamorig:Hips`), CMU BVH names and the roles themselves.
pub fn role(name: &str) -> Option<&'static str> {
    let name = name.rsplit(':').next().unwrap_or(name);
    let name = name.strip_prefix("Bip01").unwrap_or(name);
    let core: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if let Some((role, _)) = CENTRE.iter().find(|(_, names)| names.contains(&core.as_str())) {
        return Some(role);
    }
    for (prefix, left) in [("left", true), ("right", false), ("l", true), ("r", false)] {
        if let Some(found) = core.strip_prefix(prefix).and_then(|rest| sided(rest, left)) {
            return Some(found);
        }
    }
    for (suffix, left) in [("left", true), ("right", false), ("l", true), ("r", false)] {
        if let Some(found) = core.strip_suffix(suffix).and_then(|rest| sided(rest, left)) {
            return Some(found);
        }
    }
    None
}

/// The joint that plays each role in a skeleton. Limbs, hips, neck and head
/// are found by name. The spine is found by position: the joints between
/// the hips and the neck become `spine`, `spine1` and `spine2` from the
/// bottom up, whatever they are called.
pub fn roles(skeleton: &Skeleton) -> BTreeMap<&'static str, usize> {
    let mut map = BTreeMap::new();
    for (i, joint) in skeleton.joints.iter().enumerate() {
        if let Some(role) = role(&joint.name) {
            map.entry(role).or_insert(i);
        }
    }
    if let (Some(&hips), Some(&neck)) = (map.get("hips"), map.get("neck").or(map.get("head"))) {
        let mut chain = Vec::new();
        let mut at = skeleton.joints[neck].parent;
        while let Some(joint) = at.map(|p| p as usize) {
            if joint == hips {
                break;
            }
            chain.push(joint);
            at = skeleton.joints[joint].parent;
        }
        if at.is_some() && !chain.is_empty() {
            chain.reverse();
            for role in ["spine", "spine1", "spine2"] {
                map.remove(role);
            }
            map.insert("spine", chain[0]);
            if chain.len() >= 2 {
                map.insert("spine2", chain[chain.len() - 1]);
            }
            if chain.len() >= 3 {
                map.insert("spine1", chain[1]);
            }
        }
    }
    map
}

/// The joint with this name or, failing that, this role.
pub fn find_joint(skeleton: &Skeleton, name: &str) -> Option<usize> {
    skeleton
        .joint_index(name)
        .or_else(|| roles(skeleton).get(name).copied())
}

/// Like [`find_joint`], with an error that lists what the skeleton has.
pub fn require_joint(skeleton: &Skeleton, name: &str) -> Result<usize, String> {
    find_joint(skeleton, name).ok_or_else(|| {
        let names: Vec<&str> = skeleton.joints.iter().map(|j| j.name.as_str()).collect();
        format!("the skeleton has no joint `{name}`; it has: {}", names.join(", "))
    })
}

/// World rotations of the rest pose.
fn rest_world(skeleton: &Skeleton) -> (Vec<Vec3>, Vec<Quat>) {
    world_transforms(skeleton, &crate::pose::rest_pose(skeleton))
}

/// Which source joint drives each target joint: same name first, then same role.
pub fn joint_map(source: &Skeleton, target: &Skeleton) -> Vec<Option<usize>> {
    let (source_roles, target_roles) = (roles(source), roles(target));
    let by_joint: BTreeMap<usize, &str> = target_roles.iter().map(|(role, joint)| (*joint, *role)).collect();
    (0..target.joints.len())
        .map(|i| {
            by_joint
                .get(&i)
                .and_then(|role| source_roles.get(role).copied())
                .or_else(|| source.joint_index(&target.joints[i].name))
        })
        .collect()
}

/// Moves one pose from `source` to `target`. Each mapped joint turns as far
/// from its rest direction, in world space, as the source joint does, so
/// the skeletons may have different joint axes and proportions but should
/// rest in the same stance (both T-pose, say). The root translation is
/// scaled by the ratio of hip heights. Unmapped joints follow their parent.
pub fn retarget_pose(source: &Skeleton, target: &Skeleton, map: &[Option<usize>], pose: &Pose) -> Pose {
    let (source_rest_p, source_rest_r) = rest_world(source);
    let (target_rest_p, target_rest_r) = rest_world(target);
    let (source_p, source_r) = world_transforms(source, pose);
    let mut out = crate::pose::rest_pose(target);
    let mut world: Vec<Quat> = Vec::with_capacity(target.joints.len());
    let mut delta: Vec<Quat> = Vec::with_capacity(target.joints.len());
    for (i, joint) in target.joints.iter().enumerate() {
        let parent = joint.parent.map(|p| p as usize);
        let d = match map[i] {
            Some(s) => source_r[s] * source_rest_r[s].inverse(),
            None => parent.map_or(Quat::IDENTITY, |p| delta[p]),
        };
        let w = (d * target_rest_r[i]).normalize();
        out.local[i].rotation = match parent {
            Some(p) => (world[p].inverse() * w).normalize(),
            None => w,
        };
        if let (None, Some(s)) = (parent, map[i]) {
            // Height above the ground scales with the size of the figure.
            let scale = if source_rest_p[s].y.abs() > 1e-4 {
                target_rest_p[i].y / source_rest_p[s].y
            } else {
                1.0
            };
            out.local[i].translation = target_rest_p[i] + (source_p[s] - source_rest_p[s]) * scale;
        }
        world.push(w);
        delta.push(d);
    }
    out
}

/// Moves a clip made for `source` onto `target`, baked at `fps` keys per second.
pub fn retarget(clip: &Clip, source: &Skeleton, target: &Skeleton, fps: f32) -> Clip {
    let map = joint_map(source, target);
    let mut out = bake(target, &clip.name, clip.duration, clip.looped, fps, |t| {
        retarget_pose(source, target, &map, &sample_clip(clip, source, t))
    });
    // Tracks for joints outside the target skeleton (a held prop, say) ride along.
    out.tracks.extend(
        clip.tracks
            .iter()
            .filter(|t| source.joint_index(&t.joint).is_none() && target.joint_index(&t.joint).is_none())
            .cloned(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procedural::{WalkSettings, humanoid, walk_clip};
    use wurld_core::{Joint, Trs};

    #[test]
    fn names_from_many_rigs_have_roles() {
        for (name, expected) in [
            ("Pelvis", Some("hips")),
            ("mixamorig:Hips", Some("hips")),
            ("L Thigh", Some("l_thigh")),
            ("Bip01 R Calf", Some("r_calf")),
            ("LeftUpLeg", Some("l_thigh")),
            ("RightForeArm", Some("r_forearm")),
            ("LeftArm", Some("l_upper_arm")),
            ("R UpperArm", Some("r_upper_arm")),
            ("L Toe0", Some("l_toe")),
            ("RightToeBase", Some("r_toe")),
            ("thigh.L", Some("l_thigh")),
            ("l_hand", Some("l_hand")),
            ("L Finger01", None),
            ("LeftHandIndex1", None),
            ("Head", Some("head")),
        ] {
            assert_eq!(role(name), expected, "{name}");
        }
    }

    /// The humanoid with other names, other joint axes and half the size.
    fn odd_copy(source: &Skeleton) -> Skeleton {
        let twist = Quat::from_rotation_y(1.0);
        let (positions, _) = rest_world(source);
        Skeleton {
            joints: source
                .joints
                .iter()
                .enumerate()
                .map(|(i, j)| {
                    let parent_position = j.parent.map_or(Vec3::ZERO, |p| positions[p as usize]);
                    let offset = (positions[i] - parent_position) * 0.5;
                    Joint {
                        name: format!("mixamorig:{}", mixamo(&j.name)),
                        parent: j.parent,
                        // Every joint is turned about Y relative to the world, so
                        // locals are the offset seen from a turned parent.
                        rest: Trs {
                            translation: if j.parent.is_some() {
                                twist.inverse() * offset
                            } else {
                                offset
                            },
                            rotation: if j.parent.is_some() { Quat::IDENTITY } else { twist },
                            scale: Vec3::ONE,
                        },
                    }
                })
                .collect(),
        }
    }

    fn mixamo(role: &str) -> String {
        let (side, core) = match role.split_once('_') {
            Some(("l", core)) => ("Left", core),
            Some(("r", core)) => ("Right", core),
            _ => ("", role),
        };
        let core = match core {
            "thigh" => "UpLeg",
            "calf" => "Leg",
            "foot" => "Foot",
            "toe" => "ToeBase",
            "clavicle" => "Shoulder",
            "upper_arm" => "Arm",
            "forearm" => "ForeArm",
            "hand" => "Hand",
            "hips" => "Hips",
            "spine" => "Spine",
            "spine1" => "Spine1",
            "spine2" => "Spine2",
            "neck" => "Neck",
            "head" => "Head",
            other => other,
        };
        format!("{side}{core}")
    }

    #[test]
    fn retargeted_walk_keeps_its_shape_at_half_size() {
        let source = humanoid(1.8);
        let target = odd_copy(&source);
        assert_eq!(roles(&target).len(), roles(&source).len());
        let clip = walk_clip(&source, &WalkSettings::default());
        let moved = retarget(&clip, &source, &target, 30.0);
        assert_eq!((moved.duration, moved.looped), (clip.duration, clip.looped));
        for time in [0.0, 0.3, 0.71] {
            let (a, _) = world_transforms(&source, &sample_clip(&clip, &source, time));
            let (b, _) = world_transforms(&target, &sample_clip(&moved, &target, time));
            for (i, joint) in source.joints.iter().enumerate() {
                assert!(
                    (a[i] * 0.5 - b[i]).length() < 0.01,
                    "{} at {time}: {} against {}",
                    joint.name,
                    a[i] * 0.5,
                    b[i]
                );
            }
        }
    }
}
