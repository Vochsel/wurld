//! WURLD in the browser. JavaScript talks to a [`Session`]: it loads library
//! assets and places, opens a graph, edits parameters, cooks, plays stories
//! and exports. A [`Viewport`] draws the session's scene on a canvas with
//! `wurld-gpu`.
//!
//! Everything crosses the boundary as JSON strings, which keeps the API small
//! and the same from any host. The logic is in [`Engine`], plain Rust that is
//! tested natively; [`Session`] is the thin wasm-bindgen wrapper around it.
//! Calls that can fail in ordinary use (a cook, a story frame) return
//! `{"ok":false,"error":{...}}` instead of throwing, and the error names the
//! node, parameter or input it is about.
//!
//! A [`PathTrace`] path traces the session's scene a step at a time: on the GPU where the
//! browser has WebGPU, where the picture gains samples, else on the CPU, where it fills
//! tile by tile (see [`trace`]).
//!
//! Cooking is one call that runs to completion. Hosts keep their interface
//! live by running the session in a worker (`web/src/engine/worker.ts`) and
//! drawing to an `OffscreenCanvas` from there; on the main thread a host can
//! cook between frames instead.

mod engine;
pub mod ground;
pub mod preview;
pub mod trace;

pub use engine::{Engine, error_json, scene_info, top_node};
use wasm_bindgen::prelude::*;
use wurld_graph::Value;

/// The version of the engine.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// The schema of every node type, as JSON, for building editors: name,
/// category, doc, inputs, output type and parameters with ranges and docs.
#[wasm_bindgen]
pub fn node_catalog() -> String {
    wurld_nodes::registry().catalog_json()
}

/// A graph file written as the script that makes it (`wurld to-js`).
#[wasm_bindgen(js_name = toJs)]
pub fn to_js(json: &str) -> Result<String, JsError> {
    let graph = wurld_graph::Graph::from_json(json).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(wurld_script::to_js(&graph, &wurld_nodes::registry()))
}

/// The hash of a graph file: the same for the same graph natively and here,
/// however it was written. See `wurld hash`.
#[wasm_bindgen(js_name = graphHash)]
pub fn graph_hash(json: &str) -> Result<String, JsError> {
    let graph = wurld_graph::Graph::from_json(json).map_err(|e| JsError::new(&e.to_string()))?;
    Ok(wurld_script::graph_hash(&graph))
}

/// The names of the `Math` functions a script host replaces with [`script_math`], separated by spaces.
#[wasm_bindgen(js_name = scriptMathNames)]
pub fn script_math_names() -> String {
    wurld_script::MATH.join(" ")
}

/// WURLD's own maths for scripts: function number `op` of the list above.
#[wasm_bindgen(js_name = scriptMath)]
pub fn script_math(op: u32, a: f64, b: f64) -> f64 {
    wurld_script::math(op as usize, a, b)
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    /// `performance.now()`: milliseconds, in windows and workers alike.
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn performance_now() -> f64;
}

/// A cooking session. Results are cached between cooks, so changing one
/// parameter or stepping a frame only recooks what depends on it.
#[wasm_bindgen]
pub struct Session {
    engine: Engine,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

fn js_error(message: String) -> JsError {
    JsError::new(&message)
}

#[wasm_bindgen]
impl Session {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Session {
        #[cfg(target_arch = "wasm32")]
        {
            console_error_panic_hook::set_once();
            // Cook times: the browser has the clock that wasm lacks.
            wurld_graph::set_clock(|| performance_now() / 1000.0);
        }
        Session { engine: Engine::new() }
    }

    /// Adds or replaces a library asset from its file text. Returns its id.
    #[wasm_bindgen(js_name = addAsset)]
    pub fn add_asset(&mut self, json: &str) -> Result<String, JsError> {
        self.engine.add_asset(json).map_err(js_error)
    }

    /// Adds a data file under its library path, such as `places/teven/survey/geo.bin`.
    #[wasm_bindgen(js_name = addData)]
    pub fn add_data(&mut self, path: &str, bytes: Vec<u8>) {
        self.engine.add_data(path, bytes);
    }

    /// Adds or replaces a place that stories can shoot. Returns its id.
    #[wasm_bindgen(js_name = addPlace)]
    pub fn add_place(&mut self, json: &str) -> Result<String, JsError> {
        self.engine.add_place(json).map_err(js_error)
    }

    /// The schema of the node type `asset:<id>`, as JSON.
    #[wasm_bindgen(js_name = assetSchema)]
    pub fn asset_schema(&self, id: &str) -> Result<String, JsError> {
        self.engine.asset_schema(id).map_err(js_error)
    }

    /// Opens a graph; clears parameter overrides. Returns `{"ok":...}` JSON.
    #[wasm_bindgen(js_name = setGraph)]
    pub fn set_graph(&mut self, json: &str) -> String {
        self.engine.set_graph(json)
    }

    /// Replaces the open graph after a structural edit, keeping overrides.
    #[wasm_bindgen(js_name = updateGraph)]
    pub fn update_graph(&mut self, json: &str) -> String {
        self.engine.update_graph(json)
    }

    /// The open graph as file text.
    #[wasm_bindgen(js_name = graphJson)]
    pub fn graph_json(&self) -> Result<String, JsError> {
        self.engine.graph_json().map_err(js_error)
    }

    /// Sets a node parameter from JSON; `null` restores the default.
    #[wasm_bindgen(js_name = setParam)]
    pub fn set_param(&mut self, node: &str, name: &str, value: &str) -> Result<(), JsError> {
        self.engine.set_param(node, name, value).map_err(js_error)
    }

    /// Overrides a parameter of the graph itself; `null` clears it.
    #[wasm_bindgen(js_name = setOverride)]
    pub fn set_override(&mut self, name: &str, value: &str) -> Result<(), JsError> {
        self.engine.set_override(name, value).map_err(js_error)
    }

    /// Checks the open graph without cooking. Returns `{"ok":...}` JSON.
    pub fn check(&self, frame: f64, seed: u32) -> String {
        self.engine.check(frame, seed)
    }

    /// Cooks the open graph, or the node `node` if it is not empty. Returns
    /// `{"ok":true,"output":...,"stats":...,"scene":...}` or `{"ok":false,"error":...}`.
    #[wasm_bindgen(js_name = cookOpen)]
    pub fn cook_open(&mut self, frame: f64, fps: f64, seed: u32, node: &str) -> String {
        self.engine.cook_open(frame, fps, seed, node)
    }

    /// Cooks a graph file and returns the cook statistics as JSON.
    pub fn cook(&mut self, graph_json: &str, frame: f64, seed: u32, overrides: &str) -> Result<String, JsError> {
        self.engine.cook(graph_json, frame, seed, overrides).map_err(js_error)
    }

    /// Opens a story. Returns its shots and length as JSON.
    #[wasm_bindgen(js_name = loadStory)]
    pub fn load_story(&mut self, json: &str) -> String {
        self.engine.load_story(json)
    }

    #[wasm_bindgen(js_name = closeStory)]
    pub fn close_story(&mut self) {
        self.engine.close_story();
    }

    /// Cooks the open story's shot at `time` seconds. Returns the shot, its
    /// camera, captions and fade as JSON.
    #[wasm_bindgen(js_name = storyFrame)]
    pub fn story_frame(&mut self, time: f64) -> String {
        self.engine.story_frame(time)
    }

    /// The scene on show from above, as `n` by `n` grids in one `Float32Array`:
    /// eight numbers (`n`, west, north, width, depth, then zeros), then the
    /// ground's height, what stands on it, and the water's level (NaN where
    /// there is none). For walking, picking and drawing a map. A `size_x` and
    /// `size_z` above zero ask for that window of the scene alone, from
    /// (`min_x`, `min_z`); otherwise the grids cover all of it.
    #[wasm_bindgen(js_name = groundMap)]
    pub fn ground_map(&self, n: u32, min_x: f32, min_z: f32, size_x: f32, size_z: f32) -> Result<Vec<f32>, JsError> {
        self.engine
            .ground_map(n, min_x, min_z, size_x, size_z)
            .map_err(js_error)
    }

    /// The scene's routes sampled every `step` seconds, as JSON.
    pub fn routes(&self, step: f32) -> String {
        self.engine.routes(step)
    }

    /// The scene's subjects (named groups) and their bounds, as JSON.
    pub fn subjects(&self) -> String {
        self.engine.subjects()
    }

    /// The last cooked geometry or scene as OBJ text.
    #[wasm_bindgen(js_name = exportObj)]
    pub fn export_obj(&self) -> Result<String, JsError> {
        self.engine.export_obj().map_err(js_error)
    }

    /// The scene on show as binary glTF.
    #[wasm_bindgen(js_name = exportGlb)]
    pub fn export_glb(&self) -> Result<Vec<u8>, JsError> {
        self.engine.export_glb().map_err(js_error)
    }

    /// Path traces the scene on show to RGBA8 pixels. `camera` is JSON, or
    /// empty for the scene's first camera.
    pub fn render(&self, width: u32, height: u32, samples: u32, camera: &str, time: f32) -> Result<Vec<u8>, JsError> {
        self.engine
            .path_trace(width, height, samples, camera, time)
            .map_err(js_error)
    }
}

/// A canvas the session's scene is drawn on with the realtime renderer.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub struct Viewport {
    renderer: wurld_gpu::Renderer,
    /// The scene version last uploaded.
    shown: u64,
}

/// Starts the realtime renderer on a canvas: an `HTMLCanvasElement`, or an
/// `OffscreenCanvas` inside a worker. `webgl` forces WebGL2 where WebGPU
/// would be used.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = createViewport)]
pub async fn create_viewport(canvas: JsValue, width: u32, height: u32, webgl: bool) -> Result<Viewport, JsError> {
    let settings = wurld_gpu::GpuSettings {
        width,
        height,
        ..Default::default()
    };
    open_viewport(canvas, settings, webgl).await
}

/// A Max viewport for one offline take. Send the unjittered camera path
/// including both endpoints. Each render still takes the true subframe pose.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = createFilmViewport)]
pub async fn create_film_viewport(canvas: JsValue, width: u32, height: u32, path: &str) -> Result<Viewport, JsError> {
    let film_path: Vec<wurld_core::Camera> =
        serde_json::from_str(path).map_err(|e| JsError::new(&format!("film path: {e}")))?;
    if film_path.is_empty()
        || film_path.iter().any(|c| {
            !c.position.is_finite()
                || !c.target.is_finite()
                || c.position.distance_squared(c.target) < 1e-8
                || !(1.0..=170.0).contains(&c.fov)
        })
    {
        return Err(JsError::new("expected a nonempty film path of valid camera poses"));
    }
    let settings = wurld_gpu::GpuSettings {
        width,
        height,
        quality: wurld_gpu::Quality::High,
        shadow_resolution: 4096,
        triangle_limit: 0,
        triangle_budget: 0,
        film_path,
        ..Default::default()
    };
    open_viewport(canvas, settings, false).await
}

#[cfg(target_arch = "wasm32")]
async fn open_viewport(canvas: JsValue, settings: wurld_gpu::GpuSettings, webgl: bool) -> Result<Viewport, JsError> {
    let renderer = if canvas.is_instance_of::<web_sys::OffscreenCanvas>() {
        wurld_gpu::Renderer::new_offscreen_canvas(canvas.unchecked_into(), settings, !webgl).await
    } else if canvas.is_instance_of::<web_sys::HtmlCanvasElement>() {
        wurld_gpu::Renderer::new_html_canvas(canvas.unchecked_into(), settings, !webgl).await
    } else {
        return Err(JsError::new("expected a canvas or an offscreen canvas"));
    };
    Ok(Viewport {
        renderer: renderer.map_err(|e| JsError::new(&e.to_string()))?,
        shown: 0,
    })
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl Viewport {
    /// `webgpu` or `webgl2`.
    pub fn backend(&self) -> String {
        self.renderer.backend().to_owned()
    }

    /// The graphics adapter's name.
    pub fn adapter(&self) -> String {
        self.renderer.adapter_name().to_owned()
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.renderer.resize(width, height);
    }

    /// Stops of exposure added to the scene's own.
    #[wasm_bindgen(js_name = setExposure)]
    pub fn set_exposure(&mut self, stops: f32) {
        self.renderer.set_exposure(stops);
    }

    /// Meters the picture as `wurld render` does, instead of a fixed exposure.
    #[wasm_bindgen(js_name = setAutoExposure)]
    pub fn set_auto_exposure(&mut self, on: bool) {
        self.renderer.set_auto_exposure(on);
    }

    /// Use the viewer’s ACES SDR display transform and lens fall-off.
    #[wasm_bindgen(js_name = setPhotoGrade)]
    pub fn set_photo_grade(&mut self, on: bool) {
        self.renderer.set_photo_grade(on);
    }

    #[wasm_bindgen(js_name = setShadows)]
    pub fn set_shadows(&mut self, on: bool) {
        self.renderer.set_shadows(on);
    }

    /// Updates the moving geometry independently of the scene. An empty node
    /// clears the layer, including when the host switches to a different place.
    #[wasm_bindgen(js_name = setActors)]
    pub fn set_actors(
        &mut self,
        session: &mut Session,
        node: &str,
        frame: f64,
        fps: f64,
        seed: u32,
    ) -> Result<(), JsError> {
        let geometry = if node.is_empty() {
            None
        } else {
            Some(session.engine.cook_actors(node, frame, fps, seed).map_err(js_error)?)
        };
        self.renderer
            .set_actors(geometry.as_ref())
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Draws the session's scene through a camera given as JSON. Uploads the
    /// scene first if it changed since the last frame; geometry that is still
    /// the same is not uploaded again.
    pub fn render(&mut self, session: &Session, camera: &str, time: f32) -> Result<(), JsError> {
        let camera: wurld_core::Camera =
            serde_json::from_str(camera).map_err(|e| JsError::new(&format!("camera: {e}")))?;
        if let Some((scene, version)) = session.engine.scene()
            && version != self.shown
        {
            self.renderer
                .set_scene(scene)
                .map_err(|e| JsError::new(&e.to_string()))?;
            self.shown = version;
        }
        self.renderer
            .render(&camera, time)
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// What a frame is made of: `smooth`, `auto` or `high`. See "Quality" in the architecture.
    #[wasm_bindgen(js_name = setQuality)]
    pub fn set_quality(&mut self, quality: &str) -> Result<(), JsError> {
        self.renderer
            .set_quality(quality.parse().map_err(|e: String| JsError::new(&e))?);
        Ok(())
    }

    /// Draws the scene at a fraction of the canvas (0.25 to 2) and scales it up: lower it
    /// when `stats().passes` or the host's own frame time run long.
    #[wasm_bindgen(js_name = setRenderScale)]
    pub fn set_render_scale(&mut self, scale: f32) {
        self.renderer.set_render_scale(scale);
    }

    /// The wind on plants: metres per second, compass bearing blown towards, gustiness 0 to 1.
    #[wasm_bindgen(js_name = setWind)]
    pub fn set_wind(&mut self, speed: f32, direction: f32, gustiness: f32) {
        self.renderer.set_wind(wurld_gpu::Wind {
            speed,
            direction,
            gustiness,
            turbulence: 1.0,
        });
    }

    /// Takes the wind from the session's place (its `wind`, `wind_direction` and `gustiness`
    /// at `time`). Returns false if the place has none.
    #[wasm_bindgen(js_name = setWindFromPlace)]
    pub fn set_wind_from_place(&mut self, session: &Session, time: f32) -> bool {
        let Some([speed, direction, gustiness, turbulence]) = session.engine.wind(time) else {
            return false;
        };
        self.renderer.set_wind(wurld_gpu::Wind {
            speed,
            direction,
            gustiness,
            turbulence,
        });
        true
    }

    /// Starts rings on the water at a point in the world (a tap), at `time` on the render clock.
    #[wasm_bindgen(js_name = addRipple)]
    pub fn add_ripple(&mut self, x: f32, y: f32, z: f32, time: f32, strength: f32) {
        self.renderer.add_ripple(wurld_core::Vec3::new(x, y, z), time, strength);
    }

    /// Rain, 0 to 1.
    #[wasm_bindgen(js_name = setRain)]
    pub fn set_rain(&mut self, amount: f32) {
        self.renderer.set_rain(amount);
    }

    /// Depth of field: an f-number and a distance in metres; an f-number of 0 goes back to the camera's own.
    #[wasm_bindgen(js_name = setFocus)]
    pub fn set_focus(&mut self, fstop: f32, distance: f32) {
        self.renderer.set_focus((fstop > 0.0).then_some((fstop, distance)));
    }

    /// Counters of the last upload and frame, as JSON. `accumulated` counts the frames averaged
    /// into a still (stop drawing at 64); `passes` are microseconds on the GPU, where measured.
    pub fn stats(&self) -> String {
        let s = self.renderer.stats();
        let p = s.passes;
        format!(
            r#"{{"meshes":{},"meshes_uploaded":{},"materials":{},"instances":{},"placed":{},"visible_instances":{},"draw_calls":{},"triangles":{},"frames":{},"msaa":{},"quality":"{}","accumulated":{},"render_width":{},"render_height":{},"passes":{{"measured":{},"shadows":{},"prepare":{},"opaque":{},"effects":{},"transparent":{},"resolve":{},"post":{}}}}}"#,
            s.meshes,
            s.meshes_uploaded,
            s.materials,
            s.instances,
            s.placed,
            s.visible_instances,
            s.draw_calls,
            s.triangles,
            s.frames,
            self.renderer.settings().msaa,
            if self.renderer.settings().film_path.is_empty() {
                self.renderer.settings().quality.name()
            } else {
                "max"
            },
            s.accumulated,
            s.render_size.0,
            s.render_size.1,
            p.measured,
            p.shadows,
            p.prepare,
            p.opaque,
            p.effects,
            p.transparent,
            p.resolve,
            p.post,
        )
    }
}

/// A progressive path trace of a session's scene. Made by [`create_path_trace`].
///
/// ```js
/// const pt = await createPathTrace(session, 640, 360, 64, cameraJson, time, 'auto')
/// while (!pt.done()) {
///   await pt.step()                       // a few samples (GPU) or one tile (CPU)
///   context.putImageData(new ImageData(new Uint8ClampedArray(await pt.pixels()), 640, 360), 0, 0)
/// }
/// pt.free()
/// ```
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub struct PathTrace {
    cpu: Option<trace::CpuTrace>,
    gpu: Option<wurld_gpu::pt::PathTracer>,
    samples: u32,
    exposure: f32,
    adapter: String,
}

/// Starts a path trace of the scene on show. `camera` is JSON, or empty for the scene's
/// first camera. `device` is `auto` (WebGPU on graphics hardware, else the CPU), `gpu`
/// (WebGPU on whatever adapter the browser offers; an error without one) or `cpu`.
///
/// The call builds the scene for tracing, which for a large place takes seconds; run it
/// in a worker. A trace is of the scene as it was: start another after a cook.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(js_name = createPathTrace)]
pub async fn create_path_trace(
    session: &Session,
    width: u32,
    height: u32,
    samples: u32,
    camera: String,
    time: f32,
    device: String,
) -> Result<PathTrace, JsError> {
    let (scene, _) = session
        .engine
        .scene()
        .ok_or_else(|| JsError::new("nothing has been cooked yet"))?;
    let settings = trace::trace_settings(width, height, samples, &camera, time).map_err(js_error)?;
    let mut made = PathTrace {
        cpu: None,
        gpu: None,
        samples: settings.samples,
        exposure: scene.environment.exposure,
        adapter: "cpu".into(),
    };
    match device.as_str() {
        "cpu" => {}
        "auto" | "gpu" => {
            {
                let options = wurld_gpu::pt::PtOptions {
                    allow_software: device == "gpu",
                    ..Default::default()
                };
                let opened = match wurld_gpu::pt::PathTracer::new(options).await {
                    Ok(mut tracer) => tracer.set_scene(scene, &settings).map(|()| tracer),
                    Err(error) => Err(error),
                };
                match opened {
                    Ok(tracer) => {
                        made.adapter = tracer.adapter().name.clone();
                        made.gpu = Some(tracer);
                        return Ok(made);
                    }
                    // `auto` falls back: no WebGPU, a software adapter, or a scene too large.
                    Err(error) if device == "gpu" => return Err(JsError::new(&error.to_string())),
                    Err(_) => {}
                }
            }
        }
        other => {
            return Err(JsError::new(&format!(
                "`{other}` is not a device; write auto, cpu or gpu"
            )));
        }
    }
    made.cpu = Some(trace::CpuTrace::new(scene, &settings));
    Ok(made)
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl PathTrace {
    /// `gpu` or `cpu`: where this trace runs.
    pub fn device(&self) -> String {
        if self.cpu.is_some() { "cpu" } else { "gpu" }.into()
    }

    /// The graphics adapter's name, or `cpu`.
    pub fn adapter(&self) -> String {
        self.adapter.clone()
    }

    /// Does a little more and resolves to the progress, 0 to 1. On the GPU: `budget` more
    /// samples through every pixel (0 picks: 1 at first, then 4). On the CPU: the next
    /// tile, at the full sample count; `budget` is ignored.
    pub async fn step(&mut self, budget: u32) -> Result<f32, JsError> {
        if let Some(tracer) = &mut self.gpu {
            let done = tracer.samples_done();
            let most = self.samples.saturating_sub(done);
            let wanted = if budget > 0 {
                budget
            } else if done == 0 {
                1
            } else {
                4
            };
            tracer
                .step(wanted.min(most))
                .map_err(|e| JsError::new(&e.to_string()))?;
            tracer.wait().await;
            return Ok(self.progress());
        }
        if let Some(cpu) = &mut self.cpu {
            cpu.step();
        }
        Ok(self.progress())
    }

    /// How far the trace is, 0 to 1: samples of the count asked for, or tiles of the frame.
    pub fn progress(&self) -> f32 {
        if let Some(tracer) = &self.gpu {
            return tracer.samples_done() as f32 / self.samples.max(1) as f32;
        }
        self.cpu.as_ref().map_or(1.0, trace::CpuTrace::progress)
    }

    pub fn done(&self) -> bool {
        self.progress() >= 1.0
    }

    /// The picture so far through the default grade: RGBA8, sRGB, rows from the top. On the
    /// CPU, pixels of tiles not traced yet have alpha 0.
    pub async fn pixels(&self) -> Result<Vec<u8>, JsError> {
        if let Some(tracer) = &self.gpu {
            let beauty = tracer.read_beauty().await.map_err(|e| JsError::new(&e.to_string()))?;
            return Ok(trace::graded(&beauty, self.exposure));
        }
        Ok(self.cpu.as_ref().map(trace::CpuTrace::pixels).unwrap_or_default())
    }

    /// CPU only, for sharing a frame between workers: how many tiles the frame has (0 on the GPU).
    #[wasm_bindgen(js_name = tileCount)]
    pub fn tile_count(&self) -> u32 {
        self.cpu.as_ref().map_or(0, trace::CpuTrace::tile_count)
    }

    /// CPU only: a tile's `[x, y, width, height]`.
    #[wasm_bindgen(js_name = tileRect)]
    pub fn tile_rect(&self, index: u32) -> Vec<u32> {
        self.cpu
            .as_ref()
            .map_or(Vec::new(), |cpu| cpu.tile_rect(index).to_vec())
    }

    /// CPU only: traces a tile and returns its linear RGB without keeping it. A worker
    /// posts the result to the worker that gathers the frame.
    #[wasm_bindgen(js_name = renderTile)]
    pub fn render_tile(&self, index: u32) -> Vec<f32> {
        self.cpu.as_ref().map_or(Vec::new(), |cpu| cpu.render_tile(index))
    }

    /// CPU only: puts a tile another worker traced into this frame; `step` then skips it.
    #[wasm_bindgen(js_name = putTile)]
    pub fn put_tile(&mut self, index: u32, rgb: Vec<f32>) -> Result<(), JsError> {
        match &mut self.cpu {
            Some(cpu) => cpu.put_tile(index, &rgb).map_err(js_error),
            None => Err(JsError::new("tiles belong to a CPU trace")),
        }
    }
}

/// A digest of results that must be identical natively and in wasm: noise,
/// random numbers, expression maths and a cooked graph. `tools/check-wasm.mjs`
/// calls [`wurld_digest_matches`] in the wasm build.
pub fn digest() -> u64 {
    use wurld_core::{NoiseKind, NoiseSpec, Rng, StableHasher, Vec3};
    let mut hasher = StableHasher::new();
    let mut rng = Rng::new(2026);
    for kind in [
        NoiseKind::Value,
        NoiseKind::Perlin,
        NoiseKind::Simplex,
        NoiseKind::Worley,
    ] {
        let noise = NoiseSpec {
            kind,
            octaves: 4,
            frequency: 0.37,
            seed: 9,
            ..Default::default()
        };
        for _ in 0..200 {
            let p = Vec3::new(rng.range(-50.0, 50.0), rng.range(-50.0, 50.0), rng.range(-50.0, 50.0));
            hasher.u64(noise.sample(p).to_bits() as u64);
            hasher.u64(rng.on_sphere().x.to_bits() as u64);
        }
    }
    let graph = r#"{ "wurld": 1, "output": "out", "nodes": {
        "grid": { "type": "grid", "params": { "columns": 24, "rows": 24 } },
        "hills": { "type": "noise_displace", "inputs": { "in": "grid" }, "params": { "amplitude": 1.5, "frequency": 0.3, "seed": 4 } },
        "points": { "type": "scatter", "inputs": { "surface": "hills" }, "params": { "count": 500, "seed": 11 } },
        "waves": { "type": "wrangle", "inputs": { "in": "points" },
                   "params": { "code": "@P.y += sin(@P.x * 1.7) * cos(@P.z) + pow(abs(@P.x), 0.37) + atan2(@P.z, @P.x); @pscale = exp(rand(@id) - 1);" } },
        "rock": { "type": "box", "params": { "divisions": 2 } },
        "spun": { "type": "transform", "inputs": { "in": "rock" }, "params": { "rotate": [17, 31, 43] } },
        "out": { "type": "copy_to_points", "inputs": { "geometry": "spun", "points": "waves" }, "params": { "align_to_normal": true, "pack": false } } } }"#;
    let mut engine = Engine::new();
    engine.cook(graph, 3.0, 5, "").expect("the digest graph cooks");
    if let Some(Value::Geometry(geometry)) = engine.last() {
        for p in geometry.positions() {
            hasher
                .u64(p.x.to_bits() as u64)
                .u64(p.y.to_bits() as u64)
                .u64(p.z.to_bits() as u64);
        }
    }
    hasher.finish()
}

/// What [`digest`] returns on every platform.
pub const DIGEST: u64 = 8_258_557_396_393_637_347;

/// 1 if this build computes [`DIGEST`], else 0.
#[unsafe(no_mangle)]
pub extern "C" fn wurld_digest_matches() -> u32 {
    (digest() == DIGEST) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: &str = r#"{ "wurld": 1, "kind": "asset", "meta": { "id": "prop/block" },
        "params": [{ "name": "size", "type": "float", "default": 1 }],
        "nodes": { "out": { "type": "box", "params": { "size": "=ch('../size')" } } }, "output": "out" }"#;

    #[test]
    fn session_cooks_with_assets_and_overrides() {
        let mut engine = Engine::new();
        let graph = r#"{ "wurld": 1, "params": [{ "name": "big", "type": "float", "default": 2 }],
            "nodes": { "out": { "type": "asset:prop/block", "params": { "size": "=ch('../big')" } } }, "output": "out" }"#;
        assert_eq!(
            engine.cook(graph, 0.0, 0, "").unwrap_err(),
            "node `out`: asset `prop/block`: no such asset"
        );
        assert_eq!(engine.add_asset(BLOCK).unwrap(), "prop/block");
        let stats: serde_json::Value =
            serde_json::from_str(&engine.cook(graph, 0.0, 0, r#"{ "big": 6 }"#).unwrap()).unwrap();
        assert_eq!(stats["output"], "geometry: 8 points, 6 prims");
        assert_eq!(stats["nodes"][0]["path"], "out/out");
        let Some(Value::Geometry(geometry)) = engine.last() else {
            panic!()
        };
        assert_eq!(geometry.bounds().max.x, 3.0);
        assert!(engine.export_obj().unwrap().contains("f 1 2 3 4") || engine.export_obj().unwrap().contains("\nf "));
        assert!(
            engine
                .cook(graph, 0.0, 0, "{ big: 6 }")
                .unwrap_err()
                .starts_with("overrides:")
        );
    }

    #[test]
    fn a_held_pose_keeps_the_source_mesh_for_the_next_step() {
        let mut engine = Engine::new();
        let graph = r#"{ "wurld": 1, "nodes": {
            "mesh": { "type": "box" },
            "idle": { "type": "transform", "inputs": { "in": "mesh" },
                "params": { "translate": "=vec3(floor($T * 12), 0, 0)" } }
        }, "output": "idle" }"#;
        engine.set_graph(graph);
        let first = engine.cook_actors("idle", 0.0, 24.0, 0).unwrap();
        for frame in [1, 1, 2, 3, 4, 5, 6, 7, 8] {
            let next = engine.cook_actors("idle", frame as f64, 24.0, 0).unwrap();
            assert_eq!(next.bounds().centre().x, (frame / 2) as f32);
            assert!(first.shares_topology(&next), "rebuilt the source mesh at {frame}");
        }
    }

    #[test]
    fn actor_frames_share_terrain_without_displacing_the_open_scene() {
        use std::sync::Arc;

        let mut engine = Engine::new();
        let graph = r#"{ "wurld": 1, "params": [{ "name": "rate", "type": "float", "default": 1 }],
            "nodes": {
                "land": { "type": "grid" },
                "body": { "type": "box" },
                "player": { "type": "transform", "inputs": { "in": "body" },
                    "params": { "translate": "=vec3($T * ch('../rate'), $SEED, 0)" } },
                "out": { "type": "scene_output", "inputs": { "geometry": "land" } }
            }, "output": "out" }"#;
        let parse = |result: String| serde_json::from_str::<serde_json::Value>(&result).unwrap();
        assert_eq!(parse(engine.set_graph(graph))["ok"], true);
        engine.set_override("rate", "3").unwrap();
        assert_eq!(parse(engine.cook_open(0.0, 24.0, 5, ""))["ok"], true);
        let (scene, version) = engine.scene().unwrap();
        let scene = scene.clone();
        let terrain = &scene.root.instances.prototypes()[0];

        // More poses than the evaluator's normal cache lifetime, followed by
        // a backwards seek. No demand for the terrain until the last pose.
        for frame in [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 12.0, 1.5] {
            let actor = engine.cook_actors("player", frame, 24.0, 5).unwrap();
            let centre = actor.bounds().centre();
            assert_eq!(centre.x, frame as f32 * 0.125);
            assert_eq!(centre.y, 5.0);
        }
        assert!(Arc::ptr_eq(
            terrain,
            &engine.cook_actors("land", 12.0, 24.0, 5).unwrap()
        ));
        assert!(
            engine
                .cook_actors("out", 0.0, 24.0, 5)
                .unwrap_err()
                .contains("expected geometry")
        );
        assert!(matches!(engine.last(), Some(Value::Scene(last)) if Arc::ptr_eq(last, &scene)));
        assert_eq!(engine.scene().unwrap().1, version);
        let again = parse(engine.cook_open(0.0, 24.0, 5, ""));
        assert!(again["stats"]["nodes"].as_array().unwrap().is_empty());
        assert_eq!(engine.scene().unwrap().1, version);
    }

    #[test]
    fn digest_is_pinned() {
        assert_eq!(digest(), DIGEST, "update DIGEST only when results are meant to change");
        assert!(node_catalog().contains("\"wrangle\""));
        assert_eq!(version(), "0.1.0");
    }
}
