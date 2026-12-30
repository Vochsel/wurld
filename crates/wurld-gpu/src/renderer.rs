//! Device set-up, pipelines and the frame.

use crate::actors::ActorPass;
use crate::cull::{Culling, FilmRail, Lens, Selection, Stock, frustum_planes, in_view, select_clipped};
use crate::field::{CanopyField, CloudField, WaterLevels};
use crate::fx::{self, Targets, Timer};
use crate::scene::{
    GpuScene, InstanceRaw, MaterialUniform, RibbonVertex, SpriteRaw, Vertex, WaterUniform, pack_pattern,
};
use crate::sky::SkyDome;
use crate::{GpuError, GpuSettings, PassTimes, Quality, RenderStats, Wind};
use bytemuck::{Pod, Zeroable};
use std::collections::HashSet;
use wgpu::util::DeviceExt;
use wurld_core::math::{cos, pow, sin, tan};
use wurld_core::{Camera, Image, LightKind, Mat4, Pattern, Scene, Vec3, Vec4};

const NOISE: &str = include_str!("shaders/noise.wgsl");
const FRAME: &str = concat!(include_str!("shaders/rail.wgsl"), include_str!("shaders/frame.wgsl"));
const SHADOW_LOOKUP: &str = include_str!("shaders/shadow_lookup.wgsl");
const WIND: &str = include_str!("shaders/wind.wgsl");
const SCREEN: &str = include_str!("shaders/screen.wgsl");
pub(crate) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Lights drawn in one frame: the ones that matter most to the view.
const LIGHTS: usize = 16;
const RIPPLES: usize = 8;
/// Copies of the frame's uniforms in one buffer: the frame itself, and the other views drawn for it.
const FRAME_SLOTS: usize = 8;
use crate::STILL_FRAMES;
const CASCADES: usize = 4;
const MIRROR: usize = 1 + CASCADES;
const VIEWS: usize = MIRROR + 1;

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
    film_rail: [[f32; 4]; 3],
    light_count: [u32; 4],
    lights: [LightUniform; LIGHTS],
    prev_view_proj: [[f32; 4]; 4],
    plain_view_proj: [[f32; 4]; 4],
    jitter: [f32; 4],
    proj: [f32; 4],
    wind: [f32; 4],
    wind_time: [f32; 4],
    effects: [f32; 4],
    lens: [f32; 4],
    cloud_field: [f32; 4],
    cloud_more: [f32; 4],
    water_map: [f32; 4],
    water_base: [f32; 4],
    mirror: [f32; 4],
    ripples: [[f32; 4]; RIPPLES],
    reflected_view_proj: [[f32; 4]; 4],
    fog_sun: [f32; 4],
    canopy: [f32; 4],
    hills: [[f32; 4]; 2],
    forest_sun: [[f32; 4]; 3],
    grade: [f32; 4],
    room_origin: [f32; 4],
    room_span: [f32; 4],
    outlook: [f32; 4],
    panes: crate::window::Windows,
}

/// What a shadow cascade is drawn with.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, PartialEq)]
struct ShadowUniform {
    view_proj: [[f32; 4]; 4],
    wind: [f32; 4],
    more: [f32; 4],
    camera: [f32; 4],
    film_rail: [[f32; 4]; 3],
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

/// What to draw for one view, and what it was chosen for.
#[derive(Default)]
struct View {
    chosen: Selection,
    /// A moving selection may have inherited its detail. Rebuild it
    /// from the budget alone when the camera comes to rest.
    provisional: bool,
    /// The instances on the GPU, in a buffer that only grows.
    buffer: Option<wgpu::Buffer>,
    key: Option<(Culling, u64)>,
    planes: Vec<Vec4>,
}

impl View {
    /// How far the camera has moved since this was chosen, as a share of the margin it was
    /// chosen with. From 1 on, something in view may be missing.
    fn age(&self, culling: &Culling, planes: &[Vec4], version: u64) -> f32 {
        let Some((was, of)) = &self.key else {
            return f32::INFINITY;
        };
        let same = *of == version
            && was.film == culling.film
            && planes.len() == self.planes.len()
            && (was.pixels / culling.pixels - 1.0).abs() < 0.15
            && (was.budget, was.limit, was.finest) == (culling.budget, culling.limit, culling.finest);
        if !same {
            return f32::INFINITY;
        }
        // All details, including blades, now use the swept eye for a take.
        // A fixed light view can reuse its caster list while wind and actors
        // still redraw the moving depths. Any change of map expires the list.
        if culling.film.is_some() && matches!(culling.lens, Lens::Parallel(_)) {
            let fixed = Culling {
                eye: was.eye,
                ..*culling
            };
            return if *was == fixed && planes == self.planes {
                0.0
            } else {
                f32::INFINITY
            };
        }
        // Compare the actual side planes. Looking only at the camera's
        // forward vector misses a roll, a wider lens or a changing aspect.
        let travel = was.eye.distance(culling.eye);
        let mut age = travel / was.margin[0];
        if culling.lens == Lens::Perspective {
            // An unbooked tree fade can be nearer than the frustum guard.
            // A zoom moves its endpoints even at a stationary eye.
            if travel > 0.0 && travel >= 0.9 * self.chosen.travel {
                return f32::INFINITY;
            }
            age = age.max((was.pixels / culling.pixels - 1.0).abs() / 0.03);
        }
        for (&old, &new) in self.planes.iter().zip(planes) {
            let turn = old.truncate().distance(new.truncate());
            match (was.lens, culling.lens) {
                (Lens::Perspective, Lens::Perspective) => {
                    let offset = new.dot(culling.eye.extend(1.0)) - old.dot(was.eye.extend(1.0));
                    age = age.max((travel + offset) / was.margin[0]).max(turn / was.margin[1]);
                }
                (Lens::Parallel(a), Lens::Parallel(b)) if turn <= 1e-6 && (a / b - 1.0).abs() < 0.02 => {
                    // A translated or enlarged light-space footprint only
                    // needs another list once it reaches the cached border.
                    age = age.max((new.w - old.w) / was.plane_margin(0.0));
                }
                _ => return f32::INFINITY,
            }
        }
        age
    }

    /// Chooses anew. `others` are the draws that other views have in them.
    fn cull(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut GpuScene,
        culling: Culling,
        planes: Vec<Vec4>,
        others: &HashSet<u32>,
    ) {
        self.key = Some((culling, scene.instance_version));
        self.planes = planes;
        // A retry after fetching geometry is still the same camera step.
        let previous = self.provisional.then_some(self.chosen.detail);
        loop {
            let stocks: Vec<Stock> = scene
                .draws
                .iter()
                .map(|draw| Stock {
                    draw,
                    levels: &scene.mesh(draw.mesh).levels,
                    patches: &scene.mesh(draw.mesh).patches,
                })
                .collect();
            select_clipped(&stocks, &culling, &self.planes, previous, &mut self.chosen);
            // Wood seen from near for the first time comes with simpler copies: choose again.
            let runs = &self.chosen.runs;
            let mine: HashSet<u32> = runs.iter().map(|r| r.draw).collect();
            if !scene.fetch(device, runs.iter().map(|r| r.draw), |d| {
                mine.contains(&d) || others.contains(&d)
            }) {
                break;
            }
        }
        let bytes: &[u8] = bytemuck::cast_slice(&self.chosen.instances);
        if bytes.is_empty() {
            return;
        }
        let size = bytes.len() as u64;
        let buffer = match self.buffer.take() {
            Some(buffer) if buffer.size() >= size => buffer,
            _ => device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instances in view"),
                size: (size + size / 2).min(device.limits().max_buffer_size).max(size),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        };
        queue.write_buffer(&buffer, 0, bytes);
        self.buffer = Some(buffer);
    }
}

/// Budget the main view to the internal resolution. A fixed allowance keeps
/// the nearest plants and the distant skyline when the host scales down.
fn geometry_budget(quality: Quality, requested: usize, (w, h): (u32, u32)) -> usize {
    let pixels = (w as usize).saturating_mul(h as usize).min(1_750_000);
    match quality {
        Quality::Smooth => requested.min(750_000 + pixels),
        Quality::Auto => requested.min(1_500_000 + 2 * pixels),
        Quality::High => requested,
    }
}

struct Pipelines {
    // Single and double sided, in that order. Multisampling keeps the
    // original coverage at primitive edges, with a single pair of pipelines.
    mesh: [wgpu::RenderPipeline; 2],
    moving: Option<wgpu::RenderPipeline>,
    solid: Option<[wgpu::RenderPipeline; 2]>,
    reflected: Option<wgpu::RenderPipeline>,
    glass: wgpu::RenderPipeline,
    // Depth only, then the same with the leaf-print cutout.
    shadow: [wgpu::RenderPipeline; 2],
    sky: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    sprite: wgpu::RenderPipeline,
    ribbon: wgpu::RenderPipeline,
    curve: wgpu::RenderPipeline,
    post: wgpu::RenderPipeline,
    meter: wgpu::RenderPipeline,
    ao: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    taa: wgpu::RenderPipeline,
    bright: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    focus: wgpu::RenderPipeline,
    air: wgpu::RenderPipeline,
}

/// The bind group layouts pipelines are built from.
struct SceneLayouts {
    frame: wgpu::BindGroupLayout,
    material: wgpu::BindGroupLayout,
    water: wgpu::BindGroupLayout,
    shadow: wgpu::BindGroupLayout,
    /// The depth buffer as the multisampled path's water reads it.
    old_depth: wgpu::BindGroupLayout,
    fx: fx::Layouts,
    /// The three volumes of the cloud field.
    clouds: wgpu::BindGroupLayout,
}

/// What the textures in the frame's bind group are made with.
struct FrameParts {
    shadow_sampler: wgpu::Sampler,
    sky_sampler: wgpu::Sampler,
    screen_sampler: wgpu::Sampler,
    tile_sampler: wgpu::Sampler,
    sky: wgpu::TextureView,
    cloud_map: wgpu::TextureView,
    water_level: wgpu::TextureView,
    canopy: wgpu::TextureView,
    grain: wgpu::TextureView,
    mineral: wgpu::TextureView,
    room: wgpu::TextureView,
    outlook: wgpu::TextureView,
    sprig: wgpu::TextureView,
    grain_sampler: wgpu::Sampler,
}

/// What must stay the same from one frame to the next for them to be averaged into a still.
#[derive(Clone, Copy, PartialEq)]
struct Still {
    view_proj: Mat4,
    time: f32,
    scene: u64,
    state: u64,
}

pub(crate) struct Inner {
    device: wgpu::Device,
    queue: wgpu::Queue,
    backend: wgpu::Backend,
    adapter_name: String,
    target: Target,
    target_format: wgpu::TextureFormat,
    hdr_format: wgpu::TextureFormat,
    /// Whether the device can multisample the scene's targets.
    can_multisample: bool,
    samples: u32,
    /// Whether frames go through the temporal pass and what comes with it.
    fine: bool,
    /// Whether the multisampled path's water can read the depth buffer it is tested against.
    depth_readable: bool,
    settings: GpuSettings,
    pipelines: Pipelines,
    layouts: SceneLayouts,
    frame_parts: FrameParts,
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    black: wgpu::TextureView,
    aces: wgpu::TextureView,
    shadow_view: wgpu::TextureView,
    shadow_size: u32,
    shadow_buffer: wgpu::Buffer,
    shadow_bind_group: wgpu::BindGroup,
    shadow_stride: u32,
    /// Uniforms of the casters actually drawn into the persistent atlas.
    shadow_frame: Option<[ShadowUniform; CASCADES]>,
    quad: wgpu::Buffer,
    targets: Targets,
    scene: GpuScene,
    actors: Option<crate::actors::Actors>,
    views: [View; VIEWS],
    /// The camera of the last frame: where it was, where it looked, and its clip volume.
    last_camera: (Vec3, Vec3, Mat4),
    sky: SkyDome,
    sky_texture: wgpu::Texture,
    sh: [Vec3; 9],
    stats: RenderStats,
    /// Frames drawn through the temporal pass since it was last reset.
    frame_number: u64,
    /// Which of the two histories holds the average so far.
    history_at: usize,
    /// Whether the last frame left a meter reading to go on from.
    metered: bool,
    /// Camera calibration, chroma compression, corner fall-off and display transform.
    grade: [f32; 4],
    averaged: u32,
    still: Option<Still>,
    prev_view_proj: Mat4,
    prev_time: f32,
    /// Counts the scenes set, and everything else that changes the picture.
    scene_version: u64,
    state_version: u64,
    wind: Wind,
    ripples: Vec<[f32; 4]>,
    rain: f32,
    focus: Option<(f32, f32)>,
    timer: Option<Timer>,
    /// The baked cloud layer, where it is marched.
    clouds: Option<CloudGpu>,
    /// Set when the sky changed, so the layer is baked again.
    clouds_stale: bool,
    no_clouds: wgpu::BindGroup,
    /// Corner, size and base height of the map of water levels, and what it was made from.
    water_levels: Option<(wurld_core::Vec2, wurld_core::Vec2, f32)>,
    water_key: u64,
    surfaces: crate::reflection::Surfaces,
    /// Only reuse an image that was actually rendered into the current targets.
    reflection_frame: Option<Still>,
    /// World-to-canopy transform and the roots from which it was baked.
    canopy_map: [f32; 4],
    hills: [[f32; 4]; 2],
    room_bounds: [[f32; 4]; 2],
    outlook: [f32; 4],
    panes: crate::window::Windows,
    forest_sun: [[f32; 4]; 3],
    canopy_key: u64,
}

/// The cloud field on the GPU.
struct CloudGpu {
    field: CloudField,
    group: wgpu::BindGroup,
}

fn is_srgb(format: wgpu::TextureFormat) -> bool {
    format.remove_srgb_suffix() != format
}

/// WebGL2 cannot load from a depth texture, so there the passes that read the scene's depth
/// read it from the third channel of the motion target, where the meshes also write it (as
/// a square root, which half floats hold evenly from near to far).
fn packed_depth(source: &str) -> String {
    let mut out = String::with_capacity(source.len() + 128);
    let mut rest = source;
    const LOAD: &str = "textureLoad(scene_depth, ";
    while let Some(at) = rest.find(LOAD) {
        let Some(end) = rest[at..].find(", 0)") else { break };
        out.push_str(&rest[..at]);
        out.push_str("packed_depth(");
        out.push_str(&rest[at..at + end + 4]);
        out.push(')');
        rest = &rest[at + end + 4..];
    }
    out.push_str(rest);
    out.replace(
        "var scene_depth: texture_depth_2d;",
        "var scene_depth: texture_2d<f32>;",
    ) + "\nfn packed_depth(v: vec4<f32>) -> f32 {\n    return v.z * v.z;\n}\n"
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

pub(crate) fn texture(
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
pub(crate) fn projection(fov_degrees: f32, aspect: f32, near: f32) -> Mat4 {
    let f = 1.0 / tan(fov_degrees.clamp(1.0, 170.0).to_radians() * 0.5);
    Mat4::from_cols(
        Vec4::new(f / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, -1.0),
        Vec4::new(0.0, 0.0, near, 0.0),
    )
}

/// A teleport, a large change of direction or a lens cut leaves too little
/// of the previous picture to reuse its light reading or temporal samples.
/// Scale the travel threshold with the subject to allow fast aerial moves.
fn camera_cut(last: (Vec3, Vec3, Mat4), camera: &Camera, plain: Mat4, forward: Vec3) -> bool {
    let (eye, direction, matrix) = last;
    if matrix == Mat4::ZERO || matrix == plain {
        return false;
    }
    let travel = (0.45 * camera.position.distance(camera.target)).clamp(5.0, 40.0);
    let up = matrix.row(1).truncate();
    let now = plain.row(1).truncate();
    let zoom = up.length_squared() / now.length_squared();
    eye.distance_squared(camera.position) > travel * travel
        || direction.dot(forward) < 0.72
        || up.dot(now) < 0.72 * up.length() * now.length()
        || !(0.36..=2.78).contains(&zoom)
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

struct Cascades {
    matrices: [Mat4; CASCADES],
    far: [f32; CASCADES],
    texel: [f32; CASCADES],
    count: usize,
}

/// Four world-space corners at a given forward depth in a perspective
/// view. The reflected view has the same convention, including overscan.
fn view_corners(eye: Vec3, matrix: Mat4, depth: f32) -> [Vec3; 4] {
    let axis = |row| {
        let v = matrix.row(row).truncate();
        v / v.length_squared().max(1e-16)
    };
    let centre = eye + matrix.row(3).truncate() * depth;
    let (right, up) = (axis(0) * depth, axis(1) * depth);
    [
        centre - right - up,
        centre + right - up,
        centre + right + up,
        centre - right + up,
    ]
}

/// Receivers in the reflected camera still choose their cascade by depth
/// in the main camera. Clip all eight edges of the mirror pyramid against
/// that depth interval. Its vertices and the new edge intersections span
/// the entire set of possible reflection samples, including wave deflection.
fn mirror_receivers(
    points: &mut Vec<Vec3>,
    main: &Culling,
    mirror: crate::reflection::Mirror,
    far: f32,
    start: f32,
    end: f32,
) {
    let depth = |p: Vec3| main.matrix.row(3).truncate().dot(p - main.eye);
    let corners = view_corners(mirror.eye, mirror.matrix, far);
    for i in 0..4 {
        let a = corners[i];
        let da = depth(a);
        if (start..=end).contains(&da) {
            points.push(a);
        }
        for b in [mirror.eye, corners[(i + 1) % 4]] {
            let db = depth(b);
            for split in [start, end] {
                if (da < split && split < db) || (db < split && split < da) {
                    points.push(a.lerp(b, (split - da) / (db - da)));
                }
            }
        }
    }
    if (start..=end).contains(&depth(mirror.eye)) {
        points.push(mirror.eye);
    }
}

/// Keep every possible shadow ray, including the sky portion of the
/// camera frustum used for mist. In light space rays travel along Z,
/// so a receiver's XY bounds also enclose all its off-camera casters.
fn caster_planes(
    cascades: &Cascades,
    i: usize,
    main: &Culling,
    mirror: Option<crate::reflection::Mirror>,
) -> Vec<Vec4> {
    let mut planes = frustum_planes(&cascades.matrices[i]);
    if planes.len() != 6 {
        return planes;
    }
    // Cover the full overlap in shadow_lookup, including the first
    // sample of the air march in front of the camera's near plane.
    let previous = if i > 0 { cascades.far[i - 1] } else { 0.0 };
    let earlier = if i > 1 { cascades.far[i - 2] } else { 0.0 };
    let start = previous - 0.12 * (previous - earlier);
    let end = cascades.far[i];
    let mut points = Vec::with_capacity(24);
    for depth in [start, end] {
        points.extend(view_corners(main.eye, main.matrix, depth));
    }
    if let Some(m) = mirror {
        // The projection has infinite reach, but only receivers inside
        // this light box can use the slice. Maximise reflected depth
        // over its clip box [-1,1]² × [0,1], then clip to the overlap.
        let d = cascades.matrices[i].inverse().transpose() * m.matrix.row(3);
        let last = d.w + d.x.abs() + d.y.abs() + d.z.max(0.0);
        if last > 0.0 {
            let lo = if i == 0 { f32::NEG_INFINITY } else { start };
            mirror_receivers(&mut points, main, m, last + cascades.texel[i], lo, end);
        }
    }

    // Support the projected frustum in eight directions. No near Z
    // plane is added: a low sun can pick up a caster a long way away.
    let (x, y) = (planes[0].truncate(), planes[2].truncate());
    for axis in [x + y, x - y] {
        let axis = axis.normalize();
        planes.push(axis.extend(f32::INFINITY));
        planes.push((-axis).extend(f32::INFINITY));
    }
    // The largest disc is 4.5 texels. Include the bilinear taps, normal
    // offset, subpixel jitter and the half-resolution mist samples.
    let padding = 8.0 * cascades.texel[i] + 2.0 * end / main.pixels.max(1.0);
    for (index, plane) in planes.iter_mut().enumerate() {
        if index == 4 {
            continue;
        }
        let axis = plane.truncate();
        let support = points.iter().map(|p| -axis.dot(*p)).fold(f32::NEG_INFINITY, f32::max);
        plane.w = plane.w.min(support + padding);
    }
    planes
}

/// Anchor the foliage coverage pattern to the light's texel grid. A
/// camera pan translates each tile by whole texels, with Y inverted on
/// the way from clip to raster coordinates. Subtract that translation
/// from the phase, retaining the pixel-centre offset. Reduce before
/// multiplying so even very large, negative origins are safe.
fn shadow_noise_origin(matrix: Mat4, size: u32) -> f32 {
    // 22 fractional bits of the gradient in shadow.wgsl. A single f32
    // carries the phase exactly, without changing the uniform layout.
    const MASK: i64 = (1 << 22) - 1;
    let shift = |t: f32| (f64::from(t) * (0.5 * f64::from(size))).round() as i64 & MASK;
    let x = shift(matrix.w_axis.x);
    let y = shift(matrix.w_axis.y);
    ((152_983 - x * 281_482 + y * 24_483) & MASK) as f32
}

/// The cached selection's padded XY bounds, expressed in this frame's
/// texels. The atlas keeps its original projection and texel alignment.
fn shadow_window(view: &View, matrix: Mat4, size: u32) -> [u32; 4] {
    let full = [0, 0, size, size];
    let Some((was, _)) = &view.key else {
        return full;
    };
    let planes = frustum_planes(&matrix);
    if planes.len() < 4 || view.planes.len() < 4 {
        return full;
    }
    let pixels = 0.5 * size as f32 * matrix.row(0).truncate().length();
    let [left, right, bottom, top] = [0, 1, 2, 3].map(|i| {
        ((planes[i].w - view.planes[i].w - was.plane_margin(0.0)) * pixels)
            .floor()
            .clamp(0.0, size as f32) as u32
    });
    if left + right >= size || top + bottom >= size {
        return full;
    }
    [left, top, size - left - right, size - top - bottom]
}

/// Fit nested, stationary light-space squares to a sampled camera move.
/// The next square includes the entire inner one before its blend starts.
/// Padding covers jitter, filtered taps, bias and intermediate shutter poses.
fn film_squares(
    path: &[Camera],
    aspect: f32,
    far: [f32; CASCADES],
    lx: Vec3,
    ly: Vec3,
    size: u32,
) -> [[f32; 3]; CASCADES] {
    let mut squares = [[0.0; 3]; CASCADES];
    for (i, end) in far.into_iter().enumerate() {
        let mut lo = [f32::MAX; 2];
        let mut hi = [f32::MIN; 2];
        for camera in path {
            let m = projection(camera.fov, aspect, camera.near.max(0.01)) * camera.view_matrix();
            for corner in view_corners(camera.position, m, end)
                .into_iter()
                .chain([camera.position])
            {
                for (j, axis) in [lx, ly].iter().enumerate() {
                    let v = axis.dot(corner);
                    lo[j] = lo[j].min(v);
                    hi[j] = hi[j].max(v);
                }
            }
        }
        let x = (lo[0] + hi[0]) * 0.5;
        let y = (lo[1] + hi[1]) * 0.5;
        let mut radius = (hi[0] - x).max(hi[1] - y) + 0.5;
        if i > 0 {
            let [cx, cy, last] = squares[i - 1];
            radius = radius.max(((cx - x).abs().max((cy - y).abs()) + last) / 0.8);
        }
        let pad = size as f32 / (size as f32 - 24.0);
        squares[i] = [x, y, radius * pad];
    }
    squares
}

/// Protect the resolution of the three inner maps when extending the landscape map.
/// An explicit distance still controls all four splits, including very short ones.
fn shadow_splits(near: f32, reach: f32, distance: f32) -> [f32; CASCADES] {
    let (base, far) = if distance > 0.0 {
        let end = distance.max(near + 0.01);
        (end, end)
    } else {
        let end = reach.min(900.0).max(near * 8.0);
        (end.min(500.0).max(near * 8.0), end)
    };
    // On a landscape the original 25 m close slice lost posts and
    // fingers between texels. Fit roughly 9, 50 and 180 metres before
    // the horizon map. Ease in so a room keeps its original distribution.
    let landscape = if distance > 0.0 {
        0.0
    } else {
        ((base - 80.0) / 420.0).clamp(0.0, 1.0)
    };
    std::array::from_fn(|i| {
        if i + 1 == CASCADES {
            return far;
        }
        let f = (i + 1) as f32 / CASCADES as f32;
        let uniform = near + (base - near) * f;
        let logarithmic = near * pow(base / near, f);
        let logarithmic_weight = 0.8 + landscape * [0.13, 0.02, -0.18][i];
        uniform + (logarithmic - uniform) * logarithmic_weight
    })
}

/// Smallest sphere enclosing both frustum rectangles. Work along the optical axis
/// so the radius is independent of the camera's rotation and world coordinates.
fn slice_sphere(start: f32, end: f32, tan2: f32, size: u32) -> (f32, f32) {
    let distance = (0.5 * (start + end) * (1.0 + tan2)).min(end);
    let radius = ((end - distance) * (end - distance) + end * end * tan2).sqrt();
    // Reserve 1 texel for snapping, 1.1 for normal bias, 4.5 for
    // the solar disc and half a texel for bilinear comparisons.
    let padded = radius * size as f32 / (size - 16) as f32;
    (distance, (padded * 16.0).ceil() / 16.0)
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
                // Only to time the passes, where it is on offer.
                required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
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
        let can_multisample = supports(hdr_format, 4) && supports(DEPTH, 4);
        // The temporal pass needs a float target for motion.
        let fine = settings.quality != Quality::Smooth && hdr_format == wgpu::TextureFormat::Rgba16Float;
        let samples = if !fine && settings.msaa >= 4 && can_multisample {
            4
        } else {
            1
        };
        // WebGL cannot sample a depth buffer that is bound for testing.
        let depth_readable = backend != wgpu::Backend::Gl;

        let sampler_entry = |binding: u32, kind| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(kind),
            count: None,
        };
        let float = wgpu::TextureSampleType::Float { filterable: true };
        let sprig_entry = |binding| wgpu::BindGroupLayoutEntry {
            ty: wgpu::BindingType::Texture {
                sample_type: float,
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            ..texture_entry(binding, float, false)
        };
        let volume_entry = |binding| wgpu::BindGroupLayoutEntry {
            ty: wgpu::BindingType::Texture {
                sample_type: float,
                view_dimension: wgpu::TextureViewDimension::D3,
                multisampled: false,
            },
            ..texture_entry(binding, float, false)
        };
        let layouts = SceneLayouts {
            frame: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("frame"),
                entries: &[
                    uniform_entry(0, true, size_of::<FrameUniform>() as u64),
                    texture_entry(1, wgpu::TextureSampleType::Depth, false),
                    sampler_entry(2, wgpu::SamplerBindingType::Comparison),
                    texture_entry(3, float, false),
                    sampler_entry(4, wgpu::SamplerBindingType::Filtering),
                    sampler_entry(5, wgpu::SamplerBindingType::Filtering),
                    sampler_entry(6, wgpu::SamplerBindingType::Filtering),
                    texture_entry(7, float, false),
                    texture_entry(8, float, false),
                    texture_entry(9, float, false),
                    texture_entry(10, float, false),
                    sampler_entry(11, wgpu::SamplerBindingType::Filtering),
                    sprig_entry(12),
                    volume_entry(13),
                    volume_entry(14),
                    texture_entry(15, float, false),
                ],
            }),
            material: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("material"),
                entries: &[uniform_entry(0, true, size_of::<MaterialUniform>() as u64)],
            }),
            water: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("water"),
                entries: &[uniform_entry(0, false, size_of::<WaterUniform>() as u64)],
            }),
            shadow: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("shadow pass"),
                entries: &[
                    uniform_entry(0, true, size_of::<ShadowUniform>() as u64),
                    sprig_entry(1),
                    sampler_entry(2, wgpu::SamplerBindingType::Filtering),
                ],
            }),
            old_depth: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("scene depth"),
                entries: &[texture_entry(
                    0,
                    wgpu::TextureSampleType::Depth,
                    settings.msaa >= 4 && can_multisample,
                )],
            }),
            fx: fx::Layouts::new(&device, !depth_readable),
            clouds: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("cloud field"),
                entries: &[0, 1, 2].map(|binding| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: float,
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                }),
            }),
        };

        let shadow_size = match settings.shadow_resolution {
            // Half-resolution tiles drop narrow posts between light-grid
            // samples in the second slice. Reserve them for the low-cost
            // GL mode and let the adapter limit constrain smaller devices.
            0 if backend == wgpu::Backend::Gl && settings.quality == Quality::Smooth => 1024,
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
        let sky_texture = texture(
            &device,
            "sky",
            (crate::sky::WIDTH as u32, crate::sky::HEIGHT as u32),
            wgpu::TextureFormat::Rgba16Float,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let linear = |label: &str, u: wgpu::AddressMode, v: wgpu::AddressMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: u,
                address_mode_v: v,
                address_mode_w: v,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            })
        };
        let (clamp, repeat) = (wgpu::AddressMode::ClampToEdge, wgpu::AddressMode::Repeat);
        let black = Self::plain_texture(&device, &queue, "black", [0.0; 4]);
        let scene = GpuScene::new(&device, &queue, &layouts.material);
        let frame_parts = FrameParts {
            shadow_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("shadow"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                compare: Some(wgpu::CompareFunction::LessEqual),
                ..Default::default()
            }),
            sky_sampler: linear("sky", repeat, clamp),
            screen_sampler: linear("screen", clamp, clamp),
            tile_sampler: linear("tile", repeat, repeat),
            sky: sky_texture.create_view(&Default::default()),
            cloud_map: Self::plain_texture(&device, &queue, "no clouds", [1.0, 0.0, 0.0, 0.0]),
            water_level: Self::plain_texture(&device, &queue, "no water", [-1e4, 0.0, 0.0, 0.0]),
            canopy: Self::plain_texture(&device, &queue, "no canopy", [0.0; 4]),
            grain: crate::grain::bake(&device, &queue),
            mineral: crate::grain::mineral(&device, &queue),
            sprig: scene.sprigs.view(),
            room: crate::bounce::upload(&device, &queue, None),
            outlook: crate::window::upload(&device, &queue, None),
            grain_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("surface detail"),
                address_mode_u: repeat,
                address_mode_v: repeat,
                address_mode_w: repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 4,
                ..Default::default()
            }),
        };
        let frame_stride = (size_of::<FrameUniform>() as u32)
            .next_multiple_of(device.limits().min_uniform_buffer_offset_alignment.max(16));
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: (frame_stride as usize * FRAME_SLOTS) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bind_group = Self::frame_group(&device, &layouts.frame, &frame_buffer, &shadow_view, &frame_parts);
        let shadow_stride = (size_of::<ShadowUniform>() as u32)
            .next_multiple_of(device.limits().min_uniform_buffer_offset_alignment.max(16));
        let shadow_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow pass"),
            size: (shadow_stride as usize * CASCADES) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow pass"),
            layout: &layouts.shadow,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &shadow_buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(size_of::<ShadowUniform>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&frame_parts.sprig),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&frame_parts.grain_sampler),
                },
            ],
        });
        let quad = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("quad"),
            contents: bytemuck::cast_slice(&[[-1.0f32, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]]),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let pipelines = Self::pipelines(
            &device,
            &layouts,
            hdr_format,
            target_format,
            samples,
            fine,
            depth_readable,
        );
        // One upload per device, shared by all cameras and render scales.
        // The cube contains sRGB codes. Do not request automatic sRGB decoding.
        const SDR: &[u8; 48 * 48 * 48 * 4] = include_bytes!("aces-sdr.rgba");
        let aces = Self::volume(
            &device,
            &queue,
            "ACES SDR",
            (48, 48, 48),
            wgpu::TextureFormat::Rgba8Unorm,
            SDR,
        );
        let targets = Targets::new(
            &device,
            &layouts.fx,
            Self::scaled(&settings),
            hdr_format,
            samples,
            fine,
            (depth_readable && !fine).then_some(&layouts.old_depth),
            &black,
            &aces,
        );
        let sky = SkyDome::new(&scene.environment);
        Self::upload_sky(&queue, &sky_texture, &sky);
        let timer = Timer::new(&device, &queue);
        let one = Self::volume(
            &device,
            &queue,
            "no cloud",
            (1, 1, 1),
            wgpu::TextureFormat::R8Unorm,
            &[0],
        );
        let no_clouds = Self::volume_group(&device, &layouts.clouds, [&one, &one, &one]);
        Ok(Self {
            device,
            queue,
            backend,
            adapter_name: info.name,
            target,
            target_format,
            hdr_format,
            can_multisample,
            samples,
            fine,
            depth_readable,
            settings,
            pipelines,
            layouts,
            frame_parts,
            frame_buffer,
            frame_bind_group,
            black,
            aces,
            shadow_view,
            shadow_size,
            shadow_buffer,
            shadow_bind_group,
            shadow_stride,
            shadow_frame: None,
            quad,
            targets,
            scene,
            actors: None,
            views: Default::default(),
            last_camera: (Vec3::ZERO, Vec3::ZERO, Mat4::ZERO),
            sh: sky.irradiance_sh(),
            sky,
            sky_texture,
            stats: RenderStats::default(),
            frame_number: 0,
            history_at: 0,
            metered: false,
            grade: [1.0, 1.0, 0.0, 0.0],
            averaged: 0,
            still: None,
            prev_view_proj: Mat4::IDENTITY,
            prev_time: 0.0,
            scene_version: 0,
            state_version: 0,
            wind: Wind::default(),
            ripples: Vec::new(),
            rain: 0.0,
            focus: None,
            timer,
            clouds: None,
            clouds_stale: true,
            no_clouds,
            water_levels: None,
            water_key: 0,
            surfaces: Default::default(),
            reflection_frame: None,
            canopy_map: [0.0; 4],
            hills: [[0.0; 4]; 2],
            room_bounds: [[0.0; 4]; 2],
            outlook: [0.0; 4],
            panes: Default::default(),
            forest_sun: [[0.; 4]; 3],
            canopy_key: 0,
        })
    }

    /// The size the scene is drawn at: the display's, times the render scale.
    fn scaled(settings: &GpuSettings) -> (u32, u32) {
        let scale = settings.render_scale.clamp(0.25, 2.0);
        (
            ((settings.width as f32 * scale).round() as u32).max(1),
            ((settings.height as f32 * scale).round() as u32).max(1),
        )
    }

    /// A texture of one texel.
    fn plain_texture(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, value: [f32; 4]) -> wgpu::TextureView {
        let texture = texture(
            device,
            label,
            (1, 1),
            wgpu::TextureFormat::Rgba16Float,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let texel = value.map(crate::sky::f16_bits);
        queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(&texel),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: Some(1),
            },
            texture.size(),
        );
        texture.create_view(&Default::default())
    }

    /// A filterable, uncompressed 3D texture.
    fn volume(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        (width, height, depth): (u32, u32, u32),
        format: wgpu::TextureFormat,
        texels: &[u8],
    ) -> wgpu::TextureView {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: depth,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            texture.as_image_copy(),
            texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * format.block_copy_size(None).unwrap()),
                rows_per_image: Some(height),
            },
            size,
        );
        texture.create_view(&Default::default())
    }

    fn volume_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        views: [&wgpu::TextureView; 3],
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud field"),
            layout,
            entries: &[0, 1, 2].map(|i| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: wgpu::BindingResource::TextureView(views[i]),
            }),
        })
    }

    /// A square map of half floats, four to a texel.
    fn map_texture(&self, label: &str, side: u32, texels: &[u16]) -> wgpu::TextureView {
        let texture = texture(
            &self.device,
            label,
            (side, side),
            wgpu::TextureFormat::Rgba16Float,
            1,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        self.queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side * 8),
                rows_per_image: Some(side),
            },
            texture.size(),
        );
        texture.create_view(&Default::default())
    }

    fn refresh_frame_group(&mut self) {
        self.frame_bind_group = Self::frame_group(
            &self.device,
            &self.layouts.frame,
            &self.frame_buffer,
            &self.shadow_view,
            &self.frame_parts,
        );
    }

    /// Bakes the cloud layer if the sky has one and it is marched, and again when the sky
    /// changes or the camera or the wind has carried the view towards the edge of the grid.
    fn update_clouds(&mut self, camera: &Camera, time: f32) {
        let environment = self.scene.environment;
        let wanted = self.fine && environment.clouds.coverage > 0.0;
        let fresh = self.clouds.as_ref().is_some_and(|c| {
            let drift = (time - c.field.time).abs() * environment.clouds.wind.length();
            !self.clouds_stale && drift + c.field.centre.distance(camera.position) < 4000.0
        });
        if wanted && fresh {
            return;
        }
        let had = self.clouds.is_some();
        self.clouds = None;
        self.clouds_stale = false;
        if wanted && let Some(field) = CloudField::bake(&environment, camera.position, time) {
            let (device, queue) = (&self.device, &self.queue);
            let shape = Self::volume(
                device,
                queue,
                "cloud shape",
                (field.n, field.n, field.ny),
                wgpu::TextureFormat::R8Unorm,
                &field.shape,
            );
            let half = field.n / 2;
            let light = Self::volume(
                device,
                queue,
                "cloud light",
                (half, half, field.ny),
                wgpu::TextureFormat::R8Unorm,
                &field.light,
            );
            let side = field.puff;
            let puffs = Self::volume(
                device,
                queue,
                "cloud puffs",
                (side, side, side),
                wgpu::TextureFormat::R8Unorm,
                &field.puffs,
            );
            self.frame_parts.cloud_map = self.map_texture("cloud map", crate::field::MAP, &field.map);
            let group = Self::volume_group(device, &self.layouts.clouds, [&shape, &light, &puffs]);
            self.clouds = Some(CloudGpu { field, group });
            self.refresh_frame_group();
        } else if had {
            self.frame_parts.cloud_map =
                Self::plain_texture(&self.device, &self.queue, "no clouds", [1.0, 0.0, 0.0, 0.0]);
            self.refresh_frame_group();
        }
    }

    fn frame_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        buffer: &wgpu::Buffer,
        shadow: &wgpu::TextureView,
        parts: &FrameParts,
    ) -> wgpu::BindGroup {
        let view = wgpu::BindingResource::TextureView;
        let sampler = wgpu::BindingResource::Sampler;
        let resources = [
            wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer,
                offset: 0,
                size: wgpu::BufferSize::new(size_of::<FrameUniform>() as u64),
            }),
            view(shadow),
            sampler(&parts.shadow_sampler),
            view(&parts.sky),
            sampler(&parts.sky_sampler),
            sampler(&parts.screen_sampler),
            sampler(&parts.tile_sampler),
            view(&parts.cloud_map),
            view(&parts.water_level),
            view(&parts.canopy),
            view(&parts.grain),
            sampler(&parts.grain_sampler),
            view(&parts.sprig),
            view(&parts.mineral),
            view(&parts.room),
            view(&parts.outlook),
        ];
        let entries: Vec<_> = resources
            .into_iter()
            .enumerate()
            .map(|(i, resource)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource,
            })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout,
            entries: &entries,
        })
    }

    /// Builds the pipelines and targets again, after the quality or the size changed.
    fn rebuild(&mut self, pipelines: bool) {
        if pipelines {
            self.fine = self.settings.quality != Quality::Smooth && self.hdr_format == wgpu::TextureFormat::Rgba16Float;
            self.samples = if !self.fine && self.settings.msaa >= 4 && self.can_multisample {
                4
            } else {
                1
            };
            self.pipelines = Self::pipelines(
                &self.device,
                &self.layouts,
                self.hdr_format,
                self.target_format,
                self.samples,
                self.fine,
                self.depth_readable,
            );
        }
        self.targets = Targets::new(
            &self.device,
            &self.layouts.fx,
            Self::scaled(&self.settings),
            self.hdr_format,
            self.samples,
            self.fine,
            (self.depth_readable && !self.fine).then_some(&self.layouts.old_depth),
            &self.black,
            &self.aces,
        );
        self.still = None;
        self.frame_number = 0;
        self.reflection_frame = None;
        self.metered = false;
    }

    fn pipelines(
        device: &wgpu::Device,
        layouts: &SceneLayouts,
        hdr_format: wgpu::TextureFormat,
        target_format: wgpu::TextureFormat,
        samples: u32,
        fine: bool,
        depth_readable: bool,
    ) -> Pipelines {
        let (frame, material, water, shadow) = (&layouts.frame, &layouts.material, &layouts.water, &layouts.shadow);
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
                attributes: &wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32x2],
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
            /// With the temporal pass, opaque things are drawn to a second target, their motion:
            /// whether this pipeline is one of them, and whether it writes there.
            motion: Option<bool>,
        }
        let build = |spec: Spec| {
            let mut targets = vec![spec.format.map(|format| wgpu::ColorTargetState {
                format,
                blend: spec.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })];
            if let (Some(_), true) = (spec.motion, fine) {
                targets.push(Some(wgpu::ColorTargetState {
                    format: hdr_format,
                    blend: spec.blend,
                    // WebGL2 has one blend and one mask for all targets, so those that have
                    // no motion of their own write nought there themselves.
                    write_mask: wgpu::ColorWrites::ALL,
                }));
            }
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
                    targets: if spec.format.is_some() { &targets } else { &[] },
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        // WebGL2 cannot read raw depths from a hardware comparison sampler.
        let shadow_disc = if depth_readable {
            include_str!("shaders/shadow_disc.wgsl")
        } else {
            include_str!("shaders/shadow_disc_gl.wgsl")
        };
        let scene_layout = layout("scene", &[Some(frame), Some(material)]);
        let mesh_module = shader(
            device,
            "mesh",
            &[
                NOISE,
                FRAME,
                WIND,
                SHADOW_LOOKUP,
                shadow_disc,
                include_str!("shaders/mesh.wgsl"),
            ],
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
            motion: Some(true),
        };
        let pair = |label, double, fragment| {
            [(label, Some(wgpu::Face::Back)), (double, None)].map(|(label, cull)| {
                build(Spec {
                    entries: ("vs_main", Some(fragment)),
                    ..mesh_spec(label, cull)
                })
            })
        };
        let mesh = pair("mesh", "mesh double sided", "fs_main");
        // The moving stream carries the last rendered positions and transforms.
        // No extra vertex bindings for the much larger static scene.
        let moving = fine.then(|| {
            build(Spec {
                entries: ("vs_actor", Some("fs_actor")),
                buffers: &[
                    mesh_buffers[0].clone(),
                    mesh_buffers[1].clone(),
                    wgpu::VertexBufferLayout {
                        array_stride: size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![9 => Float32x3],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: size_of::<InstanceRaw>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![10 => Float32x4, 11 => Float32x4, 12 => Float32x4],
                    },
                ],
                ..mesh_spec("moving meshes", None)
            })
        });
        let solid = (samples == 1).then(|| pair("solid", "solid double sided", "fs_solid"));
        let reflected = fine.then(|| {
            build(Spec {
                entries: ("vs_reflected", Some("fs_reflected")),
                motion: None,
                samples: 1,
                ..mesh_spec("reflected geometry", None)
            })
        });
        // Blend after the sky in the same pass. Zero premultiplied motion leaves
        // the velocity and WebGL2 depth of what is seen through the pane intact.
        let glass = build(Spec {
            entries: ("vs_main", Some("fs_glass")),
            depth: Some((false, wgpu::CompareFunction::Greater)),
            blend: Some(premultiplied),
            motion: Some(false),
            ..mesh_spec("glass", None)
        });

        let shadow_layout = layout("shadow", &[Some(shadow)]);
        let shadow_module = shader(
            device,
            "shadow",
            &[
                WIND,
                include_str!("shaders/rail.wgsl"),
                include_str!("shaders/shadow.wgsl"),
            ],
        );
        let shadow = [
            ("shadow", ("vs_main", None)),
            ("leaf shadow", ("vs_sprig", Some("fs_sprig"))),
        ]
        .map(|(label, entries)| {
            build(Spec {
                label,
                layout: &shadow_layout,
                module: &shadow_module,
                entries,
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
                motion: None,
            })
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
            motion: Some(false),
        });

        let mut water_source = include_str!("shaders/water.wgsl").to_owned();
        let reads_depth = depth_readable && !fine;
        if fine {
            water_source = water_source.replace("//FINE ", "");
            water_source.push_str(include_str!("shaders/water_optics.wgsl"));
            if !depth_readable {
                water_source = packed_depth(&water_source);
            }
        } else if reads_depth {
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
        let water_module = shader(
            device,
            "water",
            &[NOISE, FRAME, SHADOW_LOOKUP, shadow_disc, &water_source],
        );
        let water_layout = if fine {
            layout("water", &[Some(frame), Some(water), Some(&layouts.fx.water)])
        } else if reads_depth {
            layout("water", &[Some(frame), Some(water), Some(&layouts.old_depth)])
        } else {
            layout("water", &[Some(frame), Some(water)])
        };
        let water_vertex = [wgpu::VertexBufferLayout {
            array_stride: size_of::<[f32; 9]>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x2],
        }];
        let transparent = Some((false, wgpu::CompareFunction::Greater));
        let water = build(Spec {
            label: "water",
            layout: &water_layout,
            module: &water_module,
            entries: ("vs_main", Some("fs_main")),
            buffers: &water_vertex,
            cull: None,
            strip: false,
            // With the temporal pass the shader tests depth itself.
            depth: if fine { None } else { transparent },
            bias: Default::default(),
            format: Some(hdr_format),
            blend: Some(premultiplied),
            samples,
            motion: None,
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
            motion: None,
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
            motion: None,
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
            motion: Some(false),
        });

        // Passes that work on pictures: one triangle, the frame, and what they read.
        let screen = |label: &str, source: &str, entry: &str, reads: &wgpu::BindGroupLayout, format, blend| {
            let packed = packed_depth(source);
            let source = if depth_readable { source } else { packed.as_str() };
            let module = shader(device, label, &[NOISE, FRAME, SCREEN, source]);
            build(Spec {
                label,
                layout: &layout(label, &[Some(frame), Some(reads)]),
                module: &module,
                entries: ("vs_screen", Some(entry)),
                buffers: &[],
                cull: None,
                strip: false,
                depth: None,
                bias: Default::default(),
                format: Some(format),
                blend,
                samples: 1,
                motion: None,
            })
        };
        let fx = &layouts.fx;
        let post = screen(
            "post",
            include_str!("shaders/post.wgsl"),
            "fs_main",
            &fx.display,
            target_format,
            None,
        );
        let meter = screen(
            "meter",
            include_str!("shaders/meter.wgsl"),
            "fs_meter",
            &fx.two,
            hdr_format,
            None,
        );
        let ao = screen(
            "occlusion",
            include_str!("shaders/ao.wgsl"),
            "fs_ao",
            &fx.colour_depth,
            wgpu::TextureFormat::R8Unorm,
            None,
        );
        // What is there, times alpha, plus colour.
        let over = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::SrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let composite = screen(
            "composite",
            include_str!("shaders/composite.wgsl"),
            "fs_composite",
            &fx.three_depth,
            hdr_format,
            Some(wgpu::BlendState {
                color: over,
                alpha: over,
            }),
        );
        let taa = screen(
            "temporal",
            include_str!("shaders/taa.wgsl"),
            "fs_taa",
            &fx.three_depth,
            hdr_format,
            None,
        );
        // The air is drawn to two targets at once: clouds and sunlit mist.
        let air = {
            let mut source = include_str!("shaders/air.wgsl").to_owned();
            if !depth_readable {
                source = packed_depth(&source);
            }
            let module = shader(
                device,
                "air",
                &[NOISE, FRAME, SHADOW_LOOKUP, shadow_disc, SCREEN, &source],
            );
            let target = Some(wgpu::ColorTargetState {
                format: hdr_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("air"),
                layout: Some(&layout("air", &[Some(frame), Some(&fx.depth), Some(&layouts.clouds)])),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_screen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_air"),
                    compilation_options: Default::default(),
                    targets: &[target.clone(), target],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let glow = include_str!("shaders/bloom.wgsl");
        let bright = screen("glow bright", glow, "fs_bright", &fx.two, hdr_format, None);
        let down = screen("glow down", glow, "fs_down", &fx.one, hdr_format, None);
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let up = screen(
            "glow up",
            glow,
            "fs_up",
            &fx.one,
            hdr_format,
            Some(wgpu::BlendState { color: add, alpha: add }),
        );
        let focus = screen(
            "focus",
            include_str!("shaders/dof.wgsl"),
            "fs_dof",
            &fx.colour_depth,
            hdr_format,
            None,
        );

        Pipelines {
            mesh,
            moving,
            solid,
            reflected,
            glass,
            shadow,
            sky,
            water,
            sprite,
            ribbon,
            curve,
            post,
            meter,
            ao,
            composite,
            taa,
            bright,
            down,
            up,
            focus,
            air,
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

    /// Meters the picture as `wurld render` does, instead of a fixed exposure.
    pub fn set_auto_exposure(&mut self, on: bool) {
        self.settings.auto_exposure = on;
    }

    pub fn set_photo_grade(&mut self, on: bool) {
        self.grade = if on {
            // Exposure gain and yellow-green chroma compression. The
            // Three.js display shader imports this same pair alongside the LUT.
            let [gain, turf]: [f32; 2] = include!("aces-camera.json");
            [gain, turf, 0.166, 1.0]
        } else {
            [1.0, 1.0, 0.0, 0.0]
        };
    }

    pub fn set_shadows(&mut self, on: bool) {
        if self.settings.shadows != on {
            self.settings.shadows = on;
            self.state_version += 1;
        }
    }

    pub fn set_quality(&mut self, quality: Quality) {
        if self.settings.quality != quality {
            self.settings.quality = quality;
            self.rebuild(true);
        }
    }

    pub fn set_render_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() { scale.clamp(0.25, 2.0) } else { 1.0 };
        if self.settings.render_scale != scale {
            self.settings.render_scale = scale;
            if Self::scaled(&self.settings) != self.targets.size {
                self.rebuild(false);
            }
        }
    }

    pub fn set_wind(&mut self, wind: Wind) {
        if self.wind != wind {
            self.wind = wind;
            self.state_version += 1;
        }
    }

    pub fn add_ripple(&mut self, position: Vec3, time: f32, strength: f32) {
        if self.ripples.len() == RIPPLES {
            self.ripples.remove(0);
        }
        self.ripples.push([position.x, position.z, time, strength]);
        self.state_version += 1;
    }

    pub fn clear_ripples(&mut self) {
        self.ripples.clear();
        self.state_version += 1;
    }

    pub fn set_rain(&mut self, amount: f32) {
        let amount = if amount.is_finite() {
            amount.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if self.rain != amount {
            self.rain = amount;
            self.state_version += 1;
        }
    }

    pub fn set_focus(&mut self, focus: Option<(f32, f32)>) {
        if self.focus != focus {
            self.focus = focus;
            self.state_version += 1;
        }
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
        self.rebuild(false);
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

    pub fn set_actors(&mut self, geometry: Option<&std::sync::Arc<wurld_core::Geometry>>) -> Result<(), GpuError> {
        if let Some(geometry) = geometry {
            let actors = self
                .actors
                .get_or_insert_with(|| crate::actors::Actors::new(&self.device, &self.layouts.material));
            if !actors.set(
                &self.device,
                &self.queue,
                &self.layouts.material,
                geometry,
                self.settings.instance_budget,
            )? {
                return Ok(());
            }
        } else if self.actors.take().is_none() {
            return Ok(());
        }
        // New pose, same static draw lists. Only caches containing their pixels change.
        self.state_version += 1;
        self.shadow_frame = None;
        Ok(())
    }

    pub fn set_scene(&mut self, scene: &Scene) {
        let environment = self.scene.environment;
        let previous_room = self.scene.room_key;
        let room = self.scene.set(
            &self.device,
            &self.queue,
            &self.layouts.material,
            &self.layouts.water,
            scene,
            (self.settings.instance_budget, self.settings.curve_budget),
        );
        if self.scene.room_key != previous_room {
            self.frame_parts.room = crate::bounce::upload(&self.device, &self.queue, room.as_ref());
            let outlook = room.as_ref().and_then(|p| p.outlook.as_ref());
            self.frame_parts.outlook = crate::window::upload(&self.device, &self.queue, outlook);
            self.outlook = outlook.map_or([0.0; 4], |v| v.eye.extend(1.0).to_array());
            self.panes = room.as_ref().map(|p| p.panes).unwrap_or_default();
            self.room_bounds = room.map_or([[0.0; 4]; 2], |p| {
                let span = Vec3::from_array(p.dims.map(|n| n as f32)) * p.step;
                [p.origin.extend(p.step).to_array(), span.extend(0.0).to_array()]
            });
            self.refresh_frame_group();
        }
        // Wind and camera motion leave the stand light unchanged.
        let sun = scene.environment.sun.direction();
        let canopy_key = if self.scene.crowns.is_empty() && self.scene.landscape.is_empty() {
            0
        } else {
            let mut hash = wurld_core::StableHasher::new();
            hash.u64(self.scene.land_version)
                .bytes(bytemuck::cast_slice(&self.scene.crowns))
                .bytes(bytemuck::bytes_of(&sun.to_array()))
                .finish()
        };
        if canopy_key != self.canopy_key {
            self.canopy_key = canopy_key;
            let field = CanopyField::bake(&self.scene.crowns, sun).or_else(|| {
                (!self.scene.landscape.is_empty()).then(|| CanopyField {
                    map: [0.0; 4],
                    sun: [[0.0; 4]; 3],
                    side: 1024,
                    texels: vec![0; 4 * 1024 * 1024],
                })
            });
            if let Some(mut field) = field {
                self.hills = crate::hills::bake(&mut field, &self.scene.landscape, sun);
                self.forest_sun = field.sun;
                self.canopy_map = field.map;
                self.frame_parts.canopy = self.map_texture("canopy", field.side, &field.texels);
            } else {
                self.canopy_map = [0.0; 4];
                self.hills = [[0.0; 4]; 2];
                self.frame_parts.canopy = Self::plain_texture(&self.device, &self.queue, "no canopy", [0.0; 4]);
            }
            self.refresh_frame_group();
        }
        // The level of the water, for wet banks, when the water itself changed.
        let key = scene.water.iter().fold(scene.water.len() as u64, |key, water| {
            (key ^ std::sync::Arc::as_ptr(&water.surface) as usize as u64).wrapping_mul(0x0100_0000_01b3)
        });
        if key != self.water_key {
            self.water_key = key;
            let levels = WaterLevels::new(&scene.water);
            self.frame_parts.water_level = match &levels {
                Some(levels) => self.map_texture("water level", crate::field::LEVELS, &levels.texels),
                None => Self::plain_texture(&self.device, &self.queue, "no water", [-1e4, 0.0, 0.0, 0.0]),
            };
            self.water_levels = levels.as_ref().map(|l| (l.min, l.size, l.base));
            self.surfaces = levels.map(|l| l.surfaces).unwrap_or_default();
            self.refresh_frame_group();
        }
        if environment != scene.environment {
            self.clouds_stale = true;
            self.sky = SkyDome::new(&scene.environment);
            self.sh = self.sky.irradiance_sh();
            Self::upload_sky(&self.queue, &self.sky_texture, &self.sky);
        }
        self.scene_version += 1;
        let upload = self.scene.stats;
        if upload.materials_uploaded {
            // A change of transmission alone can add or remove a shadow caster.
            self.shadow_frame = None;
        }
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
        let path = &self.settings.film_path;
        let reference = path.first().unwrap_or(camera);
        let near = reference.near.max(0.05);
        let far = shadow_splits(
            near,
            reference.position.distance(bounds.centre()) + reach * 0.5,
            self.settings.shadow_distance,
        );
        let forward = (camera.target - camera.position).normalize_or(Vec3::NEG_Z);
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

        let film = (!path.is_empty()).then(|| film_squares(path, aspect, far, lx, ly, self.shadow_size));
        let mut start = near;
        for (i, end) in far.into_iter().enumerate() {
            let (distance, radius) = slice_sphere(start, end, tan_x * tan_x + tan_y * tan_y, self.shadow_size);
            let centre = camera.position + forward * distance;
            let texel = 2.0 * radius / self.shadow_size as f32;
            // Move in whole texels so shadow edges do not crawl.
            let cx = (lx.dot(centre) / texel).floor() * texel;
            let cy = (ly.dot(centre) / texel).floor() * texel;
            let [cx, cy, radius] = film.as_ref().map_or([cx, cy, radius], |squares| squares[i]);
            let texel = 2.0 * radius / self.shadow_size as f32;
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
            // Match the blend region in shadow_lookup.wgsl, including the first split.
            let previous = if i == 0 { 0.0 } else { out.far[i - 1] };
            start = end - 0.12 * (end - previous);
        }
        out.count = CASCADES;
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn frame_uniform(
        &self,
        camera: &Camera,
        time: f32,
        view_proj: Mat4,
        plain: Mat4,
        jitter: [f32; 2],
        near: f32,
        cascades: &Cascades,
    ) -> FrameUniform {
        let environment = &self.scene.environment;
        let (width, height) = (self.targets.size.0 as f32, self.targets.size.1 as f32);
        let v4 = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
        let sun = &self.sky;
        let direct = sun.sun_light;
        let forward = (camera.target - camera.position).normalize_or(Vec3::NEG_Z);
        let ambient_up = self.sh[0] + self.sh[1];
        let fog_light = ambient_up + direct * 0.25;
        let mut lights = [LightUniform::zeroed(); LIGHTS];
        // More lights than fit: the ones that give the most light near the camera and what it looks at.
        let focus = camera.position + forward * camera.position.distance(camera.target).clamp(1.0, 30.0);
        let mut order: Vec<(f32, usize)> = self
            .scene
            .lights
            .iter()
            .enumerate()
            .map(|(i, light)| {
                let at = match light.kind {
                    LightKind::Point { position, .. }
                    | LightKind::Spot { position, .. }
                    | LightKind::Area { position, .. } => position,
                };
                let d2 = at.distance_squared(focus).min(at.distance_squared(camera.position));
                (light.intensity * light.color.max_element() / (d2 + 4.0), i)
            })
            .collect();
        if order.len() > LIGHTS {
            order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            order.truncate(LIGHTS);
            order.sort_by_key(|o| o.1);
        }
        for (slot, (_, index)) in lights.iter_mut().zip(&order) {
            let light = &self.scene.lights[*index];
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
        let field = self.clouds.as_ref().map(|c| &c.field);
        // Under cloud the sky's light is the grey of the cloud base from every side, not the
        // blue of clear air: as much light, without the colour or the direction.
        let mut sh = self.sh;
        if let Some(field) = field {
            let cover = field.cover.clamp(0.0, 1.0);
            let grey = Vec3::splat(sh[0].dot(Vec3::new(0.2126, 0.7152, 0.0722)) * 0.95);
            sh[0] = sh[0].lerp(grey, cover);
            for c in &mut sh[1..] {
                *c *= 1.0 - 0.7 * cover;
            }
        }
        // SkyDome normalises atmospheric scattering independently of
        // direct sunlight. Allow an extra diffuse bounce when the key
        // is raised above that reference. Leave authored gradients alone.
        let mut sh = sh.map(|c| v4(c, 0.0));
        if matches!(environment.sky, wurld_core::Sky::Physical { .. }) {
            let daylight = direct.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            sh[0][3] = (0.82 * (daylight - environment.sky_intensity)).clamp(0.0, 1.0);
        }
        let quality = self.settings.quality;
        let scale = height / (2.0 * tan(camera.fov.clamp(1.0, 170.0).to_radians() * 0.5));
        // The lens: `wurld_render`'s, a 24 mm frame behind an aperture of focal / fstop.
        let (fstop, focus) = self
            .focus
            .unwrap_or((camera.fstop, if camera.focus > 0.0 { camera.focus } else { 0.0 }));
        let focus = if focus > 0.0 {
            focus
        } else {
            camera.position.distance(camera.target)
        }
        .max(0.05);
        let lens = if self.fine && fstop > 0.0 {
            let focal = 0.012 * 2.0 * scale / height;
            let radius = focal / (2.0 * fstop);
            let most = if quality == Quality::High { 0.03 } else { 0.02 } * height;
            [focus, radius / focus * scale, most, 0.0]
        } else {
            [focus, 0.0, 0.0, 0.0]
        };
        let bearing = self.wind.direction.to_radians();
        let mut ripples = [[0.0f32; 4]; RIPPLES];
        for (slot, ripple) in ripples.iter_mut().zip(&self.ripples) {
            *slot = *ripple;
        }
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
                match (self.settings.auto_exposure, self.metered) {
                    (false, _) => 0.0,
                    (true, false) => 1.0,
                    (true, true) => 0.1,
                },
                // Keep all 32 bits of the seed in two exactly representable halves.
                (clouds.seed >> 16) as f32,
                // The key is the path tracer's, so the two expose alike.
                pow(2.0, environment.exposure + self.settings.exposure) * wurld_render::comp::KEY,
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
            clouds_wind: [
                clouds.wind.x,
                clouds.wind.y,
                (clouds.seed & 0xffff) as f32,
                field.map_or(0.0, |f| time - f.time),
            ],
            sh,
            cascade_vp: cascades.matrices.map(|m| m.to_cols_array_2d()),
            cascade_far: cascades.far,
            cascade_texel: cascades.texel,
            shadow: [
                0.5 / self.shadow_size as f32,
                cascades.count as f32,
                if self.settings.film_path.is_empty() { 0.0 } else { 1.0 },
                0.0,
            ],
            film_rail: FilmRail::packed(FilmRail::new(&self.settings.film_path)),
            light_count: [order.len() as u32, self.ripples.len() as u32, 0, 0],
            lights,
            prev_view_proj: self.prev_view_proj.to_cols_array_2d(),
            plain_view_proj: plain.to_cols_array_2d(),
            jitter: [
                jitter[0],
                jitter[1],
                if self.fine {
                    (self.frame_number % 4096) as f32
                } else {
                    0.0
                },
                self.averaged.min(STILL_FRAMES) as f32,
            ],
            proj: [near, scale, quality as u32 as f32, height],
            wind: [
                sin(bearing),
                -cos(bearing),
                self.wind.speed.max(0.0),
                self.wind.gustiness.clamp(0.0, 1.0),
            ],
            wind_time: [self.wind.turbulence.max(0.0), self.prev_time, 1e9, 0.0],
            effects: [
                if self.fine { 1.0 } else { 0.0 },
                if self.fine { 1.0 } else { 0.0 },
                self.rain,
                self.rain,
            ],
            lens,
            cloud_field: field.map_or([0.0; 4], |f| [f.min.x, f.min.y, 1.0 / f.extent, 1.0]),
            cloud_more: field.map_or([0.0; 4], |f| [f.sigma, f.offset.x, f.offset.y, f.offset.z]),
            water_map: self
                .water_levels
                .map_or([0.0; 4], |w| [w.0.x, w.0.y, 1.0 / w.1.x, 1.0 / w.1.y]),
            water_base: [
                self.water_levels.map_or(0.0, |w| w.2),
                self.water_levels.is_some() as u32 as f32,
                0.0,
                0.0,
            ],
            mirror: [0.0; 4],
            ripples,
            reflected_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            fog_sun: v4(fog.color * direct * 0.25, 0.0),
            canopy: self.canopy_map,
            hills: self.hills,
            room_origin: self.room_bounds[0],
            room_span: self.room_bounds[1],
            outlook: self.outlook,
            panes: self.panes,
            forest_sun: self.forest_sun,
            grade: self.grade,
        }
    }

    /// A pass that draws one triangle over a whole target.
    #[allow(clippy::too_many_arguments)]
    fn screen_pass(
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        target: &wgpu::TextureView,
        keep: bool,
        pipeline: &wgpu::RenderPipeline,
        frame: &wgpu::BindGroup,
        reads: &wgpu::BindGroup,
        stamps: Option<wgpu::RenderPassTimestampWrites>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if keep {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes: stamps,
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, frame, &[0]);
        pass.set_bind_group(1, reads, &[]);
        pass.draw(0..3, 0..1);
    }

    pub fn render(&mut self, camera: &Camera, time: f32) -> Result<(), GpuError> {
        let (width, height) = self.targets.size;
        let aspect = self.settings.width as f32 / self.settings.height as f32;
        let near = if self.backend == wgpu::Backend::Gl {
            // WebGL's depth range costs precision; a farther near plane buys some back.
            camera.near.max(0.2)
        } else {
            camera.near.max(0.01)
        };
        let plain = projection(camera.fov, aspect, near) * camera.view_matrix();
        let forward = plain.row(3).truncate().normalize_or_zero();
        if camera_cut(self.last_camera, camera, plain, forward) {
            self.metered = false;
            self.frame_number = 0;
            self.last_camera = (Vec3::ZERO, Vec3::ZERO, Mat4::ZERO);
        }
        // Frames of the same picture are averaged; anything else starts again.
        let still = Still {
            view_proj: plain,
            time,
            scene: self.scene_version,
            state: self.state_version,
        };
        self.averaged = if self.fine && self.still == Some(still) && self.frame_number > 0 {
            (self.averaged + 1).min(1 << 20)
        } else {
            0
        };
        self.still = Some(still);
        if self.frame_number == 0 {
            self.prev_view_proj = plain;
            self.prev_time = time;
        }
        // Each frame is drawn a fraction of a pixel aside: a Halton sequence over the pixel.
        let jitter = if self.fine {
            let index = if self.averaged > 0 {
                self.averaged
            } else {
                (self.frame_number % 16) as u32
            } + 1;
            let halton = |mut i: u32, base: u32| {
                let (mut f, mut r) = (1.0f32, 0.0f32);
                while i > 0 {
                    f /= base as f32;
                    r += f * (i % base) as f32;
                    i /= base;
                }
                r
            };
            [
                (halton(index, 2) - 0.5) * 2.0 / width as f32,
                (halton(index, 3) - 0.5) * 2.0 / height as f32,
            ]
        } else {
            [0.0; 2]
        };
        let projected = projection(camera.fov, aspect, near);
        let mut jittered = projected;
        // w is -z of the view: adding to the third column moves x and y by a share of w.
        jittered.z_axis.x -= jitter[0];
        jittered.z_axis.y -= jitter[1];
        let view_proj = jittered * camera.view_matrix();
        self.update_clouds(camera, time);
        let cascades = self.cascades(camera, aspect);
        let mut uniform = self.frame_uniform(camera, time, view_proj, plain, jitter, near, &cascades);

        // What a frame may weigh by quality: `auto` has to hold on a laptop.
        let budget = geometry_budget(self.settings.quality, self.settings.triangle_budget, self.targets.size);
        let (limit, finest) = match self.settings.quality {
            Quality::Smooth => (5_000_000, 0.8),
            Quality::Auto => (8_000_000, 1.0),
            // No machine draws the thousand million triangles a wood asks for.
            Quality::High => (20_000_000, 2.0),
        };
        let limit = match self.settings.triangle_limit {
            0 => limit,
            limit => limit,
        };
        // Culled without the jitter, a little wider than the view, and kept while the camera
        // moves by less than that. The faster it moves the wider, so that a flight has a few
        // frames between one time and the next. Once it rests, every view is chosen anew, so
        // that a still depends only on where it was taken from.
        let (was_eye, was_forward, was_plain) = self.last_camera;
        self.last_camera = (camera.position, forward, plain);
        let resting = was_plain == plain;
        let first = was_plain == Mat4::ZERO;
        let speed = if first { 0.0 } else { was_eye.distance(camera.position) };
        let spin = if first { 0.0 } else { was_forward.distance(forward) };
        // An idle view only needs a narrow guard for the jittered edges,
        // wind and the first camera movement. Retain a larger travel
        // margin when the camera is moving through the landscape.
        let guard = (2.0 / width.min(height).max(1) as f32).max(0.015);
        // A capture never trades geometry already in view to pay for a
        // new stand entering the frame. Size once for the closest approach
        // and the longest lens, and reserve no moving-view budget.
        let film = FilmRail::new(&self.settings.film_path);
        let (budget, limit, finest) = if film.is_some() {
            (0, 0, 1.25)
        } else {
            (budget, limit, finest)
        };
        let fov = self
            .settings
            .film_path
            .iter()
            .map(|c| c.fov)
            .reduce(f32::min)
            .unwrap_or(camera.fov);
        let culling = Culling {
            film,
            matrix: plain,
            lens: Lens::Perspective,
            eye: camera.position,
            pixels: height as f32 / (2.0 * tan(fov.clamp(1.0, 170.0).to_radians() * 0.5)),
            budget,
            limit,
            finest,
            coarsest: finest * 0.25,
            margin: if film.is_some() || resting || first {
                [1.0, guard]
            } else {
                [
                    (speed * 10.0).clamp(1.0, 15.0),
                    guard.max((spin * 10.0).clamp(0.045, 0.4)),
                ]
            },
        };
        self.scene.update_grass(camera.position, culling.margin[0], film);
        let version = self.scene.instance_version;
        // One view a frame is renewed before it has to be.
        let mut spare = true;
        let continuous = film.is_none() && !first && !resting && speed <= 15.0 && spin < 0.25;
        let mut renew = |view: &mut View, culling: &Culling, planes: &[Vec4]| {
            let age = view.age(culling, planes, version);
            let exact = view.key.is_some_and(|(was, of)| {
                of == version
                    && was.matrix == culling.matrix
                    && was.margin == culling.margin
                    && was.pixels == culling.pixels
                    && view.planes == planes
            });
            let refresh = age >= 0.9
                || ((resting || first) && (view.provisional || !exact))
                || (age >= 0.4 && std::mem::replace(&mut spare, false));
            if refresh {
                view.provisional = continuous
                    && view.key.is_some_and(|(was, of)| {
                        of == version
                            && was.eye.distance_squared(culling.eye) <= 30.0 * 30.0
                            && (was.pixels / culling.pixels - 1.0).abs() < 0.15
                    });
            }
            refresh
        };
        let others = |views: &[View], except: usize| -> HashSet<u32> {
            let current = |v: &&View| v.key.is_some_and(|(_, of)| of == version);
            let others = views.iter().enumerate().filter(|(i, _)| *i != except).map(|(_, v)| v);
            others
                .filter(current)
                .flat_map(|v| v.chosen.runs.iter().map(|r| r.draw))
                .collect()
        };
        let planes = frustum_planes(&plain);
        if renew(&mut self.views[0], &culling, &planes) {
            let others = others(&self.views, 0);
            self.views[0].cull(&self.device, &self.queue, &mut self.scene, culling, planes, &others);
        }
        // Leaves thin out in the shaders by the detail the view settled for.
        let small = culling.pixels * self.views[0].chosen.detail;
        uniform.wind_time[3] = small;
        // A single visible reach is enough to warrant a draw. With none in
        // view, avoid both the HDR copy and the mirrored camera selection.
        let mut visible_water = Vec::new();
        if !self.scene.water.is_empty() {
            let planes = frustum_planes(&view_proj);
            for (i, water) in self.scene.water.iter().enumerate() {
                if water.reaches.iter().any(|bounds| in_view(&planes, bounds)) {
                    visible_water.push(i);
                }
            }
        }
        // The mirror is unjittered and shares the infinite main projection. A still pays
        // for it once. Reuse each view's existing instance buffer while moving.
        let mirror = self
            .pipelines
            .reflected
            .as_ref()
            .filter(|_| !visible_water.is_empty())
            .and_then(|_| self.surfaces.mirror(camera.position, plain));
        if let Some(m) = mirror {
            use crate::reflection::OVERSCAN;
            let high = self.settings.quality == Quality::High;
            // A ridge on the horizon is still present in a quiet pool.
            // Filter by its projected size, just as in the direct view.
            let matrix = m.matrix;
            let local = Culling {
                eye: m.eye,
                matrix,
                pixels: culling.pixels * OVERSCAN
                    / self.targets.size.0.max(self.targets.size.1).div_ceil(1024).max(2) as f32,
                budget: budget.min(if high { 2_850_000 } else { 1_850_000 }),
                limit: limit.min(if high { 6_000_000 } else { 4_000_000 }),
                finest: if high { 1.0 } else { 0.75 },
                coarsest: 0.14,
                ..culling
            };
            // The reflected fragment shader already discards everything
            // under the local plane. Reject entire runs and patches first.
            let mut planes = frustum_planes(&matrix);
            planes.push(m.plane + 0.018 * Vec4::W);
            if renew(&mut self.views[MIRROR], &local, &planes) {
                self.reflection_frame = None;
                let others = others(&self.views, MIRROR);
                self.views[MIRROR].cull(&self.device, &self.queue, &mut self.scene, local, planes, &others);
            }
            uniform.water_base[2] = m.plane.x;
            uniform.water_base[3] = m.plane.z;
            uniform.mirror = [
                m.plane.w,
                m.strength,
                local.pixels * self.views[MIRROR].chosen.detail,
                m.plane.y,
            ];
            uniform.reflected_view_proj = matrix.to_cols_array_2d();
        }
        self.queue
            .write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&uniform));
        let mut shadow_frame = [ShadowUniform::zeroed(); CASCADES];
        for (i, shadow) in shadow_frame.iter_mut().enumerate().take(cascades.count) {
            let planes = if film.is_some() {
                frustum_planes(&cascades.matrices[i])
            } else {
                caster_planes(&cascades, i, &culling, mirror)
            };
            // Parallel bounds move in metres, including at points close
            // to the camera. Use the cascade radius for angular travel.
            let radius = 0.5 * cascades.texel[i] * self.shadow_size as f32;
            let sweep = culling.margin[1].min(0.10) * radius;
            let culling = Culling {
                matrix: cascades.matrices[i],
                lens: Lens::Parallel(1.0 / cascades.texel[i]),
                pixels: small,
                budget: budget / 4,
                limit: limit / 2,
                finest: 1.0,
                coarsest: 0.1,
                margin: [culling.margin[0], sweep],
                ..culling
            };
            if renew(&mut self.views[1 + i], &culling, &planes) {
                self.shadow_frame = None;
                let others = others(&self.views, 1 + i);
                self.views[1 + i].cull(&self.device, &self.queue, &mut self.scene, culling, planes, &others);
            }
            *shadow = ShadowUniform {
                view_proj: cascades.matrices[i].to_cols_array_2d(),
                wind: uniform.wind,
                film_rail: uniform.film_rail,
                more: [
                    uniform.wind_time[0],
                    if uniform.wind[2] > 0.0 { time } else { 0.0 },
                    shadow_noise_origin(cascades.matrices[i], self.shadow_size),
                    small * self.views[1 + i].chosen.detail,
                ],
                camera: [camera.position.x, camera.position.y, camera.position.z, uniform.proj[1]],
            };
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
            visible_instances: self.views[0].chosen.instances.len(),
            accumulated: self.averaged,
            render_size: self.targets.size,
            ..self.stats
        };
        stats.draw_calls = 0;
        stats.triangles = 0;
        // Times of an earlier frame arrive when the GPU has finished it.
        #[cfg(not(target_arch = "wasm32"))]
        let _ = self.device.poll(wgpu::PollType::Poll);
        let timing = self.timer.as_mut().is_some_and(Timer::begin);
        if let Some(timer) = &self.timer {
            let t = timer.times;
            stats.passes = PassTimes {
                measured: true,
                shadows: t[0],
                prepare: t[6],
                opaque: t[1],
                effects: t[2],
                transparent: t[3],
                resolve: t[4],
                post: t[5],
            };
        }
        let query_set = self.timer.as_ref().filter(|_| timing).map(|t| t.set.clone());
        let mut timed = [false; fx::PARTS];
        let (set, used) = (query_set.as_ref(), &mut timed);
        // Timestamps for a pass that begins a part of the frame, ends it, or both.
        let mut stamps = move |part: usize, first: bool, last: bool| {
            let query_set = set.filter(|_| first || last)?;
            used[part] |= last;
            Some(wgpu::RenderPassTimestampWrites {
                query_set,
                beginning_of_pass_write_index: first.then_some(part as u32 * 2),
                end_of_pass_write_index: last.then_some(part as u32 * 2 + 1),
            })
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());

        // The subpixel camera jitter never reaches the shadow projection. In particular a
        // 64-sample still only needs one shadow pass. A changed selection invalidates the
        // map even if it happens to have the same uniforms as the previous frame.
        if cascades.count > 0 && self.shadow_frame != Some(shadow_frame) {
            for (i, shadow) in shadow_frame.iter().enumerate() {
                self.queue.write_buffer(
                    &self.shadow_buffer,
                    (i as u32 * self.shadow_stride) as u64,
                    bytemuck::bytes_of(shadow),
                );
            }
            self.shadow_frame = Some(shadow_frame);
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
                timestamp_writes: stamps(0, true, true),
                ..Default::default()
            });
            let size = self.shadow_size as f32;
            for i in 0..cascades.count {
                let mut masked = false;
                pass.set_pipeline(&self.pipelines.shadow[0]);
                pass.set_viewport((i % 2) as f32 * size, (i / 2) as f32 * size, size, size, 0.0, 1.0);
                let [x, y, w, h] = shadow_window(&self.views[1 + i], cascades.matrices[i], self.shadow_size);
                pass.set_scissor_rect(
                    x + (i as u32 % 2) * self.shadow_size,
                    y + (i as u32 / 2) * self.shadow_size,
                    w,
                    h,
                );
                pass.set_bind_group(0, &self.shadow_bind_group, &[i as u32 * self.shadow_stride]);
                if let Some(actors) = &self.actors {
                    stats.draw_calls += actors.draw(&mut pass, cascades.matrices[i], ActorPass::Shadow).1;
                }
                let view = &self.views[1 + i];
                let Some(instances) = &view.buffer else {
                    continue;
                };
                let stride = size_of::<InstanceRaw>() as u64;
                let mut bound = u32::MAX;
                for run in &view.chosen.runs {
                    let draw = &self.scene.draws[run.draw as usize];
                    let mesh = self.scene.mesh(draw.mesh);
                    let Some((vertex, index)) = &mesh.buffers else {
                        continue;
                    };
                    // Only simplified foliage has a print. Keep early depth
                    // testing for solid surfaces and the original geometry.
                    let print = run.level > 0 && (draw.plant.is_some() || draw.parts.iter().any(|p| p.leaf_print));
                    if masked != print {
                        masked = print;
                        pass.set_pipeline(&self.pipelines.shadow[masked as usize]);
                    }
                    if std::mem::replace(&mut bound, run.draw) != run.draw {
                        pass.set_vertex_buffer(0, vertex.slice(..));
                        pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
                    }
                    let first = run.first as u64 * stride;
                    pass.set_vertex_buffer(1, instances.slice(first..first + run.count as u64 * stride));
                    // Keep the normal single draw for opaque meshes. For buildings
                    // with panes, only the opaque parts cast a shadow.
                    if draw.parts.iter().any(|part| part.material.transmissive) {
                        for (i, part) in draw.parts.iter().enumerate() {
                            if part.material.transmissive {
                                continue;
                            }
                            let indices = run.indices(match run.level {
                                0 => part.indices.clone(),
                                level => mesh.levels[level as usize - 1].parts[i].clone(),
                            });
                            if !indices.is_empty() {
                                pass.draw_indexed(indices, 0, 0..run.count);
                                stats.draw_calls += 1;
                            }
                        }
                        continue;
                    }
                    let indices = run.indices(match run.level {
                        0 => 0..draw.triangles * 3,
                        level => mesh.levels[level as usize - 1].indices.clone(),
                    });
                    pass.draw_indexed(indices, 0, 0..run.count);
                    stats.draw_calls += 1;
                }
            }
        }

        let fine = self.targets.fine.as_ref();
        if mirror.is_some()
            && self.reflection_frame != Some(still)
            && let Some((colour, depth)) = fine.map(|f| &f.reflection)
            && let Some(pipeline) = &self.pipelines.reflected
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("local water reflection"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: colour,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: stamps(6, true, true),
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.frame_bind_group, &[0]);
            let view = &self.views[MIRROR];
            let stride = size_of::<InstanceRaw>() as u64;
            let mut bound = u32::MAX;
            for (run, instances) in view.chosen.runs.iter().zip(view.buffer.iter().cycle()) {
                let draw = &self.scene.draws[run.draw as usize];
                let mesh = self.scene.mesh(draw.mesh);
                let Some((vertex, index)) = &mesh.buffers else { continue };
                if std::mem::replace(&mut bound, run.draw) != run.draw {
                    pass.set_vertex_buffer(0, vertex.slice(..));
                    pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
                }
                let first = run.first as u64 * stride;
                pass.set_vertex_buffer(1, instances.slice(first..first + run.count as u64 * stride));
                for (i, part) in draw.parts.iter().enumerate() {
                    if part.material.transmissive {
                        continue;
                    }
                    let indices = run.indices(match run.level {
                        0 => part.indices.clone(),
                        level => mesh.levels[level as usize - 1].parts[i].clone(),
                    });
                    if indices.is_empty() {
                        continue;
                    }
                    pass.set_bind_group(1, &self.scene.material_bind_group, &[part.material.offset]);
                    pass.draw_indexed(indices, 0, 0..run.count);
                    stats.draw_calls += 1;
                }
            }
            if let Some(actors) = &self.actors {
                let reflected = Mat4::from_cols_array_2d(&uniform.reflected_view_proj);
                stats.draw_calls += actors.draw(&mut pass, reflected, ActorPass::Mirror).1;
            }
            self.reflection_frame = Some(still);
        }
        let colour_view = self.targets.msaa.as_ref().unwrap_or(&self.targets.hdr_view);
        let transparent = (fine.is_none() && !visible_water.is_empty())
            || !self.scene.sprites.is_empty()
            || !self.scene.ribbons.is_empty();
        let resolve = self.targets.msaa.as_ref().map(|_| &self.targets.hdr_view);
        {
            let colour = Some(wgpu::RenderPassColorAttachment {
                view: colour_view,
                depth_slice: None,
                resolve_target: if transparent { None } else { resolve },
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            });
            // Motion is cleared to "nothing wrote here": the temporal pass then follows the camera.
            let motion = fine.map(|fine| {
                Some(wgpu::RenderPassColorAttachment {
                    view: &fine.motion,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })
            });
            let attachments: Vec<_> = std::iter::once(colour).chain(motion).collect();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("opaque"),
                color_attachments: &attachments,
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: stamps(1, true, true),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_bind_group, &[0]);
            let view = &self.views[0];
            let stride = size_of::<InstanceRaw>() as u64;
            let mut bound = u32::MAX;
            let mut glass = Vec::new();
            // Solid surfaces first, then the depth-dependent cutouts in the
            // same render pass. Simplified shoots and aggregate plants carry spray UVs.
            let solids = self.pipelines.solid.as_ref();
            let batches = solids.into_iter().chain(std::iter::once(&self.pipelines.mesh));
            for (batch, pipelines) in batches.enumerate() {
                let mut double = None;
                for (run, instances) in view.chosen.runs.iter().zip(view.buffer.iter().cycle()) {
                    let draw = &self.scene.draws[run.draw as usize];
                    if solids.is_some() {
                        let masked = draw.plant.is_some()
                            || run.fading
                            || draw
                                .parts
                                .iter()
                                .any(|p| p.material.cutout || (run.level > 0 && p.leaf_print));
                        if masked as usize != batch {
                            continue;
                        }
                    }
                    let mesh = self.scene.mesh(draw.mesh);
                    let Some((vertex, index)) = &mesh.buffers else {
                        continue;
                    };
                    if std::mem::replace(&mut bound, run.draw) != run.draw {
                        pass.set_vertex_buffer(0, vertex.slice(..));
                        pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
                    }
                    let first = run.first as u64 * stride;
                    pass.set_vertex_buffer(1, instances.slice(first..first + run.count as u64 * stride));
                    for (i, part) in draw.parts.iter().enumerate() {
                        let indices = run.indices(match run.level {
                            0 => part.indices.clone(),
                            level => mesh.levels[level as usize - 1].parts[i].clone(),
                        });
                        if indices.is_empty() {
                            continue;
                        }
                        if part.material.transmissive {
                            // Sort whole instanced runs, so a street of windows stays
                            // batched. Their middle instance represents the run.
                            let rows = view.chosen.instances[(run.first + run.count / 2) as usize].rows;
                            let p = mesh.centre.extend(1.0);
                            let centre = Vec3::from_array(rows.map(|row| Vec4::from_array(row).dot(p)));
                            let depth = plain.row(3).dot(centre.extend(1.0));
                            glass.push((depth, *run, indices, part.material.offset));
                            continue;
                        }
                        // A twig that has become a card is seen from both sides.
                        let both = part.material.double_sided || run.level > 0;
                        if double != Some(both) {
                            double = Some(both);
                            pass.set_pipeline(&pipelines[both as usize]);
                        }
                        pass.set_bind_group(1, &self.scene.material_bind_group, &[part.material.offset]);
                        pass.draw_indexed(indices, 0, 0..run.count);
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
            stats.triangles = view.chosen.triangles;
            if let Some(actors) = &self.actors {
                let kind = ActorPass::Main {
                    plain: &self.pipelines.mesh[1],
                    moving: self.pipelines.moving.as_ref().filter(|_| self.frame_number > 0),
                };
                let (visible, calls, triangles) = actors.draw(&mut pass, view_proj, kind);
                stats.visible_instances += visible;
                stats.draw_calls += calls;
                stats.triangles += triangles;
            }
            pass.set_pipeline(&self.pipelines.sky);
            pass.draw(0..3, 0..1);
            stats.draw_calls += 1;
            if !glass.is_empty() {
                let instances = view.buffer.as_ref().expect("visible glass has an instance buffer");
                glass.sort_by(|a, b| b.0.total_cmp(&a.0));
                pass.set_pipeline(&self.pipelines.glass);
                for (_, run, indices, offset) in glass {
                    let mesh = self.scene.mesh(self.scene.draws[run.draw as usize].mesh);
                    let (vertex, index) = mesh.buffers.as_ref().expect("visible glass has mesh buffers");
                    let first = run.first as u64 * stride;
                    pass.set_vertex_buffer(0, vertex.slice(..));
                    pass.set_vertex_buffer(1, instances.slice(first..first + run.count as u64 * stride));
                    pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
                    pass.set_bind_group(1, &self.scene.material_bind_group, &[offset]);
                    pass.draw_indexed(indices, 0, 0..run.count);
                    stats.draw_calls += 1;
                }
            }
        }

        if let Some(fine) = fine {
            // Occlusion from the depth buffer, then it and the air are laid over the scene.
            Self::screen_pass(
                &mut encoder,
                "occlusion",
                &fine.ao,
                false,
                &self.pipelines.ao,
                &self.frame_bind_group,
                &fine.ao_group,
                stamps(2, true, false),
            );
            {
                let both = [&fine.cloud, &fine.shaft].map(|view| {
                    Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })
                });
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("air"),
                    color_attachments: &both,
                    ..Default::default()
                });
                pass.set_pipeline(&self.pipelines.air);
                pass.set_bind_group(0, &self.frame_bind_group, &[0]);
                pass.set_bind_group(1, &fine.air_group, &[]);
                pass.set_bind_group(2, self.clouds.as_ref().map_or(&self.no_clouds, |c| &c.group), &[]);
                pass.draw(0..3, 0..1);
            }
            Self::screen_pass(
                &mut encoder,
                "composite",
                &self.targets.hdr_view,
                true,
                &self.pipelines.composite,
                &self.frame_bind_group,
                &fine.composite_group,
                stamps(2, false, true),
            );
        }

        let draw_water = |pass: &mut wgpu::RenderPass, stats: &mut RenderStats| {
            for &i in &visible_water {
                let water = &self.scene.water[i];
                pass.set_bind_group(1, &water.bind_group, &[]);
                pass.set_vertex_buffer(0, water.vertex.slice(..));
                pass.set_index_buffer(water.index.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..water.count, 0, 0..1);
                stats.draw_calls += 1;
            }
        };
        let water_first = fine.filter(|_| !visible_water.is_empty());
        if let Some(fine) = water_first {
            // Water looks through itself and mirrors what is around it: both come from a copy of
            // the scene so far. It is tested against the depth buffer in its shader, which
            // reads the buffer, so that the same works on WebGL2.
            encoder.copy_texture_to_texture(
                self.targets.hdr.as_image_copy(),
                fine.copy.as_image_copy(),
                self.targets.hdr.size(),
            );
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("water"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.hdr_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                timestamp_writes: stamps(3, true, !transparent),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_bind_group, &[0]);
            pass.set_pipeline(&self.pipelines.water);
            pass.set_bind_group(2, &fine.water_group, &[]);
            draw_water(&mut pass, &mut stats);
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
                // Read only, so the multisampled path's water can also sample it.
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: None,
                    stencil_ops: None,
                }),
                timestamp_writes: stamps(3, water_first.is_none(), true),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.frame_bind_group, &[0]);
            if fine.is_none() && !visible_water.is_empty() {
                pass.set_pipeline(&self.pipelines.water);
                if let Some(depth) = &self.targets.depth_group {
                    pass.set_bind_group(2, depth, &[]);
                }
                draw_water(&mut pass, &mut stats);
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

        let frame = &self.frame_bind_group;
        let metering = self.settings.auto_exposure;
        let post_reads = if let Some(fine) = fine {
            let (from, to) = (self.history_at, 1 - self.history_at);
            Self::screen_pass(
                &mut encoder,
                "temporal",
                &fine.history[to],
                false,
                &self.pipelines.taa,
                frame,
                &fine.taa_groups[from],
                stamps(4, true, true),
            );
            if metering {
                Self::screen_pass(
                    &mut encoder,
                    "meter",
                    &self.targets.meter[to],
                    false,
                    &self.pipelines.meter,
                    frame,
                    &self.targets.meter_groups[to],
                    None,
                );
            }
            // Glow: halve, halve again, then spread each level over the one above.
            for (level, (view, _)) in fine.glow.iter().enumerate() {
                let (pipeline, reads) = if level == 0 {
                    (&self.pipelines.bright, &fine.history_read[to])
                } else {
                    (&self.pipelines.down, &fine.glow_read[level - 1])
                };
                let first = stamps(5, level == 0, false);
                Self::screen_pass(&mut encoder, "glow", view, false, pipeline, frame, reads, first);
            }
            for level in (0..fine.glow.len() - 1).rev() {
                Self::screen_pass(
                    &mut encoder,
                    "glow",
                    &fine.glow[level].0,
                    true,
                    &self.pipelines.up,
                    frame,
                    &fine.glow_read[level + 1],
                    None,
                );
            }
            if uniform.lens[2] > 0.0 {
                Self::screen_pass(
                    &mut encoder,
                    "focus",
                    &fine.focus,
                    false,
                    &self.pipelines.focus,
                    frame,
                    &fine.focus_groups[to],
                    None,
                );
                &fine.post_focus[to]
            } else {
                &fine.post[to]
            }
        } else {
            let to = 1 - self.history_at;
            if metering {
                Self::screen_pass(
                    &mut encoder,
                    "meter",
                    &self.targets.meter[to],
                    false,
                    &self.pipelines.meter,
                    frame,
                    &self.targets.meter_groups[to],
                    None,
                );
            }
            &self.targets.plain_post[to]
        };
        Self::screen_pass(
            &mut encoder,
            "post",
            &target_view,
            false,
            &self.pipelines.post,
            frame,
            post_reads,
            stamps(5, fine.is_none(), true),
        );
        if timing && let Some(timer) = self.timer.as_mut() {
            timer.used = timed;
            timer.end(&mut encoder);
        }
        if let Some(actors) = &mut self.actors {
            actors.remember(&self.device, &mut encoder, self.fine);
        }
        self.queue.submit([encoder.finish()]);
        if timing && let Some(timer) = self.timer.as_mut() {
            timer.submitted();
        }
        if let Some(texture) = surface_texture {
            self.queue.present(texture);
        }
        self.metered = metering;
        self.history_at = 1 - self.history_at;
        if self.fine {
            self.frame_number += 1;
        }
        self.prev_view_proj = plain;
        self.prev_time = time;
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

#[cfg(test)]
mod renderer_tests {
    use super::*;

    fn camera_view() -> Culling {
        Culling {
            matrix: projection(52.0, 1.2, 0.1),
            lens: Lens::Perspective,
            eye: Vec3::ZERO,
            pixels: 700.0,
            budget: 0,
            limit: 0,
            finest: 1.0,
            coarsest: 0.25,
            margin: [1.0, 0.015],
            film: None,
        }
    }

    #[test]
    fn film_light_squares_cover_every_sample_and_never_double_blend() {
        let path = [
            (Vec3::new(127.0, 83.0, 253.0), Vec3::new(10.0, 28.0, 32.0)),
            (Vec3::new(110.0, 68.0, 220.0), Vec3::new(-5.0, 20.0, 42.0)),
            (Vec3::new(87.0, 53.0, 192.0), Vec3::new(-19.0, 12.0, 52.0)),
        ]
        .map(|(position, target)| Camera {
            position,
            target,
            fov: 44.0,
            ..Default::default()
        });
        let sun = Vec3::new(0.86, 0.29, -0.42).normalize();
        let lx = Vec3::Y.cross(sun).normalize();
        let ly = sun.cross(lx);
        let far = shadow_splits(0.1, 4000.0, 0.0);
        let aspect = 16.0 / 9.0;
        for size in [512, 2048, 4096] {
            let squares = film_squares(&path, aspect, far, lx, ly, size);
            for (i, [x, y, radius]) in squares.into_iter().enumerate() {
                if i > 0 {
                    let [cx, cy, last] = squares[i - 1];
                    assert!(last + (cx - x).abs().max((cy - y).abs()) < radius * 0.82);
                }
                for pose in &path {
                    let m = projection(pose.fov, aspect, pose.near) * pose.view_matrix();
                    for p in view_corners(pose.position, m, far[i])
                        .into_iter()
                        .chain([pose.position])
                    {
                        let edge = (lx.dot(p) - x).abs().max((ly.dot(p) - y).abs()) / radius;
                        assert!(edge < 1.0 - 16.0 / size as f32);
                    }
                }
            }
        }
    }

    #[test]
    fn camera_cuts_discard_history_but_flight_keeps_it() {
        let cam = Camera {
            position: Vec3::ZERO,
            target: -20.0 * Vec3::Z,
            ..Camera::default()
        };
        let clip = |c: &Camera| projection(c.fov, 1.2, 0.1) * c.view_matrix();
        let last = (cam.position, -Vec3::Z, clip(&cam));
        let cut = |next: Camera| camera_cut(last, &next, clip(&next), clip(&next).row(3).truncate());
        let fly = |metres| Camera {
            position: metres * Vec3::X,
            target: cam.target + metres * Vec3::X,
            ..cam.clone()
        };
        assert!(!cut(cam.clone()));
        assert!(!cut(fly(1.4)));
        assert!(!cut(Camera {
            position: 12.0 * Vec3::X,
            target: -200.0 * Vec3::Z,
            ..cam.clone()
        }));
        assert!(!cut(Camera {
            fov: 40.0,
            target: cam.target + Vec3::X,
            ..cam.clone()
        }));
        assert!(cut(fly(12.0)));
        assert!(cut(Camera {
            fov: 15.0,
            ..cam.clone()
        }));
        assert!(cut(Camera {
            up: Vec3::X,
            ..cam.clone()
        }));
        assert!(cut(Camera { target: Vec3::X, ..cam }));
    }

    #[test]
    fn a_film_light_list_survives_only_camera_travel() {
        let light = Culling {
            film: FilmRail::new(&[Camera::default()]),
            lens: Lens::Parallel(24.0),
            ..camera_view()
        };
        let view = View {
            key: Some((light, 5)),
            planes: frustum_planes(&light.matrix),
            ..View::default()
        };
        let moved = Culling {
            eye: 90.0 * Vec3::X,
            ..light
        };
        assert_eq!(view.age(&moved, &view.planes, 5), 0.0);
        assert!(view.age(&moved, &view.planes, 6).is_infinite());
        assert!(
            view.age(&Culling { film: None, ..moved }, &view.planes, 5)
                .is_infinite()
        );
        assert!(
            view.age(
                &Culling {
                    matrix: Mat4::IDENTITY,
                    ..moved
                },
                &view.planes,
                5
            )
            .is_infinite()
        );
        let mut planes = view.planes.clone();
        planes[0].w += 0.01;
        assert!(view.age(&moved, &planes, 5).is_infinite());
    }

    #[test]
    fn unbooked_fade_or_zoom_expires_a_cached_view_inside_the_guard() {
        let main = camera_view();
        let mut view = View {
            key: Some((main, 1)),
            planes: frustum_planes(&main.matrix),
            ..View::default()
        };
        view.chosen.travel = 0.5;
        let age = |eye, pixels| view.age(&Culling { eye, pixels, ..main }, &view.planes, 1);
        assert!(age(0.2 * Vec3::X, main.pixels) < 0.9);
        assert!(age(0.5 * Vec3::X, main.pixels) >= 0.9);
        assert!(age(Vec3::ZERO, main.pixels * 1.04) >= 0.9);
    }

    #[test]
    fn cached_view_catches_roll_and_lens_changes() {
        let main = camera_view();
        let view = View {
            key: Some((main, 7)),
            planes: frustum_planes(&main.matrix),
            ..View::default()
        };
        assert_eq!(view.age(&main, &view.planes, 7), 0.0);
        let roll = Mat4::from_cols(Vec4::Y, -Vec4::X, Vec4::Z, Vec4::W);
        for matrix in [
            main.matrix * roll,
            projection(56.0, 1.2, 0.1),
            projection(52.0, 1.4, 0.1),
        ] {
            let next = Culling { matrix, ..main };
            assert!(view.age(&next, &frustum_planes(&matrix), 7) > 1.0);
        }
    }

    #[test]
    fn shadow_noise_is_fixed_on_the_world_grid_as_each_tile_moves() {
        // Replicate the shader's unsigned phase before it becomes a
        // float. Both axes move, and atlas Y runs opposite to clip Y.
        for size in [1024, 2048, 4096] {
            let phase = |x: i32, y: i32, u: i32, v: i32| {
                let mut matrix = Mat4::IDENTITY;
                matrix.w_axis.x = 2.0 * x as f32 / size as f32;
                matrix.w_axis.y = 2.0 * y as f32 / size as f32;
                let origin = shadow_noise_origin(matrix, size) as u32;
                (u as u32 * 281_482 + v as u32 * 24_483 + origin) & 0x3f_ffff
            };
            let pixel = (2 * size - 1) as i32;
            for (x, y) in [(0, 0), (12_000_005, -9_123_457), (-11_500_001, 7_500_010)] {
                let at = phase(x, y, pixel, pixel);
                assert_eq!(at, phase(x - 127, y + 93, pixel - 127, pixel - 93));
                assert_ne!(at, phase(x, y, pixel - 1, pixel));
            }
        }
    }

    #[test]
    fn shadow_bounds_keep_filtered_casters_for_both_cameras_and_overlap() {
        use crate::reflection::{Mirror, OVERSCAN};
        let main = camera_view();
        let mirror = Mirror {
            plane: Vec3::Y.extend(1.0),
            strength: 1.0,
            eye: -2.0 * Vec3::Y,
            matrix: Mat4::from_scale(Vec3::new(OVERSCAN, OVERSCAN, 1.0))
                * main.matrix
                * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0)),
        };
        // An overhead sun. A tall branch can lie entirely offscreen.
        let rotation = Mat4::from_cols(Vec4::X, Vec4::Z, -Vec4::Y, Vec4::W);
        let matrix = orthographic(-100.0, 100.0, -100.0, 100.0, -300.0, 300.0) * rotation;
        let cascades = Cascades {
            matrices: [matrix; CASCADES],
            far: [10.0, 30.0, 55.0, 80.0],
            texel: [200.0 / 1024.0; CASCADES],
            count: CASCADES,
        };
        let shadow = Culling {
            lens: Lens::Parallel(1.0 / cascades.texel[1]),
            matrix,
            margin: [1.0, 2.0],
            ..main
        };
        let view = View {
            key: Some((shadow, 3)),
            planes: caster_planes(&cascades, 1, &main, Some(mirror)),
            ..View::default()
        };
        let [x, y, w, h] = shadow_window(&view, matrix, 1024);
        assert!(w < 600 && h < 600);
        for depth in [8.8, 21.0, 30.0] {
            for (eye, projection) in [(main.eye, main.matrix), (mirror.eye, mirror.matrix)] {
                for p in view_corners(eye, projection, depth) {
                    let caster = (p + 150.0 * Vec3::Y + 6.0 * cascades.texel[1] * Vec3::X).extend(1.0);
                    assert!(view.planes.iter().all(|plane| plane.dot(caster) >= -1e-4));
                    let clip = matrix * caster;
                    let px = (clip.x * 0.5 + 0.5) * 1024.0;
                    let py = (0.5 - clip.y * 0.5) * 1024.0;
                    assert!((x as f32..(x + w) as f32).contains(&px));
                    assert!((y as f32..(y + h) as f32).contains(&py));
                }
            }
        }
        let outside = Vec4::new(60.0, 0.0, -22.0, 1.0);
        assert!(frustum_planes(&matrix).iter().all(|plane| plane.dot(outside) > 0.0));
        assert!(view.planes.iter().any(|plane| plane.dot(outside) < 0.0));
        let mut moved = view.planes.clone();
        moved[0].w += 1.5;
        assert!(view.age(&shadow, &moved, 3) < 1.0);
        let translated = Culling {
            eye: 1.5 * Vec3::X,
            ..shadow
        };
        assert!(view.age(&translated, &moved, 3) > 1.0);
        moved[0].w += 2.0;
        assert!(view.age(&shadow, &moved, 3) > 1.0);
    }

    #[test]
    fn small_views_scale_the_soft_budget_only() {
        let small = (640, 360);
        let full = (1920, 1080);
        for (quality, cap) in [(Quality::Smooth, 2_500_000), (Quality::Auto, 5_000_000)] {
            let low = geometry_budget(quality, usize::MAX, small);
            assert!(low > cap / 3 && low < cap / 2);
            assert_eq!(geometry_budget(quality, usize::MAX, full), cap);
            assert_eq!(geometry_budget(quality, 50_000, full), 50_000);
            assert_eq!(geometry_budget(quality, 0, small), 0);
        }
        assert_eq!(geometry_budget(Quality::High, 12_000_000, small), 12_000_000);
    }

    #[test]
    fn landscape_reach_preserves_the_inner_cascades() {
        let short = shadow_splits(0.05, 500.0, 0.0);
        let long = shadow_splits(0.05, 3600.0, 0.0);
        assert_eq!(&short[..3], &long[..3]);
        assert_eq!(long[3], 900.0);
        assert!((8.0..10.0).contains(&long[0]));
        assert!((45.0..55.0).contains(&long[1]));
        assert!((165.0..200.0).contains(&long[2]));
        // A one-centimetre post spans a texel even with a wide-angle lens.
        let (_, radius) = slice_sphere(0.05, long[0], 1.2, 2048);
        assert!(2.0 * radius / 2048.0 < 0.01);
        assert_eq!(shadow_splits(0.05, 3600.0, 1200.0)[3], 1200.0);
        assert_eq!(shadow_splits(0.05, 210.0, 0.0)[3], 210.0);
        for near in [0.01, 0.2, 150.0] {
            assert!(shadow_splits(near, 90.0, 0.0).windows(2).all(|p| p[1] > p[0]));
        }
    }

    #[test]
    fn sphere_contains_all_corners_with_room_for_filtering() {
        for tan2 in [0.01, 0.5, 1.0, 12.5] {
            for size in [256, 1024, 2048] {
                let (d, r) = slice_sphere(8.0, 60.0, tan2, size);
                let texel = 2.0 * r / size as f32;
                for z in [8.0, 60.0] {
                    let corner = ((z - d) * (z - d) + z * z * tan2).sqrt();
                    assert!(corner + 2.99 * texel < r);
                }
            }
        }
    }
}
