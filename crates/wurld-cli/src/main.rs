//! `wurld`: cook, check and (soon) render WURLD graphs from the command line.

use clap::{Parser, Subcommand};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use wurld_anim::Story;
use wurld_graph::{AssetResolver, CookContext, Cooked, Evaluator, FsResolver, Graph, ParamSpec, Value};

#[derive(Parser)]
#[command(name = "wurld", version, about = "Build 3D worlds procedurally.")]
struct Cli {
    /// The library folder (holding assets/ and places/). By default the
    /// nearest `library` folder beside or above the file, or the current folder.
    #[arg(long, global = true)]
    library: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a starter asset or place file into the library.
    New {
        /// `asset` or `place`.
        kind: String,
        /// `category/name` for an asset, a folder name for a place.
        id: String,
    },
    /// Cook a graph file and print what it made.
    Cook {
        file: PathBuf,
        #[command(flatten)]
        options: CookOptions,
        /// Cook this node instead of the graph's output.
        #[arg(long)]
        node: Option<String>,
        /// Print the statistics as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Check graph files without cooking: types, wires, parameters, assets.
    Check { files: Vec<PathBuf> },
    /// List node types, optionally those whose name or category contains a word.
    Nodes {
        filter: Option<String>,
        /// Print the full schema as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the assets in the library.
    Assets,
    /// Cook a graph and write it to a file: .obj now, .glb later.
    Export {
        file: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        options: CookOptions,
    },
    /// Render a still of a place. Not implemented yet.
    Render {
        file: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Render a story to frames. Prints the shot list; rendering is not implemented yet.
    Film { story: PathBuf },
    /// Render a thumbnail of every asset in the library. Not implemented yet.
    Thumbs,
}

#[derive(clap::Args)]
struct CookOptions {
    /// The frame to cook.
    #[arg(long, default_value_t = 0.0)]
    frame: f64,
    #[arg(long, default_value_t = 24.0)]
    fps: f64,
    /// The world seed.
    #[arg(long, default_value_t = 0)]
    seed: u32,
    /// Override a graph parameter: `--set stones=900` or `--set hour==$F/24`.
    #[arg(long = "set", value_name = "NAME=VALUE")]
    set: Vec<String>,
}

impl CookOptions {
    fn context(&self) -> Result<CookContext, String> {
        let mut overrides = BTreeMap::new();
        for item in &self.set {
            let (name, value) = item
                .split_once('=')
                .ok_or_else(|| format!("`--set {item}` should look like NAME=VALUE"))?;
            // Numbers, booleans and lists are read as JSON; anything else is a string.
            let json = serde_json::from_str(value).unwrap_or_else(|_| serde_json::Value::String(value.to_owned()));
            let spec: ParamSpec = serde_json::from_value(json).map_err(|e| format!("--set {name}: {e}"))?;
            overrides.insert(name.to_owned(), spec);
        }
        Ok(CookContext {
            frame: self.frame,
            fps: self.fps,
            seed: self.seed,
            overrides,
        })
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Exit code for commands that are not implemented yet.
const NOT_IMPLEMENTED: u8 = 2;

fn run(cli: Cli) -> Result<ExitCode, String> {
    let library = |beside: &Path| -> PathBuf {
        let start = beside
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        cli.library
            .clone()
            .or_else(|| FsResolver::find_library(start))
            .unwrap_or_else(|| PathBuf::from("library"))
    };
    match &cli.command {
        Command::New { kind, id } => new(&library(Path::new("./x")), kind, id)?,
        Command::Cook {
            file,
            options,
            node,
            json,
        } => {
            let (graph, mut evaluator) = open(file, &library(file))?;
            let context = options.context()?;
            let cooked = match node {
                Some(node) => evaluator.cook_node(&graph, node, &context),
                None => evaluator.cook(&graph, &context),
            }
            .map_err(|e| format!("{}: {e}", file.display()))?;
            if *json {
                let stats = serde_json::to_string_pretty(&cooked.stats).map_err(|e| e.to_string())?;
                println!("{stats}");
            } else {
                print_cook(file, &graph, &cooked);
            }
        }
        Command::Check { files } => {
            if files.is_empty() {
                return Err("give at least one file to check".into());
            }
            let mut failed = false;
            for file in files {
                let result = open(file, &library(file)).and_then(|(graph, evaluator)| {
                    evaluator
                        .check(&graph, &CookContext::default())
                        .map_err(|e| e.to_string())
                });
                match result {
                    Ok(jobs) => println!("ok     {} ({jobs} node results)", file.display()),
                    Err(error) => {
                        failed = true;
                        println!("FAILED {}: {error}", file.display());
                    }
                }
            }
            if failed {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Nodes { filter, json } => {
            let registry = wurld_nodes::registry();
            if *json {
                println!("{}", registry.catalog_json());
                return Ok(ExitCode::SUCCESS);
            }
            let filter = filter.as_deref().unwrap_or("");
            let mut category = "";
            let mut defs: Vec<_> = registry
                .iter()
                .filter(|d| d.name.contains(filter) || d.category.contains(filter))
                .collect();
            defs.sort_by(|a, b| (&a.category, &a.name).cmp(&(&b.category, &b.name)));
            for def in &defs {
                if def.category != category {
                    category = &def.category;
                    println!("\n{category}");
                }
                println!("  {:<18} {}", def.name, def.doc);
                if !filter.is_empty() {
                    for input in &def.inputs {
                        println!("      input {:<14} {:?} ({:?})", input.name, input.ty, input.kind);
                    }
                    for param in &def.params {
                        let default = serde_json::to_string(&param.default).unwrap_or_default();
                        println!("      {:<20} {:?} = {default}  {}", param.name, param.ty, param.doc);
                    }
                }
            }
            println!(
                "\n{} node types. Give a word to filter and see inputs and parameters.",
                defs.len()
            );
        }
        Command::Assets => {
            let library = library(Path::new("./x"));
            let resolver = FsResolver::new(&library);
            let ids = resolver.list();
            for id in &ids {
                match resolver.resolve(id) {
                    Ok(graph) => println!("{id:<28} {:<24} {}", graph.meta.name, graph.meta.tags.join(", ")),
                    Err(error) => println!("{id:<28} FAILED: {error}"),
                }
            }
            println!("{} assets in {}", ids.len(), library.display());
        }
        Command::Export { file, output, options } => {
            let (graph, mut evaluator) = open(file, &library(file))?;
            let cooked = evaluator
                .cook(&graph, &options.context()?)
                .map_err(|e| format!("{}: {e}", file.display()))?;
            let geometry = match &cooked.value {
                Value::Geometry(geometry) => geometry.clone(),
                Value::Scene(scene) => scene.root.clone(),
                other => return Err(format!("cannot export a {:?}", other.ty())),
            };
            match output.extension().and_then(|e| e.to_str()) {
                Some("obj") => {
                    let text = wurld_io::obj::export_obj(&geometry).map_err(|e| e.to_string())?;
                    std::fs::write(output, text).map_err(|e| format!("cannot write {}: {e}", output.display()))?;
                    println!("wrote {}", output.display());
                }
                _ => {
                    eprintln!("wurld export: only .obj is implemented so far (.glb is the job of wurld-io)");
                    return Ok(ExitCode::from(NOT_IMPLEMENTED));
                }
            }
        }
        Command::Film { story } => {
            let text = std::fs::read_to_string(story).map_err(|e| format!("cannot read {}: {e}", story.display()))?;
            let film = Story::from_json(&text).map_err(|e| format!("{}: {e}", story.display()))?;
            println!(
                "{} — {:.1} s, {} frames at {} fps, {}x{}",
                film.title,
                film.duration(),
                film.frames(),
                film.fps,
                film.resolution[0],
                film.resolution[1]
            );
            let mut start = 0.0;
            for beat in &film.beats {
                println!("  {} {}", beat.id, beat.title);
                for shot in &beat.shots {
                    println!(
                        "    {start:>7.2} s  {:<16} {:>5.1} s  in {}",
                        shot.id, shot.duration, shot.place
                    );
                    start += shot.duration;
                }
            }
            eprintln!("wurld film: rendering is not implemented yet (wurld-render, wurld-gpu)");
            return Ok(ExitCode::from(NOT_IMPLEMENTED));
        }
        Command::Render { .. } | Command::Thumbs => {
            // The signatures exist so this compiles against them from day one.
            let _ = (
                wurld_render::RenderSettings::default(),
                wurld_gpu::GpuSettings::default(),
            );
            eprintln!("wurld: this command is not implemented yet (wurld-render, wurld-gpu, wurld-io)");
            return Ok(ExitCode::from(NOT_IMPLEMENTED));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Loads a graph file and makes an evaluator over the node library and the asset library.
fn open(file: &Path, library: &Path) -> Result<(Arc<Graph>, Evaluator), String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let graph = Graph::from_json(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut evaluator = Evaluator::new(Arc::new(wurld_nodes::registry()), Arc::new(FsResolver::new(library)));
    evaluator.validate = true;
    Ok((Arc::new(graph), evaluator))
}

fn print_cook(file: &Path, graph: &Graph, cooked: &Cooked) {
    let stats = &cooked.stats;
    let title = if graph.meta.name.is_empty() {
        file.display().to_string()
    } else {
        graph.meta.name.clone()
    };
    println!("{title}");
    println!("  {:<36} {:<16} {:>9}  result", "node", "type", "ms");
    for node in &stats.nodes {
        println!(
            "  {:<36} {:<16} {:>9.2}  {}",
            node.path,
            node.ty,
            node.seconds * 1000.0,
            node.summary
        );
    }
    println!(
        "  {} nodes cooked, {} cached, in {:.1} ms (plan {:.1} ms)",
        stats.nodes.len(),
        stats.cached,
        stats.cook_seconds * 1000.0,
        stats.plan_seconds * 1000.0
    );
    println!("output: {}", cooked.value.summary());
    let root = match &cooked.value {
        Value::Geometry(geometry) => geometry.clone(),
        Value::Scene(scene) => {
            let names: Vec<&str> = scene.cameras.iter().map(|c| c.name.as_str()).collect();
            println!("  cameras: {}", names.join(", "));
            let materials: Vec<&str> = scene.materials.keys().map(String::as_str).collect();
            println!("  materials: {}", materials.join(", "));
            let sun = scene.environment.sun;
            println!("  sun: azimuth {}°, elevation {}°", sun.azimuth, sun.elevation);
            scene.root.clone()
        }
        _ => return,
    };
    let flat = root.flatten();
    let triangles = |mesh: &wurld_core::Geometry| {
        (0..mesh.num_prims())
            .map(|p| mesh.prim_vertices(p).len().saturating_sub(2))
            .sum::<usize>()
    };
    let per_mesh: Vec<usize> = flat.meshes.iter().map(|m| triangles(m)).collect();
    let drawn: usize = flat.instances.iter().map(|i| per_mesh[i.mesh as usize]).sum();
    println!(
        "  {} distinct meshes ({} triangles stored), {} placements ({} triangles drawn)",
        flat.meshes.len(),
        per_mesh.iter().sum::<usize>(),
        flat.instances.len(),
        drawn
    );
    let bounds = root.bounds();
    if !bounds.is_empty() {
        println!("  bounds: {:.2} to {:.2} m", bounds.min, bounds.max);
    }
}

fn new(library: &Path, kind: &str, id: &str) -> Result<(), String> {
    let (path, text) = match kind {
        "asset" => {
            let (category, name) = id.split_once('/').ok_or("an asset id looks like `category/name`")?;
            (
                library.join(format!("assets/{id}.json")),
                ASSET_TEMPLATE
                    .replace("{id}", id)
                    .replace("{category}", category)
                    .replace("{name}", name),
            )
        }
        "place" => (
            library.join(format!("places/{id}/place.json")),
            PLACE_TEMPLATE.replace("{id}", id),
        ),
        other => return Err(format!("cannot make a new `{other}`; choose `asset` or `place`")),
    };
    if path.exists() {
        return Err(format!("{} already exists", path.display()));
    }
    Graph::from_json(&text).map_err(|e| format!("the built-in template is broken: {e}"))?;
    let folder = path.parent().expect("the path has a folder");
    std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("wrote {}", path.display());
    println!("next: wurld cook {}", path.display());
    Ok(())
}

const ASSET_TEMPLATE: &str = r#"{
  "wurld": 1,
  "kind": "asset",
  "meta": {
    "id": "{id}",
    "name": "{name}",
    "category": "{category}",
    "tags": [],
    "licence": "CC0-1.0",
    "author": "",
    "source": "",
    "description": ""
  },
  "params": [
    { "name": "size", "type": "float", "default": 1, "min": 0.1, "max": 10, "doc": "Overall size in metres." }
  ],
  "nodes": {
    "shape": { "type": "box", "params": { "size": "=ch(\"../size\")", "centre": [0, "=ch(\"../size\") / 2", 0] } },
    "surface": { "type": "material", "params": { "name": "{id}", "base_color": [0.6, 0.6, 0.6] } },
    "out": { "type": "material_assign", "inputs": { "in": "shape", "material": "surface" } }
  },
  "output": "out"
}
"#;

const PLACE_TEMPLATE: &str = r#"{
  "wurld": 1,
  "kind": "place",
  "meta": { "id": "{id}", "name": "{id}", "description": "" },
  "params": [
    { "name": "hour", "type": "float", "default": 9, "min": 0, "max": 24, "doc": "Local hour of day." }
  ],
  "nodes": {
    "ground": { "type": "grid", "params": { "size": [100, 0, 100], "columns": 50, "rows": 50 } },
    "out": {
      "type": "scene_output",
      "inputs": { "geometry": ["ground"] },
      "params": { "sun_elevation": "=max(2, 90 - abs(ch(\"../hour\") - 12) * 15)", "camera_position": [0, 3, 30] }
    }
  },
  "output": "out"
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_cook() {
        for (text, expect) in [(ASSET_TEMPLATE, "geometry"), (PLACE_TEMPLATE, "scene")] {
            let graph = Arc::new(
                Graph::from_json(
                    &text
                        .replace("{id}", "prop/thing")
                        .replace("{category}", "prop")
                        .replace("{name}", "thing"),
                )
                .unwrap(),
            );
            let mut evaluator = Evaluator::new(
                Arc::new(wurld_nodes::registry()),
                Arc::new(wurld_graph::MemoryResolver::new()),
            );
            let cooked = evaluator.cook(&graph, &CookContext::default()).unwrap();
            assert!(cooked.value.summary().starts_with(expect), "{}", cooked.value.summary());
        }
    }

    #[test]
    fn set_reads_json_strings_and_expressions() {
        let options = CookOptions {
            frame: 0.0,
            fps: 24.0,
            seed: 0,
            set: vec!["a=3".into(), "b=rain".into(), "c==$F*2".into(), "d=[1,2,3]".into()],
        };
        let overrides = options.context().unwrap().overrides;
        assert_eq!(overrides["a"], ParamSpec::Num(3.0));
        assert_eq!(overrides["b"], ParamSpec::Str("rain".into()));
        assert_eq!(overrides["c"], ParamSpec::Expr("$F*2".into()));
        assert!(matches!(&overrides["d"], ParamSpec::List(items) if items.len() == 3));
        assert!(
            CookOptions {
                set: vec!["oops".into()],
                ..options
            }
            .context()
            .is_err()
        );
    }
}
