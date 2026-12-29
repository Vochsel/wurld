//! Realtime renderer for WURLD on wgpu: headless natively, and in the browser
//! on WebGPU with a WebGL2 fallback.
//!
//! One [`Renderer`] draws a [`Scene`] the same way everywhere:
//!
//! - instanced meshes, culled against the view and each shadow cascade;
//! - principled shading with the procedural [`wurld_core::Pattern`]s ported to
//!   WGSL (`shaders/noise.wgsl`; `tests/pattern.rs` compares them with the CPU);
//! - four cascades of sun shadows in one atlas;
//! - a sky from the scene's environment, which also lights surfaces through
//!   spherical harmonics and glossy reflection;
//! - height fog, water with waves and Fresnel reflection, particles and ribbons;
//! - high dynamic range, 4x multisampling and a filmic tone map.
//!
//! Buffers are keyed by the `Arc` of the geometry they were built from, so
//! setting a scene that shares geometry with the last one uploads only what is new.

pub mod flat;
pub mod pt;
mod renderer;
mod scene;
pub mod sky;

use renderer::Inner;
use wurld_core::{Camera, Image, Pattern, Scene, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub struct GpuSettings {
    pub width: u32,
    pub height: u32,
    /// Multisampling: 1 or 4. Falls back to 1 where the device cannot multisample float targets.
    pub msaa: u32,
    pub shadows: bool,
    /// Size in texels of one shadow cascade. 0 picks 2048, or 1024 on WebGL.
    pub shadow_resolution: u32,
    /// How far from the camera shadows reach, in metres. 0 fits the scene.
    pub shadow_distance: f32,
    /// Stops of exposure added to the scene's own.
    pub exposure: f32,
    /// Most triangles to draw in a frame. Beyond it, instances that are small
    /// on screen are thinned. 0 is no limit.
    pub triangle_budget: usize,
    /// A ceiling the budget does not have: the budget only thins what is small on screen,
    /// so a forest of heavy trees still draws hundreds of millions of triangles. Beyond
    /// this many, the instances smallest on screen are left out altogether: the distance
    /// of a heavy place empties. For software rasterisers and tests. 0 is no ceiling.
    pub triangle_limit: usize,
    /// Most mesh placements to keep on the GPU. A scene with more (a forest
    /// of trees with leaves) is thinned as [`flat::flatten`] describes.
    pub instance_budget: usize,
    /// Most ribbon vertices to make of curves (hair, grass, yarn): two for each point of
    /// each curve, 64 bytes each. A scene with more has its curves thinned and the kept
    /// ones widened to cover the same. 0 is no limit.
    pub curve_budget: usize,
}

impl Default for GpuSettings {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            msaa: 4,
            shadows: true,
            shadow_resolution: 0,
            shadow_distance: 0.0,
            exposure: 0.0,
            triangle_budget: 3_000_000,
            triangle_limit: 0,
            // A browser tab has far less memory to spend than a workstation.
            instance_budget: if cfg!(target_arch = "wasm32") {
                1_000_000
            } else {
                3_000_000
            },
            // 256 MB of vertices in a browser, a gigabyte natively.
            curve_budget: if cfg!(target_arch = "wasm32") {
                4_000_000
            } else {
                16_000_000
            },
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

/// Counters from the last [`Renderer::set_scene`] and [`Renderer::render`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderStats {
    /// Distinct meshes on the GPU.
    pub meshes: usize,
    /// Meshes the last `set_scene` had to upload; the rest were reused.
    pub meshes_uploaded: usize,
    pub materials: usize,
    /// Whether the last `set_scene` changed the material buffer.
    pub materials_uploaded: bool,
    /// Instances on the GPU.
    pub instances: usize,
    /// Mesh placements in the scene. More than `instances` when the scene
    /// was thinned to the instance budget.
    pub placed: u64,
    /// Ribbon vertices the scene's curves make before thinning to the curve budget.
    pub curve_vertices: u64,
    /// Instance buffers the last `set_scene` wrote; the rest were reused.
    pub instance_buffers_uploaded: usize,
    /// Instances drawn for the camera in the last frame.
    pub visible_instances: usize,
    pub draw_calls: usize,
    /// Triangles drawn in the last frame, not counting shadows.
    pub triangles: usize,
    /// Frames drawn so far.
    pub frames: u64,
}

/// A renderer bound to a surface or an offscreen target.
pub struct Renderer {
    inner: Inner,
}

impl Renderer {
    /// A renderer that draws offscreen, for tests, thumbnails and servers.
    pub async fn new_headless(settings: GpuSettings) -> Result<Self, GpuError> {
        Ok(Self {
            inner: Inner::headless(settings).await?,
        })
    }

    /// A renderer that draws to the canvas element with this id.
    #[cfg(target_arch = "wasm32")]
    pub async fn new_canvas(canvas_id: &str, settings: GpuSettings) -> Result<Self, GpuError> {
        use wasm_bindgen::JsCast;
        let canvas = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id(canvas_id))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .ok_or_else(|| GpuError::Device(format!("no canvas element with the id `{canvas_id}`")))?;
        Self::new_html_canvas(canvas, settings, true).await
    }

    /// A renderer that draws to a canvas element. `webgpu` false forces WebGL2.
    #[cfg(target_arch = "wasm32")]
    pub async fn new_html_canvas(
        canvas: web_sys::HtmlCanvasElement,
        settings: GpuSettings,
        webgpu: bool,
    ) -> Result<Self, GpuError> {
        Ok(Self {
            inner: Inner::canvas(renderer::CanvasTarget::Html(canvas), settings, webgpu).await?,
        })
    }

    /// A renderer that draws to an offscreen canvas, usually inside a worker.
    #[cfg(target_arch = "wasm32")]
    pub async fn new_offscreen_canvas(
        canvas: web_sys::OffscreenCanvas,
        settings: GpuSettings,
        webgpu: bool,
    ) -> Result<Self, GpuError> {
        Ok(Self {
            inner: Inner::canvas(renderer::CanvasTarget::Offscreen(canvas), settings, webgpu).await?,
        })
    }

    /// `vulkan`, `metal`, `dx12`, `opengl`, `webgpu` or `webgl2`.
    pub fn backend(&self) -> &'static str {
        self.inner.backend()
    }

    /// The graphics adapter's own name.
    pub fn adapter_name(&self) -> &str {
        self.inner.adapter_name()
    }

    /// The settings in use. `msaa` is what the device granted.
    pub fn settings(&self) -> &GpuSettings {
        self.inner.settings()
    }

    pub fn stats(&self) -> RenderStats {
        self.inner.stats()
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.inner.resize(width, height);
    }

    /// Stops of exposure added to the scene's own.
    pub fn set_exposure(&mut self, stops: f32) {
        self.inner.set_exposure(stops);
    }

    pub fn set_shadows(&mut self, on: bool) {
        self.inner.set_shadows(on);
    }

    /// Uploads a scene. Meshes are keyed by their `Arc`, so setting a scene
    /// that shares geometry with the last one only uploads what changed.
    pub fn set_scene(&mut self, scene: &Scene) -> Result<(), GpuError> {
        self.inner.set_scene(scene);
        Ok(())
    }

    /// Draws one frame. `time` is in seconds, for water, clouds and wind.
    pub fn render(&mut self, camera: &Camera, time: f32) -> Result<(), GpuError> {
        self.inner.render(camera, time)
    }

    /// Reads back the last frame of a headless renderer as a linear float
    /// image. It is display-referred: exposure and the tone map are applied,
    /// so `Image::to_srgb8` gives the picture as shown.
    pub async fn read_image(&mut self) -> Result<Image, GpuError> {
        self.inner.read_image().await
    }

    /// Reads back the last frame of a headless renderer as sRGB bytes, row by row from the top.
    pub async fn read_rgba8(&mut self) -> Result<Vec<u8>, GpuError> {
        self.inner.read_rgba8().await
    }

    /// Evaluates the WGSL port of a pattern at positions, for comparing it with [`Pattern::eval`].
    pub async fn eval_pattern(&self, pattern: &Pattern, positions: &[Vec3]) -> Result<Vec<f32>, GpuError> {
        self.inner.eval_pattern(pattern, positions).await
    }
}
