//! CPU path tracer for WURLD: deterministic offline frames without a GPU,
//! natively (in parallel with the `parallel` feature) and in wasm.
//!
//! Design the owner of this crate should keep:
//! - Two-level BVH: one bottom-level tree per distinct mesh of
//!   [`wurld_core::Geometry::flatten`], one top-level tree over instances.
//! - Shade with [`wurld_core::Material::sample`], so procedural patterns match
//!   the realtime renderer.
//! - A pixel's samples depend only on `(seed, x, y, sample)`, never on thread
//!   scheduling, so an image is bit-identical on every run and machine.

pub mod fibre;
pub mod skin;

use wurld_core::{Camera, Image, Scene};

#[derive(Clone, Debug, PartialEq)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    /// Paths per pixel.
    pub samples: u32,
    /// Longest path, in bounces.
    pub max_bounces: u32,
    /// The camera to render. `None` uses the scene's first camera.
    pub camera: Option<Camera>,
    /// Seconds, for clouds, water and anything else that moves by itself.
    pub time: f32,
    pub seed: u32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            width: 960,
            height: 540,
            samples: 64,
            max_bounces: 6,
            camera: None,
            time: 0.0,
            seed: 0,
        }
    }
}

/// Renders a scene to a linear float image.
pub fn render(_scene: &Scene, _settings: &RenderSettings) -> Image {
    todo!("wurld-render: render")
}
