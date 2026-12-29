//! Animation for WURLD: skeletons and clips, skinning, IK, camera rails, and
//! the story format that turns places into films.
//!
//! The plain data types ([`wurld_core::Skeleton`], [`wurld_core::Clip`],
//! [`wurld_core::Route`]) are in `wurld-core`, so graph values can carry them.
//! This crate has the algorithms. [`rail`] and [`story`] are complete; the
//! skeletal functions are signatures for the owner of this crate to fill in.

pub mod ik;
pub mod pose;
pub mod rail;
pub mod skin;
pub mod story;

pub use story::{Beat, CameraMove, Caption, Ease, Shot, ShotAt, Story, Transition};

/// Registers this crate's nodes (clip sampling, skinning and so on).
/// There are none yet.
pub fn register(_registry: &mut wurld_graph::Registry) {}
