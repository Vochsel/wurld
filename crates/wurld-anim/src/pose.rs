//! Sampling and combining poses.
//!
//! A [`Pose`] holds one local transform per joint. Everything here is a pure
//! function of its arguments, so a pose at a time is the same whether the
//! film is played or a frame is cooked on its own.

use wurld_core::{Clip, Mat4, Pose, Quat, Skeleton, Track, Trs, Vec3};

/// The rest pose of a skeleton.
pub fn rest_pose(skeleton: &Skeleton) -> Pose {
    Pose {
        local: skeleton.joints.iter().map(|j| j.rest).collect(),
    }
}

/// Interpolates two rotations along the shorter arc and renormalises. It is
/// cheaper than a slerp and equal to it for the small steps between keys.
pub fn nlerp(a: Quat, b: Quat, t: f32) -> Quat {
    let b = if a.dot(b) < 0.0 { -b } else { b };
    let q = a * (1.0 - t) + b * t;
    let length = q.length();
    if length > 1e-8 { q / length } else { a }
}

/// Interpolates two transforms.
pub fn mix(a: &Trs, b: &Trs, t: f32) -> Trs {
    Trs {
        translation: a.translation.lerp(b.translation, t),
        rotation: nlerp(a.rotation, b.rotation, t),
        scale: a.scale.lerp(b.scale, t),
    }
}

/// The time inside a clip that `time` maps to: looped clips wrap, others
/// hold their first and last key.
pub fn clip_time(clip: &Clip, time: f32) -> f32 {
    if clip.duration <= 0.0 {
        0.0
    } else if clip.looped {
        time.rem_euclid(clip.duration)
    } else {
        time.clamp(0.0, clip.duration)
    }
}

/// The value of one track at `time`, starting from `rest` for the channels
/// the track does not animate.
pub fn sample_track(track: &Track, time: f32, rest: Trs) -> Trs {
    let n = track.times.len();
    if n == 0 {
        return rest;
    }
    // The segment [i, i + 1] that contains the time.
    let i = track.times.partition_point(|&t| t <= time).clamp(1, n.max(2) - 1) - 1;
    let j = (i + 1).min(n - 1);
    let span = track.times[j] - track.times[i];
    let t = if span > 0.0 {
        ((time - track.times[i]) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut out = rest;
    if track.translations.len() == n {
        out.translation = track.translations[i].lerp(track.translations[j], t);
    }
    if track.rotations.len() == n {
        out.rotation = nlerp(track.rotations[i], track.rotations[j], t);
    }
    if track.scales.len() == n {
        out.scale = track.scales[i].lerp(track.scales[j], t);
    }
    out
}

/// The pose of `skeleton` at `time` seconds into `clip`. Joints without a
/// track keep their rest transform. Looped clips wrap; others hold their ends.
pub fn sample_clip(clip: &Clip, skeleton: &Skeleton, time: f32) -> Pose {
    let time = clip_time(clip, time);
    let mut pose = rest_pose(skeleton);
    for track in &clip.tracks {
        if let Some(joint) = skeleton.joint_index(&track.joint) {
            pose.local[joint] = sample_track(track, time, pose.local[joint]);
        }
    }
    pose
}

/// Blends two poses of the same skeleton: `t` of 0 is `a`, 1 is `b`.
pub fn blend(a: &Pose, b: &Pose, t: f32) -> Pose {
    Pose {
        local: a.local.iter().zip(&b.local).map(|(a, b)| mix(a, b, t)).collect(),
    }
}

/// Blends with a weight per joint, as made by [`joint_mask`].
pub fn blend_masked(a: &Pose, b: &Pose, weights: &[f32]) -> Pose {
    Pose {
        local: a
            .local
            .iter()
            .zip(&b.local)
            .enumerate()
            .map(|(i, (a, b))| mix(a, b, weights.get(i).copied().unwrap_or(0.0)))
            .collect(),
    }
}

/// Adds the difference between `layer` and `reference` on top of `base`:
/// how a breathing or flinch layer is applied without replacing the motion
/// underneath.
pub fn add_layer(base: &Pose, layer: &Pose, reference: &Pose, weights: &[f32]) -> Pose {
    let mut out = base.clone();
    for (i, local) in out.local.iter_mut().enumerate() {
        let w = weights.get(i).copied().unwrap_or(0.0);
        if w <= 0.0 {
            continue;
        }
        let (l, r) = (&layer.local[i], &reference.local[i]);
        let delta = nlerp(Quat::IDENTITY, r.rotation.inverse() * l.rotation, w);
        local.rotation = (local.rotation * delta).normalize();
        local.translation += (l.translation - r.translation) * w;
        local.scale *= Vec3::ONE.lerp(l.scale / r.scale, w);
    }
    out
}

/// A weight per joint: 1 for the named joints and everything below them, 0
/// elsewhere. A name may be a joint name or a role such as `spine2`
/// (see [`crate::retarget::role`]). An empty list selects every joint.
pub fn joint_mask(skeleton: &Skeleton, roots: &[&str]) -> Vec<f32> {
    if roots.is_empty() {
        return vec![1.0; skeleton.joints.len()];
    }
    let mut mask = vec![0.0; skeleton.joints.len()];
    for (i, joint) in skeleton.joints.iter().enumerate() {
        let named = roots
            .iter()
            .any(|r| joint.name == *r || crate::retarget::role(&joint.name) == Some(*r));
        let inherited = joint.parent.is_some_and(|p| mask[p as usize] > 0.0);
        if named || inherited {
            mask[i] = 1.0;
        }
    }
    mask
}

/// The joint-to-world matrix of every joint, in joint order.
pub fn world_matrices(skeleton: &Skeleton, pose: &Pose) -> Vec<Mat4> {
    let mut world: Vec<Mat4> = Vec::with_capacity(skeleton.joints.len());
    for (joint, local) in skeleton.joints.iter().zip(&pose.local) {
        let local = local.to_mat4();
        world.push(match joint.parent {
            Some(parent) => world[parent as usize] * local,
            None => local,
        });
    }
    world
}

/// World position and rotation of every joint, ignoring scale. This is what
/// the IK solvers work in.
pub fn world_transforms(skeleton: &Skeleton, pose: &Pose) -> (Vec<Vec3>, Vec<Quat>) {
    let n = skeleton.joints.len();
    let (mut positions, mut rotations) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for (joint, local) in skeleton.joints.iter().zip(&pose.local) {
        match joint.parent {
            Some(parent) => {
                let (p, r): (Vec3, Quat) = (positions[parent as usize], rotations[parent as usize]);
                positions.push(p + r * local.translation);
                rotations.push((r * local.rotation).normalize());
            }
            None => {
                positions.push(local.translation);
                rotations.push(local.rotation);
            }
        }
    }
    (positions, rotations)
}

/// Sets the world rotation of one joint by changing its local rotation.
/// `rotations` are the current world rotations, which are updated for the
/// joint itself but not for its children.
pub fn set_world_rotation(skeleton: &Skeleton, pose: &mut Pose, rotations: &mut [Quat], joint: usize, world: Quat) {
    let parent = skeleton.joints[joint]
        .parent
        .map_or(Quat::IDENTITY, |p| rotations[p as usize]);
    pose.local[joint].rotation = (parent.inverse() * world).normalize();
    rotations[joint] = world;
}

/// The indices of a joint's children.
pub fn children(skeleton: &Skeleton, joint: usize) -> Vec<usize> {
    (0..skeleton.joints.len())
        .filter(|&i| skeleton.joints[i].parent == Some(joint as u32))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use wurld_core::Joint;

    /// A three-joint arm along +X: root at the origin, each bone 1 m long.
    pub fn arm() -> Skeleton {
        let joint = |name: &str, parent: Option<u32>, x: f32| Joint {
            name: name.into(),
            parent,
            rest: Trs {
                translation: Vec3::new(x, 0.0, 0.0),
                ..Trs::IDENTITY
            },
        };
        Skeleton {
            joints: vec![
                joint("root", None, 0.0),
                joint("mid", Some(0), 1.0),
                joint("end", Some(1), 1.0),
            ],
        }
    }

    pub fn bend_clip() -> Clip {
        Clip {
            name: "bend".into(),
            duration: 2.0,
            looped: false,
            tracks: vec![Track {
                joint: "mid".into(),
                times: vec![0.0, 2.0],
                rotations: vec![Quat::IDENTITY, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)],
                ..Default::default()
            }],
        }
    }

    #[test]
    fn samples_hold_ends_and_wrap() {
        let (skeleton, mut clip) = (arm(), bend_clip());
        let end = |pose: &Pose| world_matrices(&skeleton, pose)[2].transform_point3(Vec3::ZERO);
        assert!((end(&sample_clip(&clip, &skeleton, 0.0)) - Vec3::new(2.0, 0.0, 0.0)).length() < 1e-5);
        assert!((end(&sample_clip(&clip, &skeleton, 2.0)) - Vec3::new(1.0, 1.0, 0.0)).length() < 1e-5);
        assert_eq!(sample_clip(&clip, &skeleton, 9.0), sample_clip(&clip, &skeleton, 2.0));
        assert_eq!(sample_clip(&clip, &skeleton, -1.0), sample_clip(&clip, &skeleton, 0.0));
        let half = end(&sample_clip(&clip, &skeleton, 1.0));
        assert!(
            (half - Vec3::new(1.0 + 0.5f32.sqrt(), 0.5f32.sqrt(), 0.0)).length() < 1e-4,
            "{half}"
        );
        clip.looped = true;
        assert_eq!(sample_clip(&clip, &skeleton, 2.5), sample_clip(&clip, &skeleton, 0.5));
        // A joint without a track keeps its rest transform.
        assert_eq!(sample_clip(&clip, &skeleton, 1.0).local[2], skeleton.joints[2].rest);
    }

    #[test]
    fn blends_masks_and_layers() {
        let (skeleton, clip) = (arm(), bend_clip());
        let (a, b) = (rest_pose(&skeleton), sample_clip(&clip, &skeleton, 2.0));
        assert_eq!(blend(&a, &b, 0.0), a);
        let half = blend(&a, &b, 0.5);
        assert!(
            half.local[1]
                .rotation
                .angle_between(Quat::from_rotation_z(std::f32::consts::FRAC_PI_4))
                < 1e-4
        );
        assert_eq!(joint_mask(&skeleton, &["mid"]), vec![0.0, 1.0, 1.0]);
        assert_eq!(joint_mask(&skeleton, &[]), vec![1.0; 3]);
        assert_eq!(
            blend_masked(&a, &b, &[0.0, 0.0, 1.0]),
            a,
            "only the end joint is taken, and it does not move"
        );
        // Layering the bend on top of itself doubles it.
        let doubled = add_layer(&b, &b, &a, &[1.0; 3]);
        assert!(
            doubled.local[1]
                .rotation
                .angle_between(Quat::from_rotation_z(std::f32::consts::PI))
                < 1e-4
        );
    }

    #[test]
    fn world_transforms_match_matrices() {
        let (skeleton, clip) = (arm(), bend_clip());
        let pose = sample_clip(&clip, &skeleton, 1.3);
        let matrices = world_matrices(&skeleton, &pose);
        let (positions, rotations) = world_transforms(&skeleton, &pose);
        for i in 0..3 {
            assert!((matrices[i].transform_point3(Vec3::ZERO) - positions[i]).length() < 1e-5);
            assert!((matrices[i].transform_vector3(Vec3::X) - rotations[i] * Vec3::X).length() < 1e-5);
        }
        assert_eq!(children(&skeleton, 0), vec![1]);
    }
}
