//! The session logic, in plain Rust so it is tested natively. Everything goes
//! in and out as JSON text.

use crate::preview;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};
use wurld_anim::story::{Story, Transition};
use wurld_core::Scene;
use wurld_graph::{AssetResolver, CookContext, Evaluator, Graph, GraphError, MemoryResolver, ParamSpec, Value};

/// Assets and data files that can be added while the evaluator holds the resolver.
#[derive(Default)]
struct SharedAssets(RwLock<MemoryResolver>);

impl AssetResolver for SharedAssets {
    fn resolve(&self, id: &str) -> Result<Arc<Graph>, GraphError> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).resolve(id)
    }

    fn list(&self) -> Vec<String> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).list()
    }

    fn data(&self, path: &str) -> Result<Arc<[u8]>, GraphError> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).data(path)
    }

    fn data_stamp(&self, path: &str) -> u64 {
        // The memory resolver fingerprints each file when it arrives. Planning
        // a pose every frame must not hash the entire survey and motion data.
        self.0.read().unwrap_or_else(|e| e.into_inner()).data_stamp(path)
    }
}

/// An error as editors want it: the message, and which node, parameter or
/// input it is about. `node` is the path (`forest/trunk`); `top` is the node
/// of the open graph that the path starts at.
pub fn error_json(error: &GraphError) -> Json {
    let (kind, node, param, input, message) = match error {
        GraphError::File(message) => ("file", None, None, None, message.clone()),
        GraphError::Node { node, message } => ("node", Some(node), None, None, message.clone()),
        GraphError::Param { node, param, message } => ("param", Some(node), Some(param), None, message.clone()),
        GraphError::Input { node, input, message } => ("input", Some(node), None, Some(input), message.clone()),
        GraphError::Cycle(message) => ("cycle", None, None, None, message.clone()),
        GraphError::Asset { id, message } => ("asset", None, None, None, format!("asset `{id}`: {message}")),
        GraphError::Cook { node, message } => ("cook", Some(node), None, None, message.clone()),
    };
    let top = node.map(|path| top_node(path).to_owned());
    json!({ "kind": kind, "node": node, "top": top, "param": param, "input": input, "message": message, "text": error.to_string() })
}

/// The node of the open graph that a node path belongs to: `forest` for
/// `forest/trunk [ITER=2, NITER=5]`.
pub fn top_node(path: &str) -> &str {
    let end = path.find(['/', ' ']).unwrap_or(path.len());
    &path[..end]
}

fn failure(error: &GraphError) -> String {
    json!({ "ok": false, "error": error_json(error) }).to_string()
}

fn plain_failure(message: &str) -> String {
    json!({ "ok": false, "error": { "kind": "other", "message": message, "text": message } }).to_string()
}

/// The session: a library of assets and places, the open graph, the story,
/// and the last cooked value with a scene to draw.
pub struct Engine {
    assets: Arc<SharedAssets>,
    evaluator: Evaluator,
    /// A separate cache lifetime for the viewer's moving geometry.
    actors: Option<Evaluator>,
    graph: Option<Arc<Graph>>,
    overrides: BTreeMap<String, ParamSpec>,
    places: BTreeMap<String, Arc<Graph>>,
    story: Option<Story>,
    last: Option<Value>,
    scene: Option<Arc<Scene>>,
    /// Counts scenes, so a viewport knows when to upload.
    scene_version: u64,
    /// The extent of the last scene described, with the addresses of its
    /// geometry and water: measuring a forest takes a second, and a change of
    /// light leaves both as they were.
    extent: Option<(Vec<usize>, preview::SceneExtent)>,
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
            actors: None,
            graph: None,
            overrides: BTreeMap::new(),
            places: BTreeMap::new(),
            story: None,
            last: None,
            scene: None,
            scene_version: 0,
            extent: None,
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

    /// Adds a data file (a survey, an image) under its path in the library,
    /// such as `places/teven/survey/geo.bin`.
    pub fn add_data(&mut self, path: &str, bytes: Vec<u8>) {
        self.assets
            .0
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert_data(path, bytes);
        // Also invalidate nodes which do not declare their data dependencies.
        self.evaluator.clear_cache();
        self.actors = None;
    }

    /// Adds or replaces a place that stories can shoot. Returns its id.
    pub fn add_place(&mut self, json: &str) -> Result<String, String> {
        let graph = Graph::from_json(json).map_err(|e| e.to_string())?;
        let id = graph.meta.id.clone();
        if id.is_empty() {
            return Err("a place needs a `meta.id`".into());
        }
        self.places.insert(id.clone(), Arc::new(graph));
        Ok(id)
    }

    /// The schema of an asset as a node type: its inputs, parameters and header.
    pub fn asset_schema(&self, id: &str) -> Result<String, String> {
        let graph = self.assets.resolve(id).map_err(|e| e.to_string())?;
        let output = self.output_type(&graph);
        Ok(json!({
            "name": format!("asset:{id}"),
            "category": "asset",
            "doc": graph.meta.description,
            "meta": graph.meta,
            "inputs": graph.inputs,
            "params": graph.params,
            "output": output,
        })
        .to_string())
    }

    /// What a graph's output node produces, as far as its type says.
    fn output_type(&self, graph: &Graph) -> Json {
        let ty = graph.nodes.get(&graph.output).map(|n| n.ty.as_str()).unwrap_or("");
        match self.evaluator.registry().get(ty) {
            Some(def) => json!(def.output),
            None => json!("geometry"),
        }
    }

    /// Opens a graph for editing and cooking. Replaces the open graph and
    /// clears the parameter overrides. Returns `{"ok":true,...}` with the
    /// graph's kind, header and parameters, or `{"ok":false,"error":...}`.
    pub fn set_graph(&mut self, json: &str) -> String {
        match Graph::from_json(json) {
            Ok(graph) => {
                self.overrides.clear();
                self.actors = None;
                graph_summary(self.graph.insert(Arc::new(graph)))
            }
            Err(error) => failure(&error),
        }
    }

    /// Replaces the open graph and keeps the parameter overrides: for edits
    /// to the graph's structure.
    pub fn update_graph(&mut self, json: &str) -> String {
        match Graph::from_json(json) {
            Ok(graph) => {
                self.overrides
                    .retain(|name, _| graph.params.iter().any(|p| &p.name == name));
                self.actors = None;
                graph_summary(self.graph.insert(Arc::new(graph)))
            }
            Err(error) => failure(&error),
        }
    }

    /// The open graph as file text.
    pub fn graph_json(&self) -> Result<String, String> {
        self.graph
            .as_ref()
            .map(|g| g.to_json())
            .ok_or_else(|| "no graph is open".into())
    }

    /// Sets one parameter of a node of the open graph. `value` is JSON as in
    /// a graph file (`2.5`, `[1,2,3]`, `"=ch('../size')"`), or `null` or
    /// empty to go back to the default.
    pub fn set_param(&mut self, node: &str, name: &str, value: &str) -> Result<(), String> {
        let spec = parse_spec(value)?;
        let graph = Arc::make_mut(self.graph.as_mut().ok_or("no graph is open")?);
        let params = &mut graph
            .nodes
            .get_mut(node)
            .ok_or_else(|| format!("the graph has no node `{node}`"))?
            .params;
        match spec {
            Some(spec) => params.insert(name.to_owned(), spec),
            None => params.remove(name),
        };
        Ok(())
    }

    /// Overrides one parameter of the open graph itself (what `wurld cook
    /// --set` does), or clears the override with `null`.
    pub fn set_override(&mut self, name: &str, value: &str) -> Result<(), String> {
        match parse_spec(value)? {
            Some(spec) => self.overrides.insert(name.to_owned(), spec),
            None => self.overrides.remove(name),
        };
        Ok(())
    }

    /// The wind of the open place at `time` seconds, for the realtime renderer to animate:
    /// its promoted `wind` (m/s), `wind_direction` (bearing blown towards) and `gustiness`,
    /// each a number or keys written `seconds:value`, with any override: speed, direction,
    /// gustiness and turbulence (1 unless the place promotes it). `None` when the graph
    /// promotes no `wind`.
    pub fn wind(&self, time: f32) -> Option<[f32; 4]> {
        let graph = self.graph.as_ref()?;
        let value = |name: &str| {
            let spec = self
                .overrides
                .get(name)
                .or_else(|| graph.params.iter().find(|p| p.name == name).map(|p| &p.default))?;
            match spec {
                ParamSpec::Num(n) => Some(*n as f32),
                ParamSpec::Str(text) => keyed(text, time),
                _ => None,
            }
        };
        Some([
            value("wind")?,
            value("wind_direction").unwrap_or(90.0),
            value("gustiness").unwrap_or(0.5),
            value("turbulence").unwrap_or(1.0),
        ])
    }

    /// Checks the open graph without cooking it: `{"ok":true,"planned":n}` or the error.
    pub fn check(&self, frame: f64, seed: u32) -> String {
        let Some(graph) = &self.graph else {
            return plain_failure("no graph is open");
        };
        match self.evaluator.check(graph, &self.context(frame, 24.0, seed)) {
            Ok(planned) => json!({ "ok": true, "planned": planned }).to_string(),
            Err(error) => failure(&error),
        }
    }

    fn context(&self, frame: f64, fps: f64, seed: u32) -> CookContext {
        CookContext {
            frame,
            fps,
            seed,
            overrides: self.overrides.clone(),
        }
    }

    /// Cooks the open graph, or one of its nodes if `node` is not empty.
    /// Returns `{"ok":true,"output":summary,"type":...,"stats":{...},"scene":{...}}`
    /// or `{"ok":false,"error":{...}}`. The result becomes the scene to draw
    /// when it is something that can be drawn.
    pub fn cook_open(&mut self, frame: f64, fps: f64, seed: u32, node: &str) -> String {
        let Some(graph) = self.graph.clone() else {
            return plain_failure("no graph is open");
        };
        let context = self.context(frame, if fps > 0.0 { fps } else { 24.0 }, seed);
        let target = if node.is_empty() { graph.output.as_str() } else { node };
        match self.evaluator.cook_node(&graph, target, &context) {
            Ok(cooked) => {
                let mut out = json!({
                    "ok": true,
                    "output": cooked.value.summary(),
                    "type": cooked.value.ty(),
                    "stats": cooked.stats,
                });
                match preview::scene_of(&cooked.value) {
                    Ok(Some(scene)) => {
                        out["scene"] = self.describe(&scene);
                        self.show(scene);
                    }
                    Ok(None) => out["scene"] = Json::Null,
                    Err(message) => return plain_failure(&message),
                }
                self.last = Some(cooked.value);
                out.to_string()
            }
            Err(error) => failure(&error),
        }
    }

    /// Cooks only the moving geometry. The scene, its upload version and the
    /// result used by exports stay on the last ordinary cook.
    pub fn cook_actors(
        &mut self,
        node: &str,
        frame: f64,
        fps: f64,
        seed: u32,
    ) -> Result<Arc<wurld_core::Geometry>, String> {
        let graph = self.graph.as_ref().ok_or("no graph is open")?;
        let context = self.context(frame, if fps > 0.0 { fps } else { 24.0 }, seed);
        // Start with the place's cached terrain for projection. Subsequent poses
        // can evict one another without losing the place on a change of weather.
        let evaluator = self.actors.get_or_insert_with(|| {
            let mut evaluator = self.evaluator.fork();
            // A cached pose skips all its inputs. A spectator held for two
            // ticks still needs the same fitted kit and solved clip on the
            // next change. Allow one repeated tick during a pause or seek.
            evaluator.keep_generations = 3;
            evaluator
        });
        match evaluator
            .cook_node(graph, node, &context)
            .map_err(|e| e.to_string())?
            .value
        {
            Value::Geometry(actors) => Ok(actors),
            value => Err(format!(
                "actor node `{node}` returned {:?}, expected geometry",
                value.ty()
            )),
        }
    }

    /// Cooks a graph file. `overrides` is a JSON object of graph parameters,
    /// or an empty string. Returns the cook statistics as JSON, with the
    /// result's summary under `output`.
    pub fn cook(&mut self, graph_json: &str, frame: f64, seed: u32, overrides: &str) -> Result<String, String> {
        let graph = Arc::new(Graph::from_json(graph_json).map_err(|e| e.to_string())?);
        let overrides = match overrides.trim() {
            "" => Default::default(),
            text => serde_json::from_str::<BTreeMap<String, ParamSpec>>(text).map_err(|e| format!("overrides: {e}"))?,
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
        if let Ok(Some(scene)) = preview::scene_of(&cooked.value) {
            self.scene = Some(scene);
            self.scene_version += 1;
        }
        self.last = Some(cooked.value);
        Ok(stats.to_string())
    }

    /// The value of the last successful cook.
    pub fn last(&self) -> Option<&Value> {
        self.last.as_ref()
    }

    /// The scene to draw, and a number that changes whenever it does.
    pub fn scene(&self) -> Option<(&Arc<Scene>, u64)> {
        self.scene.as_ref().map(|s| (s, self.scene_version))
    }

    /// Grids of the scene on show seen from above, each `n` by `n`: the height
    /// of the ground, what stands on it, and the water. See [`crate::ground::ground_map`].
    /// `size_x` and `size_z` above zero ask for only that window of the scene.
    pub fn ground_map(&self, n: u32, min_x: f32, min_z: f32, size_x: f32, size_z: f32) -> Result<Vec<f32>, String> {
        let scene = self.scene.as_ref().ok_or("nothing has been cooked yet")?;
        let window = (size_x > 0.0 && size_z > 0.0).then_some([min_x, min_z, size_x, size_z]);
        Ok(crate::ground::ground_map(scene, n as usize, window))
    }

    /// The routes of the scene on show, sampled every `step` seconds, as JSON:
    /// `[{name, duration, looped, step, poses}]`, seven numbers a pose.
    pub fn routes(&self, step: f32) -> String {
        match &self.scene {
            Some(scene) => crate::ground::routes_json(scene, step).to_string(),
            None => "[]".into(),
        }
    }

    /// The subjects (named groups) of the scene on show and the box round each, as JSON.
    pub fn subjects(&self) -> String {
        match &self.scene {
            Some(scene) => crate::ground::subjects_json(scene).to_string(),
            None => "[]".into(),
        }
    }

    /// Opens a story. Returns its shots with their start times, or an error.
    pub fn load_story(&mut self, json: &str) -> String {
        match Story::from_json(json) {
            Ok(story) => {
                let mut shots = Vec::new();
                let mut start = 0.0;
                for beat in &story.beats {
                    for shot in &beat.shots {
                        shots.push(json!({
                            "beat": beat.id, "beat_title": beat.title, "id": shot.id, "place": shot.place,
                            "start": start, "duration": shot.duration, "captions": shot.captions,
                            "transition": shot.transition,
                        }));
                        start += shot.duration;
                    }
                }
                let out = json!({ "ok": true, "id": story.id, "title": story.title, "fps": story.fps,
                    "resolution": story.resolution, "duration": story.duration(), "shots": shots });
                self.story = Some(story);
                out.to_string()
            }
            Err(message) => plain_failure(&message),
        }
    }

    pub fn close_story(&mut self) {
        self.story = None;
    }

    /// Shoots the open story at `time` seconds: cooks the shot's place as the
    /// shot asks and returns `{"ok":true,"shot":...,"camera":...,"captions":[...],"fade":0..1,"stats":...}`.
    /// `fade` is how much of the picture a fade-in still hides.
    pub fn story_frame(&mut self, time: f64) -> String {
        let Some(story) = self.story.clone() else {
            return plain_failure("no story is open");
        };
        let Some(at) = story.at(time) else {
            return plain_failure("the time is outside the story");
        };
        let Some(place) = self.places.get(&at.shot.place).cloned() else {
            return plain_failure(&format!(
                "shot `{}`: the place `{}` is not loaded",
                at.shot.id, at.shot.place
            ));
        };
        let context = at.shot.cook_context(at.local, story.fps);
        let cooked = match self.evaluator.cook(&place, &context) {
            Ok(cooked) => cooked,
            Err(error) => return failure(&error),
        };
        let Value::Scene(scene) = &cooked.value else {
            return plain_failure(&format!("the place `{}` does not cook to a scene", at.shot.place));
        };
        let camera = match at.shot.camera(scene, at.local) {
            Ok(camera) => camera,
            Err(message) => return plain_failure(&message),
        };
        let captions: Vec<&str> = at
            .shot
            .captions
            .iter()
            .filter(|c| at.local >= c.at && at.local < c.at + c.duration)
            .map(|c| c.text.as_str())
            .collect();
        let fade = match at.shot.transition {
            Transition::Fade { seconds } if seconds > 0.0 => (1.0 - at.local / seconds).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let out = json!({
            "ok": true,
            "shot": { "id": at.shot.id, "beat": at.beat.id, "place": at.shot.place, "start": at.start, "local": at.local },
            "frame": context.frame,
            "camera": camera,
            "captions": captions,
            "fade": fade,
            "output": cooked.value.summary(),
            "stats": cooked.stats,
            "scene": self.describe(scene),
        });
        self.show(scene.clone());
        self.last = Some(cooked.value);
        out.to_string()
    }

    /// [`scene_info`], measuring the scene only if its geometry or water changed.
    fn describe(&mut self, scene: &Scene) -> Json {
        let mut key = vec![Arc::as_ptr(&scene.root) as usize];
        key.extend(scene.water.iter().map(|w| Arc::as_ptr(&w.surface) as usize));
        let extent = match &self.extent {
            Some((known, extent)) if *known == key => *extent,
            _ => preview::scene_extent(scene),
        };
        self.extent = Some((key, extent));
        scene_info_with(scene, extent)
    }

    /// Makes `scene` the one to draw. The version only moves when the scene
    /// is a different one, so a cook that came from the cache uploads nothing.
    fn show(&mut self, scene: Arc<Scene>) {
        if !self.scene.as_ref().is_some_and(|shown| Arc::ptr_eq(shown, &scene)) {
            self.scene_version += 1;
            self.actors = None;
        }
        self.scene = Some(scene);
    }

    fn export_geometry(&self) -> Result<Arc<wurld_core::Geometry>, String> {
        match &self.last {
            Some(Value::Geometry(geometry)) => Ok(geometry.clone()),
            Some(Value::Scene(scene)) => Ok(scene.root.clone()),
            Some(other) => Err(format!("cannot export a {:?}", other.ty())),
            None => Err("nothing has been cooked yet".into()),
        }
    }

    /// The last cooked geometry or scene as OBJ text.
    pub fn export_obj(&self) -> Result<String, String> {
        wurld_io::obj::export_obj(&self.export_geometry()?).map_err(|e| e.to_string())
    }

    /// The scene on show as binary glTF.
    pub fn export_glb(&self) -> Result<Vec<u8>, String> {
        let scene = self.scene.as_ref().ok_or("nothing has been cooked yet")?;
        wurld_io::export_glb(scene).map_err(|e| e.to_string())
    }

    /// Path traces the scene on show to sRGB bytes (RGBA), through the
    /// default grade. `camera` is JSON, or empty for the scene's first camera.
    pub fn path_trace(
        &self,
        width: u32,
        height: u32,
        samples: u32,
        camera: &str,
        time: f32,
    ) -> Result<Vec<u8>, String> {
        let scene = self.scene.as_ref().ok_or("nothing has been cooked yet")?;
        let camera = match camera.trim() {
            "" => None,
            text => Some(serde_json::from_str(text).map_err(|e| format!("camera: {e}"))?),
        };
        let settings = wurld_render::RenderSettings {
            width: width.clamp(1, 4096),
            height: height.clamp(1, 4096),
            samples: samples.max(1),
            camera,
            time,
            ..Default::default()
        };
        let image = wurld_render::render(scene, &settings);
        let graded = wurld_render::comp::Grade::default().apply(&image, scene.environment.exposure, None, 0);
        Ok(graded.to_srgb8())
    }
}

fn graph_summary(graph: &Graph) -> String {
    json!({ "ok": true, "kind": graph.kind, "meta": graph.meta, "params": graph.params,
            "nodes": graph.nodes.len(), "output": graph.output })
    .to_string()
}

fn parse_spec(value: &str) -> Result<Option<ParamSpec>, String> {
    match value.trim() {
        "" | "null" => Ok(None),
        text => serde_json::from_str::<ParamSpec>(text)
            .map(Some)
            .map_err(|e| format!("value: {e}")),
    }
}

/// What an editor needs to know about a scene: its extent, views and contents.
/// The value at `time` of a number or of keys written `seconds:value`, as the `wind` node reads them.
fn keyed(text: &str, time: f32) -> Option<f32> {
    let mut keys = Vec::new();
    for word in text.split_whitespace() {
        keys.push(match word.split_once(':') {
            Some((at, value)) => (at.parse::<f32>().ok()?, value.parse::<f32>().ok()?),
            None => (0.0, word.parse::<f32>().ok()?),
        });
    }
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (first, last) = (*keys.first()?, *keys.last()?);
    if time <= first.0 {
        return Some(first.1);
    }
    for pair in keys.windows(2) {
        if time <= pair[1].0 {
            let t = (time - pair[0].0) / (pair[1].0 - pair[0].0).max(1e-6);
            return Some(pair[0].1 + (pair[1].1 - pair[0].1) * t);
        }
    }
    Some(last.1)
}

pub fn scene_info(scene: &Scene) -> Json {
    scene_info_with(scene, preview::scene_extent(scene))
}

fn scene_info_with(scene: &Scene, extent: preview::SceneExtent) -> Json {
    let bounds = extent.bounds;
    let routes: Vec<Json> = scene
        .routes
        .iter()
        .map(|r| json!({ "name": r.name, "duration": r.duration(), "looped": r.looped }))
        .collect();
    json!({
        "bounds": if bounds.is_empty() { Json::Null } else { json!({ "min": bounds.min, "max": bounds.max }) },
        "framing": preview::framing_camera(&bounds),
        "cameras": scene.cameras,
        "routes": routes,
        "sun": scene.environment.sun,
        "meshes": extent.meshes,
        "instances": extent.instances,
        "polygons": extent.polygons,
        "materials": scene.materials.len(),
        "lights": scene.lights.len(),
        "water": scene.water.len(),
        "volumes": scene.volumes.len(),
    })
}
