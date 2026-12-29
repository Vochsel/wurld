//! The path tracer on the GPU: `wurld_render`'s integrator ported to a WGSL
//! compute shader (`shaders/pt/*.wgsl`), natively and on WebGPU.
//!
//! The scene is what the CPU renderer builds, flattened by
//! [`wurld_render::pack::Packed`]: the same trees, sky table, cloud grids and
//! sample sequences, so the two renderers agree up to sampling noise. The
//! result is a [`wurld_render::Frame`] with every auxiliary image, which the
//! denoiser and the grade take as they take the CPU's.
//!
//! ```no_run
//! # async fn demo(scene: &wurld_core::Scene) -> Result<(), wurld_gpu::GpuError> {
//! use wurld_gpu::pt::{PathTracer, PtOptions};
//! let settings = wurld_render::RenderSettings { samples: 64, ..Default::default() };
//! let mut tracer = PathTracer::new(PtOptions::default()).await?;
//! tracer.set_scene(scene, &settings)?;
//! while tracer.samples_done() < settings.samples {
//!     tracer.step(4)?; // progressive: read a frame whenever one is wanted
//! }
//! let frame = tracer.read_frame().await?;
//! # Ok(()) }
//! ```

mod shader;

use crate::GpuError;
use crate::scene::pack_pattern;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};
use wurld_core::{Camera, Image, Material, PatternSpace, Scene};
use wurld_render::pack::{Packed, Slot};
use wurld_render::{Frame, RenderSettings, SceneStats};

/// Quads of one material in the heap; `shaders/pt/shade.wgsl` reads them.
pub(crate) const MATERIAL_QUADS: u32 = 11;
/// Storage buffers the scene may be split over. With the accumulation buffer this makes
/// the eight a WebGPU shader stage may bind.
const MOST_PAGES: u64 = 7;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PtOptions {
    /// Take a software adapter (Mesa's lavapipe, SwiftShader) when there is no other.
    /// Without this, [`PathTracer::new`] fails on a machine that has no graphics hardware,
    /// so a caller that can render on the CPU does that instead.
    pub allow_software: bool,
    /// Largest storage buffer to make, in bytes; a bigger scene is split over several.
    /// 0 uses what the device allows. It is rounded down to a power of two.
    pub page_bytes: u64,
    /// Pixels along the side of the square a single dispatch covers, so that a heavy
    /// frame is a number of short jobs to the GPU rather than one long one. 0 picks.
    pub tile: u32,
}

/// What the device is, for reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterInfo {
    pub name: String,
    /// `vulkan`, `metal`, `dx12`, `opengl` or `webgpu`.
    pub backend: &'static str,
    /// The adapter computes on the CPU.
    pub software: bool,
}

struct Loaded {
    packed: Packed,
    pipeline: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
    accum: wgpu::Buffer,
    pages: usize,
    done: u32,
}

/// A progressive path tracer on a graphics device.
pub struct PathTracer {
    /// Kept for as long as the device: a browser stops answering a device whose instance is gone.
    _instance: wgpu::Instance,
    /// The first error the device reported by itself: a lost device, or a call it refused.
    trouble: Arc<Mutex<Option<String>>>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    info: AdapterInfo,
    options: PtOptions,
    page_bytes: u64,
    globals: wgpu::Buffer,
    /// Pipelines by (pages, page shift): the shader is generated for each.
    pipelines: Vec<((usize, u32), wgpu::ComputePipeline)>,
    loaded: Option<Loaded>,
}

fn backend_name(backend: wgpu::Backend) -> &'static str {
    match backend {
        wgpu::Backend::BrowserWebGpu => "webgpu",
        wgpu::Backend::Gl => "opengl",
        wgpu::Backend::Vulkan => "vulkan",
        wgpu::Backend::Metal => "metal",
        wgpu::Backend::Dx12 => "dx12",
        _ => "none",
    }
}

fn device_error(e: impl std::fmt::Display) -> GpuError {
    GpuError::Device(e.to_string())
}

/// The materials as `shaders/pt/shade.wgsl` reads them.
fn pack_materials(materials: &[Arc<Material>], alphas: &[f32], shadow_alphas: &[f32]) -> Vec<u32> {
    let mut words = Vec::with_capacity(materials.len() * MATERIAL_QUADS as usize * 4);
    for (i, m) in materials.iter().enumerate() {
        let mut flags = m.shell as u32 | (m.double_sided as u32) << 1 | (m.fibre.is_some() as u32) << 2;
        let mut pattern_i = [0u32; 4];
        let mut pattern_a = [0.0f32; 4];
        let mut layer = [0.0f32; 4];
        let mut bump = 0.0;
        if let Some(p) = &m.pattern {
            (pattern_i, pattern_a) = pack_pattern(&p.pattern);
            layer = [p.color.x, p.color.y, p.color.z, p.roughness];
            bump = p.bump;
            flags |= 8 | ((p.space == PatternSpace::World) as u32) << 4;
        }
        let fibre = m.fibre.unwrap_or_default();
        let quads: [[f32; 4]; 6] = [
            [m.base_color.x, m.base_color.y, m.base_color.z, m.roughness],
            [m.emission.x, m.emission.y, m.emission.z, m.metallic],
            [
                m.subsurface_color.x,
                m.subsurface_color.y,
                m.subsurface_color.z,
                m.subsurface,
            ],
            [
                m.scatter_radius.x,
                m.scatter_radius.y,
                m.scatter_radius.z,
                m.transmission,
            ],
            [m.ior, m.coat, m.coat_roughness, m.sheen],
            [m.sheen_roughness, alphas[i], shadow_alphas[i], f32::from_bits(flags)],
        ];
        words.extend(quads.iter().flatten().map(|v| v.to_bits()));
        words.extend_from_slice(&pattern_i);
        words.extend(pattern_a.iter().chain(&layer).map(|v| v.to_bits()));
        words.extend(
            [
                bump,
                fibre.melanin,
                fibre.redness,
                fibre.roughness,
                fibre.radial_roughness,
                fibre.tilt,
                fibre.shine,
                0.0,
            ]
            .iter()
            .map(|v| v.to_bits()),
        );
    }
    words
}

/// Whether an adapter that does not call itself a CPU is one by its name: browsers report
/// SwiftShader, and some drivers lavapipe, as an ordinary device.
fn software_name(info: &wgpu::AdapterInfo) -> bool {
    let text = format!("{} {} {}", info.name, info.driver, info.driver_info).to_lowercase();
    ["swiftshader", "llvmpipe", "lavapipe", "software", "basic render"]
        .iter()
        .any(|name| text.contains(name))
}

/// What a callback leaves for [`Mapped`], and who to wake.
type MappedState = Arc<Mutex<(Option<Result<(), wgpu::BufferAsyncError>>, Option<Waker>)>>;

/// Resolves when a buffer has been mapped, also where nothing can block (a browser).
struct Mapped {
    state: MappedState,
}

impl std::future::Future for Mapped {
    type Output = Result<(), wgpu::BufferAsyncError>;

    fn poll(self: std::pin::Pin<&mut Self>, context: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        let mut state = self.state.lock().expect("no panics hold this lock");
        match state.0.take() {
            Some(result) => Poll::Ready(result),
            None => {
                state.1 = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}

impl PathTracer {
    /// Opens a device that can run the path tracer: any adapter with compute shaders. A
    /// software adapter is refused unless the options allow it.
    pub async fn new(options: PtOptions) -> Result<Self, GpuError> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        #[cfg(not(target_arch = "wasm32"))]
        {
            descriptor.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY);
        }
        #[cfg(target_arch = "wasm32")]
        {
            descriptor.backends = wgpu::Backends::BROWSER_WEBGPU;
        }
        let instance = wgpu::Instance::new(descriptor);
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError::NoAdapter(e.to_string()))?;
        let found = adapter.get_info();
        let info = AdapterInfo {
            name: found.name.clone(),
            backend: backend_name(found.backend),
            software: found.device_type == wgpu::DeviceType::Cpu || software_name(&found),
        };
        if info.software && !options.allow_software {
            return Err(GpuError::NoAdapter(format!(
                "the only adapter, {}, computes on the CPU",
                info.name
            )));
        }
        let able = adapter.limits();
        let base = wgpu::Limits::default();
        if able.max_storage_buffers_per_shader_stage < 8 || able.max_compute_workgroups_per_dimension == 0 {
            return Err(GpuError::NoAdapter(format!("{} has no compute shaders", info.name)));
        }
        let limits = wgpu::Limits {
            max_buffer_size: able.max_buffer_size,
            max_storage_buffer_binding_size: able.max_storage_buffer_binding_size,
            ..base
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("wurld path tracer"),
                required_limits: limits.clone(),
                ..Default::default()
            })
            .await
            .map_err(device_error)?;
        let most = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size)
            .min(1 << 31);
        let wanted = if options.page_bytes == 0 {
            most
        } else {
            options.page_bytes.clamp(1 << 12, most)
        };
        // A power of two, so a quad's page and place are a shift and a mask.
        let page_bytes = 1u64 << (63 - wanted.leading_zeros());
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pt globals"),
            size: Slot::COUNT as u64 * 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let trouble = Arc::new(Mutex::new(None::<String>));
        let noted = trouble.clone();
        device.set_device_lost_callback(move |reason, message| {
            let mut first = noted.lock().expect("no panics hold this lock");
            first.get_or_insert(format!("the graphics device was lost ({reason:?}): {message}"));
        });
        let noted = trouble.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            let mut first = noted.lock().expect("no panics hold this lock");
            first.get_or_insert(error.to_string());
        }));
        Ok(Self {
            _instance: instance,
            trouble,
            device,
            queue,
            info,
            options,
            page_bytes,
            globals,
            pipelines: Vec::new(),
            loaded: None,
        })
    }

    pub fn adapter(&self) -> &AdapterInfo {
        &self.info
    }

    /// The size of the storage buffers a scene is split into.
    pub fn page_bytes(&self) -> u64 {
        self.page_bytes
    }

    /// Storage buffers the loaded scene takes.
    pub fn pages(&self) -> usize {
        self.loaded.as_ref().map_or(0, |l| l.pages)
    }

    /// What the loaded scene holds.
    pub fn stats(&self) -> SceneStats {
        self.loaded.as_ref().map(|l| l.packed.stats).unwrap_or_default()
    }

    /// Samples every pixel has so far.
    pub fn samples_done(&self) -> u32 {
        self.loaded.as_ref().map_or(0, |l| l.done)
    }

    fn pipeline(&mut self, pages: usize, shift: u32) -> wgpu::ComputePipeline {
        if let Some((_, pipeline)) = self.pipelines.iter().find(|(key, _)| *key == (pages, shift)) {
            return pipeline.clone();
        }
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pt"),
            source: wgpu::ShaderSource::Wgsl(shader::source(pages, shift).into()),
        });
        let pipeline = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("pt"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        self.pipelines.push(((pages, shift), pipeline.clone()));
        pipeline
    }

    /// Builds the scene as the CPU renderer would for these settings and uploads it.
    /// Sampling starts again from nothing.
    pub fn set_scene(&mut self, scene: &Scene, settings: &RenderSettings) -> Result<(), GpuError> {
        self.set_packed(Packed::new(scene, settings))
    }

    /// Uploads a scene that is already flattened.
    pub fn set_packed(&mut self, mut packed: Packed) -> Result<(), GpuError> {
        self.loaded = None;
        let materials = pack_materials(&packed.materials, &packed.alphas, &packed.shadow_alphas);
        packed.globals[Slot::BASE2 as usize][3] = packed.words.len() as u32 / 4;
        packed.words.extend_from_slice(&materials);
        let bytes: &[u8] = bytemuck::cast_slice(&packed.words);
        let pages = (bytes.len() as u64).div_ceil(self.page_bytes).max(1);
        if pages > MOST_PAGES {
            return Err(GpuError::Device(format!(
                "the scene takes {} MB, more than {} buffers of {} MB that this device can bind",
                bytes.len() >> 20,
                MOST_PAGES,
                self.page_bytes >> 20
            )));
        }
        let pixels = packed.width as u64 * packed.height as u64;
        if pixels * 64 > self.device.limits().max_storage_buffer_binding_size {
            return Err(GpuError::Device(format!(
                "a frame of {} by {} is larger than this device can accumulate",
                packed.width, packed.height
            )));
        }
        // A page is 2^shift quads.
        let shift = self.page_bytes.trailing_zeros() - 4;
        let pages = pages as usize;
        let pipeline = self.pipeline(pages, shift);
        let mut entries = Vec::new();
        let accum = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pt accumulation"),
            size: pixels * 64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let buffers: Vec<wgpu::Buffer> = bytes
            .chunks(self.page_bytes as usize)
            .chain(std::iter::repeat_n(&[0u8; 16][..], pages))
            .take(pages)
            .map(|chunk| {
                let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("pt scene"),
                    size: chunk.len().max(16) as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                // In pieces: a single write of a whole page would need as much staging memory again.
                for (i, piece) in chunk.chunks(32 << 20).enumerate() {
                    self.queue.write_buffer(&buffer, (i as u64) * (32 << 20), piece);
                }
                buffer
            })
            .collect();
        entries.push(wgpu::BindGroupEntry {
            binding: 0,
            resource: self.globals.as_entire_binding(),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 1,
            resource: accum.as_entire_binding(),
        });
        for (i, buffer) in buffers.iter().enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: 2 + i as u32,
                resource: buffer.as_entire_binding(),
            });
        }
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pt"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        // The words are on the GPU now; only the header is needed from here on.
        packed.words = Vec::new();
        self.loaded = Some(Loaded {
            packed,
            pipeline,
            bind,
            accum,
            pages,
            done: 0,
        });
        Ok(())
    }

    /// Looks through another camera without building the scene again, and starts sampling
    /// afresh. Returns false, and does nothing, when the scene was built around its camera
    /// (clouds, water): call [`PathTracer::set_scene`] then.
    pub fn set_camera(&mut self, camera: &Camera) -> bool {
        match &mut self.loaded {
            Some(loaded) if loaded.packed.camera_free() => {
                loaded.packed.set_camera(camera);
                loaded.done = 0;
                true
            }
            _ => false,
        }
    }

    /// Starts sampling again from nothing.
    pub fn restart(&mut self) {
        if let Some(loaded) = &mut self.loaded {
            loaded.done = 0;
        }
    }

    /// Traces `samples` more paths through every pixel.
    pub fn step(&mut self, samples: u32) -> Result<(), GpuError> {
        let Some(loaded) = &mut self.loaded else {
            return Err(GpuError::Device("no scene is loaded".into()));
        };
        if samples == 0 {
            return Ok(());
        }
        let (width, height) = (loaded.packed.width, loaded.packed.height);
        let tile = match self.options.tile {
            0 if self.info.software => width.max(height),
            0 => 256,
            tile => tile.max(8),
        };
        let mut globals = loaded.packed.globals.clone();
        globals[Slot::FRAME as usize][2] = loaded.done;
        globals[Slot::TIMES as usize][2] = samples;
        for y in (0..height).step_by(tile as usize) {
            for x in (0..width).step_by(tile as usize) {
                let (w, h) = (tile.min(width - x), tile.min(height - y));
                globals[Slot::TILE as usize] = [x, y, w, h];
                self.queue
                    .write_buffer(&self.globals, 0, bytemuck::cast_slice(&globals));
                let mut encoder = self.device.create_command_encoder(&Default::default());
                {
                    let mut pass = encoder.begin_compute_pass(&Default::default());
                    pass.set_pipeline(&loaded.pipeline);
                    pass.set_bind_group(0, &loaded.bind, &[]);
                    pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
                }
                self.queue.submit([encoder.finish()]);
            }
        }
        loaded.done += samples;
        // Natively, wait for the work, so a caller that times a step times the tracing.
        #[cfg(not(target_arch = "wasm32"))]
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(device_error)?;
        Ok(())
    }

    /// Resolves when everything queued by [`Self::step`] has been traced. Natively `step`
    /// has already waited; in a browser it only queues, and a host awaits this between
    /// steps so that the work it has asked for stays short.
    pub async fn wait(&self) {
        let state = Arc::new(Mutex::new((None, None::<Waker>)));
        let shared = state.clone();
        self.queue.on_submitted_work_done(move || {
            let mut state = shared.lock().expect("no panics hold this lock");
            state.0 = Some(Ok(()));
            if let Some(waker) = state.1.take() {
                waker.wake();
            }
        });
        #[cfg(not(target_arch = "wasm32"))]
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let _ = Mapped { state }.await;
    }

    async fn read_accumulation(&self) -> Result<(Vec<[f32; 4]>, &Loaded), GpuError> {
        let Some(loaded) = &self.loaded else {
            return Err(GpuError::Device("no scene is loaded".into()));
        };
        let size = loaded.accum.size();
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pt readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&loaded.accum, 0, &staging, 0, size);
        self.queue.submit([encoder.finish()]);
        let state = Arc::new(Mutex::new((None, None::<Waker>)));
        let shared = state.clone();
        staging.map_async(wgpu::MapMode::Read, .., move |result| {
            let mut state = shared.lock().expect("no panics hold this lock");
            state.0 = Some(result);
            if let Some(waker) = state.1.take() {
                waker.wake();
            }
        });
        #[cfg(not(target_arch = "wasm32"))]
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(device_error)?;
        if let Err(error) = (Mapped { state }).await {
            // What went wrong before says more than that the read failed.
            let earlier = self.trouble.lock().expect("no panics hold this lock").clone();
            return Err(device_error(earlier.unwrap_or_else(|| error.to_string())));
        }
        let quads: Vec<[f32; 4]> =
            bytemuck::pod_collect_to_vec(&staging.get_mapped_range(..).map_err(device_error)?[..]);
        staging.unmap();
        Ok((quads, loaded))
    }

    /// The frame so far, with every auxiliary image, as the CPU renderer returns it.
    pub async fn read_frame(&self) -> Result<Frame, GpuError> {
        let (quads, loaded) = self.read_accumulation().await?;
        let (width, height) = (loaded.packed.width, loaded.packed.height);
        let count = (width * height) as usize;
        let samples = loaded.done.max(1);
        let scale = 1.0 / samples as f32;
        let mut frame = Frame {
            width,
            height,
            beauty: Image::new(width, height),
            albedo: Image::new(width, height),
            normal: Image::new(width, height),
            depth: Vec::with_capacity(count),
            motion: Vec::with_capacity(count),
            object_id: Vec::with_capacity(count),
            material_id: Vec::with_capacity(count),
            variance: Vec::with_capacity(count),
        };
        for (i, q) in quads.as_chunks::<4>().0.iter().enumerate() {
            frame.beauty.pixels[i] = [q[0][0] * scale, q[0][1] * scale, q[0][2] * scale, 1.0];
            frame.albedo.pixels[i] = [q[1][0] * scale, q[1][1] * scale, q[1][2] * scale, 1.0];
            frame.normal.pixels[i] = [q[2][0] * scale, q[2][1] * scale, q[2][2] * scale, 1.0];
            frame.depth.push(q[2][3]);
            frame.motion.push([q[3][0], q[3][1]]);
            frame.object_id.push(q[3][2].to_bits() as i32);
            frame.material_id.push(q[3][3].to_bits() as i32);
            frame.variance.push(if samples > 1 {
                let mean = q[0][3] * scale;
                (q[1][3] * scale - mean * mean).max(0.0) / (samples - 1) as f32
            } else {
                0.0
            });
        }
        Ok(frame)
    }

    /// The picture so far: linear, scene-referred, alpha 1. Cheaper to build than a frame,
    /// for showing progress.
    pub async fn read_beauty(&self) -> Result<Image, GpuError> {
        let (quads, loaded) = self.read_accumulation().await?;
        let scale = 1.0 / loaded.done.max(1) as f32;
        let mut image = Image::new(loaded.packed.width, loaded.packed.height);
        for (pixel, q) in image.pixels.iter_mut().zip(quads.as_chunks::<4>().0) {
            *pixel = [q[0][0] * scale, q[0][1] * scale, q[0][2] * scale, 1.0];
        }
        Ok(image)
    }
}

/// Renders a frame in one go: [`wurld_render::render_frame_stats`] on a graphics device.
pub async fn render_frame(
    tracer: &mut PathTracer,
    scene: &Scene,
    settings: &RenderSettings,
) -> Result<(Frame, SceneStats), GpuError> {
    tracer.set_scene(scene, settings)?;
    let samples = settings.samples.max(1);
    while tracer.samples_done() < samples {
        // A few at a time: one dispatch must not run so long that a driver gives up on it.
        tracer.step((samples - tracer.samples_done()).min(4))?;
    }
    Ok((tracer.read_frame().await?, tracer.stats()))
}
