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
//! - high dynamic range and a filmic tone map; by [`Quality`], either 4x multisampling or
//!   a temporal pass with ambient occlusion, marched clouds, water that reflects and
//!   refracts, glow and depth of field.
//!
//! Buffers are keyed by the `Arc` of the geometry they were built from, so
//! setting a scene that shares geometry with the last one uploads only what is new.

mod actors;
mod bounce;
mod cull;
mod field;
pub mod flat;
mod fx;
mod grain;
mod grass;
mod hills;
mod lod;
pub mod pt;
mod reflection;
mod renderer;
mod scene;
pub mod sky;
mod window;

use renderer::Inner;
use wurld_core::{Camera, Image, Pattern, Scene, Vec3};

/// How much a frame is worth: what is drawn besides the plain scene. See "Quality" in
/// `docs/ARCHITECTURE.md` for the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    /// The plain scene, multisampled: for weak devices and for motion above all.
    Smooth,
    /// Everything a frame can afford: the temporal pass and what rests on it.
    #[default]
    Auto,
    /// The same with more samples, sharper shadows and trees kept as geometry for longer.
    High,
}

impl Quality {
    pub fn name(self) -> &'static str {
        match self {
            Self::Smooth => "smooth",
            Self::Auto => "auto",
            Self::High => "high",
        }
    }
}

impl std::str::FromStr for Quality {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, String> {
        match name {
            "smooth" => Ok(Self::Smooth),
            "auto" => Ok(Self::Auto),
            "high" => Ok(Self::High),
            other => Err(format!("no quality `{other}`: it is smooth, auto or high")),
        }
    }
}

/// The wind that moves plants, as a place's `wind` nodes take it. The renderer animates it
/// in the vertex shader, so time can pass without the place being cooked again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wind {
    /// Metres per second. 0 is still air.
    pub speed: f32,
    /// Compass bearing the wind blows towards, in degrees; 90 is +X.
    pub direction: f32,
    /// 0 steady, 1 all gusts.
    pub gustiness: f32,
    /// Flutter of boughs and leaves; 1 is usual.
    pub turbulence: f32,
}

/// Microseconds the GPU spent in each part of the last frame that was measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PassTimes {
    /// False where the device cannot time passes (WebGL2, and WebGPU without
    /// `timestamp-query`): everything else is then 0.
    pub measured: bool,
    pub shadows: u32,
    /// Probes, reflections and impostors drawn before the frame.
    pub prepare: u32,
    pub opaque: u32,
    /// Ambient occlusion, clouds and sunlit air.
    pub effects: u32,
    /// Water, particles and ribbons.
    pub transparent: u32,
    /// The temporal pass.
    pub resolve: u32,
    /// Glow, depth of field and the tone map.
    pub post: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GpuSettings {
    pub width: u32,
    pub height: u32,
    pub quality: Quality,
    /// The scene is drawn at this fraction of the size, from 0.25 to 2, and scaled to the
    /// display at the end: the lever for a host that keeps a frame rate.
    pub render_scale: f32,
    /// Multisampling at `smooth`, where there is no temporal pass: 1 or 4. Falls back to 1 where the device cannot multisample float targets.
    pub msaa: u32,
    pub shadows: bool,
    /// Size in texels of one shadow cascade. 0 picks 2048, or 1024 with Smooth on WebGL.
    /// A tile always fits half the device's maximum texture dimension.
    pub shadow_resolution: u32,
    /// Ordered camera samples of an offline shot. A nonempty path fixes the
    /// light projections and foliage detail over the entire move. Empty for
    /// the interactive, budgeted renderer.
    pub film_path: Vec<Camera>,
    /// How far from the camera shadows reach, in metres. 0 fits the scene.
    pub shadow_distance: f32,
    /// Stops of exposure added to the scene's own.
    pub exposure: f32,
    /// Meter the picture as `wurld_render::comp::meter` does for `wurld render`, and follow it
    /// within a few frames. Off, a scene is exposed by its own setting alone.
    pub auto_exposure: bool,
    /// How many triangles a frame aims for. Beyond it everything small on screen is drawn
    /// with less detail (simpler copies, fewer and larger leaves), down to a quarter. At
    /// `smooth` the aim is capped at 750,000 plus the internal pixel count, up to
    /// 2.5 million. `auto` doubles those values. 0 is no aim.
    pub triangle_budget: usize,
    /// A ceiling the budget does not have. Where less detail is not enough, instances are
    /// thinned, the smallest on screen the most, and then left out: the distance of a heavy
    /// place empties. 0 is the ceiling of the quality: 5 million at `smooth`, 8 at `auto`,
    /// 20 at `high`.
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
            quality: Quality::default(),
            render_scale: 1.0,
            msaa: 4,
            shadows: true,
            shadow_resolution: 0,
            film_path: Vec::new(),
            shadow_distance: 0.0,
            exposure: 0.0,
            auto_exposure: false,
            triangle_budget: 12_000_000,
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
    /// Trees drawn as impostors in the last frame.
    pub impostors: usize,
    /// Frames averaged into the picture while nothing moved; 0 while something does.
    /// A host can stop drawing once this reaches [`STILL_FRAMES`].
    pub accumulated: u32,
    /// The size the scene was drawn at, after the render scale.
    pub render_size: (u32, u32),
    pub passes: PassTimes,
}

/// Frames after which a still picture no longer improves.
pub const STILL_FRAMES: u32 = 64;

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

    /// Meters the picture as `wurld render` does, instead of a fixed exposure.
    pub fn set_auto_exposure(&mut self, on: bool) {
        self.inner.set_auto_exposure(on);
    }

    /// Use the viewer’s ACES SDR display transform and lens fall-off.
    /// Off by default. Changing the grade keeps the accumulated linear image.
    pub fn set_photo_grade(&mut self, on: bool) {
        self.inner.set_photo_grade(on);
    }

    pub fn set_shadows(&mut self, on: bool) {
        self.inner.set_shadows(on);
    }

    /// Changes what a frame is made of. Pipelines and targets are rebuilt, the scene is kept.
    pub fn set_quality(&mut self, quality: Quality) {
        self.inner.set_quality(quality);
    }

    /// Draws the scene at a fraction of the display's size (0.25 to 2). A host that
    /// measures its frame time lowers this when frames run long and raises it again.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.inner.set_render_scale(scale);
    }

    /// Sets the wind that moves plants from now on.
    pub fn set_wind(&mut self, wind: Wind) {
        self.inner.set_wind(wind);
    }

    /// Starts a ring of ripples on the water at a point in the world, as a tap or a
    /// dropped stone would, at `time` seconds on the clock given to [`Renderer::render`].
    /// The last eight are kept; each dies away in a few seconds.
    pub fn add_ripple(&mut self, position: Vec3, time: f32, strength: f32) {
        self.inner.add_ripple(position, time, strength);
    }

    pub fn clear_ripples(&mut self) {
        self.inner.clear_ripples();
    }

    /// Rain, 0 to 1: streaks in the air, ground that darkens and shines, rings on water.
    pub fn set_rain(&mut self, amount: f32) {
        self.inner.set_rain(amount);
    }

    /// Depth of field other than the camera's own: an f-number and a distance in metres.
    /// `None` goes back to the camera's `fstop` and `focus`.
    pub fn set_focus(&mut self, focus: Option<(f32, f32)>) {
        self.inner.set_focus(focus);
    }

    /// Uploads a scene. Meshes are keyed by their `Arc`, so setting a scene
    /// that shares geometry with the last one only uploads what changed.
    pub fn set_scene(&mut self, scene: &Scene) -> Result<(), GpuError> {
        self.inner.set_scene(scene);
        Ok(())
    }

    /// Updates a small group of opaque animated meshes independently of the landscape.
    /// A replacement scene keeps these actors until this is called with `None`.
    pub fn set_actors(&mut self, actors: Option<&std::sync::Arc<wurld_core::Geometry>>) -> Result<(), GpuError> {
        self.inner.set_actors(actors)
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
