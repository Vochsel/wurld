//! `wurld`: cook, check and (soon) render WURLD graphs from the command line.

mod commands;

use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use wurld_anim::Story;
use wurld_cli::script::{Built, build, find_scripts, open_file};
use wurld_cli::shoot::{StillOptions, parse_size};
use wurld_cli::{library_for, open, parse_overrides};
use wurld_graph::{AssetResolver, CookContext, Cooked, FsResolver, Graph, Value};

#[derive(Parser)]
#[command(name = "wurld", version, about = "Build 3D worlds procedurally.")]
struct Cli {
    /// The library folder (holding assets/ and places/). By default the
    /// nearest `library` folder beside or above the file, or the current folder.
    #[arg(long, global = true)]
    library: Option<PathBuf>,
    /// The path tracer for render, film, make and bench: `cpu` (the reference: the same bits
    /// everywhere), `gpu` (any adapter, software included; fails without one), or `auto`
    /// (the GPU if there is a hardware one and the scene fits it, else the CPU).
    #[arg(long, global = true, default_value = "auto")]
    device: String,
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
    /// Check graph files (.json or .js) without cooking: types, wires, parameters, assets.
    Check { files: Vec<PathBuf> },
    /// Write a graph file as the script that makes it.
    ToJs {
        file: PathBuf,
        /// Where to write. By default the script is printed.
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Compile scripts (.js) to the graph files beside them (.json). With no paths: every script in the library.
    Build {
        paths: Vec<PathBuf>,
        /// Write nothing; fail if a compiled file is out of date.
        #[arg(long)]
        check: bool,
    },
    /// Print the hash of the graph a file holds or a script makes: the same natively and in the browser.
    Hash { files: Vec<PathBuf> },
    /// Regenerate the script library from the node registry: wurld.js, wurld.d.ts and nodes.rs.
    ScriptApi {
        /// The wurld-script crate folder.
        #[arg(long, default_value = "crates/wurld-script")]
        out: PathBuf,
    },
    /// List node types, optionally those whose name or category contains a word.
    Nodes {
        filter: Option<String>,
        /// Print the full schema as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the assets in the library.
    Assets,
    /// Cook a graph and write it to a file: .glb (meshes, instances, materials, cameras) or .obj.
    Export {
        file: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[command(flatten)]
        options: CookOptions,
        /// In .glb, write a node for every placement instead of EXT_mesh_gpu_instancing.
        #[arg(long)]
        no_instancing: bool,
    },
    /// Render a still of a place, or of an asset in the studio, to .png or .exr.
    Render {
        file: PathBuf,
        /// Where to write: .png is the graded picture, .exr the linear frame with all its layers.
        #[arg(short, long, default_value = "render.png")]
        output: PathBuf,
        #[command(flatten)]
        options: CookOptions,
        #[command(flatten)]
        look: LookOptions,
    },
    /// Time the CPU and GPU path tracers on a place or asset: paths and samples per second.
    Bench {
        file: PathBuf,
        #[command(flatten)]
        options: CookOptions,
        /// A camera of the scene by name. The default is its first camera.
        #[arg(long)]
        camera: Option<String>,
        /// Width and height in pixels.
        #[arg(long, default_value = "320x180")]
        size: String,
        /// Paths per pixel that are timed, after one that is not.
        #[arg(long, default_value_t = 8)]
        samples: u32,
    },
    /// Render a story to a film (.mp4). Takes are cached, so a stopped run resumes.
    Film {
        story: PathBuf,
        /// The film file. Without it, takes are rendered into the cache and nothing is encoded.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Print the shot list and stop.
        #[arg(long)]
        list: bool,
        /// Fast preview: half size, 8 samples, short paths, no motion blur.
        #[arg(long)]
        draft: bool,
        /// Only this shot.
        #[arg(long)]
        shot: Option<String>,
        /// Only these frames, as 0..48 (the end is not included) or one frame number.
        #[arg(long)]
        frames: Option<String>,
        /// Takes to render at the same time.
        #[arg(long, default_value_t = 1)]
        jobs: usize,
        /// Width and height in pixels, as 1280x720. The default is the story's.
        #[arg(long)]
        size: Option<String>,
        /// Paths per pixel.
        #[arg(long, default_value_t = 64)]
        samples: u32,
        /// Let noisy pixels, such as hair, take up to this many times the samples.
        #[arg(long, default_value_t = 1)]
        adaptive: u32,
        /// Where takes are kept. The default is .wurld-cache beside the story.
        #[arg(long)]
        cache: Option<PathBuf>,
        /// Also write every finished frame as a PNG into this folder.
        #[arg(long)]
        frames_dir: Option<PathBuf>,
        /// A sound file to put under the pictures, from the first frame.
        #[arg(long)]
        sound: Option<PathBuf>,
        /// Grades as a JSON file (see `wurld_cli::film::Look`). The default is <story>.look.json if it exists.
        #[arg(long)]
        look: Option<PathBuf>,
        /// Show each beat's title over its first seconds.
        #[arg(long)]
        titles: bool,
        /// Keep the render's noise instead of filtering it.
        #[arg(long)]
        no_denoise: bool,
        /// Fraction of each frame the shutter is open (0 turns motion blur off).
        #[arg(long, default_value_t = 0.5)]
        shutter: f32,
    },
    /// Render a thumbnail of every asset into library/thumbs, with a contact sheet.
    Thumbs {
        /// Only assets whose id contains this.
        filter: Option<String>,
        /// Edge of the thumbnails in pixels.
        #[arg(long, default_value_t = 256)]
        size: u32,
        #[arg(long, default_value_t = 48)]
        samples: u32,
        /// Where to write. The default is thumbs/ in the library.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Render even what has not changed.
        #[arg(long)]
        force: bool,
    },
    /// Run a production: story, layout, assets, animation, fx, lighting, render, comp, edit, sound, deliver, QC.
    Make {
        /// A production folder, its production.json, or the id of one under library/productions.
        production: PathBuf,
        #[command(flatten)]
        run: RunOptions,
        /// Run this stage and what it needs, then stop.
        #[arg(long)]
        stage: Option<String>,
        /// Work on one shot: render and comp it alone.
        #[arg(long)]
        shot: Option<String>,
        /// Say what would run and for how long, from measured costs; make nothing.
        #[arg(long)]
        dry_run: bool,
        /// Run again even if nothing changed (with --stage, only that stage).
        #[arg(long)]
        force: bool,
        /// Stages, and takes, that may run at the same time.
        #[arg(long, default_value_t = 2)]
        jobs: usize,
    },
    /// Show what a production's run has made, and what is stale or missing.
    Status {
        production: PathBuf,
        #[command(flatten)]
        run: RunOptions,
        #[arg(long)]
        json: bool,
    },
    /// Show what the automated review found in a production's run, with fixes. Fails if there are errors.
    Review {
        production: PathBuf,
        #[command(flatten)]
        run: RunOptions,
        /// Print the findings as JSON, for a program.
        #[arg(long)]
        json: bool,
        /// Write the mechanical fixes into the production's override files.
        #[arg(long)]
        apply: bool,
    },
}

#[derive(clap::Args)]
struct RunOptions {
    /// draft, preview or final.
    #[arg(long, default_value = "draft")]
    quality: String,
    /// Where runs are kept. The default is renders/<production id> beside the library.
    #[arg(short, long)]
    out: Option<PathBuf>,
}

impl RunOptions {
    fn quality(&self) -> Result<wurld_pipeline::QualityName, String> {
        wurld_pipeline::QualityName::parse(&self.quality)
    }
}

#[derive(clap::Args)]
struct LookOptions {
    /// A camera of the scene by name. The default is its first camera.
    #[arg(long)]
    camera: Option<String>,
    /// Width and height in pixels, as 960x540. Assets default to 640x640.
    #[arg(long)]
    size: Option<String>,
    /// Paths per pixel.
    #[arg(long, default_value_t = 64)]
    samples: u32,
    /// Let noisy pixels, such as hair, take up to this many times the samples.
    #[arg(long, default_value_t = 1)]
    adaptive: u32,
    /// Changes the pattern of the noise and nothing else.
    #[arg(long, default_value_t = 0)]
    noise_seed: u32,
    /// Keep the render's noise instead of filtering it.
    #[arg(long)]
    no_denoise: bool,
    /// Stops of exposure to add.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    exposure: f32,
    /// A grade as a JSON file (see `wurld_render::comp::Grade`).
    #[arg(long)]
    grade: Option<PathBuf>,
    /// Seconds the shutter is open, for motion blur.
    #[arg(long, default_value_t = 0.0)]
    shutter: f32,
    /// Longest path in bounces.
    #[arg(long, default_value_t = 6)]
    bounces: u32,
}

impl LookOptions {
    fn still(&self, asset: bool) -> Result<(StillOptions, Option<wurld_render::comp::Lut>), String> {
        let (width, height) = match &self.size {
            Some(size) => parse_size(size)?,
            None if asset => (640, 640),
            None => (960, 540),
        };
        let (mut grade, mut lut) = (wurld_render::comp::Grade::still(), None);
        if let Some(path) = &self.grade {
            let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            grade = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            lut = wurld_cli::shoot::load_lut(&grade, path.parent().unwrap_or(Path::new(".")))?;
        }
        grade.exposure += self.exposure;
        Ok((
            StillOptions {
                width,
                height,
                samples: self.samples,
                adaptive: self.adaptive,
                seed: self.noise_seed,
                camera: self.camera.clone(),
                denoise: !self.no_denoise,
                grade,
                shutter: self.shutter,
                max_bounces: self.bounces,
                ..Default::default()
            },
            lut,
        ))
    }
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
        Ok(CookContext {
            frame: self.frame,
            fps: self.fps,
            seed: self.seed,
            overrides: parse_overrides(&self.set)?,
        })
    }
}

fn main() -> ExitCode {
    wurld_script::install();
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    let library = |beside: &Path| -> PathBuf { library_for(beside, cli.library.as_deref()) };
    let device = wurld_cli::device::Device::parse(&cli.device)?;
    match &cli.command {
        Command::New { kind, id } => new(&library(Path::new("./x")), kind, id)?,
        Command::Cook {
            file,
            options,
            node,
            json,
        } => {
            let opened = open_file(file)?;
            let (graph, mut evaluator) = (opened.graph.clone(), wurld_cli::evaluator(&library(file)));
            let context = options.context()?;
            let cooked = match node {
                Some(node) => evaluator.cook_node(&graph, node, &context),
                None => evaluator.cook(&graph, &context),
            }
            .map_err(|e| match &opened.script {
                Some(_) => opened.explain(&e),
                None => format!("{}: {e}", file.display()),
            })?;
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
                let result = open_file(file).and_then(|opened| {
                    wurld_cli::evaluator(&library(file))
                        .check(&opened.graph, &CookContext::default())
                        .map_err(|e| opened.explain(&e))
                });
                match result {
                    Ok(jobs) => println!("ok     {} ({jobs} node results)", file.display()),
                    // A script's errors already say where they are: `place.js:14:19: ...`.
                    Err(error) if error.starts_with(&file.display().to_string()) => {
                        failed = true;
                        println!("FAILED {error}");
                    }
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
        Command::ToJs { file, output } => {
            let opened = open_file(file)?;
            let script = wurld_script::to_js(&opened.graph, &wurld_nodes::registry());
            match output {
                Some(output) => {
                    std::fs::write(output, script).map_err(|e| format!("cannot write {}: {e}", output.display()))?;
                    println!("wrote {}", output.display());
                }
                None => print!("{script}"),
            }
        }
        Command::Build { paths, check } => {
            let paths = if paths.is_empty() {
                vec![library(Path::new("./x"))]
            } else {
                paths.clone()
            };
            let mut failed = false;
            for (script, built) in build(&find_scripts(&paths), *check) {
                let json = script.with_extension("json");
                match built {
                    Built::Current => println!("ok     {}", json.display()),
                    Built::Written if *check => {
                        failed = true;
                        println!("STALE  {}: run `wurld build {}`", json.display(), script.display());
                    }
                    Built::Written => println!("wrote  {}", json.display()),
                    Built::Module => println!("module {}", script.display()),
                    Built::Failed(error) => {
                        failed = true;
                        println!("FAILED {error}");
                    }
                }
            }
            if failed {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Hash { files } => {
            for file in files {
                println!(
                    "{}  {}",
                    wurld_script::graph_hash(&open_file(file)?.graph),
                    file.display()
                );
            }
        }
        Command::ScriptApi { out } => {
            if !out.join("js/runtime.js").is_file() {
                return Err(format!("{} is not the wurld-script crate; pass --out", out.display()));
            }
            for (file, text) in wurld_script::api::files(&wurld_nodes::registry()) {
                let path = out.join(file);
                if std::fs::read_to_string(&path).is_ok_and(|old| old == text) {
                    println!("ok     {}", path.display());
                } else {
                    std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                    println!("wrote  {}", path.display());
                }
            }
            println!("the `wurld` binary carries wurld.js: build it again to run scripts against a changed runtime");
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
        Command::Export {
            file,
            output,
            options,
            no_instancing,
        } => {
            let (graph, mut evaluator) = open(file, &library(file))?;
            let cooked = evaluator
                .cook(&graph, &options.context()?)
                .map_err(|e| format!("{}: {e}", file.display()))?;
            let written = wurld_cli::export(&cooked.value, output, !*no_instancing)?;
            println!("wrote {} ({written} bytes)", output.display());
        }
        Command::Film {
            story,
            output,
            list,
            draft,
            shot,
            frames,
            jobs,
            size,
            samples,
            adaptive,
            cache,
            frames_dir,
            sound,
            look,
            titles,
            no_denoise,
            shutter,
        } => {
            use wurld_cli::film::{FilmOptions, describe, film, parse_frames};
            if *list {
                let text =
                    std::fs::read_to_string(story).map_err(|e| format!("cannot read {}: {e}", story.display()))?;
                let parsed = Story::from_json(&text).map_err(|e| format!("{}: {e}", story.display()))?;
                print!("{}", describe(&parsed));
                return Ok(ExitCode::SUCCESS);
            }
            let look = match look {
                Some(path) => {
                    let text =
                        std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
                    Some(serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?)
                }
                None => None,
            };
            let options = FilmOptions {
                output: output.clone(),
                cache: cache.clone(),
                frames_dir: frames_dir.clone(),
                sound: sound.clone(),
                size: size.as_deref().map(parse_size).transpose()?,
                samples: *samples,
                adaptive: *adaptive,
                draft: *draft,
                shot: shot.clone(),
                frames: frames.as_deref().map(parse_frames).transpose()?,
                jobs: *jobs,
                denoise: !*no_denoise,
                shutter: *shutter,
                look,
                titles: *titles,
                device,
                ..Default::default()
            };
            let report = film(story, &library(story), &options, &|line| println!("{line}"))?;
            println!(
                "{} frames from {} takes ({} rendered, {} reused) in {:.1} s; takes are in {}",
                report.frames,
                report.rendered + report.reused,
                report.rendered,
                report.reused,
                report.seconds,
                report.cache.display()
            );
            if let Some(output) = &report.output {
                println!("wrote {}", output.display());
            }
        }
        Command::Render {
            file,
            output,
            options,
            look,
        } => {
            let (graph, mut evaluator) = open(file, &library(file))?;
            let (mut still_options, lut) = look.still(graph.kind == wurld_graph::GraphKind::Asset)?;
            still_options.device = device;
            let still = wurld_cli::shoot::shoot(
                &graph,
                &mut evaluator,
                &options.context()?,
                &still_options,
                lut.as_ref(),
            )
            .map_err(|e| format!("{}: {e}", file.display()))?;
            wurld_cli::shoot::save(&still, output)?;
            println!(
                "wrote {} ({}x{}, {} spp on the {}; {} triangles in {} objects, {} instances; cook {:.2} s, render {:.2} s, finish {:.2} s)",
                output.display(),
                still.frame.width,
                still.frame.height,
                still_options.samples,
                still.device.name(),
                still.stats.triangles,
                still.stats.objects,
                still.stats.instances,
                still.cook_seconds,
                still.render_seconds,
                still.finish_seconds
            );
        }
        Command::Thumbs {
            filter,
            size,
            samples,
            output,
            force,
        } => {
            let options = wurld_cli::thumbs::ThumbOptions {
                size: *size,
                samples: *samples,
                output: output.clone(),
                filter: filter.clone(),
                force: *force,
                ..Default::default()
            };
            let report = wurld_cli::thumbs::thumbs(&library(Path::new("./x")), &options, &|line| println!("{line}"))?;
            println!(
                "{} rendered, {} up to date, {} failed, in {}",
                report.rendered.len(),
                report.kept.len(),
                report.failed.len(),
                report.folder.display()
            );
            if let Some(sheet) = &report.sheet {
                println!("contact sheet: {}", sheet.display());
            }
            if !report.failed.is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Make {
            production,
            run,
            stage,
            shot,
            dry_run,
            force,
            jobs,
        } => return commands::make(&cli, production, run, stage, shot, *dry_run, *force, *jobs, device),
        Command::Bench {
            file,
            options,
            camera,
            size,
            samples,
        } => {
            return commands::bench(
                &cli,
                file,
                &options.context()?,
                camera.as_deref(),
                size,
                *samples,
                device,
            );
        }
        Command::Status { production, run, json } => return commands::status(&cli, production, run, *json),
        Command::Review {
            production,
            run,
            json,
            apply,
        } => return commands::review(&cli, production, run, *json, *apply),
    }
    Ok(ExitCode::SUCCESS)
}

/// A tree can place thousands of shoots, and a landscape thousands of
/// that same tree. Count each mesh once without expanding its placements.
fn triangle_counts(census: &wurld_core::Census) -> (u64, u64) {
    let (mut stored, mut drawn) = (0_u64, 0_u64);
    for (mesh, copies) in &census.meshes {
        let count = (0..mesh.num_prims())
            .filter(|&p| mesh.prim_kind(p) == wurld_core::PrimKind::Polygon)
            .map(|p| mesh.prim_vertices(p).len().saturating_sub(2) as u64)
            .sum::<u64>();
        stored = stored.saturating_add(count);
        drawn = drawn.saturating_add(count.saturating_mul(*copies));
    }
    (stored, drawn)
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
    let census = root.census();
    let (stored, drawn) = triangle_counts(&census);
    println!(
        "  {} distinct meshes ({stored} triangles stored), {} placements ({drawn} triangles drawn)",
        census.meshes.len(),
        census.placements()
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
    // The script is the source; the graph file beside it is its compiled form.
    let script = path.with_extension("js");
    if script.exists() {
        return Err(format!("{} already exists", script.display()));
    }
    let graph = Graph::from_json(&text).map_err(|e| format!("the built-in template is broken: {e}"))?;
    let folder = path.parent().expect("the path has a folder");
    std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    std::fs::write(&script, wurld_script::to_js(&graph, &wurld_nodes::registry()))
        .map_err(|e| format!("cannot write {}: {e}", script.display()))?;
    std::fs::write(&path, graph.to_json()).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("wrote {} and its compiled {}", script.display(), path.display());
    println!("next: edit the script, then wurld cook {}", script.display());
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
    use std::sync::Arc;
    use wurld_core::{Geometry, Mat4, Vec3};
    use wurld_graph::{Evaluator, ParamSpec};

    #[test]
    fn cook_counts_nested_placements_without_expanding_the_forest() {
        let mut leaf = Geometry::from_points(vec![Vec3::ZERO, Vec3::X, Vec3::Y]);
        leaf.add_polygon(&[0, 1, 2]);
        let mut tree = Geometry::from_points(vec![Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y]);
        tree.add_polygon(&[0, 1, 2, 3]);
        tree.add_polyline(&[0, 1, 2]);
        let id = tree.instances.add_prototype(Arc::new(leaf));
        tree.instances.extend(std::iter::repeat_n((id, Mat4::IDENTITY), 3));
        let mut forest = Arc::new(tree);
        for _ in 0..4 {
            let mut group = Geometry::new();
            let id = group.instances.add_prototype(forest);
            group.instances.extend(std::iter::repeat_n((id, Mat4::IDENTITY), 256));
            forest = Arc::new(group);
        }
        let census = forest.census();
        let trees = 1_u64 << 32;
        assert_eq!(census.meshes.len(), 2);
        assert_eq!(census.placements(), 4 * trees);
        assert_eq!(triangle_counts(&census), (3, 5 * trees));
    }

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
