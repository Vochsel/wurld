//! The path tracer: one function that follows a camera ray through surfaces,
//! water and media, gathering light from the sun, the sky and local lights.

use crate::accel::{Accel, Hit, Surface};
use crate::bsdf::{Bsdf, fresnel_dielectric};
use crate::fibre::FibreShade;
use crate::media::{CloudLayer, FogMedium, VolumeBox, phase_hg, sample_hg, wave_normal};
use crate::sampler::Sampler;
use crate::skin::{Medium, walk};
use crate::sky::{SkyDome, basis};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use wurld_core::math::{cos, exp, ln, sin};
use wurld_core::{Light, LightKind, Material, Rng, Vec2, Vec3};

pub(crate) struct Water {
    pub root: u32,
    /// Extinction per metre under the surface.
    pub sigma: f32,
    pub color: Vec3,
    pub wave_height: f32,
    pub wave_length: f32,
    pub flow: Vec2,
}

/// Most fibres one path scatters from.
const MAX_STRANDS: u32 = 24;
const WATER_IOR: f32 = 1.333;
/// Fog that catches less than this fraction of a ray's light is thin, and fog that catches
/// twice as much is thick: see `trace`.
const FOG_THIN: f32 = 0.3;
/// Fog and mist scatter mostly forwards.
const FOG_G: f32 = 0.55;
/// A shadow ray is always traced when what it could add to the pixel is at least this
/// (on the scale where a white card in the sun is 1); below, in proportion.
const SHADOW_WORTH: f32 = 0.02;
/// Height above a water surface, in metres, to which its banks are wet.
const WET_REACH: f32 = 0.28;
/// Fraction of its colour a fully wet surface loses, and of its roughness.
const WET_DARKENING: f32 = 0.5;
const WET_SMOOTHING: f32 = 0.45;

/// Roughness (GGX alpha) of the sun's glitter on water.
const WATER_GLINT: f32 = 0.035;

pub(crate) enum LightShape {
    Point {
        position: Vec3,
        radius: f32,
    },
    Spot {
        position: Vec3,
        radius: f32,
        axis: Vec3,
        cos_outer: f32,
        cos_inner: f32,
    },
    Area {
        position: Vec3,
        u: Vec3,
        v: Vec3,
        normal: Vec3,
        area: f32,
    },
}

pub(crate) struct LocalLight {
    pub shape: LightShape,
    /// Radiant intensity for point and spot lights, radiance for area lights.
    pub emission: Vec3,
    pub(crate) power: f32,
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

impl LocalLight {
    pub fn new(light: &Light) -> Option<Self> {
        let emission = light.color * light.intensity;
        if luminance(emission) <= 0.0 {
            return None;
        }
        let (shape, power) = match light.kind {
            LightKind::Point { position, radius } => (
                LightShape::Point {
                    position,
                    radius: radius.max(0.0),
                },
                luminance(emission) * 4.0 * PI,
            ),
            LightKind::Spot {
                position,
                direction,
                cone,
                blend,
            } => {
                let half = (cone.clamp(1.0, 179.0) * 0.5).to_radians();
                (
                    LightShape::Spot {
                        position,
                        radius: 0.0,
                        axis: direction.normalize_or(Vec3::NEG_Y),
                        cos_outer: cos(half),
                        cos_inner: cos(half * (1.0 - blend.clamp(0.0, 1.0))),
                    },
                    luminance(emission) * 4.0 * PI,
                )
            }
            LightKind::Area { position, u, v } => {
                let cross = u.cross(v);
                let area = 4.0 * cross.length();
                if area <= 0.0 {
                    return None;
                }
                (
                    LightShape::Area {
                        position,
                        u,
                        v,
                        normal: cross.normalize(),
                        area,
                    },
                    luminance(emission) * area * PI,
                )
            }
        };
        Some(Self { shape, emission, power })
    }

    fn position(&self) -> Vec3 {
        match self.shape {
            LightShape::Point { position, .. }
            | LightShape::Spot { position, .. }
            | LightShape::Area { position, .. } => position,
        }
    }

    /// How much this light matters at `p`, for choosing among lights.
    fn importance(&self, p: Vec3) -> f32 {
        let extent = match self.shape {
            LightShape::Area { area, .. } => area,
            _ => 0.01,
        };
        self.power / (self.position().distance_squared(p) + extent)
    }
}

pub(crate) struct World {
    pub accel: Accel,
    pub root: u32,
    pub waters: Vec<Water>,
    pub materials: Vec<Arc<Material>>,
    pub sky: SkyDome,
    pub fog: Option<FogMedium>,
    pub clouds: Option<CloudLayer>,
    pub volumes: Vec<VolumeBox>,
    pub lights: Vec<LocalLight>,
    pub max_bounces: u32,
    pub max_volume_bounces: u32,
    pub clamp: f32,
    /// Width of a pixel at distance 1, which bump mapping blurs over.
    pub pixel: f32,
}

/// What a path saw first, for the auxiliary images.
#[derive(Clone, Copy, Debug)]
pub(crate) struct First {
    pub albedo: Vec3,
    pub normal: Vec3,
    pub depth: f32,
    pub position: Vec3,
    pub velocity: Vec3,
    pub object: i32,
    pub material: i32,
}

impl Default for First {
    fn default() -> Self {
        Self {
            albedo: Vec3::ONE,
            normal: Vec3::ZERO,
            depth: f32::INFINITY,
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            object: -1,
            material: -1,
        }
    }
}

struct Frame {
    t: Vec3,
    b: Vec3,
    n: Vec3,
}

impl Frame {
    fn new(n: Vec3) -> Self {
        let (t, b) = basis(n);
        Self { t, b, n }
    }

    fn to_local(&self, v: Vec3) -> Vec3 {
        Vec3::new(v.dot(self.t), v.dot(self.b), v.dot(self.n))
    }

    fn to_world(&self, v: Vec3) -> Vec3 {
        self.t * v.x + self.b * v.y + self.n * v.z
    }
}

fn power_heuristic(a: f32, b: f32) -> f32 {
    if a.is_infinite() {
        return 1.0;
    }
    let (a2, b2) = (a * a, b * b);
    if a2 + b2 > 0.0 { a2 / (a2 + b2) } else { 0.0 }
}

/// Moves a point off a surface far enough to clear rounding at its distance from the origin.
fn offset(p: Vec3, n: Vec3) -> Vec3 {
    p + n * (1e-4 + 3e-6 * p.abs().max_element())
}

fn exp3(v: Vec3) -> Vec3 {
    Vec3::new(exp(v.x), exp(v.y), exp(v.z))
}

/// How a ray towards a light accounts for the cloud layer.
#[derive(Clone, Copy, PartialEq)]
enum CloudSight {
    /// Not at all.
    Clear,
    /// By the baked shadow of the layer on what is below it (rays to the sun only).
    Shadow,
}

/// A scattering point: either a surface with its BSDF or a point in a medium.
enum Vertex<'a> {
    Surface {
        frame: &'a Frame,
        bsdf: &'a Bsdf,
        wo: Vec3,
        geometric: Vec3,
    },
    Fibre {
        shade: &'a FibreShade,
    },
    Medium {
        direction: Vec3,
        albedo: Vec3,
        g: f32,
    },
}

impl Vertex<'_> {
    /// Scattering towards `wi` (times the cosine on surfaces) and the density of sampling it.
    fn eval(&self, wi: Vec3) -> (Vec3, f32) {
        match self {
            Vertex::Surface { frame, bsdf, wo, .. } => bsdf.eval(*wo, frame.to_local(wi)),
            Vertex::Fibre { shade } => shade.eval(wi),
            Vertex::Medium { direction, albedo, g } => {
                let p = phase_hg(direction.dot(wi), *g);
                (*albedo * p, p)
            }
        }
    }

    /// Where a ray towards `wi` should start.
    fn origin(&self, p: Vec3, wi: Vec3) -> Vec3 {
        match self {
            Vertex::Surface { geometric, .. } => offset(
                p,
                if wi.dot(*geometric) >= 0.0 {
                    *geometric
                } else {
                    -*geometric
                },
            ),
            // A fibre's point is already inside it, so light can leave on any side.
            Vertex::Fibre { .. } | Vertex::Medium { .. } => p,
        }
    }
}

impl World {
    /// The medium a point is in: the index of a water body the point is under.
    pub fn water_at(&self, p: Vec3) -> Option<usize> {
        self.waters.iter().position(|w| {
            let mut hit = Hit::none(f32::MAX);
            self.accel.intersect(w.root, p, Vec3::Y, 0.0, 0.0, 0, false, &mut hit)
                && self.accel.surface(w.root, &hit, p, Vec3::Y, 0.0).geometric_normal.y > 0.0
        })
    }

    /// How wet a surface point is, 0 to 1: 1 under water, and fading out over
    /// [`WET_REACH`] metres of height above a water surface that lies below it
    /// (the splash and capillary fringe of a bank).
    fn wetness(&self, p: Vec3, water: Option<usize>) -> f32 {
        if water.is_some() {
            return 1.0;
        }
        let mut wet = 0.0f32;
        for w in &self.waters {
            let mut hit = Hit::none(WET_REACH);
            if self
                .accel
                .intersect(w.root, p, Vec3::NEG_Y, 0.0, 0.0, 0, false, &mut hit)
            {
                let dry = hit.t / WET_REACH;
                wet = wet.max(1.0 - dry * dry);
            }
        }
        wet
    }

    /// The fraction of light that travels `distance` from `p` along `wi`.
    #[allow(clippy::too_many_arguments)]
    fn transmittance(
        &self,
        p: Vec3,
        wi: Vec3,
        distance: f32,
        time: f32,
        seed: u32,
        water: Option<usize>,
        sight: CloudSight,
        rng: &mut Rng,
    ) -> Vec3 {
        let mut hit = Hit::none(distance);
        if self.accel.intersect(self.root, p, wi, 0.0, time, seed, true, &mut hit) {
            return Vec3::ZERO;
        }
        let mut tr = Vec3::ONE;
        let mut start = p;
        let mut left = distance;
        if let Some(index) = water {
            // Straight through the surface: no caustics, but depth dims and tints the light.
            let body = &self.waters[index];
            let mut exit = Hit::none(distance);
            let wet = if self
                .accel
                .intersect(body.root, p, wi, 0.0, time, seed, false, &mut exit)
            {
                tr *= 0.96;
                exit.t
            } else {
                distance.min(1e4)
            };
            tr *= exp3(-self.water_extinction(body) * wet);
            start = p + wi * wet;
            left -= wet;
        }
        if let Some(fog) = &self.fog {
            tr *= exp(-fog.optical_depth(start, wi, left.min(1e6)));
        }
        if let Some(clouds) = &self.clouds
            && sight == CloudSight::Shadow
        {
            tr *= if clouds.below(start) {
                clouds.sun_shadow(start)
            } else {
                clouds.transmittance(start, wi, left, rng)
            };
        }
        for volume in &self.volumes {
            if tr == Vec3::ZERO {
                break;
            }
            tr *= volume.transmittance(start, wi, left, rng);
        }
        tr
    }

    /// Extinction per channel under water: the water's colour passes best.
    fn water_extinction(&self, body: &Water) -> Vec3 {
        let pass = (body.color / body.color.max_element().max(1e-4)).clamp(Vec3::splat(0.05), Vec3::ONE);
        Vec3::splat(body.sigma) * (Vec3::splat(1.6) - pass)
    }

    /// Light arriving at a vertex straight from the sun, the sky and one local light.
    #[allow(clippy::too_many_arguments)]
    fn direct(
        &self,
        p: Vec3,
        vertex: &Vertex,
        time: f32,
        water: Option<usize>,
        throughput: Vec3,
        sampler: &mut Sampler,
        rng: &mut Rng,
    ) -> Vec3 {
        // A shadow ray that could add only a little is traced only sometimes, and counts for more
        // when it is: deep in a canopy most of them would be spent on light too dim to see.
        let weight = luminance(throughput);
        let worth = |value: Vec3, rng: &mut Rng| -> f32 {
            let keep = (luminance(value) * weight / SHADOW_WORTH).clamp(0.05, 1.0);
            if keep >= 1.0 {
                1.0
            } else if rng.f32() < keep {
                1.0 / keep
            } else {
                0.0
            }
        };
        // The sun comes through the cloud layer's baked shadow; the sky's light already has
        // the clouds in it ([`SkyDome::add_clouds`]).
        let (to_sun, to_sky) = (CloudSight::Shadow, CloudSight::Clear);
        let seed = sampler.hash(0x51);
        let mut sum = Vec3::ZERO;
        let sky = &self.sky;
        if sky.sun_radiance != Vec3::ZERO {
            let wi = sky.sample_sun(sampler.next2());
            let (f, pdf) = vertex.eval(wi);
            if f != Vec3::ZERO {
                let weight = power_heuristic(1.0 / sky.sun_solid_angle, pdf);
                let value = f * sky.sun_radiance * (sky.sun_solid_angle * weight);
                let boost = worth(value, rng);
                if boost > 0.0 {
                    let tr = self.transmittance(vertex.origin(p, wi), wi, f32::MAX, time, seed, water, to_sun, rng);
                    sum += value * tr * boost;
                }
            }
        } else {
            sampler.next2();
        }
        let (wi, pdf_light) = sky.sample(sampler.next2());
        let (f, pdf) = vertex.eval(wi);
        if f != Vec3::ZERO && pdf_light > 0.0 {
            let value = f * sky.light(wi) * (power_heuristic(pdf_light, pdf) / pdf_light);
            let boost = worth(value, rng);
            if boost > 0.0 {
                let tr = self.transmittance(vertex.origin(p, wi), wi, f32::MAX, time, seed ^ 1, water, to_sky, rng);
                sum += value * tr * boost;
            }
        }
        if !self.lights.is_empty() {
            let u = sampler.next2();
            let pick = sampler.next1();
            if let Some((index, chosen)) = self.choose_light(p, pick) {
                let light = &self.lights[index];
                let (target, emitted, pdf_light) = match light.shape {
                    LightShape::Point { position, radius } | LightShape::Spot { position, radius, .. } => {
                        let z = 1.0 - 2.0 * u[0];
                        let r = (1.0 - z * z).max(0.0).sqrt();
                        let q = position + Vec3::new(r * cos(TAU * u[1]), z, r * sin(TAU * u[1])) * radius;
                        let d2 = q.distance_squared(p).max(1e-6);
                        let mut emitted = light.emission / d2;
                        if let LightShape::Spot {
                            axis,
                            cos_outer,
                            cos_inner,
                            ..
                        } = light.shape
                        {
                            let c = (p - position).normalize_or(axis).dot(axis);
                            let t = ((c - cos_outer) / (cos_inner - cos_outer).max(1e-5)).clamp(0.0, 1.0);
                            emitted *= t * t * (3.0 - 2.0 * t);
                        }
                        (q, emitted, f32::INFINITY)
                    }
                    LightShape::Area {
                        position,
                        u: eu,
                        v: ev,
                        normal,
                        area,
                    } => {
                        let q = position + eu * (2.0 * u[0] - 1.0) + ev * (2.0 * u[1] - 1.0);
                        let d = q - p;
                        let d2 = d.length_squared().max(1e-8);
                        let cos_light = -(d / d2.sqrt()).dot(normal);
                        if cos_light <= 1e-5 {
                            (q, Vec3::ZERO, 1.0)
                        } else {
                            let pdf = d2 / (cos_light * area);
                            (q, light.emission / pdf, pdf * chosen)
                        }
                    }
                };
                if emitted != Vec3::ZERO {
                    let d = target - p;
                    let distance = d.length();
                    let wi = d / distance;
                    let (f, pdf) = vertex.eval(wi);
                    if f != Vec3::ZERO {
                        let from = vertex.origin(p, wi);
                        let reach = (distance - 2e-4 * (1.0 + distance)).max(0.0);
                        let tr = self.transmittance(from, wi, reach, time, seed ^ 2, water, CloudSight::Clear, rng);
                        sum += f * emitted * tr * (power_heuristic(pdf_light, pdf) / chosen);
                    }
                }
            }
        }
        sum
    }

    /// Picks a light for `p`: its index and the probability of that choice.
    fn choose_light(&self, p: Vec3, pick: f32) -> Option<(usize, f32)> {
        const MOST: usize = 64;
        let n = self.lights.len();
        if n > MOST {
            let index = ((pick * n as f32) as usize).min(n - 1);
            return Some((index, 1.0 / n as f32));
        }
        let mut weights = [0.0f32; MOST];
        let mut total = 0.0;
        for (weight, light) in weights.iter_mut().zip(&self.lights) {
            *weight = light.importance(p);
            total += *weight;
        }
        if total <= 0.0 {
            return None;
        }
        let mut target = pick * total;
        for (index, &weight) in weights.iter().enumerate().take(n) {
            if target < weight || index == n - 1 {
                return (weight > 0.0).then_some((index, weight / total));
            }
            target -= weight;
        }
        None
    }

    fn light_choice_probability(&self, p: Vec3, index: usize) -> f32 {
        let n = self.lights.len();
        if n > 64 {
            return 1.0 / n as f32;
        }
        let total: f32 = self.lights.iter().map(|l| l.importance(p)).sum();
        if total > 0.0 {
            self.lights[index].importance(p) / total
        } else {
            0.0
        }
    }

    /// The nearest area light the ray strikes on its lit side before `t_max`.
    fn hit_light(&self, o: Vec3, d: Vec3, t_max: f32) -> Option<(usize, f32)> {
        let mut best = None;
        let mut nearest = t_max;
        for (index, light) in self.lights.iter().enumerate() {
            if let LightShape::Area {
                position, u, v, normal, ..
            } = light.shape
            {
                let facing = d.dot(normal);
                if facing >= -1e-6 {
                    continue;
                }
                let t = (position - o).dot(normal) / facing;
                if t <= 1e-4 || t >= nearest {
                    continue;
                }
                let q = o + d * t - position;
                if q.dot(u).abs() <= u.length_squared() && q.dot(v).abs() <= v.length_squared() {
                    nearest = t;
                    best = Some((index, t));
                }
            }
        }
        best
    }

    /// Radiance arriving along a camera ray, and what it saw first.
    pub fn trace(
        &self,
        mut o: Vec3,
        mut d: Vec3,
        time: f32,
        mut water: Option<usize>,
        sampler: &mut Sampler,
    ) -> (Vec3, First) {
        let mut first = First::default();
        let mut first_open = true;
        // After water is seen first, its albedo image shows what the water mirrors or covers,
        // so the denoiser keeps reflections and the bed apart instead of smearing them.
        let mut mirror_open = false;
        let mut seen = Vec3::ZERO; // light the camera sees directly: never clamped
        let mut gathered = Vec3::ZERO;
        let mut throughput = Vec3::ONE;
        // For weighting light found by chance against light sampling at the last vertex.
        let mut last_pdf = f32::INFINITY;
        let mut last_position = o;
        // Light sampling at the last smooth vertex already looked through glass and water.
        let mut counted = false;
        let mut skip_sun = false;
        // Clouds are traced as a medium only where they can be seen sharply: straight from the
        // camera, in mirrors and through glass, and along paths already scattering inside one.
        let mut sees_clouds = true;
        let (mut bounces, mut volume_bounces) = (0u32, 0u32);
        // Light crosses many hairs before it is lost, so fibres are counted apart.
        let (mut strands, mut shells) = (0u32, 0u32);
        // Whether the path has scattered off something matt; skin beyond that is shaded as opaque.
        let mut diffused = false;
        let mut rng = Rng::new(sampler.hash(0x77) as u64);
        let seed = sampler.hash(0x33);
        let has_media =
            self.fog.is_some() || self.clouds.is_some() || !self.volumes.is_empty() || !self.waters.is_empty();

        loop {
            let straight = bounces == 0 && volume_bounces == 0 && strands == 0;
            let add = |seen: &mut Vec3, gathered: &mut Vec3, value: Vec3| {
                if straight {
                    *seen += value;
                } else {
                    *gathered += value;
                }
            };
            let mut hit = Hit::none(f32::MAX);
            self.accel.intersect(
                self.root,
                o,
                d,
                0.0,
                time,
                seed.wrapping_add(bounces + strands),
                false,
                &mut hit,
            );
            let mut water_hit: Option<(usize, Hit)> = None;
            for (index, body) in self.waters.iter().enumerate() {
                let mut h = Hit::none(hit.t.min(water_hit.map_or(f32::MAX, |(_, h)| h.t)));
                if self.accel.intersect(body.root, o, d, 0.0, time, seed, false, &mut h) {
                    water_hit = Some((index, h));
                }
            }
            let mut t_end = water_hit.map_or(hit.t, |(_, h)| h.t);
            let light_hit = self.hit_light(o, d, t_end);
            if let Some((_, t)) = light_hit {
                t_end = t;
            }

            // Media between here and there.
            if has_media {
                // A collision: where, the medium's albedo, what it emits, its phase function's g,
                // and whether direct light at the point is still to be gathered.
                let mut event: Option<(f32, Vec3, Vec3, f32, bool)> = None;
                let mut reach = t_end;
                if let Some(index) = water {
                    let body = &self.waters[index];
                    let t = -ln((1.0 - sampler.next1()).max(1e-12)) / body.sigma;
                    if t < reach {
                        reach = t;
                        let sigma = self.water_extinction(body);
                        // Collisions are drawn at the mean rate; the weight puts the colour back.
                        event = Some((t, body.color * exp3(-(sigma - body.sigma) * t), Vec3::ZERO, 0.6, true));
                    } else {
                        throughput *= exp3(-(self.water_extinction(body) - body.sigma) * t_end.min(1e4));
                    }
                }
                for volume in &self.volumes {
                    if let Some((t, value)) = volume.sample(o, d, reach, &mut rng) {
                        reach = t;
                        event = Some((t, volume.albedo, volume.emission * value, 0.3, true));
                    }
                }
                if water.is_none()
                    && let Some(fog) = &self.fog
                {
                    let (u_within, u_event) = (sampler.next1(), sampler.next1());
                    // Thin fog rarely stops a ray, and when it does the sunlight it scatters is
                    // bright: left to chance, that is a white speck in one pixel in fifty. So the
                    // light fog scatters once towards the eye is gathered on every stretch of
                    // every path, at one point chosen along it and weighted by the fraction the
                    // fog catches.
                    let mut thin = true;
                    if let Some((t, caught)) = fog.sample_within(o, d, reach, u_within) {
                        // Between thin and thick the two ways are mixed by chance, so that no
                        // line shows in the sky where one takes over from the other.
                        let thick = ((caught - FOG_THIN) / FOG_THIN).clamp(0.0, 1.0);
                        thin = thick <= 0.0 || rng.f32() >= thick;
                        let p = o + d * t;
                        let vertex = Vertex::Medium {
                            direction: d,
                            albedo: fog.albedo,
                            g: FOG_G,
                        };
                        // Light scattered more than once is, in thin fog, a small soft addition
                        // that chance would again turn into specks; there it is taken as a
                        // brightening of the first scattering by what a second ray would catch.
                        let again = if thin { fog.scatters_again(p) } else { Vec3::ONE };
                        let weight = throughput * caught;
                        let direct = self.direct(p, &vertex, time, water, weight, sampler, &mut rng);
                        add(&mut seen, &mut gathered, weight * direct * again);
                        if thin {
                            // No collision will be drawn on this stretch, so what the fog takes
                            // from the light behind it is taken here.
                            throughput *= 1.0 - caught;
                        }
                    }
                    // In thick fog chance decides whether the path carries on from inside it, for
                    // light scattered more than once; that happens often enough there to be smooth.
                    if !thin && let Some(t) = fog.sample(o, d, reach, u_event) {
                        reach = t;
                        event = Some((t, fog.albedo, Vec3::ZERO, FOG_G, false));
                    }
                }
                // The cloud layer, where it shows sharply, is looked through on the way: it adds
                // its light and dims what is behind it, and the path carries on.
                if sees_clouds
                    && water.is_none()
                    && let Some(clouds) = &self.clouds
                {
                    let sky = &self.sky;
                    let cloud = clouds.march(o, d, reach, rng.f32(), true, d.dot(sky.sun_direction));
                    if cloud.through < 1.0 {
                        let mut light = sky.sun_radiance * (sky.sun_solid_angle * cloud.sun)
                            + sky.mean * cloud.ambient
                            + sky.overhead * cloud.above;
                        // The air between here and the cloud hazes it like anything else far away.
                        let mut clear = Vec3::ONE;
                        let mut haze = Vec3::ZERO;
                        self.aerial(o, d, cloud.distance, water, &mut clear, |v| haze += v);
                        light = light * clear + haze * (1.0 - cloud.through);
                        add(&mut seen, &mut gathered, throughput * light);
                        throughput *= cloud.through;
                        if cloud.through <= 0.0 {
                            break;
                        }
                    }
                }
                if let Some((t, albedo, emission, g, lit)) = event {
                    if first_open {
                        // The auxiliary images describe the surface behind the haze, not the haze.
                        first_open = false;
                        if let Some((index, h)) = water_hit {
                            let s = self.accel.surface(self.waters[index].root, &h, o, d, time);
                            first = First {
                                normal: s.normal,
                                depth: h.t,
                                position: s.position,
                                object: -2 - index as i32,
                                material: -2,
                                ..First::default()
                            };
                        } else if hit.found() {
                            let s = self.accel.surface(self.root, &hit, o, d, time);
                            let material = &self.materials[s.material as usize];
                            let base = (material.sample(s.object_position, s.position).base_color * s.color)
                                .clamp(Vec3::ZERO, Vec3::ONE);
                            first = First {
                                albedo: base.lerp(Vec3::ONE, material.transmission.clamp(0.0, 1.0)),
                                normal: if s.normal.dot(d) > 0.0 { -s.normal } else { s.normal },
                                depth: hit.t,
                                position: s.position,
                                velocity: s.velocity,
                                object: s.id,
                                material: s.material as i32,
                            };
                        }
                    }
                    self.aerial(o, d, t, water, &mut throughput, |v| add(&mut seen, &mut gathered, v));
                    let p = o + d * t;
                    add(&mut seen, &mut gathered, throughput * emission);
                    if volume_bounces >= self.max_volume_bounces {
                        break;
                    }
                    volume_bounces += 1;
                    let vertex = Vertex::Medium {
                        direction: d,
                        albedo,
                        g,
                    };
                    if lit {
                        let direct = self.direct(p, &vertex, time, water, throughput, sampler, &mut rng);
                        gathered += throughput * direct;
                    }
                    throughput *= albedo;
                    sees_clouds = false;
                    let scattered = sample_hg(d, g, sampler.next2());
                    last_pdf = phase_hg(d.dot(scattered), g);
                    d = scattered;
                    o = p;
                    last_position = p;
                    counted = true;
                    skip_sun = false;
                    if !self.roulette(&mut throughput, bounces + volume_bounces, sampler) {
                        break;
                    }
                    continue;
                }
            }

            let found_surface = hit.found() || water_hit.is_some() || light_hit.is_some();
            if found_surface {
                self.aerial(o, d, t_end, water, &mut throughput, |v| {
                    add(&mut seen, &mut gathered, v)
                });
            }

            // A light in the way.
            if let Some((index, t)) = light_hit {
                let light = &self.lights[index];
                let weight = if last_pdf.is_infinite() {
                    if counted { 0.0 } else { 1.0 }
                } else if let LightShape::Area { normal, area, .. } = light.shape {
                    let pdf_light = (o + d * t).distance_squared(last_position) / ((-d.dot(normal)).max(1e-6) * area)
                        * self.light_choice_probability(last_position, index);
                    power_heuristic(last_pdf, pdf_light)
                } else {
                    0.0
                };
                add(&mut seen, &mut gathered, throughput * light.emission * weight);
                if first_open {
                    first.depth = t;
                    first.albedo = Vec3::ONE;
                }
                break;
            }

            // Nothing: the sky.
            if !found_surface {
                let sky = &self.sky;
                let weight = |pdf_light: f32| {
                    if last_pdf.is_infinite() {
                        if counted { 0.0 } else { 1.0 }
                    } else {
                        power_heuristic(last_pdf, pdf_light)
                    }
                };
                // Where the cloud layer was traced along this ray, the sky behind it is clear;
                // otherwise the clouds are part of the sky's light.
                let seen_sky = if sees_clouds { sky.radiance(d) } else { sky.light(d) };
                let mut radiance = seen_sky * weight(sky.pdf(d));
                if sky.in_sun(d) && !skip_sun {
                    radiance += sky.sun_radiance * weight(1.0 / sky.sun_solid_angle);
                }
                add(&mut seen, &mut gathered, throughput * radiance);
                break;
            }

            // Water.
            if let Some((index, h)) = water_hit {
                let body = &self.waters[index];
                let s = self.accel.surface(body.root, &h, o, d, time);
                let mut normal = if s.geometric_normal.y.abs() > 0.5 {
                    let n = wave_normal(
                        s.position.x,
                        s.position.z,
                        time,
                        body.wave_height,
                        body.wave_length,
                        body.flow,
                        // About what a pixel of a 1000-pixel-wide frame covers of the surface.
                        h.t * 0.001 / d.dot(s.geometric_normal).abs().max(0.05),
                    );
                    if s.geometric_normal.y > 0.0 { n } else { -n }
                } else {
                    s.normal
                };
                let entering = d.dot(s.geometric_normal) < 0.0;
                let mut geometric = s.geometric_normal;
                if !entering {
                    normal = -normal;
                    geometric = -geometric;
                }
                let wo = -d;
                if normal.dot(wo) < 0.02 {
                    normal = (normal + wo * (0.02 - normal.dot(wo))).normalize();
                }
                if first_open {
                    first_open = false;
                    first = First {
                        albedo: Vec3::ONE,
                        normal,
                        depth: h.t,
                        position: s.position,
                        velocity: Vec3::ZERO,
                        object: -2 - index as i32,
                        material: -2,
                    };
                    mirror_open = true;
                }
                if bounces >= self.max_bounces {
                    break;
                }
                bounces += 1;
                let eta = if entering { WATER_IOR } else { 1.0 / WATER_IOR };
                let cos_o = normal.dot(wo);
                let reflectance = fresnel_dielectric(cos_o, eta);
                let frame = Frame::new(normal);
                // The sun's glitter, found by light sampling through a narrow glossy lobe.
                if entering && self.sky.sun_radiance != Vec3::ZERO {
                    let glint = Bsdf {
                        base: Vec3::ONE,
                        alpha: WATER_GLINT,
                        metallic: 1.0,
                        eta,
                        ..Bsdf::default()
                    };
                    let wi = self.sky.sample_sun(sampler.next2());
                    let (f, _) = glint.eval(frame.to_local(wo), frame.to_local(wi));
                    if f != Vec3::ZERO && wi.dot(geometric) > 0.0 {
                        let h = (wo + wi).normalize();
                        let fresnel = fresnel_dielectric(wo.dot(h).abs(), eta);
                        let from = offset(s.position, geometric);
                        let tr = self.transmittance(from, wi, f32::MAX, time, seed, None, CloudSight::Shadow, &mut rng);
                        gathered += throughput * f * fresnel * self.sky.sun_radiance * self.sky.sun_solid_angle * tr;
                    }
                }
                // Seen from the air the mirrored sky is far brighter than the depths, so the
                // reflection is followed more often than its share and weighted down to match.
                let pick = if entering {
                    (4.0 * reflectance / (1.0 + 3.0 * reflectance)).clamp(0.0, 1.0)
                } else {
                    reflectance
                };
                if sampler.next1() < pick {
                    throughput *= reflectance / pick.max(1e-6);
                    d = (normal * (2.0 * cos_o) - wo).normalize();
                    if d.dot(geometric) <= 0.0 {
                        d = (d - geometric * (2.0 * d.dot(geometric))).normalize();
                    }
                    o = offset(s.position, geometric);
                    skip_sun = entering;
                    counted = false;
                } else {
                    throughput *= (1.0 - reflectance) / (1.0 - pick).max(1e-6);
                    let sin2_t = (1.0 - cos_o * cos_o) / (eta * eta);
                    let cos_t = (1.0 - sin2_t).max(0.0).sqrt();
                    d = (normal * (cos_o / eta - cos_t) - wo / eta).normalize();
                    if d.dot(geometric) >= 0.0 {
                        d = (d - geometric * (2.0 * d.dot(geometric))).normalize();
                    }
                    o = offset(s.position, -geometric);
                    water = if entering { Some(index) } else { None };
                    skip_sun = false;
                }
                last_pdf = f32::INFINITY;
                continue;
            }

            // A surface.
            let s = self.accel.surface(self.root, &hit, o, d, time);
            let material = &self.materials[s.material as usize];
            let wo = -d;
            let entering = wo.dot(s.geometric_normal) >= 0.0;
            let (geometric, mut normal) = if entering {
                (s.geometric_normal, s.normal)
            } else {
                (-s.geometric_normal, -s.normal)
            };
            if material.shell {
                // The film of a bubble or a cornea: only its outer side reflects.
                let n = if s.normal.dot(wo) > 0.02 { s.normal } else { geometric };
                let reflectance = if entering {
                    fresnel_dielectric(n.dot(wo).max(0.0), material.ior.max(1.0001))
                } else {
                    0.0
                };
                shells += 1;
                if shells > 24 {
                    break;
                }
                // Seen straight on, half the paths try the reflection, which keeps catchlights clean.
                let chance = if straight && reflectance > 0.0 {
                    0.5
                } else {
                    reflectance
                };
                if sampler.next1() >= chance {
                    throughput *= (1.0 - reflectance) / (1.0 - chance);
                    o = offset(s.position, -geometric);
                    continue;
                }
                if first_open {
                    first_open = false;
                    first = First {
                        albedo: Vec3::ONE,
                        normal: n,
                        depth: hit.t,
                        position: s.position,
                        velocity: s.velocity,
                        object: s.id,
                        material: s.material as i32,
                    };
                }
                if bounces >= self.max_bounces {
                    break;
                }
                bounces += 1;
                throughput *= reflectance / chance;
                d = (n * (2.0 * n.dot(wo)) - wo).normalize();
                o = offset(s.position, geometric);
                last_pdf = f32::INFINITY;
                last_position = s.position;
                counted = false;
                skip_sun = false;
                continue;
            }
            if let (Some(fibre), Some((along, radius))) = (&material.fibre, s.curve) {
                if first_open {
                    first_open = false;
                    first = First {
                        albedo: (material.base_color * s.color).clamp(Vec3::ZERO, Vec3::ONE),
                        // The side of the strand that faces the viewer, not the point that was hit:
                        // the roundness of single hairs is noise to a denoiser.
                        normal: (wo - along * wo.dot(along)).normalize_or(s.normal),
                        depth: hit.t,
                        position: s.position,
                        velocity: s.velocity,
                        object: s.id,
                        material: s.material as i32,
                    };
                }
                if strands >= MAX_STRANDS {
                    break;
                }
                strands += 1;
                let shade = FibreShade::new(fibre, s.color, along, s.normal, wo);
                o = s.position - s.normal * (0.4 * radius);
                gathered += throughput
                    * self.direct(
                        o,
                        &Vertex::Fibre { shade: &shade },
                        time,
                        water,
                        throughput,
                        sampler,
                        &mut rng,
                    );
                let (wi, f, pdf) = shade.sample(sampler.next1(), sampler.next1(), sampler.next2());
                if pdf <= 1e-9 {
                    break;
                }
                throughput *= f / pdf;
                d = wi.normalize();
                last_pdf = pdf;
                last_position = o;
                counted = true;
                sees_clouds = false;
                diffused = true;
                skip_sun = false;
                if !self.roulette(&mut throughput, bounces + volume_bounces + strands, sampler) {
                    break;
                }
                continue;
            }
            let pattern = material.sample(s.object_position, s.position);
            if let Some(layer) = &material.pattern
                && layer.bump != 0.0
            {
                normal = self.bump(material, &s, normal, pattern.height, hit.t);
            }
            if normal.dot(wo) < 0.02 {
                normal = (normal + wo * (0.02 - normal.dot(wo))).normalize();
            }
            let mut base = (pattern.base_color * s.color).clamp(Vec3::ZERO, Vec3::ONE);
            // Ground and stones at the water's edge are wet: darker and smoother.
            let wet = if material.subsurface > 0.0 || material.transmission > 0.0 || s.curve.is_some() {
                0.0
            } else {
                self.wetness(s.position, water)
            };
            base *= 1.0 - WET_DARKENING * wet;
            if mirror_open {
                mirror_open = false;
                first.albedo = base;
            }
            if first_open {
                first_open = false;
                first = First {
                    albedo: base.lerp(Vec3::ONE, material.transmission.clamp(0.0, 1.0)),
                    normal,
                    depth: hit.t,
                    position: s.position,
                    velocity: s.velocity,
                    object: s.id,
                    material: s.material as i32,
                };
            }
            if material.emission != Vec3::ZERO && (entering || material.double_sided) {
                add(&mut seen, &mut gathered, throughput * material.emission);
            }
            if bounces >= self.max_bounces {
                break;
            }
            bounces += 1;
            let ior = material.ior.max(1.0001);
            let roughness = (pattern.roughness * (1.0 - WET_SMOOTHING * wet)).clamp(0.02, 1.0);
            let coat_roughness = material.coat_roughness.clamp(0.02, 1.0);
            let deep = !diffused && s.curve.is_none() && material.scatter_radius.max_element() > 0.0;
            let bsdf = Bsdf {
                base,
                alpha: (roughness * roughness).max(0.002),
                metallic: material.metallic.clamp(0.0, 1.0),
                transmission: material.transmission.clamp(0.0, 1.0),
                eta: if entering { ior } else { 1.0 / ior },
                subsurface: material.subsurface.clamp(0.0, 1.0),
                subsurface_color: material.subsurface_color,
                f0: ((ior - 1.0) / (ior + 1.0)) * ((ior - 1.0) / (ior + 1.0)),
                coat: material.coat.clamp(0.0, 1.0),
                coat_alpha: (coat_roughness * coat_roughness).max(0.002),
                sheen: material.sheen.max(0.0),
                sheen_roughness: material.sheen_roughness.clamp(0.1, 1.0),
                deep,
            };
            let frame = Frame::new(normal);
            let wo_local = frame.to_local(wo);
            if bsdf.has_smooth_lobes() {
                let vertex = Vertex::Surface {
                    frame: &frame,
                    bsdf: &bsdf,
                    wo: wo_local,
                    geometric,
                };
                let direct = self.direct(s.smooth_position, &vertex, time, water, throughput, sampler, &mut rng);
                gathered += throughput * direct;
            }
            let Some(sample) = bsdf.sample(wo_local, sampler.next2(), sampler.next1()) else {
                break;
            };
            throughput *= sample.weight;
            if sample.entered {
                let medium = Medium::new(base, material.scatter_radius);
                // Light that comes out where the skin rests on something, such as an eyelid on the
                // eye, goes straight back in.
                let touch = material.scatter_radius.max_element() * 0.5;
                let mut enter = (s.position, s.geometric_normal, s.normal);
                let mut out = None;
                for _ in 0..12 {
                    let Some((_, (h, from, along), weight)) = walk(
                        &medium,
                        enter.0 - enter.1 * 2e-5,
                        enter.2,
                        128,
                        || rng.f32(),
                        |o, d, far| {
                            self.accel
                                .inside(self.root, &hit, s.material, o, d, far, time)
                                .map(|h| (h.t, (h, o, d)))
                        },
                    ) else {
                        break;
                    };
                    throughput *= weight;
                    let leaves = self.accel.surface(self.root, &h, from, along, time);
                    let n = leaves.geometric_normal;
                    let start = offset(leaves.position, n);
                    let mut next = Hit::none(touch);
                    let touching = self
                        .accel
                        .intersect(self.root, start, n, 0.0, time, 0, false, &mut next)
                        && self.accel.surface(self.root, &next, start, n, time).curve.is_none();
                    if !touching {
                        out = Some(leaves);
                        break;
                    }
                    enter = (leaves.position, n, leaves.normal);
                }
                let Some(s) = out else {
                    break;
                };
                let frame = Frame::new(s.normal);
                let bsdf = Bsdf::default();
                let vertex = Vertex::Surface {
                    frame: &frame,
                    bsdf: &bsdf,
                    wo: Vec3::Z,
                    geometric: s.geometric_normal,
                };
                let direct = self.direct(s.smooth_position, &vertex, time, water, throughput, sampler, &mut rng);
                gathered += throughput * direct;
                let Some(sample) = bsdf.sample(Vec3::Z, sampler.next2(), 1.0) else {
                    break;
                };
                d = frame.to_world(sample.wi).normalize();
                if d.dot(s.geometric_normal) <= 0.0 {
                    break;
                }
                o = offset(s.smooth_position, s.geometric_normal);
                last_position = s.position;
                last_pdf = sample.pdf;
                counted = true;
                sees_clouds = false;
                diffused = true;
                skip_sun = false;
                if !self.roulette(&mut throughput, bounces + volume_bounces, sampler) {
                    break;
                }
                continue;
            }
            d = frame.to_world(sample.wi).normalize();
            let side = if d.dot(geometric) >= 0.0 { geometric } else { -geometric };
            // Reflections leave from the smooth surface too; rays going through start at the real one.
            o = offset(
                if sample.wi.z > 0.0 {
                    s.smooth_position
                } else {
                    s.position
                },
                side,
            );
            last_position = s.position;
            if sample.delta {
                last_pdf = f32::INFINITY;
                // Light sampling sees straight through glass, so a path that only refracts adds nothing new.
                counted = counted && sample.refracted;
            } else {
                last_pdf = sample.pdf;
                counted = true;
                sees_clouds = false;
                diffused |= roughness > 0.3 || sample.wi.z < 0.0;
            }
            skip_sun = false;
            if !self.roulette(&mut throughput, bounces + volume_bounces, sampler) {
                break;
            }
        }
        if self.clamp > 0.0 {
            let peak = gathered.max_element();
            if peak > self.clamp {
                gathered *= self.clamp / peak;
            }
        }
        let total = seen + gathered;
        (
            if total.is_finite() {
                total.max(Vec3::ZERO)
            } else {
                Vec3::ZERO
            },
            first,
        )
    }

    /// Ends weak paths at random, keeping the average.
    fn roulette(&self, throughput: &mut Vec3, depth: u32, sampler: &mut Sampler) -> bool {
        if depth < 3 {
            return throughput.max_element() > 0.0;
        }
        let keep = throughput.max_element().clamp(0.0, 0.97);
        if keep <= 0.0 || sampler.next1() >= keep {
            return false;
        }
        *throughput /= keep;
        true
    }

    /// Clear-air haze over a stretch of path: dims what is behind and adds the horizon's glow.
    fn aerial(&self, o: Vec3, d: Vec3, t: f32, water: Option<usize>, throughput: &mut Vec3, mut add: impl FnMut(Vec3)) {
        if water.is_some() || self.sky.haze == Vec3::ZERO || t < 20.0 {
            return;
        }
        // Air thins with height; take it at the middle of the stretch.
        let height = (o.y + d.y * t * 0.5).max(0.0);
        let tr = exp3(-self.sky.haze * (t.min(2e5) * exp(-height / 6000.0)));
        let level = Vec3::new(d.x, d.y.max(0.0) * 0.15 + 0.015, d.z).normalize();
        add(*throughput * (Vec3::ONE - tr) * self.sky.radiance(level));
        *throughput *= tr;
    }

    /// The shading normal tilted by the slope of the material's bump height.
    fn bump(&self, material: &Material, s: &Surface, normal: Vec3, height: f32, distance: f32) -> Vec3 {
        let step = (distance * self.pixel * 0.5).max(3e-5);
        let (t, b) = basis(normal);
        let to_object = s.to_world.inverse();
        let slope = |axis: Vec3| {
            let moved = material.sample(s.object_position + to_object * (axis * step), s.position + axis * step);
            (moved.height - height) / step
        };
        (normal - t * slope(t) - b * slope(b)).normalize_or(normal)
    }
}
