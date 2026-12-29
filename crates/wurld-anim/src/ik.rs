//! Inverse kinematics.

use wurld_core::{Quat, Vec3};

/// Solves a two-bone chain (shoulder, elbow, wrist) so the end reaches
/// `target`, bending towards `pole`. Positions are in one space; the result
/// is the world rotation to apply at the root and at the middle joint.
pub fn two_bone(_root: Vec3, _middle: Vec3, _end: Vec3, _target: Vec3, _pole: Vec3) -> (Quat, Quat) {
    todo!("wurld-anim: two_bone IK")
}
