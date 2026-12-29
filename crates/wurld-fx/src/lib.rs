//! Effects for WURLD: particles, smoke, ribbons and rigid debris.
//!
//! # How simulations cook
//!
//! The graph is memoised by content hash, so a simulation cannot keep hidden
//! state between cooks. A simulation is instead a *feedback node*
//! ([`wurld_graph::NodeDef::feedback`]): cooking frame `F` takes the node's
//! own result at frame `F - 1`, back to its `start_frame`. The evaluator
//! plans that chain and caches every frame, so playing forward cooks one step
//! per frame, and jumping to any frame gives the same result as playing to it.
//!
//! Rules for a simulation node:
//! - Step by exactly one frame (`1 / fps` seconds, split into fixed substeps
//!   if needed). Never use wall-clock time.
//! - Keep visible state in the value: particles are points with `P`, `v`,
//!   `age`, `life` and `id`. Keep the rest (a velocity grid, contact caches)
//!   in [`wurld_graph::Cook::set_state`].
//! - Draw randomness from `(seed, frame, id)` with [`wurld_core::hash`], so a
//!   particle's history does not depend on how many others exist.
//!
//! The functions here are the single steps those nodes call. They are
//! signatures for the owner of this crate to fill in.

use wurld_core::{Field, Geometry, Vec3, Volume};

/// Forces and emission for one particle step.
#[derive(Clone, Debug, PartialEq)]
pub struct ParticleSettings {
    /// Acceleration in metres per second squared.
    pub gravity: Vec3,
    /// Wind velocity in metres per second.
    pub wind: Vec3,
    /// Fraction of velocity lost per second.
    pub drag: f32,
    /// Strength of curl-noise turbulence in metres per second.
    pub turbulence: f32,
    /// Particles born per second from the emitter's points.
    pub rate: f32,
    /// Seconds a particle lives.
    pub life: f32,
    pub seed: u32,
}

/// Advances particles by `dt` seconds: ages and removes them, applies forces,
/// collides with `ground` if given, and emits new ones from `emitter`.
pub fn step_particles(
    _particles: &Geometry,
    _emitter: Option<&Geometry>,
    _ground: Option<&Field>,
    _settings: &ParticleSettings,
    _frame: f64,
    _dt: f32,
) -> Geometry {
    todo!("wurld-fx: step_particles")
}

/// The grids of a smoke simulation. `density` is what renders.
#[derive(Clone, Debug, PartialEq)]
pub struct Smoke {
    pub density: Volume,
    pub temperature: Volume,
    /// Velocity in metres per second along X, Y and Z.
    pub velocity: [Volume; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct SmokeSettings {
    /// Upward acceleration per unit of temperature.
    pub buoyancy: f32,
    /// Fraction of density lost per second.
    pub dissipation: f32,
    /// Strength of vorticity confinement, which keeps small swirls alive.
    pub vorticity: f32,
    pub wind: Vec3,
}

/// Advances smoke by `dt` seconds: adds `source` density, advects, applies
/// buoyancy and makes the velocity divergence-free.
pub fn step_smoke(_smoke: &Smoke, _source: Option<&Volume>, _settings: &SmokeSettings, _dt: f32) -> Smoke {
    todo!("wurld-fx: step_smoke")
}

/// Turns particle trails into ribbons: polygon strips `width` metres wide
/// through the last `length` positions of each particle `id`. `history` is
/// the particles of earlier frames, newest first.
pub fn ribbons(_particles: &Geometry, _history: &[&Geometry], _width: f32, _length: usize) -> Geometry {
    todo!("wurld-fx: ribbons")
}

/// Advances rigid debris by `dt` seconds. Pieces are packed instances with
/// the instance attributes `v` and `w` (angular velocity); they fall, bounce
/// on `ground` and come to rest.
pub fn step_debris(_debris: &Geometry, _ground: Option<&Field>, _gravity: Vec3, _dt: f32) -> Geometry {
    todo!("wurld-fx: step_debris")
}

/// Registers this crate's nodes (`particles`, `smoke`, `ribbons`, `debris`).
/// There are none yet.
pub fn register(_registry: &mut wurld_graph::Registry) {}
