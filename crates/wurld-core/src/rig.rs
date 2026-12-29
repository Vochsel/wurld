//! Plain data for skeletal animation. The algorithms (sampling, blending,
//! skinning, IK) are in `wurld-anim`; the types are here so graph values and
//! scenes can carry them without depending on that crate.
//!
//! Skinned geometry carries the point attributes `bone_index` and
//! `bone_weight` (both vec4; indices are whole numbers stored as floats).

use crate::math::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Translation, rotation, scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trs {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Trs {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Trs {
    pub const IDENTITY: Trs = Trs {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    pub fn to_mat4(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    /// Index of the parent joint, which must come earlier in the list.
    pub parent: Option<u32>,
    /// Rest transform relative to the parent.
    pub rest: Trs,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Skeleton {
    pub joints: Vec<Joint>,
}

impl Skeleton {
    pub fn joint_index(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.name == name)
    }
}

/// A local transform for every joint of a skeleton, in joint order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub local: Vec<Trs>,
}

/// Keyframes of one joint. An empty channel is not animated.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub joint: String,
    /// Key times in seconds, increasing. Every non-empty channel has one value per time.
    pub times: Vec<f32>,
    pub translations: Vec<Vec3>,
    pub rotations: Vec<Quat>,
    pub scales: Vec<Vec3>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub name: String,
    /// Length in seconds.
    pub duration: f32,
    pub looped: bool,
    pub tracks: Vec<Track>,
}
