//! Operations on whole clips: baking, blending, layering, retiming and root
//! motion. They return new clips, so in a graph they cook once and are
//! shared by every frame that samples them.

use crate::pose::{add_layer, blend_masked, clip_time, rest_pose, sample_clip};
use wurld_core::{Clip, Pose, Skeleton, Track, Trs, Vec3};

/// Keys per second that baked clips use unless told otherwise.
pub const BAKE_FPS: f32 = 30.0;

/// Makes a clip with a key for every joint at `fps` keys per second by
/// asking `pose_at` for the pose at each key time. A looped clip ends on a
/// key at `duration`; make `pose_at(duration)` equal `pose_at(0)` (apart from
/// root travel) for a seamless loop.
pub fn bake(
    skeleton: &Skeleton,
    name: &str,
    duration: f32,
    looped: bool,
    fps: f32,
    mut pose_at: impl FnMut(f32) -> Pose,
) -> Clip {
    let duration = duration.max(0.0);
    let steps = ((duration * fps.max(1.0)).round() as usize).max(1);
    let keys = if duration > 0.0 { steps + 1 } else { 1 };
    let times: Vec<f32> = (0..keys).map(|k| duration * k as f32 / steps as f32).collect();
    let poses: Vec<Pose> = times.iter().map(|&t| pose_at(t)).collect();
    let tracks = skeleton
        .joints
        .iter()
        .enumerate()
        .map(|(j, joint)| {
            let moves = |get: fn(&Trs) -> Vec3| poses.iter().any(|p| get(&p.local[j]) != get(&joint.rest));
            Track {
                joint: joint.name.clone(),
                times: times.clone(),
                // Most joints only rotate; leave the other channels out.
                translations: if moves(|t| t.translation) {
                    poses.iter().map(|p| p.local[j].translation).collect()
                } else {
                    Vec::new()
                },
                rotations: poses.iter().map(|p| p.local[j].rotation).collect(),
                scales: if moves(|t| t.scale) {
                    poses.iter().map(|p| p.local[j].scale).collect()
                } else {
                    Vec::new()
                },
            }
        })
        .collect();
    Clip {
        name: name.to_owned(),
        duration,
        looped,
        tracks,
    }
}

/// A clip that holds one pose.
pub fn pose_clip(skeleton: &Skeleton, name: &str, pose: &Pose) -> Clip {
    bake(skeleton, name, 0.0, false, BAKE_FPS, |_| pose.clone())
}

/// The index of the root joint the clip moves: the first joint without a parent.
pub fn root_joint(skeleton: &Skeleton) -> Option<usize> {
    skeleton.joints.iter().position(|j| j.parent.is_none())
}

/// How far the root travels over one play of the clip. A walk made on the
/// spot gives zero; a walk with root motion gives one stride forward.
pub fn root_travel(clip: &Clip, skeleton: &Skeleton) -> Vec3 {
    let Some(root) = root_joint(skeleton) else {
        return Vec3::ZERO;
    };
    let name = &skeleton.joints[root].name;
    match clip.tracks.iter().find(|t| &t.joint == name) {
        Some(track) if track.translations.len() >= 2 => {
            let travel = *track.translations.last().expect("has keys") - track.translations[0];
            Vec3::new(travel.x, 0.0, travel.z)
        }
        _ => Vec3::ZERO,
    }
}

/// The speed over the ground, in metres per second, that the clip was made for.
pub fn natural_speed(clip: &Clip, skeleton: &Skeleton) -> f32 {
    if clip.duration > 0.0 {
        root_travel(clip, skeleton).length() / clip.duration
    } else {
        0.0
    }
}

/// The pose at `time` with root motion carried across loops: after each
/// play of a looped clip the figure has moved on by [`root_travel`], instead
/// of snapping back as [`sample_clip`] does.
pub fn sample_with_root_motion(clip: &Clip, skeleton: &Skeleton, time: f32) -> Pose {
    let mut pose = sample_clip(clip, skeleton, time);
    if clip.looped
        && clip.duration > 0.0
        && let Some(root) = root_joint(skeleton)
    {
        let loops = (time / clip.duration).floor();
        pose.local[root].translation += root_travel(clip, skeleton) * loops;
    }
    pose
}

/// The pose at `time` with the steady root travel taken out, so the figure
/// moves on the spot: what [`in_place`] gives, without making a new clip.
pub fn sample_in_place(clip: &Clip, skeleton: &Skeleton, time: f32) -> Pose {
    let mut pose = sample_clip(clip, skeleton, time);
    if clip.duration > 0.0
        && let Some(root) = root_joint(skeleton)
    {
        pose.local[root].translation -= root_travel(clip, skeleton) * (clip_time(clip, time) / clip.duration);
    }
    pose
}

/// What happens to a clip's root motion when it is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootMotion {
    /// The figure travels, and keeps travelling across loops.
    Carry,
    /// The figure travels within one play and snaps back when a loop restarts.
    Loop,
    /// The figure stays on the spot.
    InPlace,
}

impl RootMotion {
    pub const NAMES: [&'static str; 3] = ["carry", "in_place", "loop"];

    pub fn from_name(name: &str) -> Self {
        match name {
            "in_place" => RootMotion::InPlace,
            "loop" => RootMotion::Loop,
            _ => RootMotion::Carry,
        }
    }

    /// The pose of a clip at `time` under this treatment.
    pub fn sample(self, clip: &Clip, skeleton: &Skeleton, time: f32) -> Pose {
        match self {
            RootMotion::Carry => sample_with_root_motion(clip, skeleton, time),
            RootMotion::Loop => sample_clip(clip, skeleton, time),
            RootMotion::InPlace => sample_in_place(clip, skeleton, time),
        }
    }
}

/// How [`in_place`] treats the root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InPlace {
    /// Remove the steady travel but keep the sway and bounce around it.
    Travel,
    /// Pin the root's horizontal position to where the clip starts.
    Pin,
}

/// Removes root motion, so the figure moves on the spot and something else
/// (a path, a crowd) decides where it goes.
pub fn in_place(clip: &Clip, skeleton: &Skeleton, mode: InPlace) -> Clip {
    let mut out = clip.clone();
    let Some(root) = root_joint(skeleton) else {
        return out;
    };
    let travel = root_travel(clip, skeleton);
    let name = &skeleton.joints[root].name;
    if let Some(track) = out.tracks.iter_mut().find(|t| &t.joint == name) {
        let Some(&first) = track.translations.first() else {
            return out;
        };
        for (translation, &time) in track.translations.iter_mut().zip(&track.times) {
            match mode {
                InPlace::Travel if clip.duration > 0.0 => *translation -= travel * (time / clip.duration),
                InPlace::Travel => {}
                InPlace::Pin => (translation.x, translation.z) = (first.x, first.z),
            }
        }
    }
    out
}

/// Blends two clips: `weight` of 0 is `a`, 1 is `b`. With `sync` the clips
/// are stretched to a common length first, so a walk and a run blend stride
/// for stride into a jog; root travel blends with them. Without it both play
/// at their own speed and the result is as long as the longer one.
pub fn blend_clips(a: &Clip, b: &Clip, skeleton: &Skeleton, weight: f32, sync: bool, fps: f32) -> Clip {
    let weight = weight.clamp(0.0, 1.0);
    let weights = vec![weight; skeleton.joints.len()];
    let duration = if sync {
        a.duration + (b.duration - a.duration) * weight
    } else {
        a.duration.max(b.duration)
    };
    let looped = a.looped && b.looped;
    let name = format!("{}+{}", a.name, b.name);
    bake(skeleton, &name, duration, looped, fps, |t| {
        let (ta, tb) = if sync && duration > 0.0 {
            (t / duration * a.duration, t / duration * b.duration)
        } else {
            (t, t)
        };
        blend_masked(
            &sample_at_end(a, skeleton, ta),
            &sample_at_end(b, skeleton, tb),
            &weights,
        )
    })
}

/// Like [`sample_clip`], except that the very end of a looped clip is its
/// last key rather than its first, so baked loops keep their root travel.
fn sample_at_end(clip: &Clip, skeleton: &Skeleton, time: f32) -> Pose {
    if clip.looped && time >= clip.duration && time < clip.duration * 2.0 {
        let mut pose = sample_clip(clip, skeleton, time - clip.duration);
        if let Some(root) = root_joint(skeleton) {
            pose.local[root].translation += root_travel(clip, skeleton);
        }
        pose
    } else {
        sample_with_root_motion(clip, skeleton, time)
    }
}

/// Puts `layer` over `base` on the joints where `mask` is above zero. With
/// `additive` the layer's difference from the rest pose is added (breathing
/// over a walk); otherwise the layer replaces the base there (a wave of the
/// arm over a walk). The result has the length and root motion of `base`.
pub fn layer_clips(
    base: &Clip,
    layer: &Clip,
    skeleton: &Skeleton,
    mask: &[f32],
    weight: f32,
    additive: bool,
    fps: f32,
) -> Clip {
    let weights: Vec<f32> = mask.iter().map(|m| m * weight.clamp(0.0, 1.0)).collect();
    let rest = rest_pose(skeleton);
    bake(skeleton, &base.name, base.duration, base.looped, fps, |t| {
        let (under, over) = (sample_at_end(base, skeleton, t), sample_clip(layer, skeleton, t));
        if additive {
            add_layer(&under, &over, &rest, &weights)
        } else {
            let mut pose = blend_masked(&under, &over, &weights);
            // The base keeps the root's place in the world.
            if let Some(root) = root_joint(skeleton) {
                pose.local[root].translation = under.local[root].translation;
            }
            pose
        }
    })
}

/// Which piece of a clip [`retime`] takes and how it replays it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Retime {
    /// Seconds into the clip where the piece starts.
    pub start: f32,
    /// Seconds into the clip where it ends; 0 or less means the clip's end.
    pub end: f32,
    /// How many times faster it plays.
    pub speed: f32,
    pub reverse: bool,
    pub looped: bool,
}

impl Default for Retime {
    fn default() -> Self {
        Self {
            start: 0.0,
            end: 0.0,
            speed: 1.0,
            reverse: false,
            looped: false,
        }
    }
}

/// A piece of a clip, replayed at another speed.
pub fn retime(clip: &Clip, skeleton: &Skeleton, how: &Retime, fps: f32) -> Clip {
    let end = if how.end <= 0.0 {
        clip.duration
    } else {
        how.end.min(clip.duration)
    };
    let start = how.start.clamp(0.0, end);
    let speed = if how.speed.abs() < 1e-4 { 1.0 } else { how.speed.abs() };
    let duration = (end - start) / speed;
    // Hold the ends rather than wrapping, so a trimmed loop keeps its last key.
    let held = Clip {
        looped: false,
        ..clip.clone()
    };
    bake(skeleton, &clip.name, duration, how.looped, fps, |t| {
        let source = if how.reverse {
            end - t * speed
        } else {
            start + t * speed
        };
        sample_clip(&held, skeleton, source.clamp(start, end))
    })
}

/// Applies `change` to the pose at every key of a clip: how IK, look-at and
/// foot planting are run over a whole clip. `change` gets the pose and its time.
pub fn map_poses(clip: &Clip, skeleton: &Skeleton, fps: f32, mut change: impl FnMut(&mut Pose, f32)) -> Clip {
    let mut out = bake(skeleton, &clip.name, clip.duration, clip.looped, fps, |t| {
        let mut pose = sample_at_end(clip, skeleton, t);
        change(&mut pose, t);
        pose
    });
    out.tracks.extend(
        clip.tracks
            .iter()
            .filter(|t| skeleton.joint_index(&t.joint).is_none())
            .cloned(),
    );
    out
}

/// Where a looped clip is after `time` seconds, as a fraction of one play.
pub fn phase(clip: &Clip, time: f32) -> f32 {
    if clip.duration > 0.0 {
        clip_time(clip, time) / clip.duration
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::tests::{arm, bend_clip};
    use crate::pose::world_transforms;
    use crate::procedural::{RunSettings, WalkSettings, humanoid, run_clip, walk_clip};
    use wurld_core::Quat;

    #[test]
    fn baking_reproduces_a_clip() {
        let (skeleton, clip) = (arm(), bend_clip());
        let baked = bake(&skeleton, "baked", clip.duration, false, 30.0, |t| {
            sample_clip(&clip, &skeleton, t)
        });
        assert_eq!(baked.tracks.len(), 3);
        assert_eq!(baked.tracks[1].times.len(), 61);
        assert!(
            baked.tracks[1].translations.is_empty(),
            "joints that only rotate have no translation keys"
        );
        for time in [0.0, 0.37, 1.0, 2.0] {
            let (a, b) = (
                sample_clip(&clip, &skeleton, time),
                sample_clip(&baked, &skeleton, time),
            );
            assert!(a.local[1].rotation.angle_between(b.local[1].rotation) < 1e-3);
        }
        let still = pose_clip(&skeleton, "still", &sample_clip(&clip, &skeleton, 2.0));
        assert_eq!(still.duration, 0.0);
        assert!(
            sample_clip(&still, &skeleton, 5.0).local[1]
                .rotation
                .angle_between(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
                < 1e-5
        );
    }

    #[test]
    fn root_motion_travels_and_can_be_removed() {
        let skeleton = humanoid(1.8);
        let settings = WalkSettings::default();
        let walk = walk_clip(&skeleton, &settings);
        let speed = natural_speed(&walk, &skeleton);
        assert!((speed - settings.speed).abs() < 0.01, "{speed}");
        let hips = |clip: &Clip, time: f32| sample_with_root_motion(clip, &skeleton, time).local[0].translation;
        // Three and a half cycles in, the figure has walked speed x time.
        let time = walk.duration * 3.5;
        assert!((hips(&walk, time).z - speed * time).abs() < 0.05);
        // Carried root motion is continuous across the loop.
        let step = hips(&walk, walk.duration + 0.001) - hips(&walk, walk.duration - 0.001);
        assert!(step.length() < 0.01, "{step}");
        let still = in_place(&walk, &skeleton, InPlace::Travel);
        assert_eq!(natural_speed(&still, &skeleton), 0.0);
        assert!(hips(&still, time).z.abs() < 0.05);
        assert!(
            (hips(&still, 0.3).y - hips(&walk, 0.3).y).abs() < 1e-6,
            "the bounce stays"
        );
        let spot = sample_in_place(&walk, &skeleton, 0.7);
        assert!((spot.local[0].translation - hips(&still, 0.7)).length() < 1e-4);
        assert_eq!(RootMotion::from_name("in_place").sample(&walk, &skeleton, 0.7), spot);
        let pinned = in_place(&walk, &skeleton, InPlace::Pin);
        assert_eq!(hips(&pinned, 0.4).x, hips(&pinned, 0.0).x);
    }

    #[test]
    fn walk_and_run_blend_into_a_jog() {
        let skeleton = humanoid(1.8);
        let walk = walk_clip(&skeleton, &WalkSettings::default());
        let run = run_clip(&skeleton, &RunSettings::default());
        let jog = blend_clips(&walk, &run, &skeleton, 0.5, true, 30.0);
        assert!(jog.looped);
        assert!((jog.duration - (walk.duration + run.duration) / 2.0).abs() < 1e-5);
        let (slow, fast, between) = (
            natural_speed(&walk, &skeleton),
            natural_speed(&run, &skeleton),
            natural_speed(&jog, &skeleton),
        );
        assert!(slow < between && between < fast, "{slow} {between} {fast}");
        assert_eq!(
            blend_clips(&walk, &run, &skeleton, 0.0, true, 30.0).duration,
            walk.duration
        );
    }

    #[test]
    fn layers_replace_or_add_on_masked_joints() {
        let skeleton = humanoid(1.8);
        let walk = walk_clip(&skeleton, &WalkSettings::default());
        // A layer that raises the left arm.
        let mut raised = rest_pose(&skeleton);
        let arm = skeleton.joint_index("l_upper_arm").unwrap();
        raised.local[arm].rotation = Quat::from_rotation_z(1.0);
        let wave = pose_clip(&skeleton, "raise", &raised);
        let mask = crate::pose::joint_mask(&skeleton, &["l_clavicle"]);
        let layered = layer_clips(&walk, &wave, &skeleton, &mask, 1.0, false, 30.0);
        let (a, b) = (
            sample_clip(&walk, &skeleton, 0.4),
            sample_clip(&layered, &skeleton, 0.4),
        );
        assert!(b.local[arm].rotation.angle_between(Quat::from_rotation_z(1.0)) < 1e-3);
        let leg = skeleton.joint_index("r_thigh").unwrap();
        assert!(
            a.local[leg].rotation.angle_between(b.local[leg].rotation) < 1e-3,
            "legs keep walking"
        );
        assert_eq!(natural_speed(&layered, &skeleton), natural_speed(&walk, &skeleton));
        let added = layer_clips(&walk, &wave, &skeleton, &mask, 1.0, true, 30.0);
        let c = sample_clip(&added, &skeleton, 0.4);
        assert!(
            c.local[arm]
                .rotation
                .angle_between(a.local[arm].rotation * Quat::from_rotation_z(1.0))
                < 1e-3
        );
    }

    #[test]
    fn retime_trims_speeds_and_reverses() {
        let (skeleton, clip) = (arm(), bend_clip());
        let end = |clip: &Clip, time: f32| world_transforms(&skeleton, &sample_clip(clip, &skeleton, time)).0[2];
        let fast = retime(
            &clip,
            &skeleton,
            &Retime {
                speed: 2.0,
                ..Default::default()
            },
            30.0,
        );
        assert_eq!(fast.duration, 1.0);
        assert!((end(&fast, 0.5) - end(&clip, 1.0)).length() < 1e-3);
        let back = retime(
            &clip,
            &skeleton,
            &Retime {
                start: 1.0,
                end: 2.0,
                reverse: true,
                ..Default::default()
            },
            30.0,
        );
        assert_eq!(back.duration, 1.0);
        assert!((end(&back, 0.0) - end(&clip, 2.0)).length() < 1e-3);
        assert!((end(&back, 1.0) - end(&clip, 1.0)).length() < 1e-3);
        assert_eq!(phase(&fast, 0.25), 0.25);
    }
}
