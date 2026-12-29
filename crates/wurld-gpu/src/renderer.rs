//! Device set-up, pipelines and the frame.

use crate::scene::{
    GpuScene, InstanceRaw, MaterialUniform, RibbonVertex, SpriteRaw, Vertex, WaterUniform, pack_pattern,
};
use crate::sky::SkyDome;
use crate::{GpuError, GpuSettings, RenderStats};
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use wurld_core::math::{cos, pow, tan};
use wurld_core::{Camera, Image, LightKind, Mat4, Pattern, Scene, Vec3, Vec4};

const NOISE: &str = include_str!("shaders/noise.wgsl");
const FRAME: &str = include_str!("shaders/frame.wgsl");
const SHADOW_LOOKUP: &str = include_str!("shaders/shadow_lookup.wgsl");
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const CASCADES: usize = 4;
const VIEWS: usize = 1 + CASCADES;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightUniform {
    position: [f32; 4],
    color: [f32; 4],
    direction: [f32; 4],
    cone: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameUniform {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera: [f32; 4],
    forward: [f32; 4],
    viewport: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    sky: [f32; 4],
    haze: [f32; 4],
    fog: [f32; 4],
    fog_color: [f32; 4],
    clouds: [f32; 4],
    clouds_wind: [f32; 4],
    sh: [[f32; 4]; 9],
    cascade_vp: [[[f32; 4]; 4]; CASCADES],
    cascade_far: [f32; 4],
    cascade_texel: [f32; 4],
    shadow: [f32; 4],
    light_count: [u32; 4],
    lights: [LightUniform; 8],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ProbeUniform {
    pattern_i: [u32; 4],
    pattern_a: [f32; 4],
}

enum Target {
    Offscreen {
        texture: wgpu::Texture,
    },
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Surface {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
}

/// What a canvas renderer draws to.
#[cfg(target_arch = "wasm32")]
pub(crate) enum CanvasTarget {
    Html(web_sys::HtmlCanvasElement),
    Offscreen(web_sys::OffscreenCanvas),
}

/// The colour and depth textures the scene is drawn into before tone mapping.
struct Buffers {
    /// Multisampled colour, when multisampling is on.
    msaa: Option<wgpu::TextureView>,
    hdr: wgpu::TextureView,
    depth: wgpu::TextureView,
    post_bind_group: wgpu::BindGroup,
    depth_bind_group: Option<wgpu::BindGroup>,
}

/// What to draw for one view: runs of instances in each draw's buffer.
#[derive(Default)]
struct View {
    /// For each draw of the scene, runs of (first instance, count).
    runs: Vec<Vec<(u32, u32)>>,
    instances: usize,
    triangles: usize,
    /// What this was culled for.
    key: Option<(Mat4, Detail, u64)>,
}

/// How large an instance looks, for leaving out what is too small to see.
#[derive(Clone, Copy, PartialEq)]
enum Detail {
    /// From an eye point: `scale` is pixels per radian.
    Perspective { eye: Vec3, scale: f32 },
    /// A parallel projection of `scale` pixels per metre.
    Parallel { scale: f32 },
}

struct Pipelines {
    mesh: wgpu::RenderPipeline,
    mesh_double: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    sky: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    sprite: wgpu::RenderPipeline,
    ribbon: wgpu::RenderPipeline,
    curve: wgpu::RenderPipeline,
    post: wgpu::RenderPipeline,
}

pub(crate) struct Inner {
    device: wgpu::Device,
    queue: wgpu::Queue,
    backend: wgpu::Backend,
    adapter_name: String,
    target: Target,
    target_format: wgpu::TextureFormat,
    hdr_format: wgpu::TextureFormat,
    samples: u32,
    /// Whether the water shader can read the depth buffer it is tested against.
    depth_readable: bool,
    settings: GpuSettings,
    pipelines: Pipelines,
    material_layout: wgpu::BindGroupLayout,
    water_layout: wgpu::BindGroupLayout,
    post_layout: wgpu::BindGroupLayout,
    depth_layout: wgpu::BindGroupLayout,
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    shadow_size: u32,
    shadow_buffer: wgpu::Buffer,
    shadow_bind_group: wgpu::BindGroup,
    shadow_stride: u32,
    quad: wgpu::Buffer,
    buffers: Buffers,
    scene: GpuScene,
    views: [View; VIEWS],
    sky: SkyDome,
    sky_texture: wgpu::Texture,
    sh: [Vec3; 9],
    stats: RenderStats,
}

fn is_srgb(format: wgpu::TextureFormat) -> bool {
    format.remove_srgb_suffix() != format
}

fn shader(device: &wgpu::Device, label: &str, parts: &[&str]) -> wgpu::ShaderModule {
    let source = parts.concat();
    #[cfg(not(target_arch = "wasm32"))]
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.as_str().into()),
    });
    // Natively the compiler has already run, so its messages can be shown
    // with the line they point at. Browsers report them in the console.
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::future::Future;
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        let failed = matches!(
            std::pin::pin!(scope.pop()).poll(&mut context),
            std::task::Poll::Ready(Some(_))
        );
        if failed && let std::task::Poll::Ready(info) = std::pin::pin!(module.get_compilation_info()).poll(&mut context)
        {
            let lines: Vec<&str> = source.lines().collect();
            let messages: Vec<String> = info
                .messages
                .iter()
                .map(|m| {
                    let line = m.location.map_or(0, |l| l.line_number as usize);
                    format!(
                        "{} (line {line}: `{}`)",
                        m.message,
                        lines.get(line.wrapping_sub(1)).unwrap_or(&"").trim()
                    )
                })
                .collect();
            panic!("the shader `{label}` does not compile: {}", messages.join("; "));
        }
    }
    module
}

fn uniform_entry(binding: u32, dynamic: bool, size: u64) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: wgpu::BufferSize::new(size),
        },
        count: None,
    }
}

fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType, multisampled: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled,
        },
        count: None,
    }
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    samples: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// Reversed infinite perspective: the near plane is depth 1, infinity is 0.
fn projection(fov_degrees: f32, aspect: f32, near: f32) -> Mat4 {
    let f = 1.0 / tan(fov_degrees.clamp(1.0, 170.0).to_radians() * 0.5);
    Mat4::from_cols(
        Vec4::new(f / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, -1.0),
        Vec4::new(0.0, 0.0, near, 0.0),
    )
}

/// Orthographic projection of a right-handed view space to depth 0 (near) to 1.
fn orthographic(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Mat4 {
    let (w, h, d) = (right - left, top - bottom, far - near);
    Mat4::from_cols(
        Vec4::new(2.0 / w, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 / h, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -1.0 / d, 0.0),
        Vec4::new(-(right + left) / w, -(top + bottom) / h, -near / d, 1.0),
    )
}

/// The planes of a clip volume, pointing inwards. Planes at infinity are left out.
fn frustum_planes(m: &Mat4) -> Vec<Vec4> {
    let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2]
        .into_iter()
        .filter_map(|p| {
            let length = p.truncate().length();
            (length > 1e-12).then(|| p / length)
        })
        .collect()
}

impl View {
    /// Chooses what to draw: chunks of instances inside the clip volume of
    /// `matrix`, thinned where instances are only a few pixels across, and
    /// thinned further if that still is more than `budget` triangles.
    fn cull(&mut self, scene: &GpuScene, matrix: &Mat4, detail: Detail, budget: usize, limit: usize) {
        let key = (*matrix, detail, scene.instance_version);
        if self.key == Some(key) {
            return;
        }
        self.key = Some(key);
        let planes = frustum_planes(matrix);
        // Below `GONE` pixels an instance is left out; below `FULL` only some are drawn.
        const GONE: f32 = 0.6;
        const FULL: f32 = 4.0;
        // (draw, chunk, instances wanted, pixels)
        let mut picks: Vec<(u32, u32, u32, f32)> = Vec::new();
        let mut triangles = 0usize;
        for (d, draw) in scene.draws.iter().enumerate() {
            for (c, chunk) in draw.chunks.iter().enumerate() {
                let centre = chunk.sphere.truncate();
                let point = centre.extend(1.0);
                if planes.iter().any(|p| p.dot(point) < -chunk.sphere.w) {
                    continue;
                }
                let pixels = match detail {
                    Detail::Perspective { eye, scale } => {
                        let distance = (eye.distance(centre) - chunk.sphere.w).max(1e-3);
                        2.0 * chunk.instance_radius / distance * scale
                    }
                    Detail::Parallel { scale } => 2.0 * chunk.instance_radius * scale,
                };
                if pixels < GONE {
                    continue;
                }
                let keep = ((pixels - GONE) / (FULL - GONE)).clamp(0.0, 1.0);
                let count = ((chunk.count as f32 * keep).ceil() as u32).clamp(1, chunk.count);
                triangles += count as usize * draw.triangles as usize;
                picks.push((d as u32, c as u32, count, pixels));
            }
        }
        if budget > 0 && triangles > budget {
            // Over budget: take from the instances that are small on screen.
            let small = |pixels: f32| pixels < 48.0;
            let fixed: usize = picks
                .iter()
                .filter(|p| !small(p.3))
                .map(|p| p.2 as usize * scene.draws[p.0 as usize].triangles as usize)
                .sum();
            let factor = (budget.saturating_sub(fixed) as f32 / (triangles - fixed).max(1) as f32).clamp(0.02, 1.0);
            for pick in picks.iter_mut().filter(|p| small(p.3)) {
                pick.2 = ((pick.2 as f32 * factor).ceil() as u32).max(1);
            }
        }
        if limit > 0 {
            // A ceiling: the largest on screen first, and nothing once it is reached.
            let mut order: Vec<usize> = (0..picks.len()).collect();
            order.sort_by(|&a, &b| picks[b].3.total_cmp(&picks[a].3).then(a.cmp(&b)));
            let mut left = limit;
            for (rank, i) in order.into_iter().enumerate() {
                let each = (scene.draws[picks[i].0 as usize].triangles as usize).max(1);
                // The largest thing in view is drawn whatever it weighs.
                let fit = (left / each).max((rank == 0) as usize);
                picks[i].2 = picks[i].2.min(fit as u32);
                left = left.saturating_sub(picks[i].2 as usize * each);
            }
            picks.retain(|pick| pick.2 > 0);
        }
        self.runs.clear();
        self.runs.resize(scene.draws.len(), Vec::new());
        self.instances = 0;
        self.triangles = 0;
        for (d, c, count, _) in picks {
            let draw = &scene.draws[d as usize];
            let chunk = &draw.chunks[c as usize];
            self.instances += count as usize;
            self.triangles += count as usize * draw.triangles as usize;
            let runs = &mut self.runs[d as usize];
            // Whole neighbouring chunks join into one run.
            match runs.last_mut() {
                Some((first, length)) if *first + *length == chunk.first && count == chunk.count => *length += count,
                _ => runs.push((chunk.first, count)),
            }
        }
    }
}

struct Cascades {
    matrices: [Mat4; CASCADES],
    far: [f32; CASCADES],
    texel: [f32; CASCADES],
    count: usize,
}

impl Inner {
    #[cfg(not(target_arch = "wasm32"))]
    pub async fn headless(settings: GpuSettings) -> Result<Self, GpuError> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY | wgpu::Backends::GL);
        let instance = wgpu::Instance::new(descriptor);
        Self::with_instance(instance, None, settings).await
    }

    #[cfg(target_arch = "wasm32")]
    pub async fn headless(settings: GpuSettings) -> Result<Self, GpuError> {
        let instance = wgpu::util::new_instance_with_webgpu_detection(Self::web_descriptor(true)).await;
        Self::with_instance(instance, None, settings).await
    }

    #[cfg(target_arch = "wasm32")]
    fn web_descriptor(webgpu: bool) -> wgpu::InstanceDescriptor {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = if webgpu {
            wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL
        } else {
            wgpu::Backends::GL
        };
        descriptor
    }

    /// `webgpu` false forces WebGL2 even where WebGPU is available.
    #[cfg(target_arch = "wasm32")]
    pub async fn canvas(canvas: CanvasTarget, settings: GpuSettings, webgpu: bool) -> Result<Self, GpuError> {
        let instance = wgpu::util::new_instance_with_webgpu_detection(Self::web_descriptor(webgpu)).await;
        let target = match canvas {
            CanvasTarget::Html(canvas) => wgpu::SurfaceTarget::Canvas(canvas),
            CanvasTarget::Offscreen(canvas) => wgpu::SurfaceTarget::OffscreenCanvas(canvas),
        };
        let surface = instance
            .create_surface(target)
            .map_err(|e| GpuError::Device(e.to_string()))?;
        Self::with_instance(instance, Some(surface), settings).await
    }

    async fn with_instance(
        instance: wgpu::Instance,
        surface: Option<wgpu::Surface<'static>>,
        settings: GpuSettings,
    ) -> Result<Self, GpuError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: surface.as_ref(),
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError::NoAdapter(e.to_string()))?;
        let info = adapter.get_info();
        let backend = info.backend;
        let base = if backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            wgpu::Limits::downlevel_defaults()
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("wurld"),
                // Nothing past what every device has: large scenes are split over buffers.
                required_limits: base.using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError::Device(e.to_string()))?;

        let size = (settings.width.max(1), settings.height.max(1));
        let (target, target_format) = match surface {
            Some(surface) => {
                let capabilities = surface.get_capabilities(&adapter);
                let format = capabilities
                    .formats
                    .iter()
                    .copied()
                    .find(|f| is_srgb(*f))
                    .or(capabilities.formats.first().copied())
                    .ok_or_else(|| GpuError::Device("the canvas supports no texture format".into()))?;
                let config = wgpu::SurfaceConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    format,
                    width: size.0,
                    height: size.1,
                    present_mode: wgpu::PresentMode::Fifo,
                    desired_maximum_frame_latency: 2,
                    alpha_mode: capabilities
                        .alpha_modes
                        .first()
                        .copied()
                        .unwrap_or(wgpu::CompositeAlphaMode::Auto),
                    view_formats: vec![],
                    color_space: wgpu::SurfaceColorSpace::Auto,
                };
                surface.configure(&device, &config);
                (Target::Surface { surface, config }, format)
            }
            None => {
                let format = wgpu::TextureFormat::Rgba8UnormSrgb;
                let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
                (
                    Target::Offscreen {
                        texture: texture(&device, "target", size, format, 1, usage),
                    },
                    format,
                )
            }
        };

        // High dynamic range where the device can render to it.
        let supports = |format: wgpu::TextureFormat, samples: u32| {
            let features = adapter.get_texture_format_features(format);
            features.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
                && features.flags.sample_count_supported(samples)
        };
        let hdr_format = if supports(wgpu::TextureFormat::Rgba16Float, 1) {
            wgpu::TextureFormat::Rgba16Float
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let samples = if settings.msaa >= 4 && supports(hdr_format, 4) && supports(DEPTH, 4) {
            4
        } else {
            1
        };
        // WebGL cannot sample a depth buffer that is bound for testing.
        let depth_readable = backend != wgpu::Backend::Gl;

        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                uniform_entry(0, false, size_of::<FrameUniform>() as u64),
                texture_entry(1, wgpu::TextureSampleType::Depth, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                texture_entry(3, wgpu::TextureSampleType::Float { filterable: true }, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("material"),
            entries: &[uniform_entry(0, true, size_of::<MaterialUniform>() as u64)],
        });
        let water_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water"),
            entries: &[uniform_entry(0, false, size_of::<WaterUniform>() as u64)],
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow pass"),
            entries: &[uniform_entry(0, true, 64)],
        });
        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[texture_entry(
                0,
                wgpu::TextureSampleType::Float { filterable: false },
                false,
            )],
        });
        let depth_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene depth"),
            entries: &[texture_entry(0, wgpu::TextureSampleType::Depth, samples > 1)],
        });

        let shadow_size = match settings.shadow_resolution {
            0 if backend == wgpu::Backend::Gl => 1024,
            0 => 2048,
            n => n.clamp(256, 4096),
        }
        .min(device.limits().max_texture_dimension_2d / 2);
        let shadow_texture = texture(
            &device,
            "shadow atlas",
            (shadow_size * 2, shadow_size * 2),
            DEPTH,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let shadow_view = shadow_texture.create_view(&Default::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let sky_texture = texture(
            &device,
            "sky",
            (crate::sky::WIDTH as u32, crate::sky::HEIGHT as u32),
            wgpu::TextureFormat::Rgba16Float,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let sky_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sky"),
            address_mode_u: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: size_of::<FrameUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &frame_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&sky_texture.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&sky_sampler),
                },
            ],
        });
        let shadow_stride = device.limits().min_uniform_buffer_offset_alignment.max(64);
        let shadow_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow pass"),
            size: (shadow_stride as usize * CASCADES) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow pass"),
            layout: &shadow_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &shadow_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(64),
                }),
            }],
        });
        let quad = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("quad"),
            contents: bytemuck::cast_slice(&[[-1.0f32, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]]),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let pipelines = Self::pipelines(
            &device,
            [
                &frame_layout,
                &material_layout,
                &water_layout,
                &shadow_layout,
                &post_layout,
                &depth_layout,
            ],
            hdr_format,
            target_format,
            samples,
            depth_readable,
        );
        let buffers = Self::buffers(
            &device,
            size,
            hdr_format,
            samples,
            &post_layout,
            &depth_layout,
            depth_readable,
        );
        let scene = GpuScene::new(&device, &material_layout);
        let sky = SkyDome::new(&scene.environment);
        Self::upload_sky(&queue, &sky_texture, &sky);
        Ok(Self {
            device,
            queue,
            backend,
            adapter_name: info.name,
            target,
            target_format,
            hdr_format,
            samples,
            depth_readable,
            settings,
            pipelines,
            material_layout,
            water_layout,
            post_layout,
            depth_layout,
            frame_buffer,
            frame_bind_group,
            shadow_view,
            shadow_size,
            shadow_buffer,
            shadow_bind_group,
            shadow_stride,
            quad,
            buffers,
            scene,
            views: Default::default(),
            sh: sky.irradiance_sh(),
            sky,
            sky_texture,
            stats: RenderStats::default(),
        })
    }

    fn buffers(
        device: &wgpu::Device,
        size: (u32, u32),
        hdr_format: wgpu::TextureFormat,
        samples: u32,
        post_layout: &wgpu::BindGroupLayout,
        depth_layout: &wgpu::BindGroupLayout,
        depth_readable: bool,
    ) -> Buffers {
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let sampled = attachment | wgpu::TextureUsages::TEXTURE_BINDING;
        let hdr = texture(device, "hdr", size, hdr_format, 1, sampled).create_view(&Default::default());
        let msaa = (samples > 1).then(|| {
            texture(device, "hdr msaa", size, hdr_format, samples, attachment).create_view(&Default::default())
        });
        let depth_usage = if depth_readable { sampled } else { attachment };
        let depth_texture = texture(device, "depth", size, DEPTH, samples, depth_usage);
        let depth = depth_texture.create_view(&Default::default());
        let post_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: post_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&hdr),
            }],
        });
        let depth_bind_group = depth_readable.then(|| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("scene depth"),
                layout: depth_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&depth),
                }],
            })
        });
        Buffers {
            msaa,
            hdr,
            depth,
            post_bind_group,
            depth_bind_group,
        }
    }

    fn pipelines(
        device: &wgpu::Device,
        [frame, material, water, shadow, post, depth]: [&wgpu::BindGroupLayout; 6],
        hdr_format: wgpu::TextureFormat,
        target_format: wgpu::TextureFormat,
        samples: u32,
        depth_readable: bool,
    ) -> Pipelines {
        let layout = |label: &str, groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let mesh_buffers = [
            wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3],
            },
            wgpu::VertexBufferLayout {
                array_stride: size_of::<InstanceRaw>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4],
            },
        ];
        let premultiplied = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        struct Spec<'a> {
            label: &'a str,
            layout: &'a wgpu::PipelineLayout,
            module: &'a wgpu::ShaderModule,
            entries: (&'a str, Option<&'a str>),
            buffers: &'a [wgpu::VertexBufferLayout<'a>],
            cull: Option<wgpu::Face>,
            strip: bool,
            /// Depth format, whether it is written, and the test.
            depth: Option<(bool, wgpu::CompareFunction)>,
            bias: wgpu::DepthBiasState,
            format: Option<wgpu::TextureFormat>,
            blend: Option<wgpu::BlendState>,
            samples: u32,
        }
        let build = |spec: Spec| {
            let targets = [spec.format.map(|format| wgpu::ColorTargetState {
                format,
                blend: spec.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })];
            let buffers: Vec<_> = spec.buffers.iter().cloned().map(Some).collect();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(spec.label),
                layout: Some(spec.layout),
                vertex: wgpu::VertexState {
                    module: spec.module,
                    entry_point: Some(spec.entries.0),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: if spec.strip {
                        wgpu::PrimitiveTopology::TriangleStrip
                    } else {
                        wgpu::PrimitiveTopology::TriangleList
                    },
                    cull_mode: spec.cull,
                    ..Default::default()
                },
                depth_stencil: spec.depth.map(|(write, compare)| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: spec.bias,
                }),
                multisample: wgpu::MultisampleState {
                    count: spec.samples,
                    ..Default::default()
                },
                fragment: spec.entries.1.map(|entry| wgpu::FragmentState {
                    module: spec.module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let scene_layout = layout("scene", &[Some(frame), Some(material)]);
        let mesh_module = shader(
            device,
            "mesh",
            &[NOISE, FRAME, SHADOW_LOOKUP, include_str!("shaders/mesh.wgsl")],
        );
        let mesh_spec = |label, cull| Spec {
            label,
            layout: &scene_layout,
            module: &mesh_module,
            entries: ("vs_main", Some("fs_main")),
            buffers: &mesh_buffers,
            cull,
            strip: false,
            depth: Some((true, wgpu::CompareFunction::Greater)),
            bias: Default::default(),
            format: Some(hdr_format),
            blend: None,
            samples,
        };
        let mesh = build(mesh_spec("mesh", Some(wgpu::Face::Back)));
        let mesh_double = build(mesh_spec("mesh double sided", None));

        let shadow_layout = layout("shadow", &[Some(shadow)]);
        let shadow_module = shader(device, "shadow", &[include_str!("shaders/shadow.wgsl")]);
        let shadow = build(Spec {
            label: "shadow",
            layout: &shadow_layout,
            module: &shadow_module,
            entries: ("vs_main", None),
            buffers: &mesh_buffers,
            cull: None,
            strip: false,
            depth: Some((true, wgpu::CompareFunction::Less)),
            bias: wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 2.0,
                clamp: 0.0,
            },
            format: None,
            blend: None,
            samples: 1,
        });

        let frame_layout = layout("frame only", &[Some(frame)]);
        let sky_module = shader(device, "sky", &[NOISE, FRAME, include_str!("shaders/sky.wgsl")]);
        let sky = build(Spec {
            label: "sky",
            layout: &frame_layout,
            module: &sky_module,
            entries: ("vs_main", Some("fs_main")),
            buffers: &[],
            cull: None,
            strip: false,
            depth: Some((false, wgpu::CompareFunction::GreaterEqual)),
            bias: Default::default(),
            format: Some(hdr_format),
            blend: None,
            samples,
        });

        let mut water_source = include_str!("shaders/water.wgsl").to_owned();
        if depth_readable {
            water_source = water_source
                .replace("//DEPTH ", "")
                .replace(
                    "DEPTH_TYPE",
                    if samples > 1 {
                        "texture_depth_multisampled_2d"
                    } else {
                        "texture_depth_2d"
                    },
                )
                .replace("DEPTH_LOAD", "textureLoad(scene_depth, vec2<i32>(in.clip.xy), 0)");
        }
        let water_module = shader(device, "water", &[NOISE, FRAME, SHADOW_LOOKUP, &water_source]);
        let water_layout = if depth_readable {
            layout("water", &[Some(frame), Some(water), Some(depth)])
        } else {
            layout("water", &[Some(frame), Some(water)])
        };
        let position_only = [wgpu::VertexBufferLayout {
            array_stride: 12,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3],
        }];
        let transparent = Some((false, wgpu::CompareFunction::Greater));
        let water = build(Spec {
            label: "water",
            layout: &water_layout,
            module: &water_module,
            entries: ("vs_main", Some("fs_main")),
            buffers: &position_only,
            cull: None,
            strip: false,
            depth: transparent,
            bias: Default::default(),
            format: Some(hdr_format),
            blend: Some(premultiplied),
            samples,
        });

        let sprite_module = shader(device, "sprite", &[NOISE, FRAME, include_str!("shaders/sprite.wgsl")]);
        let sprite_buffers = [
            wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2],
            },
            wgpu::VertexBufferLayout {
                array_stride: size_of::<SpriteRaw>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![1 => Float32x4, 2 => Float32x4, 3 => Float32x4],
            },
        ];
        let sprite = build(Spec {
            label: "sprite",
            layout: &frame_layout,
            module: &sprite_module,
            entries: ("vs_sprite", Some("fs_sprite")),
            buffers: &sprite_buffers,
            cull: None,
            strip: true,
            depth: transparent,
            bias: Default::default(),
            format: Some(hdr_format),
            blend: Some(premultiplied),
            samples,
        });
        let ribbon_buffers = [wgpu::VertexBufferLayout {
            array_stride: size_of::<RibbonVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4],
        }];
        let ribbon = build(Spec {
            label: "ribbon",
            layout: &frame_layout,
            module: &sprite_module,
            entries: ("vs_ribbon", Some("fs_ribbon")),
            buffers: &ribbon_buffers,
            cull: None,
            strip: false,
            depth: transparent,
            bias: Default::default(),
            format: Some(hdr_format),
            blend: Some(premultiplied),
            samples,
        });
        let curve = build(Spec {
            label: "curve",
            layout: &frame_layout,
            module: &sprite_module,
            entries: ("vs_ribbon", Some("fs_curve")),
            buffers: &ribbon_buffers,
            cull: None,
            strip: false,
            depth: Some((true, wgpu::CompareFunction::Greater)),
            bias: Default::default(),
            format: Some(hdr_format),
            blend: None,
            samples,
        });

        let post_layout = layout("post", &[Some(frame), Some(post)]);
        let post_module = shader(device, "post", &[NOISE, FRAME, include_str!("shaders/post.wgsl")]);
        let post = build(Spec {
            label: "post",
            layout: &post_layout,
            module: &post_module,
            entries: ("vs_main", Some("fs_main")),
            buffers: &[],
            cull: None,
            strip: false,
            depth: None,
            bias: Default::default(),
            format: Some(target_format),
            blend: None,
            samples: 1,
        });

        Pipelines {
            mesh,
            mesh_double,
            shadow,
            sky,
            water,
            sprite,
            ribbon,
            curve,
            post,
        }
    }

    pub fn backend(&self) -> &'static str {
        match self.backend {
            wgpu::Backend::BrowserWebGpu => "webgpu",
            wgpu::Backend::Gl => {
                if cfg!(target_arch = "wasm32") {
                    "webgl2"
                } else {
                    "opengl"
                }
            }
            wgpu::Backend::Vulkan => "vulkan",
            wgpu::Backend::Metal => "metal",
            wgpu::Backend::Dx12 => "dx12",
            _ => "none",
        }
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn settings(&self) -> &GpuSettings {
        &self.settings
    }

    pub fn stats(&self) -> RenderStats {
        self.stats
    }

    pub fn set_exposure(&mut self, stops: f32) {
        self.settings.exposure = stops;
    }

    pub fn set_shadows(&mut self, on: bool) {
        self.settings.shadows = on;
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let size = (width.max(1), height.max(1));
        if size == (self.settings.width, self.settings.height) {
            return;
        }
        (self.settings.width, self.settings.height) = size;
        match &mut self.target {
            Target::Offscreen { texture: target } => {
                let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
                *target = texture(&self.device, "target", size, self.target_format, 1, usage);
            }
            Target::Surface { surface, config } => {
                (config.width, config.height) = size;
                surface.configure(&self.device, config);
            }
        }
        self.buffers = Self::buffers(
            &self.device,
            size,
            self.hdr_format,
            self.samples,
            &self.post_layout,
            &self.depth_layout,
            self.depth_readable,
        );
    }

    fn upload_sky(queue: &wgpu::Queue, texture: &wgpu::Texture, sky: &SkyDome) {
        queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(&sky.texels_f16()),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(texture.width() * 8),
                rows_per_image: Some(texture.height()),
            },
            texture.size(),
        );
    }

    pub fn set_scene(&mut self, scene: &Scene) {
        let environment = self.scene.environment;
        self.scene.set(
            &self.device,
            &self.queue,
            &self.material_layout,
            &self.water_layout,
            scene,
            (self.settings.instance_budget, self.settings.curve_budget),
        );
        if environment != scene.environment {
            self.sky = SkyDome::new(&scene.environment);
            self.sh = self.sky.irradiance_sh();
            Self::upload_sky(&self.queue, &self.sky_texture, &self.sky);
        }
        let upload = self.scene.stats;
        self.stats.meshes = upload.meshes;
        self.stats.placed = upload.placed;
        self.stats.curve_vertices = upload.curve_vertices;
        self.stats.meshes_uploaded = upload.meshes_uploaded;
        self.stats.materials = upload.materials;
        self.stats.materials_uploaded = upload.materials_uploaded;
        self.stats.instances = upload.instances;
        self.stats.instance_buffers_uploaded = upload.instance_buffers_uploaded;
    }

    /// Splits the view into cascades and fits a stable shadow projection to each.
    fn cascades(&self, camera: &Camera, aspect: f32) -> Cascades {
        let mut out = Cascades {
            matrices: [Mat4::IDENTITY; CASCADES],
            far: [0.0; CASCADES],
            texel: [1.0; CASCADES],
            count: 0,
        };
        let sun = self.sky.sun_direction;
        let bounds = self.scene.bounds;
        if !self.settings.shadows || sun.y <= 0.0 || bounds.is_empty() || self.sky.sun_light.max_element() <= 0.0 {
            return out;
        }
        let reach = bounds.size().length();
        let near = camera.near.max(0.05);
        let far = if self.settings.shadow_distance > 0.0 {
            self.settings.shadow_distance
        } else {
            // As far as the scene goes from here, within reason.
            let centre = bounds.centre();
            (camera.position.distance(centre) + reach * 0.5).clamp(near * 8.0, 500.0)
        };
        let forward = (camera.target - camera.position).normalize_or(Vec3::NEG_Z);
        let right = forward.cross(camera.up).normalize_or(Vec3::X);
        let up = right.cross(forward);
        let tan_y = tan(camera.fov.clamp(1.0, 170.0).to_radians() * 0.5);
        let tan_x = tan_y * aspect;

        // Light space: x and y span the map, z points at the sun.
        let side = if sun.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
        let lx = side.cross(sun).normalize();
        let ly = sun.cross(lx);
        let rotation = Mat4::from_cols(
            Vec4::new(lx.x, ly.x, sun.x, 0.0),
            Vec4::new(lx.y, ly.y, sun.y, 0.0),
            Vec4::new(lx.z, ly.z, sun.z, 0.0),
            Vec4::W,
        );
        // The scene's extent towards the sun bounds the depth range.
        let (mut z_min, mut z_max) = (f32::MAX, f32::MIN);
        for i in 0..8 {
            let corner = Vec3::new(
                if i & 1 == 0 { bounds.min.x } else { bounds.max.x },
                if i & 2 == 0 { bounds.min.y } else { bounds.max.y },
                if i & 4 == 0 { bounds.min.z } else { bounds.max.z },
            );
            let z = sun.dot(corner);
            z_min = z_min.min(z);
            z_max = z_max.max(z);
        }

        let mut start = near;
        for i in 0..CASCADES {
            let f = (i + 1) as f32 / CASCADES as f32;
            let uniform = near + (far - near) * f;
            let logarithmic = near * pow(far / near, f);
            let end = uniform + (logarithmic - uniform) * 0.8;
            // A sphere around the slice keeps the projection the same size as the camera turns.
            let mut points = Vec::with_capacity(8);
            for d in [start, end] {
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    points.push(camera.position + forward * d + right * (sx * tan_x * d) + up * (sy * tan_y * d));
                }
            }
            let centre = points.iter().copied().sum::<Vec3>() / 8.0;
            let radius = points.iter().map(|p| p.distance(centre)).fold(0.0, f32::max);
            let radius = (radius * 16.0).ceil() / 16.0;
            let texel = 2.0 * radius / self.shadow_size as f32;
            // Move in whole texels so shadow edges do not crawl.
            let cx = (lx.dot(centre) / texel).floor() * texel;
            let cy = (ly.dot(centre) / texel).floor() * texel;
            let margin = 1.0 + reach * 0.01;
            let projection = orthographic(
                cx - radius,
                cx + radius,
                cy - radius,
                cy + radius,
                -(z_max + margin),
                -(z_min - margin),
            );
            out.matrices[i] = projection * rotation;
            out.far[i] = end;
            out.texel[i] = texel;
            start = end;
        }
        out.count = CASCADES;
        out
    }

    fn frame_uniform(&self, camera: &Camera, time: f32, view_proj: Mat4, cascades: &Cascades) -> FrameUniform {
        let environment = &self.scene.environment;
        let (width, height) = (self.settings.width as f32, self.settings.height as f32);
        let v4 = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
        let sun = &self.sky;
        let direct = sun.sun_light;
        let forward = (camera.target - camera.position).normalize_or(Vec3::NEG_Z);
        let ambient_up = self.sh[0] + self.sh[1];
        let fog_light = ambient_up + direct * 0.25;
        let mut lights = [LightUniform::zeroed(); 8];
        for (slot, light) in lights.iter_mut().zip(&self.scene.lights) {
            let color = light.color * light.intensity;
            *slot = match light.kind {
                LightKind::Point { position, radius } => LightUniform {
                    position: v4(position, radius),
                    color: v4(color, 0.0),
                    direction: [0.0; 4],
                    cone: [0.0; 4],
                },
                LightKind::Spot {
                    position,
                    direction,
                    cone,
                    blend,
                } => {
                    let outer = cos((cone * 0.5).to_radians());
                    let inner = cos((cone * 0.5 * (1.0 - blend.clamp(0.0, 1.0))).to_radians());
                    LightUniform {
                        position: v4(position, 0.0),
                        color: v4(color, 1.0),
                        direction: v4(direction.normalize_or(Vec3::NEG_Y), outer),
                        cone: [inner.max(outer + 1e-4), 0.0, 0.0, 0.0],
                    }
                }
                // An area light is drawn as a spot with the power it sends forwards.
                LightKind::Area { position, u, v } => {
                    let area = 4.0 * u.cross(v).length();
                    LightUniform {
                        position: v4(position, u.length().max(v.length())),
                        color: v4(color * area, 1.0),
                        direction: v4(u.cross(v).normalize_or(Vec3::NEG_Y), 0.0),
                        cone: [0.6, 0.0, 0.0, 0.0],
                    }
                }
            };
        }
        let fog = environment.fog;
        let clouds = environment.clouds;
        FrameUniform {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            camera: v4(camera.position, time),
            forward: v4(forward, !is_srgb(self.target_format) as u32 as f32),
            viewport: [width, height, 1.0 / width, 1.0 / height],
            sun_dir: v4(
                sun.sun_direction,
                cos((environment.sun.size.max(0.2) * 0.5).to_radians()),
            ),
            sun_color: v4(direct, (cascades.count > 0) as u32 as f32),
            sky: [
                sun.sun_bearing,
                0.0,
                0.0,
                pow(2.0, environment.exposure + self.settings.exposure),
            ],
            haze: v4(sun.haze, (sun.haze != Vec3::ZERO) as u32 as f32),
            fog: [
                fog.density.max(0.0),
                fog.base,
                std::f32::consts::LN_2 / fog.falloff.max(0.01),
                0.0,
            ],
            fog_color: v4(fog.color * fog_light, 0.0),
            clouds: [clouds.coverage.clamp(0.0, 1.0), clouds.base, clouds.top, clouds.density],
            clouds_wind: [clouds.wind.x, clouds.wind.y, clouds.seed as f32, 0.0],
            sh: self.sh.map(|c| v4(c, 0.0)),
            cascade_vp: cascades.matrices.map(|m| m.to_cols_array_2d()),
            cascade_far: cascades.far,
            cascade_texel: cascades.texel,
            shadow: [0.5 / self.shadow_size as f32, cascades.count as f32, 0.0, 0.0],
            light_count: [self.scene.lights.len().min(8) as u32, 0, 0, 0],
            lights,
        }
    }

    pub fn render(&mut self, camera: &Camera, time: f32) -> Result<(), GpuError> {
        let (width, height) = (self.settings.width, self.settings.height);
        let aspect = width as f32 / height as f32;
        let near = if self.backend == wgpu::Backend::Gl {
            // WebGL's depth range costs precision; a farther near plane buys some back.
            camera.near.max(0.2)
        } else {
            camera.near.max(0.01)
        };
        let view_proj = projection(camera.fov, aspect, near) * camera.view_matrix();
        let cascades = self.cascades(camera, aspect);
        let uniform = self.frame_uniform(camera, time, view_proj, &cascades);
        self.queue
            .write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&uniform));

        let budget = self.settings.triangle_budget;
        let limit = self.settings.triangle_limit;
        let scale = height as f32 / (2.0 * tan(camera.fov.clamp(1.0, 170.0).to_radians() * 0.5));
        let eye = Detail::Perspective {
            eye: camera.position,
            scale,
        };
        self.views[0].cull(&self.scene, &view_proj, eye, budget, limit);
        for i in 0..cascades.count {
            let detail = Detail::Parallel {
                scale: 1.0 / cascades.texel[i],
            };
            self.views[1 + i].cull(&self.scene, &cascades.matrices[i], detail, budget / 2, limit / 2);
            self.queue.write_buffer(
                &self.shadow_buffer,
                (i as u32 * self.shadow_stride) as u64,
                bytemuck::cast_slice(&cascades.matrices[i].to_cols_array()),
            );
        }

        let surface_texture = match &self.target {
            Target::Offscreen { .. } => None,
            Target::Surface { surface, config } => match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(texture) | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                    Some(texture)
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    surface.configure(&self.device, config);
                    return Ok(());
                }
                // Nothing to draw to this frame.
                _ => return Ok(()),
            },
        };
        let target_view = match (&self.target, &surface_texture) {
            (Target::Offscreen { texture }, _) => texture.create_view(&Default::default()),
            (_, Some(texture)) => texture.texture.create_view(&Default::default()),
            _ => unreachable!("a surface target always has a surface texture here"),
        };

        let mut stats = RenderStats {
            visible_instances: self.views[0].instances,
            ..self.stats
        };
        stats.draw_calls = 0;
        stats.triangles = 0;
        let mut encoder = self.device.create_command_encoder(&Default::default());

        if cascades.count > 0 {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipelines.shadow);
            let size = self.shadow_size as f32;
            for i in 0..cascades.count {
                pass.set_viewport((i % 2) as f32 * size, (i / 2) as f32 * size, size, size, 0.0, 1.0);
                pass.set_bind_group(0, &self.shadow_bind_group, &[i as u32 * self.shadow_stride]);
                let view = &self.views[1 + i];
                let stride = size_of::<InstanceRaw>() as u64;
                for (draw, runs) in self.scene.draws.iter().zip(&view.runs) {
                    let Some((vertex, index)) = &self.scene.mesh(draw.mesh).buffers else {
                        continue;
                    };
                    if runs.is_empty() {
                        continue;
                    }
                    pass.set_vertex_buffer(0, vertex.slice(..));
                    pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
                    for &(first, count) in runs {
                        pass.set_vertex_buffer(
                            1,
                            draw.buffer
                                .slice(first as u64 * stride..(first + count) as u64 * stride),
                        );
                        pass.draw_indexed(0..draw.triangles * 3, 0, 0..count);
                        stats.draw_calls += 1;
                    }
                }
            }
        }

        let colour_view = self.buffers.msaa.as_ref().unwrap_or(&self.buffers.hdr);
        let transparent =
            !self.scene.water.is_empty() || !self.scene.sprites.is_empty() || !self.scene.ribbons.is_empty();
        let resolve = self.buffers.msaa.as_ref().map(|_| &self.buffers.hdr);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("opaque"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: colour_view,
                    depth_slice: None,
                    resolve_target: if transparent { None } else { resolve },
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.buffers.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_bind_group, &[]);
            let view = &self.views[0];
            let stride = size_of::<InstanceRaw>() as u64;
            let mut double = None;
            for (draw, runs) in self.scene.draws.iter().zip(&view.runs) {
                let Some((vertex, index)) = &self.scene.mesh(draw.mesh).buffers else {
                    continue;
                };
                if runs.is_empty() {
                    continue;
                }
                pass.set_vertex_buffer(0, vertex.slice(..));
                pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
                for &(first, count) in runs {
                    pass.set_vertex_buffer(
                        1,
                        draw.buffer
                            .slice(first as u64 * stride..(first + count) as u64 * stride),
                    );
                    for part in &draw.parts {
                        if double != Some(part.double_sided) {
                            double = Some(part.double_sided);
                            pass.set_pipeline(if part.double_sided {
                                &self.pipelines.mesh_double
                            } else {
                                &self.pipelines.mesh
                            });
                        }
                        pass.set_bind_group(1, &self.scene.material_bind_group, &[part.material_offset]);
                        pass.draw_indexed(part.indices.clone(), 0, 0..count);
                        stats.draw_calls += 1;
                    }
                }
            }
            for (vertex, index, count) in &self.scene.ribbons {
                pass.set_pipeline(&self.pipelines.curve);
                pass.set_vertex_buffer(0, vertex.slice(..));
                pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..*count, 0, 0..1);
                stats.draw_calls += 1;
            }
            stats.triangles = view.triangles;
            pass.set_pipeline(&self.pipelines.sky);
            pass.draw(0..3, 0..1);
            stats.draw_calls += 1;
        }

        if transparent {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("transparent"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: colour_view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                // Read only, so the water can also sample it.
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.buffers.depth,
                    depth_ops: None,
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_bind_group, &[]);
            if !self.scene.water.is_empty() {
                pass.set_pipeline(&self.pipelines.water);
                if let Some(depth) = &self.buffers.depth_bind_group {
                    pass.set_bind_group(2, depth, &[]);
                }
                for water in &self.scene.water {
                    pass.set_bind_group(1, &water.bind_group, &[]);
                    pass.set_vertex_buffer(0, water.vertex.slice(..));
                    pass.set_index_buffer(water.index.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..water.count, 0, 0..1);
                    stats.draw_calls += 1;
                }
            }
            for (vertex, index, count) in &self.scene.ribbons {
                pass.set_pipeline(&self.pipelines.ribbon);
                pass.set_vertex_buffer(0, vertex.slice(..));
                pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..*count, 0, 0..1);
                stats.draw_calls += 1;
            }
            for (sprites, count) in &self.scene.sprites {
                pass.set_pipeline(&self.pipelines.sprite);
                pass.set_vertex_buffer(0, self.quad.slice(..));
                pass.set_vertex_buffer(1, sprites.slice(..));
                pass.draw(0..4, 0..*count);
                stats.draw_calls += 1;
            }
        }

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("post"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipelines.post);
            pass.set_bind_group(0, &self.frame_bind_group, &[]);
            pass.set_bind_group(1, &self.buffers.post_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        if let Some(texture) = surface_texture {
            self.queue.present(texture);
        }
        stats.frames = self.stats.frames + 1;
        self.stats = stats;
        Ok(())
    }

    /// Waits for a buffer to map and returns its bytes.
    async fn read_buffer(&self, buffer: &wgpu::Buffer) -> Result<Vec<u8>, GpuError> {
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| GpuError::Device(e.to_string()))?;
        receiver
            .try_recv()
            .map_err(|_| GpuError::Device("reading back is not supported on this device".into()))?
            .map_err(|e| GpuError::Device(e.to_string()))?;
        let bytes = buffer
            .get_mapped_range(..)
            .map_err(|e| GpuError::Device(e.to_string()))?
            .to_vec();
        buffer.unmap();
        Ok(bytes)
    }

    async fn read_texture(&self, source: &wgpu::Texture, bytes_per_pixel: u32) -> Result<Vec<u8>, GpuError> {
        let (width, height) = (source.width(), source.height());
        let row = (width * bytes_per_pixel).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            source.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            source.size(),
        );
        self.queue.submit([encoder.finish()]);
        let padded = self.read_buffer(&buffer).await?;
        let line = (width * bytes_per_pixel) as usize;
        let mut out = Vec::with_capacity(line * height as usize);
        for y in 0..height as usize {
            out.extend_from_slice(&padded[y * row as usize..y * row as usize + line]);
        }
        Ok(out)
    }

    pub async fn read_image(&mut self) -> Result<Image, GpuError> {
        let Target::Offscreen { texture } = &self.target else {
            return Err(GpuError::Device("only a headless renderer can be read back".into()));
        };
        let bytes = self.read_texture(texture, 4).await?;
        let mut image = Image::new(texture.width(), texture.height());
        let decode = |v: u8| {
            let c = v as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                pow((c + 0.055) / 1.055, 2.4)
            }
        };
        let table: Vec<f32> = (0..=255).map(decode).collect();
        for (pixel, rgba) in image.pixels.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *pixel = [
                table[rgba[0] as usize],
                table[rgba[1] as usize],
                table[rgba[2] as usize],
                rgba[3] as f32 / 255.0,
            ];
        }
        Ok(image)
    }

    pub async fn read_rgba8(&mut self) -> Result<Vec<u8>, GpuError> {
        let Target::Offscreen { texture } = &self.target else {
            return Err(GpuError::Device("only a headless renderer can be read back".into()));
        };
        self.read_texture(texture, 4).await
    }

    pub async fn eval_pattern(&self, pattern: &Pattern, positions: &[Vec3]) -> Result<Vec<f32>, GpuError> {
        if positions.is_empty() {
            return Ok(Vec::new());
        }
        let width = 256u32;
        let height = (positions.len() as u32).div_ceil(width);
        let mut texels = vec![[0.0f32; 4]; (width * height) as usize];
        for (texel, p) in texels.iter_mut().zip(positions) {
            *texel = [p.x, p.y, p.z, 1.0];
        }
        let format = wgpu::TextureFormat::Rgba32Float;
        let input = texture(
            &self.device,
            "probe positions",
            (width, height),
            format,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        self.queue.write_texture(
            input.as_image_copy(),
            bytemuck::cast_slice(&texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 16),
                rows_per_image: Some(height),
            },
            input.size(),
        );
        let output = texture(
            &self.device,
            "probe values",
            (width, height),
            format,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let layout = self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("probe"),
            entries: &[
                uniform_entry(0, false, size_of::<ProbeUniform>() as u64),
                texture_entry(1, wgpu::TextureSampleType::Float { filterable: false }, false),
            ],
        });
        let (pattern_i, pattern_a) = pack_pattern(pattern);
        let uniform = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("probe"),
            contents: bytemuck::bytes_of(&ProbeUniform { pattern_i, pattern_a }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("probe"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&input.create_view(&Default::default())),
                },
            ],
        });
        let module = shader(
            &self.device,
            "probe",
            &[NOISE, include_str!("shaders/pattern_test.wgsl")],
        );
        let pipeline_layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("probe"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("probe"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let view = output.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("probe"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Default::default(),
                })],
                ..Default::default()
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        let bytes = self.read_texture(&output, 16).await?;
        Ok(bytes
            .as_chunks::<16>()
            .0
            .iter()
            .take(positions.len())
            .map(|texel| f32::from_le_bytes([texel[0], texel[1], texel[2], texel[3]]))
            .collect())
    }
}
