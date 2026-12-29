//! WURLD in the browser. JavaScript talks to a [`Session`]: it adds assets,
//! cooks graphs and (once the renderers land) draws them.
//!
//! Everything crosses the boundary as JSON strings, which keeps the API small
//! and the same from any host. The logic is in [`Engine`], plain Rust that is
//! tested natively; [`Session`] is the thin wasm-bindgen wrapper around it.

use std::sync::{Arc, RwLock};
use wasm_bindgen::prelude::*;
use wurld_graph::{AssetResolver, CookContext, Evaluator, Graph, GraphError, MemoryResolver, ParamSpec, Value};

/// Assets that can be added while the evaluator holds the resolver.
#[derive(Default)]
struct SharedAssets(RwLock<MemoryResolver>);

impl AssetResolver for SharedAssets {
    fn resolve(&self, id: &str) -> Result<Arc<Graph>, GraphError> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).resolve(id)
    }

    fn list(&self) -> Vec<String> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).list()
    }
}

/// The session logic, without the JavaScript types.
pub struct Engine {
    assets: Arc<SharedAssets>,
    evaluator: Evaluator,
    last: Option<Value>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        let assets = Arc::new(SharedAssets::default());
        let evaluator = Evaluator::new(Arc::new(wurld_nodes::registry()), assets.clone());
        Self {
            assets,
            evaluator,
            last: None,
        }
    }

    /// Adds or replaces a library asset from its file text. Returns its id.
    pub fn add_asset(&mut self, json: &str) -> Result<String, String> {
        self.assets
            .0
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert_json(json)
            .map_err(|e| e.to_string())
    }

    /// Cooks a graph file. `overrides` is a JSON object of graph parameters,
    /// or an empty string. Returns the cook statistics as JSON, with the
    /// result's summary under `output`.
    pub fn cook(&mut self, graph_json: &str, frame: f64, seed: u32, overrides: &str) -> Result<String, String> {
        let graph = Arc::new(Graph::from_json(graph_json).map_err(|e| e.to_string())?);
        let overrides = match overrides.trim() {
            "" => Default::default(),
            text => serde_json::from_str::<std::collections::BTreeMap<String, ParamSpec>>(text)
                .map_err(|e| format!("overrides: {e}"))?,
        };
        let context = CookContext {
            frame,
            seed,
            overrides,
            ..Default::default()
        };
        let cooked = self.evaluator.cook(&graph, &context).map_err(|e| e.to_string())?;
        let mut stats = serde_json::to_value(&cooked.stats).map_err(|e| e.to_string())?;
        stats["output"] = cooked.value.summary().into();
        self.last = Some(cooked.value);
        Ok(stats.to_string())
    }

    /// The value of the last successful cook.
    pub fn last(&self) -> Option<&Value> {
        self.last.as_ref()
    }

    /// The last cooked geometry or scene as OBJ text.
    pub fn export_obj(&self) -> Result<String, String> {
        let geometry = match &self.last {
            Some(Value::Geometry(geometry)) => geometry.clone(),
            Some(Value::Scene(scene)) => scene.root.clone(),
            Some(other) => return Err(format!("cannot export a {:?}", other.ty())),
            None => return Err("nothing has been cooked yet".into()),
        };
        wurld_io::obj::export_obj(&geometry).map_err(|e| e.to_string())
    }
}

/// The version of the engine.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

/// The schema of every node type, as JSON, for building editors.
#[wasm_bindgen]
pub fn node_catalog() -> String {
    wurld_nodes::registry().catalog_json()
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

#[wasm_bindgen]
impl Session {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Session {
        Session { engine: Engine::new() }
    }

    /// Adds or replaces a library asset from its file text. Returns its id.
    #[wasm_bindgen(js_name = addAsset)]
    pub fn add_asset(&mut self, json: &str) -> Result<String, JsError> {
        self.engine.add_asset(json).map_err(|e| JsError::new(&e))
    }

    /// Cooks a graph file and returns the cook statistics as JSON.
    pub fn cook(&mut self, graph_json: &str, frame: f64, seed: u32, overrides: &str) -> Result<String, JsError> {
        self.engine
            .cook(graph_json, frame, seed, overrides)
            .map_err(|e| JsError::new(&e))
    }

    /// The last cooked geometry or scene as OBJ text.
    #[wasm_bindgen(js_name = exportObj)]
    pub fn export_obj(&self) -> Result<String, JsError> {
        self.engine.export_obj().map_err(|e| JsError::new(&e))
    }

    /// Path traces the last cooked scene to RGBA8 pixels. Not implemented yet.
    pub fn render(&self, _width: u32, _height: u32, _samples: u32) -> Result<Vec<u8>, JsError> {
        // Will call `wurld_render::render` and `Image::to_srgb8`; realtime
        // drawing to a canvas will go through `wurld_gpu::Renderer`.
        let _ = (
            wurld_render::RenderSettings::default(),
            wurld_gpu::GpuSettings::default(),
        );
        Err(JsError::new("rendering is not implemented yet"))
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
