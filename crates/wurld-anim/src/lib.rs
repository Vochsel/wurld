//! Animation for WURLD: skeletons and clips, skinning, IK, procedural
//! motion, camera rails and framing, and the story format that turns places
//! into films.
//!
//! The plain data types ([`wurld_core::Skeleton`], [`wurld_core::Clip`],
//! [`wurld_core::Route`]) are in `wurld-core`, so graph values can carry them.
//! This crate has the algorithms and the nodes that use them. See
//! `docs/ARCHITECTURE.md`, "Animation and effects".

pub mod bvh;
pub mod camera;
pub mod clip;
pub mod crowd;
pub mod framing;
pub mod ground;
pub mod ik;
pub mod keys;
pub mod legacy;
pub mod library;
pub mod nodes;
pub mod pack;
pub mod path;
pub mod pose;
pub mod procedural;
pub mod rail;
pub mod retarget;
pub mod skin;
pub mod story;

pub use story::{Beat, CameraMove, Caption, Ease, Handheld, Shot, ShotAt, Story, Subject, Transition};

/// Registers this crate's nodes.
pub fn register(registry: &mut wurld_graph::Registry) {
    nodes::register(registry);
    camera::register(registry);
    crowd::register(registry);
}
