//! Effects for WURLD: particles, weather, smoke and fire, trails, rigid
//! debris, flocks, projectiles, water and cloth.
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
//! - Draw randomness from `(seed, id)` with [`wurld_core::hash`], so a
//!   particle's history does not depend on how many others exist.
//!
//! Effects that can be written as a function of time are not simulated at
//! all: rain, snow, dust, ripples, splashes and projectiles take a `time`
//! parameter that follows the film, and cost the same at any frame.
//!
//! Each module has the plain step functions and the nodes that call them.

pub mod cloth;
pub mod flock;
pub mod particles;
pub mod projectile;
pub mod rigid;
pub mod sim;
pub mod smoke;
pub mod trails;
pub mod water;
pub mod weather;

/// Registers this crate's nodes.
pub fn register(registry: &mut wurld_graph::Registry) {
    particles::register(registry);
    weather::register(registry);
    smoke::register(registry);
    trails::register(registry);
    projectile::register(registry);
    water::register(registry);
    rigid::register(registry);
    flock::register(registry);
    cloth::register(registry);
}
