//! Sampling and combining poses.

use wurld_core::{Clip, Mat4, Pose, Skeleton};

/// The pose of `skeleton` at `time` seconds into `clip`. Joints without a
/// track keep their rest transform. Looped clips wrap; others hold their ends.
pub fn sample_clip(_clip: &Clip, _skeleton: &Skeleton, _time: f32) -> Pose {
    todo!("wurld-anim: sample_clip")
}

/// Blends two poses of the same skeleton: `t` of 0 is `a`, 1 is `b`.
pub fn blend(_a: &Pose, _b: &Pose, _t: f32) -> Pose {
    todo!("wurld-anim: blend")
}

/// The joint-to-world matrix of every joint, in joint order.
pub fn world_matrices(_skeleton: &Skeleton, _pose: &Pose) -> Vec<Mat4> {
    todo!("wurld-anim: world_matrices")
}
