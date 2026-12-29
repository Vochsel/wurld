//! Rendering a still: cook, trace, denoise, grade and write.

use crate::cook_scene;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use wurld_core::{Camera, Image, Scene};
use wurld_graph::{CookContext, Evaluator, Graph};
use wurld_render::comp::{Grade, Lut};
use wurld_render::{Frame, RenderSettings, SceneStats};

/// How to shoot a still.
#[derive(Clone, Debug, PartialEq)]
pub struct StillOptions {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    /// Noisy pixels may take up to this many times the samples.
    pub adaptive: u32,
    /// A camera of the scene by name. `None` is the scene's first camera.
    pub camera: Option<String>,
    pub denoise: bool,
    pub grade: Grade,
    pub seed: u32,
    /// Seconds of shutter for motion blur; 0 is off.
    pub shutter: f32,
    pub max_bounces: u32,
    pub no_clouds: bool,
    /// The path tracer that renders.
    pub device: crate::device::Device,
}

impl Default for StillOptions {
    fn default() -> Self {
        Self {
            width: 960,
            height: 540,
            samples: 64,
            adaptive: 1,
            camera: None,
            denoise: true,
            grade: Grade::still(),
            seed: 0,
            shutter: 0.0,
            max_bounces: 6,
            no_clouds: false,
            device: crate::device::Device::Cpu,
        }
    }
}

/// Parses `960x540`.
pub fn parse_size(text: &str) -> Result<(u32, u32), String> {
    let parsed = text
        .split_once(['x', 'X'])
        .and_then(|(w, h)| Some((w.trim().parse::<u32>().ok()?, h.trim().parse::<u32>().ok()?)))
        .filter(|&(w, h)| w > 0 && h > 0 && w <= 16384 && h <= 16384);
    parsed.ok_or_else(|| format!("`{text}` is not a size; write it like 960x540"))
}

/// The scene's camera of a name, or its first, or a default.
pub fn find_camera(scene: &Scene, name: Option<&str>) -> Result<Camera, String> {
    match name {
        None => Ok(scene.cameras.first().cloned().unwrap_or_default()),
        Some(name) => scene.camera(name).cloned().ok_or_else(|| {
            let known: Vec<&str> = scene.cameras.iter().map(|c| c.name.as_str()).collect();
            format!("the scene has no camera `{name}`; it has: {}", known.join(", "))
        }),
    }
}

/// A rendered still and how long each stage took.
pub struct Still {
    /// The linear frame with its auxiliary images, after denoising if asked.
    pub frame: Frame,
    /// The graded picture, display-linear 0..1.
    pub picture: Image,
    pub stats: SceneStats,
    /// The device that rendered: `Cpu` or `Gpu`.
    pub device: crate::device::Device,
    pub cook_seconds: f64,
    pub render_seconds: f64,
    pub finish_seconds: f64,
}

/// Renders a cooked scene at a time in seconds.
pub fn shoot_scene(scene: &Scene, options: &StillOptions, time: f32, lut: Option<&Lut>) -> Result<Still, String> {
    let camera = find_camera(scene, options.camera.as_deref())?;
    // For renderer development: `WURLD_DUMP_SCENE=scene.json` keeps the cooked scene, which
    // `cargo run -p wurld-render --example look` renders without cooking anything.
    if let Some(path) = std::env::var_os("WURLD_DUMP_SCENE") {
        let text = serde_json::to_string(scene).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    let settings = RenderSettings {
        width: options.width,
        height: options.height,
        samples: options.samples,
        adaptive: options.adaptive,
        max_bounces: options.max_bounces,
        camera: Some(camera),
        time,
        seed: options.seed,
        shutter: options.shutter,
        no_clouds: options.no_clouds,
        ..Default::default()
    };
    let start = Instant::now();
    let (mut frame, stats, device) = crate::device::render(options.device, scene, &settings)?;
    let render_seconds = start.elapsed().as_secs_f64();
    let start = Instant::now();
    if options.denoise {
        crate::clean::denoise(&mut frame)?;
    }
    let stops = if crate::studio::is_studio(scene) {
        scene.environment.exposure
    } else {
        options.grade.stops(&frame.beauty, scene.environment.exposure)
    };
    let picture = options
        .grade
        .apply(&frame.beauty, stops, lut, (time * 24.0).round() as u32);
    Ok(Still {
        frame,
        picture,
        stats,
        device,
        cook_seconds: 0.0,
        render_seconds,
        finish_seconds: start.elapsed().as_secs_f64(),
    })
}

/// Cooks a graph (a place, or an asset shown in the studio) and renders it.
pub fn shoot(
    graph: &Arc<Graph>,
    evaluator: &mut Evaluator,
    context: &CookContext,
    options: &StillOptions,
    lut: Option<&Lut>,
) -> Result<Still, String> {
    let start = Instant::now();
    let scene = cook_scene(graph, evaluator, context)?;
    let cook_seconds = start.elapsed().as_secs_f64();
    let time = (context.frame / context.fps.max(1e-9)) as f32;
    let mut still = shoot_scene(&scene, options, time, lut)?;
    still.cook_seconds = cook_seconds;
    Ok(still)
}

/// Loads the LUT a grade names, relative to `beside`.
pub fn load_lut(grade: &Grade, beside: &Path) -> Result<Option<Lut>, String> {
    let Some(name) = &grade.lut else {
        return Ok(None);
    };
    let path = beside.join(name);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Lut::parse(&text)
        .map(Some)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Every image of a frame as EXR channels: the beauty as `R G B A`, then the
/// layers `albedo`, `normal`, `depth.Z`, `motion.X/Y`, `id.object` and `id.material`.
pub fn frame_channels(frame: &Frame) -> Vec<wurld_io::exr::Channel> {
    use wurld_io::exr::{Channel, Sample, rgba_channels};
    let mut channels = rgba_channels("", &frame.beauty, true);
    channels.extend(rgba_channels("albedo", &frame.albedo, false));
    let mut normal = rgba_channels("normal", &frame.normal, false);
    for (channel, axis) in normal.iter_mut().zip(["X", "Y", "Z"]) {
        channel.name = format!("normal.{axis}");
    }
    channels.extend(normal);
    let exact = |name: &str, data: Vec<f32>| Channel {
        name: name.to_owned(),
        sample: Sample::Float,
        data,
    };
    channels.push(exact("depth.Z", frame.depth.clone()));
    channels.push(exact("motion.X", frame.motion.iter().map(|m| m[0]).collect()));
    channels.push(exact("motion.Y", frame.motion.iter().map(|m| m[1]).collect()));
    channels.push(exact("id.object", frame.object_id.iter().map(|&i| i as f32).collect()));
    channels.push(exact(
        "id.material",
        frame.material_id.iter().map(|&i| i as f32).collect(),
    ));
    channels
}

/// Writes a still by the extension of `path`: `.png` is the graded picture;
/// `.exr` is the linear frame with every auxiliary image as layers.
pub fn save(still: &Still, path: &Path) -> Result<(), String> {
    let bytes = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => wurld_io::encode_png(&still.picture),
        Some("exr") => wurld_io::exr::encode(still.frame.width, still.frame.height, &frame_channels(&still.frame)),
        _ => return Err(format!("cannot write {}: use .png or .exr", path.display())),
    }
    .map_err(|e| e.to_string())?;
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_parse() {
        assert_eq!(parse_size("960x540").unwrap(), (960, 540));
        assert_eq!(parse_size("64X64").unwrap(), (64, 64));
        assert!(parse_size("960").is_err());
        assert!(parse_size("0x10").is_err());
    }

    #[test]
    fn cameras_are_found_by_name() {
        let mut scene = Scene::default();
        scene.cameras.push(Camera {
            name: "wide".into(),
            ..Default::default()
        });
        assert_eq!(find_camera(&scene, None).unwrap().name, "wide");
        assert_eq!(find_camera(&scene, Some("wide")).unwrap().name, "wide");
        assert!(find_camera(&scene, Some("tight")).unwrap_err().contains("wide"));
    }
}
