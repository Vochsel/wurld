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
//! Cooking is one call that runs to completion. Hosts keep their interface
//! live by running the session in a worker (`web/src/engine/worker.ts`) and
//! drawing to an `OffscreenCanvas` from there; on the main thread a host can
//! cook between frames instead.

mod engine;
pub mod preview;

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

    #[wasm_bindgen(js_name = setShadows)]
    pub fn set_shadows(&mut self, on: bool) {
        self.renderer.set_shadows(on);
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

    /// Counters of the last upload and frame, as JSON.
    pub fn stats(&self) -> String {
        let s = self.renderer.stats();
        format!(
            r#"{{"meshes":{},"meshes_uploaded":{},"materials":{},"instances":{},"placed":{},"visible_instances":{},"draw_calls":{},"triangles":{},"frames":{},"msaa":{}}}"#,
            s.meshes,
            s.meshes_uploaded,
            s.materials,
            s.instances,
            s.placed,
            s.visible_instances,
            s.draw_calls,
            s.triangles,
            s.frames,
            self.renderer.settings().msaa
        )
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
    fn digest_is_pinned() {
        assert_eq!(digest(), DIGEST, "update DIGEST only when results are meant to change");
        assert!(node_catalog().contains("\"wrangle\""));
        assert_eq!(version(), "0.1.0");
    }
}
