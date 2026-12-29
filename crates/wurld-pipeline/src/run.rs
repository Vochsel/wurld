//! The stage graph and the runner: keys, the manifest, resuming, estimates.

use crate::cost::{Costs, Estimate, human};
use crate::grammar::ShotNote;
use crate::production::{Production, Quality, QualityName};
use crate::stages;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use wurld_anim::Story;
use wurld_core::StableHasher;

/// Bump when a stage's results change, so old work is not reused.
const PIPELINE_VERSION: u64 = 1;

/// The departments of a production, in the order they are usually thought of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Performance,
    Story,
    Layout,
    Assets,
    Animation,
    Fx,
    Lighting,
    Render,
    Comp,
    Edit,
    Sound,
    Deliver,
    Qc,
}

impl Stage {
    pub const ALL: [Stage; 13] = [
        Stage::Performance,
        Stage::Story,
        Stage::Layout,
        Stage::Assets,
        Stage::Animation,
        Stage::Fx,
        Stage::Lighting,
        Stage::Render,
        Stage::Comp,
        Stage::Edit,
        Stage::Sound,
        Stage::Deliver,
        Stage::Qc,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Stage::Performance => "performance",
            Stage::Story => "story",
            Stage::Layout => "layout",
            Stage::Assets => "assets",
            Stage::Animation => "animation",
            Stage::Fx => "fx",
            Stage::Lighting => "lighting",
            Stage::Render => "render",
            Stage::Comp => "comp",
            Stage::Edit => "edit",
            Stage::Sound => "sound",
            Stage::Deliver => "deliver",
            Stage::Qc => "qc",
        }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        Self::ALL.into_iter().find(|s| s.name() == text).ok_or_else(|| {
            let names: Vec<&str> = Self::ALL.iter().map(|s| s.name()).collect();
            format!("there is no stage `{text}`; the stages are: {}", names.join(", "))
        })
    }

    /// What must be finished before this stage can run.
    pub fn needs(self) -> &'static [Stage] {
        match self {
            Stage::Performance => &[],
            Stage::Story => &[Stage::Performance],
            Stage::Layout | Stage::Assets | Stage::Animation | Stage::Fx => &[Stage::Story],
            Stage::Lighting => &[Stage::Layout],
            Stage::Render => &[Stage::Assets, Stage::Animation, Stage::Fx],
            Stage::Comp => &[Stage::Render, Stage::Lighting],
            Stage::Edit => &[Stage::Comp],
            Stage::Sound => &[Stage::Performance, Stage::Animation, Stage::Fx],
            Stage::Deliver => &[Stage::Edit, Stage::Sound],
            Stage::Qc => &[Stage::Deliver],
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Stage::Performance => "lay the cast's acting on the clock; speak the lines",
            Stage::Story => "resolve shot templates and overrides into a story; check continuity and pacing",
            Stage::Layout => "previz: a rough animatic and a storyboard sheet",
            Stage::Assets => "check every place and asset the shots use; gather thumbnails",
            Stage::Animation => "track each subject through its shots; find footfalls",
            Stage::Fx => "run simulations through each shot; note weather and water",
            Stage::Lighting => "read the light of each shot; balance exposure between shots",
            Stage::Render => "path trace every take",
            Stage::Comp => "grade, dissolve and caption the frames",
            Stage::Edit => "cut the film: title cards, the frame order, the silent picture",
            Stage::Sound => "ambience and effects tied to the scenes",
            Stage::Deliver => "the film with sound, poster, contact sheet, report",
            Stage::Qc => "automated review of pictures, scenes, lengths and loudness",
        }
    }

    /// Every stage this one rests on, and itself, in running order.
    pub fn closure(self) -> Vec<Stage> {
        let mut set = vec![self];
        let mut i = 0;
        while i < set.len() {
            for &need in set[i].needs() {
                if !set.contains(&need) {
                    set.push(need);
                }
            }
            i += 1;
        }
        set.sort();
        set
    }
}

/// What the pipeline asks its host to do: the film and thumbnail functions of `wurld_cli`.
pub trait Backend: Sync {
    /// Renders a story, or part of one, as `wurld film` does.
    fn film(&self, request: &FilmRequest, progress: &(dyn Fn(&str) + Sync)) -> Result<FilmResult, String>;

    /// Renders the thumbnail of one asset into `folder/<id>.png`.
    fn thumbnail(&self, library: &Path, asset: &str, size: u32, samples: u32, folder: &Path) -> Result<(), String>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilmRequest {
    pub story: PathBuf,
    pub library: PathBuf,
    /// Where takes are kept.
    pub cache: PathBuf,
    /// The film file; `None` only renders takes.
    pub output: Option<PathBuf>,
    /// Also write finished frames here as PNG.
    pub frames_dir: Option<PathBuf>,
    pub size: (u32, u32),
    pub samples: u32,
    pub draft: bool,
    pub shot: Option<String>,
    /// A look file, in the shape of `wurld film --look`.
    pub look: Option<PathBuf>,
    pub jobs: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FilmResult {
    pub frames: u64,
    pub rendered: usize,
    pub reused: usize,
    pub seconds: f64,
}

/// A backend for work that renders nothing, such as `status`.
pub struct NoBackend;

impl Backend for NoBackend {
    fn film(&self, _: &FilmRequest, _: &(dyn Fn(&str) + Sync)) -> Result<FilmResult, String> {
        Err("this run has no renderer".into())
    }

    fn thumbnail(&self, _: &Path, _: &str, _: u32, _: u32, _: &Path) -> Result<(), String> {
        Err("this run has no renderer".into())
    }
}

/// What a stage hands back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// Files and folders worth opening, relative to the run's folder.
    pub outputs: Vec<String>,
    /// One line for the log and the manifest.
    pub note: String,
    /// How much work it was (frames, shots, seconds of sound), for learning costs.
    pub units: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Done,
    Failed,
}

/// The manifest's record of a stage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// Hash of everything that decided the result, as hex.
    pub key: String,
    pub state: State,
    pub seconds: f64,
    /// Unix time the stage finished.
    pub finished: u64,
    #[serde(default)]
    pub outputs: Vec<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `manifest.json`: what has been made in a run folder, and from what.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub production: String,
    pub quality: String,
    pub stages: BTreeMap<String, Record>,
}

/// Everything a stage may use.
pub struct Ctx<'a> {
    pub production: &'a Production,
    /// The production's folder.
    pub folder: PathBuf,
    /// The library the shots cook against: the real one, or an overlay with the production's own places.
    pub library: PathBuf,
    /// The folder of this run: `<out>/<quality>`.
    pub out: PathBuf,
    pub quality: Quality,
    pub backend: &'a dyn Backend,
    /// Only this shot, when iterating on one.
    pub shot: Option<String>,
    pub jobs: usize,
    pub progress: &'a (dyn Fn(&str) + Sync),
    pub(crate) digests: Mutex<BTreeMap<String, u64>>,
    pub(crate) costs: Mutex<Costs>,
}

impl Ctx<'_> {
    pub fn dir(&self, stage: Stage) -> PathBuf {
        self.out.join(stage.name())
    }

    pub fn say(&self, stage: Stage, message: &str) {
        (self.progress)(&format!("{:<9} {message}", stage.name()));
    }

    /// The story the story stage resolved, at the production's format.
    pub fn story(&self) -> Result<Story, String> {
        let path = self.dir(Stage::Story).join("story.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Story::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The story at this run's frame rate and picture size.
    pub fn story_at(&self, fps: f64, size: (u32, u32)) -> Result<Story, String> {
        let mut story = self.story()?;
        story.fps = fps;
        story.resolution = [size.0, size.1];
        Ok(story)
    }

    pub fn notes(&self) -> Result<BTreeMap<String, ShotNote>, String> {
        crate::read_json(&self.dir(Stage::Story).join("notes.json"))
    }

    pub fn fps(&self) -> f64 {
        self.quality.frame_rate(&self.production.format)
    }

    pub fn size(&self) -> (u32, u32) {
        self.quality.size(&self.production.format)
    }

    /// The bytes of a file as a hash; 0 when it does not exist.
    pub fn file_hash(&self, path: &Path) -> u64 {
        match std::fs::read(path) {
            Ok(bytes) => {
                let mut hasher = StableHasher::new();
                hasher.bytes(&bytes);
                hasher.finish()
            }
            Err(_) => 0,
        }
    }

    /// A hash of a place and of everything in the library it might draw on.
    /// Small files are hashed by content, large ones by size and date.
    pub fn place_digest(&self, place: &str) -> u64 {
        let mut digests = self.digests.lock().unwrap_or_else(|e| e.into_inner());
        let mut of = |folder: PathBuf| -> u64 {
            let key = folder.to_string_lossy().into_owned();
            *digests.entry(key).or_insert_with(|| tree_digest(&folder))
        };
        let mut hasher = StableHasher::new();
        hasher
            .u64(of(self.library.join("places").join(place)))
            .u64(of(self.library.join("assets")))
            .u64(of(self.library.join("characters")))
            .u64(of(self.library.join("motions")));
        hasher.finish()
    }

    pub(crate) fn record_cost(&self, name: &str, seconds: f64, units: f64) {
        self.costs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record(name, seconds, units);
    }
}

/// A hash of the files under a folder, following links: names, and content
/// for files under a megabyte, size and modification time for larger ones.
pub fn tree_digest(folder: &Path) -> u64 {
    fn walk(folder: &Path, files: &mut Vec<PathBuf>, depth: usize) {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            if path.is_dir() {
                if depth < 12 {
                    walk(&path, files, depth + 1);
                }
            } else {
                files.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(folder, &mut files, 0);
    files.sort();
    let mut hasher = StableHasher::new();
    for file in files {
        hasher.str(&file.strip_prefix(folder).unwrap_or(&file).to_string_lossy());
        let Ok(meta) = std::fs::metadata(&file) else { continue };
        if meta.len() < 1 << 20 {
            if let Ok(bytes) = std::fs::read(&file) {
                hasher.bytes(&bytes);
            }
        } else {
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            hasher.u64(meta.len()).u64(modified);
        }
    }
    hasher.finish()
}

#[derive(Clone, Debug, PartialEq)]
pub struct MakeOptions {
    pub quality: QualityName,
    /// Run this stage and what it needs, and stop there. `None` runs everything.
    pub stage: Option<Stage>,
    /// Work on one shot: render and comp it alone, and stop before the edit.
    pub shot: Option<String>,
    /// Say what would run and how long it would take; make nothing.
    pub dry_run: bool,
    /// Run the chosen stage (or every stage) again even if nothing changed.
    pub force: bool,
    /// Stages that may run at the same time, and takes rendered at the same time.
    pub jobs: usize,
    /// Where runs are kept. The default is `renders/<production id>` beside the library.
    pub out: Option<PathBuf>,
    /// The library folder. The default is the nearest `library` above the production.
    pub library: Option<PathBuf>,
}

impl Default for MakeOptions {
    fn default() -> Self {
        Self {
            quality: QualityName::Draft,
            stage: None,
            shot: None,
            dry_run: false,
            force: false,
            jobs: 2,
            out: None,
            library: None,
        }
    }
}

/// How a stage fared in a run.
#[derive(Clone, Debug, PartialEq)]
pub enum Ran {
    /// Its key was unchanged and its outputs are there.
    Cached,
    Done,
    Failed(String),
    /// Not reached, because something it needs failed or it is beyond `--stage` or `--shot`.
    Skipped(String),
    /// Dry run: it would run, for about this long.
    Planned(Estimate),
}

#[derive(Clone, Debug, PartialEq)]
pub struct StageReport {
    pub stage: Stage,
    pub ran: Ran,
    pub seconds: f64,
    pub note: String,
    pub outputs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MakeReport {
    pub production: String,
    pub quality: QualityName,
    /// The folder of the run.
    pub out: PathBuf,
    pub stages: Vec<StageReport>,
    pub seconds: f64,
}

impl MakeReport {
    pub fn failed(&self) -> Option<(&Stage, &str)> {
        self.stages.iter().find_map(|s| match &s.ran {
            Ran::Failed(error) => Some((&s.stage, error.as_str())),
            _ => None,
        })
    }

    /// The run as a table.
    pub fn table(&self) -> String {
        let mut out = String::new();
        let mut total = 0.0;
        let mut guessed = false;
        for report in &self.stages {
            let (state, time) = match &report.ran {
                Ran::Cached => ("cached".to_owned(), String::new()),
                Ran::Done => ("done".to_owned(), human(report.seconds)),
                Ran::Failed(_) => ("FAILED".to_owned(), human(report.seconds)),
                Ran::Skipped(_) => ("skipped".to_owned(), String::new()),
                Ran::Planned(estimate) => {
                    total += estimate.seconds;
                    guessed |= !estimate.measured;
                    (
                        "would run".to_owned(),
                        format!(
                            "~{}{}",
                            human(estimate.seconds),
                            if estimate.measured { "" } else { " (guess)" }
                        ),
                    )
                }
            };
            let detail = match &report.ran {
                Ran::Failed(error) | Ran::Skipped(error) => error.clone(),
                _ => report.note.clone(),
            };
            out.push_str(&format!(
                "  {:<10} {:<10} {:>18}  {detail}\n",
                report.stage.name(),
                state,
                time
            ));
        }
        if self.stages.iter().any(|s| matches!(s.ran, Ran::Planned(_))) {
            out.push_str(&format!(
                "  about {} in all{}\n",
                human(total),
                if guessed {
                    "; guesses become measurements after the first run"
                } else {
                    ", from measured costs"
                }
            ));
        }
        out
    }
}

/// Where the time of a run folder went: each stage as it was last made, and
/// each shot's rendering with its seconds a frame. Written as `timings.md`
/// after every run, finished or not.
pub fn timings(out: &Path, manifest: &Manifest) -> String {
    let mut text = format!(
        "# {} at {}: where the time went\n\n| Stage | Time | Result |\n| --- | --- | --- |\n",
        manifest.production, manifest.quality
    );
    let mut total = 0.0;
    for stage in Stage::ALL {
        let Some(record) = manifest.stages.get(stage.name()) else {
            continue;
        };
        total += record.seconds;
        let result = match (&record.state, &record.error) {
            (State::Failed, Some(error)) => format!("FAILED: {error}"),
            _ => record.note.clone(),
        };
        text += &format!("| {} | {} | {result} |\n", stage.name(), human(record.seconds));
    }
    text += &format!("| all | {} | each stage as it was last made |\n", human(total));
    let mut shots: Vec<(String, stages::render::ShotRecord)> = std::fs::read_dir(out.join("render/shots"))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| {
                    let name = e.path().file_stem()?.to_string_lossy().into_owned();
                    Some((name, crate::read_json(&e.path()).ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    if !shots.is_empty() {
        shots.sort_by(|a, b| a.0.cmp(&b.0));
        text += "\n| Shot | Place | Frames | Rendered | Reused | Time | A frame |\n| --- | --- | --- | --- | --- | --- | --- |\n";
        let (mut frames, mut seconds) = (0usize, 0.0);
        for (name, shot) in &shots {
            let each = if shot.rendered > 0 {
                format!("{:.1} s", shot.seconds / shot.rendered as f64)
            } else {
                "-".to_owned()
            };
            text += &format!(
                "| {name} | {} | {} | {} | {} | {} | {each} |\n",
                shot.place,
                shot.frames,
                shot.rendered,
                shot.reused,
                human(shot.seconds)
            );
            frames += shot.rendered;
            seconds += shot.seconds;
        }
        if frames > 0 {
            text += &format!(
                "\n{frames} takes rendered in {}: {:.1} s a frame. A shot's time is of the run that last rendered it; reused takes cost nothing.\n",
                human(seconds),
                seconds / frames as f64
            );
        }
    }
    text
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Where a production's runs live, and the library its shots cook against.
pub struct Paths {
    pub library: PathBuf,
    pub root: PathBuf,
}

/// Finds the library and the output folder of a production, and builds the
/// overlay library if the production carries places or assets of its own.
pub fn paths(
    production: &Production,
    folder: &Path,
    library: Option<&Path>,
    out: Option<&Path>,
) -> Result<Paths, String> {
    let real = match library {
        Some(path) => path.to_path_buf(),
        None => wurld_graph::FsResolver::find_library(folder)
            .ok_or_else(|| format!("no `library` folder above {}; give --library", folder.display()))?,
    };
    let real = real.canonicalize().map_err(|e| format!("{}: {e}", real.display()))?;
    let root = match out {
        Some(path) => path.to_path_buf(),
        None => real
            .parent()
            .unwrap_or(Path::new("."))
            .join("renders")
            .join(&production.id),
    };
    let own: Vec<&str> = ["places", "assets"]
        .into_iter()
        .filter(|name| folder.join(name).is_dir())
        .collect();
    if own.is_empty() {
        return Ok(Paths { library: real, root });
    }
    let overlay = root.join("library");
    build_overlay(&real, folder, &overlay)?;
    Ok(Paths { library: overlay, root })
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) -> Result<(), String> {
    let target = target
        .canonicalize()
        .map_err(|e| format!("{}: {e}", target.display()))?;
    std::os::unix::fs::symlink(&target, at).map_err(|e| format!("cannot link {}: {e}", at.display()))
}

#[cfg(not(unix))]
fn link(_: &Path, at: &Path) -> Result<(), String> {
    Err(format!(
        "cannot link {}: productions with their own places need a system with symbolic links",
        at.display()
    ))
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    list.sort();
    list
}

/// A library folder made of links: everything of the real library, with the
/// production's `places/<id>` and `assets/<category>/<name>.json` laid over it.
fn build_overlay(real: &Path, production: &Path, overlay: &Path) -> Result<(), String> {
    if overlay.exists() {
        std::fs::remove_dir_all(overlay).map_err(|e| format!("cannot clear {}: {e}", overlay.display()))?;
    }
    let make =
        |folder: &Path| std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()));
    make(overlay)?;
    for entry in entries(real) {
        let name = entry.file_name().expect("a listed entry has a name").to_owned();
        if name == "places" || name == "assets" || name == "productions" {
            continue;
        }
        link(&entry, &overlay.join(name))?;
    }
    // Later layers replace earlier ones of the same name.
    for (part, depth) in [("places", 1), ("assets", 2)] {
        let mut links: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
        for base in [real, production] {
            let mut level = vec![base.join(part)];
            for _ in 0..depth {
                level = level.iter().filter(|p| p.is_dir()).flat_map(|p| entries(p)).collect();
            }
            for target in level {
                let relative = target.strip_prefix(base).expect("found under the base").to_path_buf();
                links.insert(relative, target);
            }
        }
        make(&overlay.join(part))?;
        for (relative, target) in links {
            let at = overlay.join(&relative);
            if let Some(parent) = at.parent() {
                make(parent)?;
            }
            link(&target, &at)?;
        }
    }
    Ok(())
}

fn load_manifest(out: &Path, production: &Production, quality: QualityName) -> Manifest {
    crate::read_json::<Manifest>(&out.join("manifest.json")).unwrap_or_else(|_| Manifest {
        production: production.id.clone(),
        quality: quality.name().to_owned(),
        stages: BTreeMap::new(),
    })
}

/// True if a finished stage's record still stands: same key, outputs present.
fn current(record: Option<&Record>, key: u64, out: &Path) -> bool {
    record.is_some_and(|r| {
        r.state == State::Done && r.key == format!("{key:016x}") && r.outputs.iter().all(|o| out.join(o).exists())
    })
}

/// Runs a production. `progress` hears about stages and takes as they finish.
pub fn make(
    path: &Path,
    options: &MakeOptions,
    backend: &dyn Backend,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<MakeReport, String> {
    let started = Instant::now();
    let (production, folder) = Production::load(path)?;
    let paths = paths(&production, &folder, options.library.as_deref(), options.out.as_deref())?;
    let out = paths.root.join(options.quality.name());
    std::fs::create_dir_all(&out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let costs_path = paths.root.join("costs.json");
    let ctx = Ctx {
        production: &production,
        folder,
        library: paths.library,
        out: out.clone(),
        quality: production.quality(options.quality),
        backend,
        shot: options.shot.clone(),
        jobs: options.jobs.max(1),
        progress,
        digests: Mutex::new(BTreeMap::new()),
        costs: Mutex::new(Costs::load(&costs_path)),
    };
    let mut wanted: Vec<Stage> = match options.stage {
        Some(stage) => stage.closure(),
        None => Stage::ALL.to_vec(),
    };
    let beyond_shot =
        |stage: Stage| ctx.shot.is_some() && matches!(stage, Stage::Edit | Stage::Sound | Stage::Deliver | Stage::Qc);
    wanted.retain(|&stage| !beyond_shot(stage) || options.stage == Some(stage));
    let forced = |stage: Stage| options.force && options.stage.is_none_or(|chosen| chosen == stage);
    let manifest = Mutex::new(load_manifest(&out, &production, options.quality));
    let mut reports: BTreeMap<Stage, StageReport> = BTreeMap::new();

    if options.dry_run {
        let mut will_run: Vec<Stage> = Vec::new();
        for &stage in &wanted {
            let upstream = stage.needs().iter().any(|need| will_run.contains(need));
            let cached = !upstream
                && !forced(stage)
                && stages::key(stage, &ctx).is_ok_and(|key| {
                    current(
                        manifest.lock().expect("no panics hold this").stages.get(stage.name()),
                        key ^ PIPELINE_VERSION,
                        &out,
                    )
                });
            let ran = if cached {
                Ran::Cached
            } else {
                will_run.push(stage);
                Ran::Planned(stages::estimate(stage, &ctx))
            };
            reports.insert(
                stage,
                StageReport {
                    stage,
                    ran,
                    seconds: 0.0,
                    note: stage.about().to_owned(),
                    outputs: Vec::new(),
                },
            );
        }
    } else {
        let run_one = |stage: Stage| -> StageReport {
            let begun = Instant::now();
            let mut report = StageReport {
                stage,
                ran: Ran::Done,
                seconds: 0.0,
                note: String::new(),
                outputs: Vec::new(),
            };
            let key = match stages::key(stage, &ctx) {
                Ok(key) => key ^ PIPELINE_VERSION,
                Err(error) => {
                    report.ran = Ran::Failed(error);
                    return report;
                }
            };
            let before = manifest
                .lock()
                .expect("no panics hold this")
                .stages
                .get(stage.name())
                .cloned();
            if !forced(stage) && current(before.as_ref(), key, &out) {
                let record = before.expect("a current record exists");
                ctx.say(stage, &format!("cached  {}", record.note));
                (report.ran, report.note, report.outputs) = (Ran::Cached, record.note, record.outputs);
                return report;
            }
            ctx.say(stage, stage.about());
            let result = stages::run(stage, &ctx);
            report.seconds = begun.elapsed().as_secs_f64();
            let mut record = Record {
                key: format!("{key:016x}"),
                state: State::Done,
                seconds: report.seconds,
                finished: now(),
                outputs: Vec::new(),
                note: String::new(),
                error: None,
            };
            match result {
                Ok(outcome) => {
                    ctx.record_cost(
                        &format!("{}/{}", stage.name(), ctx.quality.name.name()),
                        report.seconds,
                        outcome.units,
                    );
                    ctx.say(stage, &format!("done in {}  {}", human(report.seconds), outcome.note));
                    (record.outputs, record.note) = (outcome.outputs.clone(), outcome.note.clone());
                    (report.outputs, report.note) = (outcome.outputs, outcome.note);
                }
                Err(error) => {
                    ctx.say(stage, &format!("FAILED  {error}"));
                    (record.state, record.error) = (State::Failed, Some(error.clone()));
                    report.ran = Ran::Failed(error);
                }
            }
            // The manifest is written after every stage, so a run that is
            // stopped keeps what it finished.
            let mut manifest = manifest.lock().expect("no panics hold this");
            manifest.stages.insert(stage.name().to_owned(), record);
            if let Err(error) = crate::write_json(&out.join("manifest.json"), &*manifest)
                && !matches!(report.ran, Ran::Failed(_))
            {
                report.ran = Ran::Failed(error);
            }
            report
        };
        // Waves: everything whose needs are met runs together, a few at a time.
        let mut pending = wanted.clone();
        while !pending.is_empty() {
            let finished: Vec<Stage> = reports
                .iter()
                .filter(|(_, r)| matches!(r.ran, Ran::Done | Ran::Cached))
                .map(|(stage, _)| *stage)
                .collect();
            let ok = |stage: &Stage| finished.contains(stage);
            let (ready, waiting): (Vec<Stage>, Vec<Stage>) =
                pending.iter().copied().partition(|s| s.needs().iter().all(ok));
            if ready.is_empty() {
                for stage in waiting {
                    let blocker = stage
                        .needs()
                        .iter()
                        .find(|need| !ok(need))
                        .expect("something blocks it");
                    reports.insert(
                        stage,
                        StageReport {
                            stage,
                            ran: Ran::Skipped(format!("`{}` did not finish", blocker.name())),
                            seconds: 0.0,
                            note: String::new(),
                            outputs: Vec::new(),
                        },
                    );
                }
                break;
            }
            for group in ready.chunks(ctx.jobs) {
                let finished: Vec<StageReport> = std::thread::scope(|scope| {
                    let run_one = &run_one;
                    let handles: Vec<_> = group.iter().map(|&stage| scope.spawn(move || run_one(stage))).collect();
                    handles
                        .into_iter()
                        .zip(group)
                        .map(|(handle, &stage)| {
                            handle.join().unwrap_or_else(|_| StageReport {
                                stage,
                                ran: Ran::Failed("the stage panicked".into()),
                                seconds: 0.0,
                                note: String::new(),
                                outputs: Vec::new(),
                            })
                        })
                        .collect()
                });
                for report in finished {
                    reports.insert(report.stage, report);
                }
            }
            pending = waiting;
        }
        let costs = ctx.costs.lock().unwrap_or_else(|e| e.into_inner()).clone();
        crate::write_json(&costs_path, &costs)?;
        let manifest = manifest.lock().expect("no panics hold this");
        crate::write_file(&out.join("timings.md"), timings(&out, &manifest).as_bytes())?;
    }
    for stage in Stage::ALL {
        if !reports.contains_key(&stage) && !options.dry_run {
            let why = if beyond_shot(stage) {
                "not made for a single shot (--shot)"
            } else {
                "beyond --stage"
            };
            reports.insert(
                stage,
                StageReport {
                    stage,
                    ran: Ran::Skipped(why.to_owned()),
                    seconds: 0.0,
                    note: String::new(),
                    outputs: Vec::new(),
                },
            );
        }
    }
    Ok(MakeReport {
        production: production.id.clone(),
        quality: options.quality,
        out,
        stages: reports.into_values().collect(),
        seconds: started.elapsed().as_secs_f64(),
    })
}

/// How a stage stands, for `wurld status`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StageStatus {
    pub stage: Stage,
    /// `done`, `stale` (its inputs changed), `failed`, `missing`, or `waiting` (something it needs is not done).
    pub state: String,
    pub seconds: f64,
    pub note: String,
    pub outputs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    pub production: String,
    pub title: String,
    pub quality: QualityName,
    pub out: PathBuf,
    pub stages: Vec<StageStatus>,
}

impl Status {
    pub fn table(&self) -> String {
        let mut out = format!(
            "{} ({}) at {}: {}\n",
            self.production,
            self.title,
            self.quality.name(),
            self.out.display()
        );
        for stage in &self.stages {
            let time = if stage.seconds > 0.0 {
                human(stage.seconds)
            } else {
                String::new()
            };
            out.push_str(&format!(
                "  {:<10} {:<8} {:>12}  {}\n",
                stage.stage.name(),
                stage.state,
                time,
                stage.note
            ));
        }
        out
    }
}

/// Reads a run folder and says what is made, what is stale and what is missing. Makes nothing.
pub fn status(path: &Path, quality: QualityName, library: Option<&Path>, out: Option<&Path>) -> Result<Status, String> {
    let (production, folder) = Production::load(path)?;
    // The overlay is only rebuilt by `make`; status reads what is there.
    let real = match library {
        Some(path) => path.to_path_buf(),
        None => wurld_graph::FsResolver::find_library(&folder)
            .ok_or_else(|| format!("no `library` folder above {}; give --library", folder.display()))?,
    };
    let real = real.canonicalize().map_err(|e| format!("{}: {e}", real.display()))?;
    let root = match out {
        Some(path) => path.to_path_buf(),
        None => real
            .parent()
            .unwrap_or(Path::new("."))
            .join("renders")
            .join(&production.id),
    };
    let overlay = root.join("library");
    let run = root.join(quality.name());
    let ctx = Ctx {
        production: &production,
        folder,
        library: if overlay.is_dir() { overlay } else { real },
        out: run.clone(),
        quality: production.quality(quality),
        backend: &NoBackend,
        shot: None,
        jobs: 1,
        progress: &|_| {},
        digests: Mutex::new(BTreeMap::new()),
        costs: Mutex::new(Costs::default()),
    };
    let manifest = load_manifest(&run, &production, quality);
    let mut stages: Vec<StageStatus> = Vec::new();
    for stage in Stage::ALL {
        let record = manifest.stages.get(stage.name());
        let upstream_done = stage
            .needs()
            .iter()
            .all(|need| stages.iter().any(|s| s.stage == *need && s.state == "done"));
        let state = match record {
            None if upstream_done => "missing",
            None => "waiting",
            Some(record) if record.state == State::Failed => "failed",
            Some(_) if !upstream_done => "stale",
            Some(record) => match crate::stages::key(stage, &ctx) {
                Ok(key) if current(Some(record), key ^ PIPELINE_VERSION, &run) => "done",
                _ => "stale",
            },
        };
        stages.push(StageStatus {
            stage,
            state: state.to_owned(),
            seconds: record.map_or(0.0, |r| r.seconds),
            note: record.map_or(String::new(), |r| r.error.clone().unwrap_or_else(|| r.note.clone())),
            outputs: record.map_or(Vec::new(), |r| r.outputs.clone()),
        });
    }
    Ok(Status {
        production: production.id.clone(),
        title: production.title.clone(),
        quality,
        out: run,
        stages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_know_their_order() {
        assert_eq!(Stage::parse("render").unwrap(), Stage::Render);
        assert!(Stage::parse("rendre").unwrap_err().contains("story, layout"));
        assert_eq!(
            Stage::Comp.closure(),
            [
                Stage::Performance,
                Stage::Story,
                Stage::Layout,
                Stage::Assets,
                Stage::Animation,
                Stage::Fx,
                Stage::Lighting,
                Stage::Render,
                Stage::Comp
            ]
        );
        assert_eq!(
            Stage::Sound.closure(),
            [
                Stage::Performance,
                Stage::Story,
                Stage::Animation,
                Stage::Fx,
                Stage::Sound
            ]
        );
        // Every stage comes after what it needs, so the declared order is a running order.
        for stage in Stage::ALL {
            assert!(stage.needs().iter().all(|need| *need < stage), "{stage:?}");
        }
    }

    #[test]
    fn tree_digests_follow_content() {
        let folder = std::env::temp_dir().join(format!("wurld-pipeline-digest-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("a")).unwrap();
        std::fs::write(folder.join("a/one.json"), "1").unwrap();
        let first = tree_digest(&folder);
        assert_eq!(first, tree_digest(&folder));
        std::fs::write(folder.join("a/one.json"), "2").unwrap();
        let second = tree_digest(&folder);
        assert_ne!(first, second);
        std::fs::write(folder.join("a/two.json"), "").unwrap();
        assert_ne!(second, tree_digest(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
