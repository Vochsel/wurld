//! Realtime renderer for WURLD on wgpu: headless natively, and in the browser
//! on WebGPU with a WebGL2 fallback.
//!
//! These are the signatures the CLI and the web API are written against. The
//! owner of this crate adds the `wgpu` dependency and fills them in.
//! Procedural materials must match [`wurld_core::Pattern::eval`], ported to WGSL.

use wurld_core::{Camera, Image, Scene};

#[derive(Clone, Debug, PartialEq)]
pub struct GpuSettings {
    pub width: u32,
    pub height: u32,
    /// Multisampling: 1 or 4.
    pub msaa: u32,
    pub shadows: bool,
}

impl Default for GpuSettings {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            msaa: 4,
            shadows: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum GpuError {
    #[error("no suitable graphics adapter: {0}")]
    NoAdapter(String),
    #[error("graphics device error: {0}")]
    Device(String),
}

/// A renderer bound to a surface or an offscreen target.
pub struct Renderer {
    _private: (),
}

impl Renderer {
    /// A renderer that draws offscreen, for tests, thumbnails and servers.
    pub async fn new_headless(_settings: GpuSettings) -> Result<Self, GpuError> {
        todo!("wurld-gpu: new_headless")
    }

    /// A renderer that draws to the canvas element with this id.
    #[cfg(target_arch = "wasm32")]
    pub async fn new_canvas(_canvas_id: &str, _settings: GpuSettings) -> Result<Self, GpuError> {
        todo!("wurld-gpu: new_canvas")
    }

    pub fn resize(&mut self, _width: u32, _height: u32) {
        todo!("wurld-gpu: resize")
    }

    /// Uploads a scene. Meshes are keyed by their `Arc`, so setting a scene
    /// that shares geometry with the last one only uploads what changed.
    pub fn set_scene(&mut self, _scene: &Scene) -> Result<(), GpuError> {
        todo!("wurld-gpu: set_scene")
    }

    /// Draws one frame. `time` is in seconds, for water, clouds and wind.
    pub fn render(&mut self, _camera: &Camera, _time: f32) -> Result<(), GpuError> {
        todo!("wurld-gpu: render")
    }

    /// Reads back the last frame as a linear float image.
    pub async fn read_image(&mut self) -> Result<Image, GpuError> {
        todo!("wurld-gpu: read_image")
    }
}
