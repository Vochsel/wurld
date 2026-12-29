//! CPU path tracer for WURLD: deterministic offline frames without a GPU,
//! natively (in parallel with the `parallel` feature) and in wasm.
//!
//! - [`render`] and [`render_frame`] trace a [`Scene`] through a camera.
//! - [`denoise`] cleans a frame using its auxiliary images.
//! - [`comp`] grades, tone maps, titles and joins frames; it is plain data
//!   (serde) so a pipeline can store a grade per shot.
//!
//! A pixel's samples depend only on `(seed, x, y, sample)`, never on thread
//! scheduling, so an image is bit-identical on every run and machine.
//! See `docs/ARCHITECTURE.md`, "Rendering and compositing".

mod accel;
mod bsdf;
mod bvh;
pub mod comp;
mod denoise;
pub mod fibre;
mod integrator;
mod media;
pub mod pack;
mod sampler;
pub mod skin;
mod sky;
mod temporal;
pub mod text;
pub mod tiles;

use accel::Accel;
pub use denoise::{DenoiseSettings, History, denoise, denoise_image, reproject};
use integrator::{First, LocalLight, Water, World};
use sampler::Sampler;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;
pub use temporal::{TemporalFrame, accumulate};
use wurld_core::math::{cos, sin, tan};
use wurld_core::{Camera, Image, Material, Scene, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    /// Paths per pixel.
    pub samples: u32,
    /// Pixels that are still noisy, such as hair and soft shadow, may take up to this many
    /// times `samples`. 1 gives every pixel the same.
    pub adaptive: u32,
    /// Longest path, in bounces off surfaces.
    pub max_bounces: u32,
    /// The camera to render. `None` uses the scene's first camera.
    pub camera: Option<Camera>,
    /// Seconds, for clouds, water and anything else that moves by itself.
    pub time: f32,
    pub seed: u32,
    /// Seconds the shutter stays open from `time`. 0 turns motion blur off.
    /// Geometry moves by its `v` attribute (points and instances).
    pub shutter: f32,
    /// The camera when the shutter closes, for blur from camera movement. With the shutter
    /// shut (`shutter` 0) it is the camera 1/24 s later and only the motion image uses it.
    pub camera_close: Option<Camera>,
    /// Most scatterings inside fog, cloud and smoke on one path.
    pub max_volume_bounces: u32,
    /// Ceiling on the light one path may bring from beyond the first hit; it
    /// trades a little energy for far fewer bright speckles. 0 turns it off.
    pub clamp: f32,
    /// Skip the cloud layer (for fast previews).
    pub no_clouds: bool,
    /// Where in each pixel's sample sequence this render starts. The frames of a shot share
    /// a `seed` and give each frame the next stretch of the sequence, so that what
    /// neighbouring frames sample is spread evenly over time as well as over the pixel.
    pub sample_offset: u32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            width: 960,
            height: 540,
            samples: 64,
            adaptive: 1,
            max_bounces: 6,
            camera: None,
            time: 0.0,
            seed: 0,
            shutter: 0.0,
            camera_close: None,
            max_volume_bounces: 12,
            clamp: 24.0,
            no_clouds: false,
            sample_offset: 0,
        }
    }
}

/// A rendered frame with its auxiliary images, all row by row from the top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Linear radiance. Alpha is 1.
    pub beauty: Image,
    /// Surface colour at the first hit (white for sky).
    pub albedo: Image,
    /// World-space shading normal at the first hit (zero for sky).
    pub normal: Image,
    /// Distance from the camera in metres; infinite for sky.
    pub depth: Vec<f32>,
    /// Movement on screen in pixels (x right, y down) while the shutter is
    /// open, or over 1/24 s when it is not.
    pub motion: Vec<[f32; 2]>,
    /// The `id` of the instance at the pixel centre: -1 for none, and -2 and below for water.
    pub object_id: Vec<i32>,
    /// Index into the scene's materials in name order, plus one (0 is the default material); -1 for sky.
    pub material_id: Vec<i32>,
    /// How uncertain each pixel of `beauty` still is: the variance of its brightness, as
    /// estimated from the spread of its samples. The denoiser smooths in proportion.
    pub variance: Vec<f32>,
}

/// The most triangles a scene may gain by baking small instanced prototypes into the meshes
/// that hold them (a tree's leaves into the tree), which traces several times faster than
/// instances that overlap. About 80 bytes each.
#[cfg(not(target_arch = "wasm32"))]
const BAKE_BUDGET: usize = 10_000_000;
#[cfg(target_arch = "wasm32")]
const BAKE_BUDGET: usize = 1_500_000;

/// The relative error at which an adaptive pixel is done.
const NOISE_FLOOR: f32 = 0.03;

struct Lens {
    position: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    /// Half the image height at distance 1.
    half_height: f32,
    aspect: f32,
    radius: f32,
    focus: f32,
}

impl Lens {
    fn new(camera: &Camera, aspect: f32) -> Self {
        let forward = (camera.target - camera.position).normalize_or(Vec3::NEG_Z);
        let right = forward.cross(camera.up).normalize_or(Vec3::X);
        let up = right.cross(forward);
        let half_height = tan((camera.fov.clamp(0.1, 179.0) * 0.5).to_radians());
        // A full-frame sensor, 24 mm tall, gives the focal length and so the aperture.
        let focal = 0.012 / half_height;
        Self {
            position: camera.position,
            right,
            up,
            forward,
            half_height,
            aspect,
            radius: if camera.fstop > 0.0 {
                focal / (2.0 * camera.fstop)
            } else {
                0.0
            },
            focus: camera.focus_distance().max(0.01),
        }
    }

    /// A ray through the image point `(sx, sy)` in -1..1 (y up).
    fn ray(&self, sx: f32, sy: f32, lens: [f32; 2]) -> (Vec3, Vec3) {
        let d = self.forward + self.right * (sx * self.half_height * self.aspect) + self.up * (sy * self.half_height);
        if self.radius <= 0.0 {
            return (self.position, d.normalize());
        }
        let r = lens[0].sqrt() * self.radius;
        let phi = TAU * lens[1];
        let origin = self.position + self.right * (r * cos(phi)) + self.up * (r * sin(phi));
        ((origin), (self.position + d * self.focus - origin).normalize())
    }

    /// Where a world point lands in the image, in pixels.
    fn project(&self, p: Vec3, width: f32, height: f32) -> Option<[f32; 2]> {
        let v = p - self.position;
        let z = v.dot(self.forward);
        (z > 1e-6).then(|| {
            [
                (v.dot(self.right) / (z * self.half_height * self.aspect) * 0.5 + 0.5) * width,
                (0.5 - v.dot(self.up) / (z * self.half_height) * 0.5) * height,
            ]
        })
    }
}

fn mix_camera(a: &Camera, b: &Camera, t: f32) -> Camera {
    Camera {
        position: a.position.lerp(b.position, t),
        target: a.target.lerp(b.target, t),
        up: a.up.lerp(b.up, t),
        fov: a.fov + (b.fov - a.fov) * t,
        ..a.clone()
    }
}

/// The camera a render uses: the one in the settings, else the scene's first, else a default.
pub fn render_camera(scene: &Scene, settings: &RenderSettings) -> Camera {
    settings
        .camera
        .clone()
        .or_else(|| scene.cameras.first().cloned())
        .unwrap_or_default()
}

fn prepare(scene: &Scene, settings: &RenderSettings, camera: &Camera) -> World {
    // Material 0 is the default; the rest follow in name order.
    let mut materials: Vec<Arc<Material>> = vec![Arc::default()];
    let mut ids = HashMap::new();
    for (name, material) in &scene.materials {
        ids.insert(name.clone(), materials.len() as u32);
        materials.push(material.clone());
    }
    let alphas: Vec<f32> = materials.iter().map(|m| m.alpha.clamp(0.0, 1.0)).collect();
    // Glass lets most light through to what it shadows (without focusing it).
    let shadow_alphas: Vec<f32> = materials
        .iter()
        .map(|m| {
            if m.shell {
                return 0.0;
            }
            m.alpha.clamp(0.0, 1.0) * (1.0 - 0.9 * m.transmission.clamp(0.0, 1.0) * (1.0 - m.metallic.clamp(0.0, 1.0)))
        })
        .collect();
    let solids: Vec<bool> = materials.iter().map(|m| m.scatter_radius.max_element() > 0.0).collect();
    let mut roots = vec![scene.root.clone()];
    roots.extend(scene.water.iter().map(|w| w.surface.clone()));
    let patterned: Vec<bool> = materials
        .iter()
        .map(|m| {
            m.pattern
                .as_ref()
                .is_some_and(|p| p.space == wurld_core::PatternSpace::Object)
        })
        .collect();
    let (accel, indices) = Accel::build(
        &roots,
        &ids,
        &alphas,
        &shadow_alphas,
        &patterned,
        &solids,
        settings.shutter.max(0.0),
        BAKE_BUDGET,
    );
    let waters = scene
        .water
        .iter()
        .zip(&indices[1..])
        .map(|(w, &root)| Water {
            root,
            sigma: std::f32::consts::LN_2 / w.clarity.max(0.01),
            color: w.color.clamp(Vec3::splat(0.001), Vec3::ONE),
            wave_height: w.wave_height,
            wave_length: w.wave_length,
            flow: w.flow,
        })
        .collect();
    let mut sky = sky::SkyDome::new(&scene.environment);
    let clouds = if settings.no_clouds {
        None
    } else {
        media::CloudLayer::new(
            &scene.environment.clouds,
            camera.position,
            settings.time,
            scene.environment.sun.direction(),
        )
    };
    if let Some(clouds) = &clouds {
        sky.add_clouds(clouds, camera.position);
    }
    World {
        root: indices[0],
        accel,
        waters,
        materials,
        sky,
        fog: media::FogMedium::new(&scene.environment.fog),
        clouds,
        volumes: scene.volumes.iter().filter_map(media::VolumeBox::new).collect(),
        lights: scene.lights.iter().filter_map(LocalLight::new).collect(),
        max_bounces: settings.max_bounces,
        max_volume_bounces: settings.max_volume_bounces,
        clamp: settings.clamp,
        pixel: 2.0 * tan((camera.fov.clamp(0.1, 179.0) * 0.5).to_radians()) / settings.height.max(1) as f32,
    }
}

/// Counts of what a render had to trace, for reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneStats {
    /// Distinct geometries.
    pub objects: usize,
    /// Triangles stored (each prototype once).
    pub triangles: usize,
    /// Instance placements stored (each level once).
    pub instances: usize,
}

/// Renders a scene to a linear float image.
pub fn render(scene: &Scene, settings: &RenderSettings) -> Image {
    render_frame(scene, settings).beauty
}

/// Renders a scene with its auxiliary images.
pub fn render_frame(scene: &Scene, settings: &RenderSettings) -> Frame {
    render_frame_stats(scene, settings).0
}

/// [`render_frame`], also reporting what was built.
pub fn render_frame_stats(scene: &Scene, settings: &RenderSettings) -> (Frame, SceneStats) {
    let (width, height) = (settings.width.max(1), settings.height.max(1));
    let camera = render_camera(scene, settings);
    let world = prepare(scene, settings, &camera);
    let stats = SceneStats {
        objects: world.accel.objects.len(),
        triangles: world.accel.triangles,
        instances: world.accel.instances,
    };
    let aspect = width as f32 / height as f32;
    let open = Lens::new(&camera, aspect);
    let shutter = settings.shutter.max(0.0);
    let later = settings.camera_close.as_ref().map(|c| Lens::new(c, aspect));
    let close_camera = settings.camera_close.clone().filter(|_| shutter > 0.0);
    let close = close_camera.as_ref().map(|c| Lens::new(c, aspect));
    let camera_water = world.water_at(camera.position);
    let samples = settings.samples.max(1);
    let motion_time = if shutter > 0.0 { shutter } else { 1.0 / 24.0 };

    struct Pixel {
        beauty: Vec3,
        albedo: Vec3,
        normal: Vec3,
        centre: First,
        variance: f32,
    }
    let pixel = |x: u32, y: u32| -> Pixel {
        let mut out = Pixel {
            beauty: Vec3::ZERO,
            albedo: Vec3::ZERO,
            normal: Vec3::ZERO,
            centre: First::default(),
            variance: 0.0,
        };
        let (mut sum, mut sum2) = (0.0f32, 0.0f32);
        let most = samples.saturating_mul(settings.adaptive.max(1));
        let mut taken = 0;
        for s in 0..most {
            // Every so often, stop if the picture would not change visibly any more.
            if s >= samples.max(8) && s.is_multiple_of(4) {
                let n = s as f32;
                let mean = sum / n;
                let variance = (sum2 / n - mean * mean).max(0.0) / (n - 1.0);
                if variance.sqrt() < NOISE_FLOOR * (mean + 0.02) {
                    break;
                }
            }
            taken = s + 1;
            let mut sampler = Sampler::new(settings.seed, y * width + x, settings.sample_offset.wrapping_add(s));
            let jitter = sampler.next2();
            let lens_sample = sampler.next2();
            let shutter_sample = sampler.next1();
            // The first sample goes through the pixel centre so the id images are stable.
            let (jx, jy) = if s == 0 { (0.5, 0.5) } else { (jitter[0], jitter[1]) };
            let sx = (x as f32 + jx) / width as f32 * 2.0 - 1.0;
            let sy = 1.0 - (y as f32 + jy) / height as f32 * 2.0;
            let time = shutter * shutter_sample;
            let (o, d) = match (&close, &close_camera) {
                (Some(_), Some(end)) if shutter_sample > 0.0 => {
                    Lens::new(&mix_camera(&camera, end, shutter_sample), aspect).ray(sx, sy, lens_sample)
                }
                _ => open.ray(sx, sy, lens_sample),
            };
            let (radiance, first) = world.trace(o, d, time, camera_water, &mut sampler);
            out.beauty += radiance;
            let l = comp::luminance(radiance);
            sum += l;
            sum2 += l * l;
            out.albedo += first.albedo;
            out.normal += first.normal;
            if s == 0 {
                out.centre = first;
            }
        }
        let scale = 1.0 / taken as f32;
        out.beauty *= scale;
        out.albedo *= scale;
        out.normal *= scale;
        if taken > 1 {
            let mean = sum * scale;
            out.variance = (sum2 * scale - mean * mean).max(0.0) / (taken - 1) as f32;
        }
        out
    };

    let pixels: Vec<Pixel> = rows(width, height, &pixel);

    let count = (width * height) as usize;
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
        variance: pixels.iter().map(|p| p.variance).collect(),
    };
    let then = later.as_ref().unwrap_or(&open);
    for (i, p) in pixels.iter().enumerate() {
        frame.beauty.pixels[i] = [p.beauty.x, p.beauty.y, p.beauty.z, 1.0];
        frame.albedo.pixels[i] = [p.albedo.x, p.albedo.y, p.albedo.z, 1.0];
        frame.normal.pixels[i] = [p.normal.x, p.normal.y, p.normal.z, 1.0];
        let c = &p.centre;
        frame.depth.push(c.depth);
        frame.object_id.push(c.object);
        frame.material_id.push(c.material);
        let moved = if c.depth.is_finite() {
            let (w, h) = (width as f32, height as f32);
            match (
                open.project(c.position, w, h),
                then.project(c.position + c.velocity * motion_time, w, h),
            ) {
                (Some(a), Some(b)) => [b[0] - a[0], b[1] - a[1]],
                _ => [0.0, 0.0],
            }
        } else {
            [0.0, 0.0]
        };
        frame.motion.push(moved);
    }
    (frame, stats)
}

#[cfg(feature = "parallel")]
fn rows<T: Send>(width: u32, height: u32, pixel: &(impl Fn(u32, u32) -> T + Sync)) -> Vec<T> {
    use rayon::prelude::*;
    // Rows are independent and collected in order, so threads cannot change the result.
    (0..height)
        .into_par_iter()
        .flat_map_iter(|y| (0..width).map(move |x| pixel(x, y)))
        .collect()
}

#[cfg(not(feature = "parallel"))]
fn rows<T>(width: u32, height: u32, pixel: &impl Fn(u32, u32) -> T) -> Vec<T> {
    (0..height).flat_map(|y| (0..width).map(move |x| pixel(x, y))).collect()
}
