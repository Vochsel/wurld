//! The pictures a frame is made of besides the scene itself, and the passes between them:
//! ambient occlusion, clouds and sunlit air, the temporal average, glow, depth of field.

use crate::renderer::{DEPTH, texture};

/// What a pass reads: filtered colours, a 3D colour table or a depth buffer.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Reads {
    Colour,
    Volume,
    Depth,
}

pub(crate) fn reads_layout(device: &wgpu::Device, label: &str, kinds: &[Reads]) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = kinds
        .iter()
        .enumerate()
        .map(|(i, kind)| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: match kind {
                    Reads::Colour | Reads::Volume => wgpu::TextureSampleType::Float { filterable: true },
                    Reads::Depth => wgpu::TextureSampleType::Depth,
                },
                view_dimension: match kind {
                    Reads::Volume => wgpu::TextureViewDimension::D3,
                    _ => wgpu::TextureViewDimension::D2,
                },
                multisampled: false,
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

pub(crate) fn reads_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    views: &[&wgpu::TextureView],
) -> wgpu::BindGroup {
    let entries: Vec<_> = views
        .iter()
        .enumerate()
        .map(|(i, view)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: wgpu::BindingResource::TextureView(view),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

/// Layouts of what each kind of pass reads.
pub(crate) struct Layouts {
    /// One colour.
    pub one: wgpu::BindGroupLayout,
    /// Two colours.
    pub two: wgpu::BindGroupLayout,
    /// Scene, bloom, exposure and the display transform.
    pub display: wgpu::BindGroupLayout,
    /// Whether depth is read from the motion target (WebGL2).
    pub packed: bool,
    /// The depth buffer.
    pub depth: wgpu::BindGroupLayout,
    /// A colour and the depth buffer.
    pub colour_depth: wgpu::BindGroupLayout,
    /// Opaque colour and depth, then reflected colour with coverage.
    pub water: wgpu::BindGroupLayout,
    /// Three colours and the depth buffer.
    pub three_depth: wgpu::BindGroupLayout,
}

impl Layouts {
    /// `packed`: the scene's depth is read from the motion target, not the depth buffer.
    pub fn new(device: &wgpu::Device, packed: bool) -> Self {
        use Reads::Colour;
        let depth = || if packed { Colour } else { Reads::Depth };
        Self {
            packed,
            one: reads_layout(device, "one colour", &[Colour]),
            two: reads_layout(device, "two colours", &[Colour, Colour]),
            display: reads_layout(device, "display", &[Colour, Colour, Colour, Reads::Volume]),
            depth: reads_layout(device, "depth", &[depth()]),
            colour_depth: reads_layout(device, "colour and depth", &[Colour, depth()]),
            water: reads_layout(device, "water optics", &[Colour, depth(), Colour]),
            three_depth: reads_layout(device, "three colours and depth", &[Colour, Colour, Colour, depth()]),
        }
    }
}

/// Levels of the glow, each half the one before.
pub(crate) const GLOW_LEVELS: usize = 5;

/// The colour and depth textures of a frame, at the size the scene is drawn at.
pub(crate) struct Targets {
    pub size: (u32, u32),
    /// Multisampled colour, when multisampling is on.
    pub msaa: Option<wgpu::TextureView>,
    pub hdr: wgpu::Texture,
    pub hdr_view: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    /// The old way for water to read depth: the buffer it is also tested against.
    pub depth_group: Option<wgpu::BindGroup>,
    /// Everything below is only there with the temporal pass (`auto` and `high`).
    pub fine: Option<Fine>,
    /// What the last pass reads when there is no temporal pass: the scene, black for glow and
    /// each of the two exposures.
    pub plain_post: [wgpu::BindGroup; 2],
    /// One pixel each: what the light meter read in the last frame and in this one.
    pub meter: [wgpu::TextureView; 2],
    /// The meter's pass for each it writes: the finished scene, and the other reading.
    pub meter_groups: [wgpu::BindGroup; 2],
}

pub(crate) struct Fine {
    pub motion: wgpu::TextureView,
    pub ao: wgpu::TextureView,
    pub ao_group: wgpu::BindGroup,
    /// Half size: clouds (light, and in alpha what they let through) and sunlit air.
    pub cloud: wgpu::TextureView,
    pub shaft: wgpu::TextureView,
    pub air_group: wgpu::BindGroup,
    pub composite_group: wgpu::BindGroup,
    /// A copy of the opaque scene for water to look through and reflect.
    pub copy: wgpu::Texture,
    pub water_group: wgpu::BindGroup,
    /// Low resolution, single bounce. WebGL2 uses screen-space rays alone.
    pub reflection: Option<(wgpu::TextureView, wgpu::TextureView)>,
    /// The average so far and the one being made; they swap every frame.
    pub history: [wgpu::TextureView; 2],
    pub taa_groups: [wgpu::BindGroup; 2],
    pub glow: Vec<(wgpu::TextureView, (u32, u32))>,
    /// Each history with the exposure of its frame; then each glow level.
    pub history_read: [wgpu::BindGroup; 2],
    pub glow_read: Vec<wgpu::BindGroup>,
    pub focus: wgpu::TextureView,
    pub focus_groups: [wgpu::BindGroup; 2],
    /// The last pass reading each history, or the focused picture, with the glow and the
    /// exposure of its frame.
    pub post: [wgpu::BindGroup; 2],
    pub post_focus: [wgpu::BindGroup; 2],
}

impl Targets {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        layouts: &Layouts,
        size: (u32, u32),
        hdr_format: wgpu::TextureFormat,
        samples: u32,
        fine: bool,
        old_depth_layout: Option<&wgpu::BindGroupLayout>,
        black: &wgpu::TextureView,
        aces: &wgpu::TextureView,
    ) -> Self {
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let sampled = attachment | wgpu::TextureUsages::TEXTURE_BINDING;
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let colour = |label: &str, size: (u32, u32), format| view(&texture(device, label, size, format, 1, sampled));
        let hdr = texture(
            device,
            "hdr",
            size,
            hdr_format,
            1,
            sampled | wgpu::TextureUsages::COPY_SRC,
        );
        let hdr_view = view(&hdr);
        let msaa = (samples > 1).then(|| view(&texture(device, "hdr msaa", size, hdr_format, samples, attachment)));
        let depth_usage = if fine || old_depth_layout.is_some() {
            sampled
        } else {
            attachment
        };
        let depth = view(&texture(device, "depth", size, DEPTH, samples, depth_usage));
        let depth_group = old_depth_layout.map(|layout| reads_group(device, layout, &[&depth]));
        let meter = [colour("meter", (1, 1), hdr_format), colour("meter", (1, 1), hdr_format)];
        let plain_post = [0, 1].map(|to| reads_group(device, &layouts.display, &[&hdr_view, black, &meter[to], aces]));
        let fine = fine.then(|| {
            let half = (size.0.div_ceil(2), size.1.div_ceil(2));
            let motion = colour("motion", size, hdr_format);
            let depth_read = if layouts.packed { &motion } else { &depth };
            let ao = colour("occlusion", size, wgpu::TextureFormat::R8Unorm);
            let cloud = colour("clouds", half, hdr_format);
            let shaft = colour("sunlit air", half, hdr_format);
            let copy = texture(
                device,
                "scene copy",
                size,
                hdr_format,
                1,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            );
            let copy_view = view(&copy);
            let reflection = (!layouts.packed).then(|| {
                let divisor = size.0.max(size.1).div_ceil(640).max(3);
                let small = (size.0.div_ceil(divisor), size.1.div_ceil(divisor));
                (
                    colour("reflection", small, hdr_format),
                    view(&texture(device, "reflection depth", small, DEPTH, 1, attachment)),
                )
            });
            let reflected = reflection.as_ref().map_or(black, |(target, _)| target);
            let history = [colour("history", size, hdr_format), colour("history", size, hdr_format)];
            let focus = colour("focus", size, hdr_format);
            let mut glow = Vec::new();
            let mut level = size;
            for _ in 0..GLOW_LEVELS {
                level = (level.0.div_ceil(2).max(1), level.1.div_ceil(2).max(1));
                glow.push((colour("glow", level, hdr_format), level));
            }
            let taa = |from: usize| {
                reads_group(
                    device,
                    &layouts.three_depth,
                    &[&hdr_view, &history[from], &motion, depth_read],
                )
            };
            let post = |source: &wgpu::TextureView, to: usize| {
                reads_group(device, &layouts.display, &[source, &glow[0].0, &meter[to], aces])
            };
            Fine {
                ao_group: reads_group(device, &layouts.colour_depth, &[&motion, depth_read]),
                air_group: reads_group(device, &layouts.depth, &[depth_read]),
                composite_group: reads_group(device, &layouts.three_depth, &[&ao, &cloud, &shaft, depth_read]),
                water_group: reads_group(device, &layouts.water, &[&copy_view, depth_read, reflected]),
                reflection,
                taa_groups: [taa(0), taa(1)],
                history_read: [0, 1].map(|to| reads_group(device, &layouts.two, &[&history[to], &meter[to]])),
                glow_read: glow
                    .iter()
                    .map(|(view, _)| reads_group(device, &layouts.one, &[view]))
                    .collect(),
                focus_groups: [
                    reads_group(device, &layouts.colour_depth, &[&history[0], depth_read]),
                    reads_group(device, &layouts.colour_depth, &[&history[1], depth_read]),
                ],
                post: [post(&history[0], 0), post(&history[1], 1)],
                post_focus: [post(&focus, 0), post(&focus, 1)],
                motion,
                ao,
                cloud,
                shaft,
                copy,
                history,
                glow,
                focus,
            }
        });
        let meter_groups = [0, 1].map(|to| {
            let scene = fine.as_ref().map_or(&hdr_view, |f| &f.history[to]);
            reads_group(device, &layouts.two, &[scene, &meter[1 - to]])
        });
        Self {
            size,
            msaa,
            hdr,
            hdr_view,
            depth,
            depth_group,
            fine,
            plain_post,
            meter,
            meter_groups,
        }
    }
}

/// Microseconds the GPU spent in each part of a frame, where the device can measure.
pub(crate) const PARTS: usize = 7;

/// Timestamps around each part of the frame, read back a frame or two later.
pub(crate) struct Timer {
    pub set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    period: f32,
    /// Set while `read` is being mapped; holds true once the map has finished.
    pending: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// The parts whose end was stamped in the frame being measured.
    pub used: [bool; PARTS],
    pub times: [u32; PARTS],
}

impl Timer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let size = (PARTS * 2 * 8) as u64;
        Some(Self {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("pass times"),
                ty: wgpu::QueryType::Timestamp,
                count: (PARTS * 2) as u32,
            }),
            resolve: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pass times"),
                size,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            read: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pass times read"),
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            period: queue.get_timestamp_period(),
            pending: None,
            used: [false; PARTS],
            times: [0; PARTS],
        })
    }

    /// Collects the times of an earlier frame if they have arrived. Returns whether a new
    /// measurement may be started in this frame.
    pub fn begin(&mut self) -> bool {
        if let Some(flag) = &self.pending {
            if !flag.load(std::sync::atomic::Ordering::Acquire) {
                return false;
            }
            if let Ok(data) = self.read.get_mapped_range(..) {
                let stamps: Vec<u64> = bytemuck::pod_collect_to_vec(&data[..]);
                for part in 0..PARTS {
                    let (a, b) = (stamps[part * 2], stamps[part * 2 + 1]);
                    self.times[part] = if self.used[part] && b >= a {
                        ((b - a) as f64 * self.period as f64 / 1000.0) as u32
                    } else {
                        0
                    };
                }
            }
            self.read.unmap();
            self.pending = None;
        }
        self.used = [false; PARTS];
        true
    }

    pub fn end(&mut self, encoder: &mut wgpu::CommandEncoder) {
        encoder.resolve_query_set(&self.set, 0..(PARTS * 2) as u32, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.read, 0, self.read.size());
    }

    /// After the frame is submitted.
    pub fn submitted(&mut self) {
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let done = flag.clone();
        self.read.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            if result.is_ok() {
                done.store(true, std::sync::atomic::Ordering::Release);
            }
        });
        self.pending = Some(flag);
    }
}
