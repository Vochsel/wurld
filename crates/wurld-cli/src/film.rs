//! Rendering a story to a film.
//!
//! Every picture a film needs is one *take*: a shot at a moment. A take is
//! cooked, rendered and stored raw as a linear EXR under a key hashed
//! from everything that decides its pixels, so a film that is interrupted or
//! edited only renders what is new. Frames are then finished: each shares the
//! samples of the takes around it in its shot, is denoised, graded, joined across
//! transitions, captioned and piped to ffmpeg.

use crate::device::Device;
use crate::shoot::frame_channels;
use crate::{cook_scene, evaluator};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use wurld_anim::Story;
use wurld_anim::story::{Shot, Transition};
use wurld_core::{Image, Scene, StableHasher, Vec3};
use wurld_graph::{Evaluator, Graph};
use wurld_render::comp::{self, Grade, Lut};
use wurld_render::text::{Font, Title};
use wurld_render::{Frame, RenderSettings, TemporalFrame};

/// Bump when the renderer's pictures change, so old takes are not reused.
const RENDER_VERSION: u64 = 7;
/// Mixed into the key of takes made on the GPU; raise it when `wurld_gpu::pt` changes its pictures.
const GPU_VERSION: u64 = 0x6770_7503;

/// The grades of a film: a default and overrides per shot id. Stored as JSON
/// beside the story (`<story>.look.json`) or given by path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Look {
    pub grade: Grade,
    pub shots: BTreeMap<String, Grade>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            grade: Grade::film(),
            shots: BTreeMap::new(),
        }
    }
}

impl Look {
    pub fn for_shot(&self, id: &str) -> &Grade {
        self.shots.get(id).unwrap_or(&self.grade)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FilmOptions {
    /// The film file (`.mp4`). `None` renders takes and frames without encoding.
    pub output: Option<PathBuf>,
    /// Where takes are kept. The default is `.wurld-cache` beside the story.
    pub cache: Option<PathBuf>,
    /// Also write each finished frame as a PNG into this folder.
    pub frames_dir: Option<PathBuf>,
    /// A sound file to put under the pictures, from the first frame.
    pub sound: Option<PathBuf>,
    /// Size in pixels. The default is the story's resolution.
    pub size: Option<(u32, u32)>,
    pub samples: u32,
    /// Noisy pixels may take up to this many times the samples.
    pub adaptive: u32,
    pub max_bounces: u32,
    /// Fast preview: half size, few samples, short paths, no motion blur.
    pub draft: bool,
    /// Only this shot.
    pub shot: Option<String>,
    /// Only these frames of the film: first and one past the last.
    pub frames: Option<(u64, u64)>,
    /// Takes rendered at the same time. Each render already uses every core;
    /// more jobs overlap the cooking, building and denoising between renders.
    pub jobs: usize,
    pub denoise: bool,
    /// Fraction of a frame the shutter is open: 0.5 is the film standard, 0 is no motion blur.
    pub shutter: f32,
    /// Grades, when not read from `<story>.look.json`.
    pub look: Option<Look>,
    /// Show each beat's title over its first seconds.
    pub titles: bool,
    /// x264 quality: lower is better and larger. 18 is visually lossless.
    pub crf: u32,
    /// The path tracer that renders the takes. Takes are cached per device.
    pub device: Device,
}

impl Default for FilmOptions {
    fn default() -> Self {
        Self {
            output: None,
            cache: None,
            frames_dir: None,
            sound: None,
            size: None,
            samples: 64,
            adaptive: 1,
            max_bounces: 6,
            draft: false,
            shot: None,
            frames: None,
            jobs: 1,
            denoise: true,
            shutter: 0.5,
            look: None,
            titles: false,
            crf: 18,
            device: Device::Cpu,
        }
    }
}

/// Parses `a..b` (frames `a` up to but not including `b`) or a single frame.
pub fn parse_frames(text: &str) -> Result<(u64, u64), String> {
    let bad = || format!("`{text}` is not a frame range; write it like 0..48");
    match text.split_once("..") {
        Some((a, b)) => {
            let (a, b): (u64, u64) = (
                a.trim().parse().map_err(|_| bad())?,
                b.trim().parse().map_err(|_| bad())?,
            );
            if b <= a { Err(bad()) } else { Ok((a, b)) }
        }
        None => text.trim().parse().map(|a: u64| (a, a + 1)).map_err(|_| bad()),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilmReport {
    pub frames: u64,
    /// Takes that had to be rendered, and takes found in the cache.
    pub rendered: usize,
    pub reused: usize,
    pub seconds: f64,
    pub output: Option<PathBuf>,
    pub cache: PathBuf,
}

/// One picture to render: a shot at `local` seconds into it.
#[derive(Clone, Debug, PartialEq)]
struct Take {
    shot: usize,
    local: f64,
}

/// What a frame of the film is made of.
#[derive(Debug)]
struct FramePlan {
    index: u64,
    /// The shot on screen, and the moment in it.
    main: Take,
    /// A take of the previous shot to dissolve from, and how far the dissolve has got (0..1).
    /// `None` with `Some(progress)` in `from_black` fades up from black instead.
    from: Option<(Take, f32)>,
    from_black: Option<f32>,
}

struct Places {
    library: PathBuf,
    open: BTreeMap<String, (Arc<Graph>, Evaluator)>,
}

impl Places {
    fn scene(&mut self, shot: &Shot, local: f64, fps: f64) -> Result<Scene, String> {
        if !self.open.contains_key(&shot.place) {
            let path = self.library.join(format!("places/{}/place.json", shot.place));
            let graph = wurld_graph::read_graph_file(&path).map_err(|e| e.to_string())?;
            self.open
                .insert(shot.place.clone(), (Arc::new(graph), evaluator(&self.library)));
        }
        let (graph, evaluator) = self.open.get_mut(&shot.place).expect("just opened");
        cook_scene(graph, evaluator, &shot.cook_context(local, fps)).map_err(|e| format!("shot `{}`: {e}", shot.id))
    }
}

/// A hasher that eats what serde writes, so a scene is hashed without being held as text.
struct HashWriter(StableHasher);

impl Write for HashWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.bytes(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A hash of everything in a value that serialises.
pub fn content_hash(value: &impl Serialize) -> u64 {
    let mut writer = HashWriter(StableHasher::new());
    serde_json::to_writer(&mut writer, value).expect("hashing cannot fail");
    writer.0.finish()
}

struct Shooting<'a> {
    story: &'a Story,
    shots: Vec<&'a Shot>,
    width: u32,
    height: u32,
    samples: u32,
    adaptive: u32,
    max_bounces: u32,
    shutter: f32,
    denoise: bool,
    draft: bool,
    cache: PathBuf,
    /// The device asked for, and the one it is on this machine: `Cpu` or `Gpu`.
    device: Device,
    resolved: Device,
}

impl Shooting<'_> {
    /// Makes sure a take is in the cache; returns its file and whether it was rendered now.
    fn take(&self, take: &Take, places: &mut Places) -> Result<(PathBuf, bool), String> {
        let shot = self.shots[take.shot];
        let fps = self.story.fps;
        let scene = places.scene(shot, take.local, fps)?;
        let camera = shot.camera(&scene, take.local)?;
        let shutter = self.shutter / fps as f32;
        // The camera when the shutter closes; with no shutter, the camera 1/24 s on, which
        // only the motion image uses (finishing needs to know where things go).
        let ahead = if shutter > 0.0 { shutter as f64 } else { 1.0 / 24.0 };
        let camera_close = Some(shot.camera(&scene, take.local + ahead)?);
        // Every frame of a shot draws the next stretch of one sample sequence per pixel, so
        // the frames that are averaged when a frame is finished sample evenly between them.
        let seed = {
            let mut hasher = StableHasher::new();
            hasher.bytes(self.story.id.as_bytes()).bytes(shot.id.as_bytes());
            hasher.finish() as u32
        };
        let sample_offset = ((take.local * fps).round().max(0.0) as u32)
            .wrapping_mul(self.samples.max(1).saturating_mul(self.adaptive.max(1)));
        let time = ((shot.time + take.local * shot.speed) as f32).max(0.0);
        // A take is keyed by the device that makes it: the GPU's picture matches the CPU's
        // to within noise, not to the bit. A scene the GPU cannot hold is made on the CPU,
        // under the CPU's key.
        let mut made = None;
        for on in [self.resolved, Device::Cpu] {
            let mut hasher = StableHasher::new();
            hasher
                .u64(RENDER_VERSION)
                .u64(content_hash(&scene))
                .u64(content_hash(&(&camera, &camera_close)))
                .u64(self.width as u64)
                .u64(self.height as u64)
                .u64(self.samples as u64)
                .u64(self.adaptive as u64)
                .u64(self.max_bounces as u64)
                .u64(2 * self.draft as u64)
                .u64(seed as u64)
                .u64(sample_offset as u64)
                .f64(shutter as f64)
                .f64(time as f64);
            if on == Device::Gpu {
                hasher.u64(GPU_VERSION);
            }
            let key = hasher.finish();
            let path = self.cache.join(format!("takes/{key:016x}.exr"));
            if path.is_file() {
                return Ok((path, false));
            }
            let settings = RenderSettings {
                width: self.width,
                height: self.height,
                samples: self.samples,
                adaptive: self.adaptive,
                max_bounces: self.max_bounces,
                max_volume_bounces: if self.draft { 4 } else { 12 },
                camera: Some(camera.clone()),
                camera_close: camera_close.clone(),
                shutter,
                time,
                seed,
                sample_offset,
                ..Default::default()
            };
            let asked = if on == Device::Cpu { Device::Cpu } else { self.device };
            let (frame, _, used) = crate::device::render(asked, &scene, &settings)?;
            if used == on {
                made = Some((frame, path));
                break;
            }
        }
        let (mut frame, path) = made.expect("the CPU renders what it is asked to");
        // The scene's exposure travels with the picture, in the alpha-free fourth channel of nothing:
        // it is baked in here so the grade stage needs no scene.
        let gain = wurld_core::math::pow(2.0, scene.environment.exposure);
        for p in &mut frame.beauty.pixels {
            p[0] *= gain;
            p[1] *= gain;
            p[2] *= gain;
        }
        // Takes are kept raw, with the noise the renderer measured: finishing a frame shares
        // samples between takes before it denoises.
        let mut channels = frame_channels(&frame);
        channels.push(wurld_io::exr::Channel {
            name: "noise.V".to_owned(),
            sample: wurld_io::exr::Sample::Float,
            data: frame.variance.iter().map(|&v| v * gain * gain).collect(),
        });
        let bytes = wurld_io::exr::encode(frame.width, frame.height, &channels).map_err(|e| e.to_string())?;
        // Write beside, then rename: an interrupted run never leaves half a take.
        let partial = path.with_extension("partial");
        std::fs::write(&partial, bytes).map_err(|e| format!("cannot write {}: {e}", partial.display()))?;
        std::fs::rename(&partial, &path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        Ok((path, true))
    }
}

/// A take read back from the cache, as the raw frame it was.
fn load_take(path: &Path) -> Result<Frame, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let exr = wurld_io::exr::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let beauty = exr
        .image("")
        .ok_or_else(|| format!("{}: no colour channels", path.display()))?;
    let count = (exr.width * exr.height) as usize;
    let channel = |name: &str, fill: f32| exr.channels.get(name).cloned().unwrap_or_else(|| vec![fill; count]);
    let blank = || Image::new(exr.width, exr.height);
    let normal = match ["X", "Y", "Z"].map(|axis| exr.channels.get(&format!("normal.{axis}"))) {
        [Some(x), Some(y), Some(z)] => {
            let mut image = blank();
            for (i, p) in image.pixels.iter_mut().enumerate() {
                *p = [x[i], y[i], z[i], 1.0];
            }
            image
        }
        _ => blank(),
    };
    Ok(Frame {
        width: exr.width,
        height: exr.height,
        albedo: exr.image("albedo").unwrap_or_else(|| beauty.clone()),
        beauty,
        normal,
        depth: channel("depth.Z", f32::INFINITY),
        motion: channel("motion.X", 0.0)
            .into_iter()
            .zip(channel("motion.Y", 0.0))
            .map(|(x, y)| [x, y])
            .collect(),
        object_id: channel("id.object", -1.0).into_iter().map(|v| v as i32).collect(),
        material_id: channel("id.material", -1.0).into_iter().map(|v| v as i32).collect(),
        variance: channel("noise.V", 0.0),
    })
}

/// How many takes before and after a frame, in its shot, share their samples with it.
const TEMPORAL_REACH: u64 = 6;
/// How many takes of a shot the meter reads to set the shot's exposure.
const METERED_TAKES: usize = 5;

/// The frames of a story and what each needs.
fn plan(story: &Story, shots: &[&Shot], options: &FilmOptions) -> Result<Vec<FramePlan>, String> {
    let fps = story.fps;
    let total = story.frames();
    let mut starts = Vec::with_capacity(shots.len());
    let mut start = 0.0;
    for shot in shots {
        starts.push(start);
        start += shot.duration;
    }
    let (mut first, mut end) = options.frames.unwrap_or((0, total));
    end = end.min(total);
    if let Some(id) = &options.shot {
        let index = shots.iter().position(|s| &s.id == id).ok_or_else(|| {
            let known: Vec<&str> = shots.iter().map(|s| s.id.as_str()).collect();
            format!("the story has no shot `{id}`; it has: {}", known.join(", "))
        })?;
        first = first.max((starts[index] * fps).round() as u64);
        end = end.min(((starts[index] + shots[index].duration) * fps).round() as u64);
    }
    let mut frames = Vec::new();
    for index in first..end {
        let time = index as f64 / fps;
        // The shot whose span holds this frame (the last one for the very end).
        let shot = starts.iter().rposition(|&s| s <= time + 1e-9).unwrap_or(0);
        let local = time - starts[shot];
        let mut frame = FramePlan {
            index,
            main: Take { shot, local },
            from: None,
            from_black: None,
        };
        if let Transition::Fade { seconds } = shots[shot].transition
            && seconds > 0.0
            && local < seconds - 0.25 / story.fps
        {
            let progress = (local / seconds) as f32;
            if shot == 0 {
                frame.from_black = Some(progress);
            } else {
                // The previous shot runs on past its end while it fades out.
                let previous = Take {
                    shot: shot - 1,
                    local: shots[shot - 1].duration + local,
                };
                frame.from = Some((previous, progress));
            }
        }
        frames.push(frame);
    }
    Ok(frames)
}

/// Text over a frame: the shot's captions, fading in and out, and optionally the beat's title.
fn overlay(image: &mut Image, story: &Story, shot_index: usize, shot: &Shot, local: f64, titles: bool) {
    let font = Font::builtin();
    let ramp = |since: f64, left: f64| ((since / 0.35).min(left / 0.35)).clamp(0.0, 1.0) as f32;
    for caption in &shot.captions {
        let since = local - caption.at;
        if since >= 0.0 && since <= caption.duration {
            Title::caption(&caption.text).draw(image, font, ramp(since, caption.duration - since));
        }
    }
    if titles {
        // A beat's title shows over the first shot of the beat.
        let mut index = 0;
        for beat in &story.beats {
            if index == shot_index && !beat.title.is_empty() && local < 3.0 {
                let title = Title {
                    text: beat.title.clone(),
                    size: 0.075,
                    y: 0.46,
                    shadow: 0.5,
                    ..Default::default()
                };
                title.draw(image, font, ramp(local, 3.0 - local));
            }
            index += beat.shots.len();
        }
    }
}

fn to_rgb8(image: &Image) -> Vec<u8> {
    image
        .to_srgb8()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect()
}

/// Starts ffmpeg reading raw RGB frames on its standard input, with a sound file beside them.
fn encoder(
    output: &Path,
    (width, height): (u32, u32),
    fps: f64,
    crf: u32,
    sound: Option<&Path>,
) -> Result<std::process::Child, String> {
    if let Some(folder) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24"])
        .args(["-s", &format!("{width}x{height}"), "-r", &format!("{fps}"), "-i", "-"]);
    if let Some(sound) = sound {
        // `apad` and `shortest` give the film the length of its pictures.
        command.arg("-i").arg(sound);
        command.args(["-c:a", "aac", "-b:a", "192k", "-af", "apad", "-shortest"]);
    }
    command
        // sRGB pictures to BT.709 video, limited range, with the tags players need to show it right.
        .args([
            "-vf",
            "scale=in_range=full:out_range=tv:out_color_matrix=bt709,format=yuv420p",
        ])
        .args(["-c:v", "libx264", "-preset", "medium", "-crf", &crf.to_string()])
        .args([
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-colorspace",
            "bt709",
            "-color_range",
            "tv",
        ])
        .args(["-movflags", "+faststart"])
        .arg(output)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start ffmpeg (is it installed?): {e}"))
}

/// Renders a story. `progress` is told about each finished take and frame.
pub fn film(
    story_path: &Path,
    library: &Path,
    options: &FilmOptions,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<FilmReport, String> {
    let started = Instant::now();
    let text = std::fs::read_to_string(story_path).map_err(|e| format!("cannot read {}: {e}", story_path.display()))?;
    let story = Story::from_json(&text).map_err(|e| format!("{}: {e}", story_path.display()))?;
    let beside = story_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (look, luts_beside) = match &options.look {
        Some(look) => (look.clone(), beside.to_path_buf()),
        None => {
            let path = story_path.with_extension("").with_extension("look.json");
            if path.is_file() {
                let text =
                    std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
                (
                    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
                    beside.to_path_buf(),
                )
            } else {
                (Look::default(), beside.to_path_buf())
            }
        }
    };
    let shots: Vec<&Shot> = story.shots().collect();
    let (mut width, mut height) = options.size.unwrap_or((story.resolution[0], story.resolution[1]));
    if options.draft && options.size.is_none() {
        width /= 2;
        height /= 2;
    }
    // H.264 with 4:2:0 colour needs even sizes.
    let (width, height) = ((width.max(2) / 2) * 2, (height.max(2) / 2) * 2);
    let cache = options
        .cache
        .clone()
        .unwrap_or_else(|| beside.join(".wurld-cache"))
        .join(story.id.replace('/', "_"));
    std::fs::create_dir_all(cache.join("takes")).map_err(|e| format!("cannot create {}: {e}", cache.display()))?;
    let resolved = options.device.resolve()?;
    if resolved == Device::Gpu {
        let adapter = crate::device::adapter(options.device == Device::Gpu)?;
        progress(&format!("path tracing on the GPU: {adapter}"));
    }
    let shooting = Shooting {
        story: &story,
        shots: shots.clone(),
        width,
        height,
        samples: if options.draft {
            options.samples.min(8)
        } else {
            options.samples
        },
        adaptive: if options.draft { 1 } else { options.adaptive },
        max_bounces: if options.draft {
            options.max_bounces.min(3)
        } else {
            options.max_bounces
        },
        shutter: if options.draft {
            0.0
        } else {
            options.shutter.clamp(0.0, 1.0)
        },
        denoise: options.denoise,
        draft: options.draft,
        device: options.device,
        resolved,
        cache: cache.clone(),
    };
    let frames = plan(&story, &shots, options)?;
    if frames.is_empty() {
        return Err("no frames to render: check --shot and --frames".into());
    }

    // Stage 1: every take, several at a time.
    let mut takes: Vec<&Take> = Vec::new();
    for frame in &frames {
        takes.push(&frame.main);
        if let Some((take, _)) = &frame.from {
            takes.push(take);
        }
    }
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    type Outcome = Result<(PathBuf, bool), String>;
    let results: Mutex<Vec<Option<Outcome>>> = Mutex::new(vec![None; takes.len()]);
    let failed = Mutex::new(None::<String>);
    std::thread::scope(|scope| {
        for _ in 0..options.jobs.clamp(1, 64).min(takes.len()) {
            scope.spawn(|| {
                let mut places = Places {
                    library: library.to_path_buf(),
                    open: BTreeMap::new(),
                };
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= takes.len() || failed.lock().expect("no panics hold this").is_some() {
                        break;
                    }
                    let start = Instant::now();
                    let result = shooting.take(takes[i], &mut places);
                    let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                    match &result {
                        Ok((_, rendered)) => progress(&format!(
                            "take {finished}/{}  shot {} at {:.2} s  {}",
                            takes.len(),
                            shots[takes[i].shot].id,
                            takes[i].local,
                            if *rendered {
                                format!("rendered in {:.1} s", start.elapsed().as_secs_f64())
                            } else {
                                "reused".to_owned()
                            }
                        )),
                        Err(error) => *failed.lock().expect("no panics hold this") = Some(error.clone()),
                    }
                    results.lock().expect("no panics hold this")[i] = Some(result);
                }
            });
        }
    });
    if let Some(error) = failed.into_inner().expect("no panics hold this") {
        return Err(error);
    }
    let results: Vec<(PathBuf, bool)> = results
        .into_inner()
        .expect("no panics hold this")
        .into_iter()
        .map(|r| r.expect("every take ran"))
        .collect::<Result<_, _>>()?;
    let rendered = results.iter().filter(|r| r.1).count();

    // One exposure for each shot, so it does not pump: the median of what the meter reads
    // from a few takes spread over the shot. A grade without `auto_exposure` is left alone.
    let mut by_shot: BTreeMap<usize, Vec<(u64, &Path)>> = BTreeMap::new();
    {
        let mut cursor = 0;
        for frame in &frames {
            let local = (frame.main.local * story.fps).round() as u64;
            by_shot
                .entry(frame.main.shot)
                .or_default()
                .push((local, &results[cursor].0));
            cursor += 1;
            if let Some((take, _)) = &frame.from {
                let local = (take.local * story.fps).round() as u64;
                by_shot.entry(take.shot).or_default().push((local, &results[cursor].0));
                cursor += 1;
            }
        }
    }
    let mut exposures: BTreeMap<usize, f32> = BTreeMap::new();
    for (&shot, takes) in &mut by_shot {
        if !look.for_shot(&shots[shot].id).auto_exposure {
            continue;
        }
        takes.sort();
        let count = takes.len().min(METERED_TAKES);
        let mut readings = Vec::with_capacity(count);
        for k in 0..count {
            let (_, path) = takes[(2 * k + 1) * takes.len() / (2 * count)];
            readings.push(comp::meter(&load_take(path)?.beauty));
        }
        readings.sort_by(f32::total_cmp);
        exposures.insert(shot, readings[readings.len() / 2]);
    }
    drop(by_shot);

    // Stage 2: finish frames in order. A frame is its own take and the takes around it in
    // its shot, averaged where they show the same thing, then denoised.
    let mut luts: BTreeMap<String, Option<Lut>> = BTreeMap::new();
    let frame_of = |take: &Take| (take.local * story.fps).round() as u64;
    let mut paths: BTreeMap<(usize, u64), &Path> = BTreeMap::new();
    {
        let mut cursor = 0;
        for frame in &frames {
            paths.insert((frame.main.shot, frame_of(&frame.main)), &results[cursor].0);
            cursor += 1;
            if let Some((take, _)) = &frame.from {
                paths.insert((take.shot, frame_of(take)), &results[cursor].0);
                cursor += 1;
            }
        }
    }
    // The frame interval over the time a take's motion image covers.
    let motion_scale = if shooting.shutter > 0.0 {
        1.0 / shooting.shutter
    } else {
        (24.0 / story.fps) as f32
    };
    let mut open: BTreeMap<(usize, u64), Rc<TemporalFrame>> = BTreeMap::new();
    let mut graded = |take: &Take, path: &Path, frame: u64| -> Result<Image, String> {
        let grade = look.for_shot(&shots[take.shot].id);
        let key = grade.lut.clone().unwrap_or_default();
        if !luts.contains_key(&key) {
            luts.insert(key.clone(), crate::shoot::load_lut(grade, &luts_beside)?);
        }
        let beauty = if shooting.denoise {
            let at = frame_of(take);
            let near = |shot: usize, other: u64| {
                shot == take.shot && other + TEMPORAL_REACH >= at && other <= at + TEMPORAL_REACH
            };
            // Takes of the shots on either side stay open across a dissolve.
            open.retain(|&(shot, other), _| near(shot, other) || shot + 1 == take.shot || shot == take.shot + 1);
            let around: Vec<(usize, u64)> = paths
                .range((take.shot, at.saturating_sub(TEMPORAL_REACH))..=(take.shot, at + TEMPORAL_REACH))
                .map(|(&key, _)| key)
                .collect();
            for key in &around {
                if !open.contains_key(key) {
                    open.insert(*key, Rc::new(TemporalFrame::new(load_take(paths[key])?)));
                }
            }
            let centre = match open.get(&(take.shot, at)) {
                Some(centre) => centre.clone(),
                None => Rc::new(TemporalFrame::new(load_take(path)?)),
            };
            let others: Vec<(i32, &TemporalFrame)> = around
                .iter()
                .filter(|key| key.1 != at)
                .map(|key| ((key.1 as i64 - at as i64) as i32, &*open[key]))
                .collect();
            let mut finished = wurld_render::accumulate(&centre, &others, TEMPORAL_REACH as u32, motion_scale);
            crate::clean::denoise(&mut finished)?;
            finished.beauty
        } else {
            load_take(path)?.beauty
        };
        let stops = exposures.get(&take.shot).copied().unwrap_or(0.0);
        Ok(grade.apply(&beauty, stops, luts[&key].as_ref(), frame as u32))
    };
    let mut child = match &options.output {
        Some(output) => Some(encoder(
            output,
            (width, height),
            story.fps,
            options.crf,
            options.sound.as_deref(),
        )?),
        None => None,
    };
    if let Some(folder) = &options.frames_dir {
        std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    let mut cursor = 0;
    for frame in &frames {
        let mut picture = graded(&frame.main, &results[cursor].0, frame.index)?;
        cursor += 1;
        if let Some((take, progress)) = &frame.from {
            let before = graded(take, &results[cursor].0, frame.index)?;
            cursor += 1;
            picture = comp::dissolve(&before, &picture, *progress);
        }
        if let Some(progress) = frame.from_black {
            comp::fade(&mut picture, Vec3::ZERO, 1.0 - progress);
        }
        overlay(
            &mut picture,
            &story,
            frame.main.shot,
            shots[frame.main.shot],
            frame.main.local,
            options.titles,
        );
        if let Some(folder) = &options.frames_dir {
            let path = folder.join(format!("{:06}.png", frame.index));
            let bytes = wurld_io::encode_png(&picture).map_err(|e| e.to_string())?;
            std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        }
        if let Some(child) = &mut child {
            let stdin = child.stdin.as_mut().expect("the pipe was asked for");
            stdin
                .write_all(&to_rgb8(&picture))
                .map_err(|e| format!("ffmpeg stopped reading: {e}"))?;
        }
    }
    if let Some(mut child) = child {
        drop(child.stdin.take());
        let status = child.wait().map_err(|e| format!("ffmpeg: {e}"))?;
        if !status.success() {
            return Err(format!("ffmpeg failed ({status})"));
        }
    }
    Ok(FilmReport {
        frames: frames.len() as u64,
        rendered,
        reused: results.len() - rendered,
        seconds: started.elapsed().as_secs_f64(),
        output: options.output.clone(),
        cache,
    })
}

/// The shot list of a story as text, for `wurld film --list`.
pub fn describe(story: &Story) -> String {
    let mut out = format!(
        "{} — {:.1} s, {} frames at {} fps, {}x{}\n",
        story.title,
        story.duration(),
        story.frames(),
        story.fps,
        story.resolution[0],
        story.resolution[1]
    );
    let mut start = 0.0;
    for beat in &story.beats {
        out.push_str(&format!("  {} {}\n", beat.id, beat.title));
        for shot in &beat.shots {
            out.push_str(&format!(
                "    {start:>7.2} s  {:<16} {:>5.1} s  in {}\n",
                shot.id, shot.duration, shot.place
            ));
            start += shot.duration;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const STORY: &str = r#"{
        "wurld": 1, "id": "t/s", "fps": 10, "resolution": [64, 36],
        "beats": [
            { "id": "a", "title": "One", "shots": [
                { "id": "first", "place": "p", "duration": 1, "camera": { "move": "view", "view": "main" },
                  "transition": { "kind": "fade", "seconds": 0.3 } },
                { "id": "second", "place": "p", "duration": 0.5, "camera": { "move": "view", "view": "main" },
                  "transition": { "kind": "fade", "seconds": 0.2 } } ] } ] }"#;

    #[test]
    fn frame_ranges_parse() {
        assert_eq!(parse_frames("0..48").unwrap(), (0, 48));
        assert_eq!(parse_frames("7").unwrap(), (7, 8));
        assert!(parse_frames("5..5").is_err());
        assert!(parse_frames("a..b").is_err());
    }

    #[test]
    fn plans_shots_fades_and_ranges() {
        let story = Story::from_json(STORY).unwrap();
        let shots: Vec<&Shot> = story.shots().collect();
        let frames = plan(&story, &shots, &FilmOptions::default()).unwrap();
        assert_eq!(frames.len(), 15);
        // The film fades up from black over the first three frames.
        assert_eq!(frames[0].from_black, Some(0.0));
        assert!(frames[2].from_black.is_some() && frames[3].from_black.is_none());
        // Frame 10 starts the second shot, dissolving from the first, which runs on.
        assert_eq!(frames[10].main, Take { shot: 1, local: 0.0 });
        let (previous, progress) = frames[10].from.as_ref().unwrap();
        assert_eq!((previous.shot, previous.local, *progress), (0, 1.0, 0.0));
        assert!((frames[11].from.as_ref().unwrap().1 - 0.5).abs() < 1e-5);
        assert!(frames[12].from.is_none());
        assert_eq!(frames[9].main.shot, 0);

        let only = FilmOptions {
            shot: Some("second".into()),
            ..Default::default()
        };
        let frames = plan(&story, &shots, &only).unwrap();
        assert_eq!((frames.len(), frames[0].index), (5, 10));
        let range = FilmOptions {
            frames: Some((3, 6)),
            ..Default::default()
        };
        assert_eq!(plan(&story, &shots, &range).unwrap().len(), 3);
        let missing = FilmOptions {
            shot: Some("third".into()),
            ..Default::default()
        };
        assert!(plan(&story, &shots, &missing).unwrap_err().contains("first, second"));
    }

    #[test]
    fn looks_pick_a_grade_per_shot() {
        let look: Look = serde_json::from_str(
            r#"{ "grade": { "exposure": 0.5 }, "shots": { "night": { "exposure": 2, "temperature": -0.4 } } }"#,
        )
        .unwrap();
        assert_eq!(look.for_shot("day").exposure, 0.5);
        assert_eq!(look.for_shot("night").temperature, -0.4);
        assert_eq!(Look::default().grade, Grade::film());
        assert_ne!(content_hash(&look), content_hash(&Look::default()));
        assert_eq!(content_hash(&look), content_hash(&look.clone()));
    }
}
