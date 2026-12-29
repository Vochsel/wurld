//! The library behind the `wurld` command: cooking files to scenes, rendering
//! stills, films and thumbnails, and exporting. The binary only parses
//! arguments; a pipeline can call the same functions.

pub mod clean;
pub mod device;
pub mod film;
pub mod make;
pub mod shoot;
pub mod studio;
pub mod thumbs;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use wurld_core::Scene;
use wurld_graph::{CookContext, Evaluator, FsResolver, Graph, ParamSpec, Value};

/// The library folder for a file: `explicit`, else the nearest `library`
/// folder beside or above the file, else `library` in the current folder.
pub fn library_for(file: &Path, explicit: Option<&Path>) -> PathBuf {
    let start = file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    explicit
        .map(Path::to_path_buf)
        .or_else(|| FsResolver::find_library(start))
        .unwrap_or_else(|| PathBuf::from("library"))
}

/// An evaluator over the node library and the asset library in a folder.
pub fn evaluator(library: &Path) -> Evaluator {
    let mut evaluator = Evaluator::new(Arc::new(wurld_nodes::registry()), Arc::new(FsResolver::new(library)));
    evaluator.validate = true;
    evaluator
}

/// Loads a graph file and makes an evaluator for it.
pub fn open(file: &Path, library: &Path) -> Result<(Arc<Graph>, Evaluator), String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let graph = Graph::from_json(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok((Arc::new(graph), evaluator(library)))
}

/// Reads `NAME=VALUE` overrides. Numbers, booleans and lists are read as
/// JSON; anything else is a string, and `=expr` is an expression.
pub fn parse_overrides(items: &[String]) -> Result<BTreeMap<String, ParamSpec>, String> {
    let mut overrides = BTreeMap::new();
    for item in items {
        let (name, value) = item
            .split_once('=')
            .ok_or_else(|| format!("`--set {item}` should look like NAME=VALUE"))?;
        let json = serde_json::from_str(value).unwrap_or_else(|_| serde_json::Value::String(value.to_owned()));
        let spec: ParamSpec = serde_json::from_value(json).map_err(|e| format!("--set {name}: {e}"))?;
        overrides.insert(name.to_owned(), spec);
    }
    Ok(overrides)
}

/// Cooks a graph to a scene. A graph that makes geometry (an asset) is put in
/// the neutral studio; see [`studio::studio`].
pub fn cook_scene(graph: &Arc<Graph>, evaluator: &mut Evaluator, context: &CookContext) -> Result<Scene, String> {
    let cooked = evaluator.cook(graph, context).map_err(|e| e.to_string())?;
    match cooked.value {
        Value::Scene(scene) => Ok((*scene).clone()),
        Value::Geometry(geometry) => studio::studio(geometry, graph.meta.preview.as_ref().map(|p| &p.camera)),
        other => Err(format!(
            "cannot render a {:?}; the graph must make a scene or geometry",
            other.ty()
        )),
    }
}

/// Writes a cooked value to `output`, as .glb or .obj by its extension. Returns the bytes written.
pub fn export(value: &Value, output: &Path, instancing: bool) -> Result<usize, String> {
    let bytes = match output.extension().and_then(|e| e.to_str()) {
        Some("glb") => {
            let scene = match value {
                Value::Scene(scene) => (**scene).clone(),
                Value::Geometry(geometry) => Scene::new(geometry.clone()).map_err(|e| e.to_string())?,
                other => return Err(format!("cannot export a {:?}", other.ty())),
            };
            let options = wurld_io::GlbOptions {
                instancing: if instancing {
                    wurld_io::GlbOptions::default().instancing
                } else {
                    None
                },
                ..Default::default()
            };
            wurld_io::export_glb_with(&scene, &options).map_err(|e| e.to_string())?
        }
        Some("obj") => {
            let geometry = match value {
                Value::Geometry(geometry) => geometry.clone(),
                Value::Scene(scene) => scene.root.clone(),
                other => return Err(format!("cannot export a {:?}", other.ty())),
            };
            wurld_io::export_obj(&geometry).map_err(|e| e.to_string())?.into_bytes()
        }
        _ => return Err(format!("cannot export to {}: use .glb or .obj", output.display())),
    };
    std::fs::write(output, &bytes).map_err(|e| format!("cannot write {}: {e}", output.display()))?;
    Ok(bytes.len())
}
