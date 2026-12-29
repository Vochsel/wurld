//! Which path tracer renders: the CPU one of `wurld_render`, or the GPU one of `wurld_gpu::pt`.
//!
//! The CPU picture is the reference and is the same bits on every machine. The GPU picture
//! matches it to within noise (see ARCHITECTURE.md, "GPU path tracing") but its last bits
//! depend on the graphics driver, so cached takes are keyed by the device that made them.

use std::sync::Mutex;
use std::time::Instant;
use wurld_core::Scene;
use wurld_gpu::pt::{PathTracer, PtOptions};
use wurld_render::{Frame, RenderSettings, SceneStats};

/// What `--device` asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Device {
    /// The CPU path tracer.
    #[default]
    Cpu,
    /// The GPU if this machine has a hardware adapter and the scene fits on it; else the CPU.
    /// Never a software adapter (lavapipe, SwiftShader, WARP): those are slower than the CPU.
    Auto,
    /// The GPU, whatever adapter there is, software included; an error if there is none.
    Gpu,
}

impl Device {
    /// Reads `auto`, `cpu` or `gpu`.
    pub fn parse(text: &str) -> Result<Self, String> {
        match text {
            "auto" => Ok(Self::Auto),
            "cpu" => Ok(Self::Cpu),
            "gpu" => Ok(Self::Gpu),
            other => Err(format!("`{other}` is not a device; write auto, cpu or gpu")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Auto => "auto",
            Self::Gpu => "gpu",
        }
    }

    /// The device that will render on this machine: `Cpu` or `Gpu`. `Auto` becomes `Gpu`
    /// only with a hardware adapter; `Gpu` without any adapter is an error.
    pub fn resolve(self) -> Result<Self, String> {
        match self {
            Self::Cpu => Ok(Self::Cpu),
            Self::Auto => Ok(match with_tracer(false, |_| ()) {
                Ok(()) => Self::Gpu,
                Err(_) => Self::Cpu,
            }),
            Self::Gpu => with_tracer(true, |_| Self::Gpu),
        }
    }
}

/// The process's path tracer: one device, shader and set of buffers for every render.
struct Shared {
    software: bool,
    tracer: Result<PathTracer, String>,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

/// Runs `work` with the shared tracer, opening it first. Renders queue here: one at a time.
fn with_tracer<T>(software: bool, work: impl FnOnce(&mut PathTracer) -> T) -> Result<T, String> {
    let mut shared = SHARED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if shared.as_ref().is_none_or(|s| s.software != software) {
        let options = PtOptions {
            allow_software: software,
            ..Default::default()
        };
        *shared = Some(Shared {
            software,
            tracer: pollster::block_on(PathTracer::new(options)).map_err(|e| e.to_string()),
        });
    }
    match &mut shared.as_mut().expect("opened above").tracer {
        Ok(tracer) => Ok(work(tracer)),
        Err(reason) => Err(reason.clone()),
    }
}

/// The adapter `gpu` (or `auto`, without `software`) would use, as `name (backend)`.
pub fn adapter(software: bool) -> Result<String, String> {
    with_tracer(software, |tracer| {
        let a = tracer.adapter();
        format!(
            "{} ({}{})",
            a.name,
            a.backend,
            if a.software { ", software" } else { "" }
        )
    })
}

/// Renders a frame on a device. Returns the device that did it: `Cpu` or `Gpu`.
///
/// `Auto` falls back to the CPU when there is no hardware adapter or the scene does not fit
/// the adapter's buffers; `Gpu` reports either as an error.
pub fn render(device: Device, scene: &Scene, settings: &RenderSettings) -> Result<(Frame, SceneStats, Device), String> {
    if device != Device::Cpu {
        let traced = with_tracer(device == Device::Gpu, |tracer| {
            pollster::block_on(wurld_gpu::pt::render_frame(tracer, scene, settings)).map_err(|e| e.to_string())
        });
        match traced {
            Ok(Ok((frame, stats))) => {
                if settings.adaptive > 1 {
                    eprintln!("the GPU takes the same samples everywhere: `adaptive` has no effect there");
                }
                return Ok((frame, stats, Device::Gpu));
            }
            Ok(Err(reason)) | Err(reason) if device == Device::Gpu => return Err(reason),
            Ok(Err(reason)) => eprintln!("the GPU cannot render this ({reason}); using the CPU"),
            Err(_) => {}
        }
    }
    let (frame, stats) = wurld_render::render_frame_stats(scene, settings);
    Ok((frame, stats, Device::Cpu))
}

/// One device's speed on a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Speed {
    /// `cpu`, or the adapter's name.
    pub name: String,
    /// Seconds before the first sample: building the BVH, and on the GPU packing, uploading
    /// and compiling too.
    pub setup_seconds: f64,
    /// Seconds for the timed samples alone.
    pub seconds: f64,
    /// Camera paths per second: pixels times samples over `seconds`.
    pub paths_per_second: f64,
}

impl Speed {
    /// Samples per pixel per second at the benchmark's size.
    pub fn samples_per_second(&self, pixels: u64) -> f64 {
        self.paths_per_second / pixels.max(1) as f64
    }
}

/// Times the CPU path tracer: a render of one sample (the setup and a sample) and one of
/// `samples + 1`; their difference is the cost of `samples`.
pub fn bench_cpu(scene: &Scene, settings: &RenderSettings) -> Speed {
    let one = RenderSettings {
        samples: 1,
        ..settings.clone()
    };
    let start = Instant::now();
    wurld_render::render_frame(scene, &one);
    let first = start.elapsed().as_secs_f64();
    let more = RenderSettings {
        samples: settings.samples + 1,
        ..settings.clone()
    };
    let start = Instant::now();
    wurld_render::render_frame(scene, &more);
    let seconds = (start.elapsed().as_secs_f64() - first).max(1e-6);
    let paths = settings.width as f64 * settings.height as f64 * settings.samples as f64;
    Speed {
        name: "cpu".into(),
        setup_seconds: (first - seconds / settings.samples.max(1) as f64).max(0.0),
        seconds,
        paths_per_second: paths / seconds,
    }
}

/// Times the GPU path tracer: setup with the first sample (which compiles the shader),
/// then `samples` more. With `software`, a software adapter counts.
pub fn bench_gpu(scene: &Scene, settings: &RenderSettings, software: bool) -> Result<Speed, String> {
    with_tracer(software, |tracer| {
        let start = Instant::now();
        let more = RenderSettings {
            samples: settings.samples + 1,
            ..settings.clone()
        };
        tracer.set_scene(scene, &more).map_err(|e| e.to_string())?;
        tracer.step(1).map_err(|e| e.to_string())?;
        pollster::block_on(tracer.read_beauty()).map_err(|e| e.to_string())?;
        let setup_seconds = start.elapsed().as_secs_f64();
        let start = Instant::now();
        let mut left = settings.samples;
        while left > 0 {
            let n = left.min(4);
            tracer.step(n).map_err(|e| e.to_string())?;
            left -= n;
        }
        // Reading the picture back waits for the work to finish.
        pollster::block_on(tracer.read_beauty()).map_err(|e| e.to_string())?;
        let seconds = start.elapsed().as_secs_f64().max(1e-6);
        let paths = settings.width as f64 * settings.height as f64 * settings.samples as f64;
        Ok(Speed {
            name: tracer.adapter().name.clone(),
            setup_seconds,
            seconds,
            paths_per_second: paths / seconds,
        })
    })?
}
