//! Wind: a keyed wind field with travelling gusts, and the bending of
//! plants in it.
//!
//! Everything is a function of time. Wind speed, direction, gustiness and
//! turbulence are keyed channels; gusts are noise carried downwind by the
//! integral of the speed, so the field at any second needs no stepping.
//!
//! A tree from `tree_grow` carries a rig: every limb is a joint that bends
//! about its base like a cantilever. A limb's bend has a steady part, the
//! drag of the wind it met a moment ago (thin, long limbs bend most and
//! saturate as they streamline), and a resonant part: sway at the limb's
//! own natural frequency, which rises from a fraction of a hertz for the
//! trunk to several hertz for twigs, driven by gusts and turbulence. Bends
//! add up from trunk to twig, and leaf clusters flutter on top.
//!
//! The pose is evaluated at the frame and a shutter later, and the
//! difference is written as velocity: `v` on points (metres per second),
//! and `v` and `w` on instances (`w` is angular velocity in radians per
//! second about the instance's origin), for motion blur.

use super::par_map;
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::sync::Arc;
use wurld_core::hash::rand01;
use wurld_core::math::{atan2, cos, pow, sin};
use wurld_core::noise::{perlin2, perlin3};
use wurld_core::{AttribClass, Geometry, Instances, Mat4, Quat, Vec2, Vec3, names};

/// A scalar keyed over time: `"6"`, or `"0:2 4:14 9:5"` (seconds:value),
/// linear between keys and held outside them.
#[derive(Clone, Debug, PartialEq)]
pub struct Keys(Vec<(f32, f32)>);

impl Keys {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut keys = Vec::new();
        for word in text
            .split(|c: char| c.is_whitespace() || c == ';' || c == ',')
            .filter(|w| !w.is_empty())
        {
            let bad =
                || format!("`{word}` is not a key; write a number, or keys as `seconds:value`, such as `0:3 5:16`");
            let (time, value) = match word.split_once(':') {
                Some((t, v)) => (
                    t.parse::<f32>().map_err(|_| bad())?,
                    v.parse::<f32>().map_err(|_| bad())?,
                ),
                None => (0.0, word.parse::<f32>().map_err(|_| bad())?),
            };
            if !time.is_finite() || !value.is_finite() {
                return Err(bad());
            }
            if keys.last().is_some_and(|&(last, _)| time <= last) {
                return Err(format!("the key `{word}` is not later than the key before it"));
            }
            keys.push((time, value));
        }
        if keys.is_empty() {
            return Err("a wind channel needs a number or keys".into());
        }
        Ok(Self(keys))
    }

    #[cfg(test)]
    fn constant(value: f32) -> Self {
        Self(vec![(0.0, value)])
    }

    pub fn at(&self, t: f32) -> f32 {
        let k = &self.0;
        if t <= k[0].0 {
            return k[0].1;
        }
        for pair in k.windows(2) {
            if t <= pair[1].0 {
                let u = (t - pair[0].0) / (pair[1].0 - pair[0].0);
                return pair[0].1 + (pair[1].1 - pair[0].1) * u;
            }
        }
        k[k.len() - 1].1
    }

    /// The integral of the channel from 0 to `t`.
    pub fn integral(&self, t: f32) -> f32 {
        let k = &self.0;
        let before = |t: f32| -> f32 {
            // Integral from the first key to `t` (negative before it).
            if t <= k[0].0 {
                return (t - k[0].0) * k[0].1;
            }
            let mut sum = 0.0;
            for pair in k.windows(2) {
                let end = t.min(pair[1].0);
                if end <= pair[0].0 {
                    break;
                }
                let u = (end - pair[0].0) / (pair[1].0 - pair[0].0);
                let value = pair[0].1 + (pair[1].1 - pair[0].1) * u;
                sum += 0.5 * (pair[0].1 + value) * (end - pair[0].0);
            }
            let last = k[k.len() - 1];
            sum + (t - last.0).max(0.0) * last.1
        };
        before(t) - before(0.0)
    }
}

/// The wind over a landscape.
#[derive(Clone, Debug)]
pub struct Wind {
    /// Mean speed in metres per second.
    pub speed: Keys,
    /// Compass bearing the wind blows towards, in degrees.
    pub direction: Keys,
    /// 0 is steady; 1 swings between lulls and gusts of twice the mean.
    pub gustiness: Keys,
    /// 0 is smooth flow; 1 is rough, with eddies a few metres across.
    pub turbulence: Keys,
    /// Distance between gusts, in metres.
    pub gust_size: f32,
    pub seed: u32,
}

/// Hyperbolic tangent through the shared `exp`, so it is the same on every target.
fn tanh(x: f32) -> f32 {
    let e = wurld_core::math::exp(2.0 * x.clamp(-20.0, 20.0));
    (e - 1.0) / (e + 1.0)
}

fn bearing(degrees: f32) -> Vec3 {
    let r = degrees.to_radians();
    Vec3::new(sin(r), 0.0, -cos(r))
}

impl Wind {
    pub fn heading(&self, t: f32) -> Vec3 {
        bearing(self.direction.at(t))
    }

    /// The wind at a point and time, in metres per second.
    pub fn at(&self, x: Vec3, t: f32) -> Vec3 {
        let dir = self.heading(t);
        let speed = self.speed.at(t).max(0.0);
        // Gusts ride the wind a little slower than the air itself.
        let carried = dir * (self.speed.integral(t) * 0.7);
        let q = (x - carried) / self.gust_size.max(0.1);
        let big = perlin3(Vec3::new(q.x, t * 0.05, q.z), self.seed);
        let mid = perlin3(Vec3::new(q.x * 2.9, t * 0.14, q.z * 2.9), self.seed ^ 0xa511_e9b3);
        let gust = (1.0 + self.gustiness.at(t) * (1.1 * big + 0.5 * mid)).max(0.05);
        let rough = self.turbulence.at(t);
        let e = (x - carried) * 0.3;
        let eddy = perlin3(Vec3::new(e.x, e.y + t * 0.7, e.z), self.seed ^ 0x51ed);
        let veer = perlin3(Vec3::new(e.z * 0.6, t * 0.45, e.x * 0.6), self.seed ^ 0x7e57) * rough * 0.6;
        let across = Vec3::new(-dir.z, 0.0, dir.x);
        // Wind slows towards the ground.
        let profile = pow(x.y.max(0.05) / 10.0, 0.16).clamp(0.45, 1.3);
        (dir * cos(veer) + across * sin(veer)) * (speed * gust * profile * (1.0 + 0.35 * rough * eddy))
    }
}

/// Where a piece of geometry stands in the wind.
#[derive(Clone, Copy)]
struct Env<'a> {
    wind: &'a Wind,
    /// World position of the geometry's origin.
    origin: Vec3,
    /// Turn about Y from the geometry's frame to the world's.
    yaw: f32,
    strength: f32,
    flutter: f32,
    /// Offsets the resonant sway, so copies do not move as one.
    phase: f32,
}

impl Env<'_> {
    fn local(&self, x: Vec3, t: f32) -> Vec3 {
        let turn = Quat::from_rotation_y(self.yaw);
        turn.inverse() * self.wind.at(self.origin + turn * x, t)
    }
}

/// Smooth noise over time, about -1 to 1, with most of its energy near one
/// cycle per unit.
fn sway(t: f32, lane: f32) -> f32 {
    perlin2(Vec2::new(t * 2.0, lane), 0x5eed) * 1.6
}

struct Joint {
    pivot: Vec3,
    tip: Vec3,
    parent: i32,
    attach: f32,
    frequency: f32,
    compliance: f32,
    phase: f32,
}

#[derive(Clone, Copy)]
struct Pose {
    /// Where the pivot is now.
    c: Vec3,
    /// Rotation inherited from the limbs below.
    b: Quat,
    /// This joint's bend at its tip, as a scaled axis in the tree's frame.
    rv: Vec3,
    pivot: Vec3,
    /// The wind this joint feels.
    wind: Vec3,
}

impl Pose {
    const REST: Pose = Pose {
        c: Vec3::ZERO,
        b: Quat::IDENTITY,
        rv: Vec3::ZERO,
        pivot: Vec3::ZERO,
        wind: Vec3::ZERO,
    };

    /// Rotation of the limb at `u` along it: bend builds up from the base.
    fn frame(&self, u: f32) -> Quat {
        Quat::from_scaled_axis(self.rv * (2.0 * u - u * u)) * self.b
    }

    /// Where a point of the limb at `u` along it now is.
    fn place(&self, u: f32, rest: Vec3) -> Vec3 {
        self.c + Quat::from_scaled_axis(self.rv * (u - u * u / 3.0)) * (self.b * (rest - self.pivot))
    }
}

fn read_rig(geo: &Geometry) -> Option<(usize, Vec<Joint>)> {
    let detail = geo.attribs(AttribClass::Detail);
    let first = *detail.get::<i32>("wind_first")?.first()? as usize;
    let count = *detail.get::<i32>("wind_joints")?.first()? as usize;
    let points = geo.points();
    let (owner, flex, data) = (
        points.get::<i32>("wind_joint")?,
        points.get::<f32>("flex")?,
        points.get::<Vec3>("wind_data")?,
    );
    let p = geo.positions();
    if count == 0 || first + count * 2 > p.len() {
        return None;
    }
    Some((
        first,
        (0..count)
            .map(|j| {
                let b = first + 2 * j;
                Joint {
                    pivot: p[b],
                    tip: p[b + 1],
                    parent: owner[b],
                    attach: flex[b],
                    frequency: data[b].x,
                    compliance: data[b].y,
                    phase: data[b].z,
                }
            })
            .collect(),
    ))
}

/// The pose of every joint at a time.
fn pose_rig(joints: &[Joint], env: &Env, t: f32) -> Vec<Pose> {
    let mut poses: Vec<Pose> = Vec::with_capacity(joints.len());
    let rough = env.wind.turbulence.at(t);
    let gusty = env.wind.gustiness.at(t);
    for joint in joints {
        let (c, b) = match joint.parent {
            parent if parent >= 0 && (parent as usize) < poses.len() => {
                let p = &poses[parent as usize];
                (p.place(joint.attach, joint.pivot), p.frame(joint.attach))
            }
            _ => (joint.pivot, Quat::IDENTITY),
        };
        let rest = joint.tip - joint.pivot;
        let d = (b * rest).normalize_or(Vec3::Y);
        // A limb answers the wind of a moment ago: the slower its own
        // rhythm, the longer the moment.
        let lag = 0.22 / joint.frequency.max(0.05);
        let feel = joint.pivot + rest * 0.7;
        let w = 0.6 * env.local(feel, t - lag) + 0.4 * env.local(feel, t - 2.6 * lag);
        let speed = w.length();
        let mut rv = Vec3::ZERO;
        if speed > 1e-4 {
            let push = w / speed;
            let side = d.cross(push);
            let gain = joint.compliance * env.strength * speed * speed;
            let clock = t * joint.frequency + joint.phase + env.phase;
            let lively = gain * (0.22 + 0.5 * gusty + 0.9 * rough);
            rv = side * (gain + lively * sway(clock, 1.0))
                + d.cross(side).normalize_or_zero() * (0.6 * lively * sway(clock * 1.13, 7.0))
                + d * (0.5 * lively * sway(clock * 0.9, 13.0));
            // Streamlining: a limb cannot bend much past pointing downwind.
            let angle = rv.length();
            if angle > 1e-6 {
                let most = 0.85;
                rv *= most * tanh(angle / most) / angle;
            }
        }
        poses.push(Pose {
            c,
            b,
            rv,
            pivot: joint.pivot,
            wind: w,
        });
    }
    poses
}

fn chunked<R: Send>(count: usize, f: impl Fn(std::ops::Range<usize>) -> Vec<R> + Sync) -> Vec<R> {
    const CHUNK: usize = 16_384;
    let ranges: Vec<std::ops::Range<usize>> = (0..count.div_ceil(CHUNK))
        .map(|i| i * CHUNK..((i + 1) * CHUNK).min(count))
        .collect();
    par_map(&ranges, |_, range| f(range.clone()))
        .into_iter()
        .flatten()
        .collect()
}

struct Options {
    /// Seconds between the two poses that velocity is measured over. 0 writes none.
    shutter: f32,
    variants: usize,
    lean: f32,
}

/// Bends a rigged tree: its points, and the leaf clusters instanced on it.
fn bend_rig(geo: &Geometry, first: usize, joints: &[Joint], env: &Env, t: f32, opts: &Options) -> Geometry {
    let mut out = geo.clone();
    let rest = geo.positions();
    let owner = geo.points().get::<i32>("wind_joint").expect("a rig has owners");
    let flex = geo.points().get::<f32>("flex").expect("a rig has weights");
    let h = opts.shutter;
    let now = pose_rig(joints, env, t);
    let later = (h > 0.0).then(|| pose_rig(joints, env, t + h));
    let pose_of = |poses: &[Pose], j: i32| -> Pose {
        if j >= 0 && (j as usize) < poses.len() {
            poses[j as usize]
        } else {
            Pose::REST
        }
    };
    let moved: Vec<(Vec3, Vec3)> = chunked(first, |range| {
        range
            .map(|i| {
                let j = owner[i];
                if j < 0 {
                    return (rest[i], Vec3::ZERO);
                }
                let a = pose_of(&now, j).place(flex[i], rest[i]);
                let v = later
                    .as_ref()
                    .map_or(Vec3::ZERO, |l| (pose_of(l, j).place(flex[i], rest[i]) - a) / h);
                (a, v)
            })
            .collect()
    });
    {
        let p = out.positions_mut();
        for (i, &(a, _)) in moved.iter().enumerate() {
            p[i] = a;
        }
    }
    if h > 0.0 {
        let mut v = vec![Vec3::ZERO; rest.len()];
        for (i, &(_, velocity)) in moved.iter().enumerate() {
            v[i] = velocity;
        }
        out.points_mut().set(names::V, v).expect("one velocity per point");
    }
    drop(moved);

    // Leaf clusters ride their limb and flutter.
    let instances = &geo.instances;
    if let (Some(owners), Some(weights)) = (
        instances.attribs.get::<i32>("wind_joint"),
        instances.attribs.get::<f32>("flex"),
    ) {
        let ids = instances.attribs.get::<i32>(names::ID);
        let transforms = instances.transforms();
        let pose_leaf = |poses: &[Pose], i: usize, time: f32| -> (Vec3, Quat) {
            let m = &transforms[i];
            let origin = m.w_axis.truncate();
            let pose = pose_of(poses, owners[i]);
            let u = weights[i];
            let id = ids.map_or(i as i32, |ids| ids[i]) as u32;
            let speed = pose.wind.length();
            // Flutter: quick, small turns, livelier in rough air.
            let rate = 4.5 + 5.0 * rand01(0xf1a7, id);
            let lane = rand01(0xf1a8, id) * 97.0;
            let size = env.flutter * (0.02 * speed * (0.5 + env.wind.turbulence.at(time))).min(0.55);
            let shake = Vec3::new(
                sway(time * rate + env.phase, lane),
                sway(time * rate * 0.83 + env.phase, lane + 31.0),
                sway(time * rate * 1.21 + env.phase, lane + 59.0),
            ) * size;
            // In a gale the whole spray streams downwind.
            let along = m.y_axis.truncate().normalize_or(Vec3::Y);
            let stream = if speed > 1e-3 {
                along.cross(pose.wind / speed) * (env.flutter * 0.9 * tanh(speed * speed / 260.0))
            } else {
                Vec3::ZERO
            };
            let turn = pose.frame(u) * Quat::from_scaled_axis(shake + stream);
            (pose.place(u, origin), turn)
        };
        let posed: Vec<(Mat4, Vec3, Vec3)> = chunked(instances.len(), |range| {
            range
                .map(|i| {
                    let m = transforms[i];
                    let origin = m.w_axis.truncate();
                    let (at, turn) = pose_leaf(&now, i, t);
                    let matrix = Mat4::from_rotation_translation(turn, at) * Mat4::from_translation(-origin) * m;
                    let (v, w) = match &later {
                        Some(l) => {
                            let (at2, turn2) = pose_leaf(l, i, t + h);
                            ((at2 - at) / h, (turn2 * turn.inverse()).to_scaled_axis() / h)
                        }
                        None => (Vec3::ZERO, Vec3::ZERO),
                    };
                    (matrix, v, w)
                })
                .collect()
        });
        out.instances = with_transforms(instances, None, posed.iter().map(|p| p.0).collect());
        if h > 0.0 {
            let attribs = &mut out.instances.attribs;
            attribs
                .set(names::V, posed.iter().map(|p| p.1).collect::<Vec<_>>())
                .expect("one velocity per instance");
            attribs
                .set(names::W, posed.iter().map(|p| p.2).collect::<Vec<_>>())
                .expect("one spin per instance");
        }
    }
    out
}

/// The same instances with new transforms and, optionally, prototypes.
fn with_transforms(
    instances: &Instances,
    prototypes: Option<(Vec<Arc<Geometry>>, Vec<u32>)>,
    transforms: Vec<Mat4>,
) -> Instances {
    let mut out = Instances::default();
    let ids = match prototypes {
        Some((prototypes, ids)) => {
            let map: Vec<u32> = prototypes.into_iter().map(|p| out.add_prototype(p)).collect();
            ids.into_iter().map(|i| map[i as usize]).collect::<Vec<u32>>()
        }
        None => {
            let map: Vec<u32> = instances
                .prototypes()
                .iter()
                .map(|p| out.add_prototype(p.clone()))
                .collect();
            instances.prototype_ids().iter().map(|&i| map[i as usize]).collect()
        }
    };
    out.extend(ids.into_iter().zip(transforms));
    out.attribs = instances.attribs.clone();
    out
}

/// Bends loose geometry by its `flex` attribute (or by height without one):
/// grass, flowers, reeds, flags.
fn bend_flex(geo: &Geometry, env: &Env, t: f32, opts: &Options) -> Geometry {
    let mut out = geo.clone();
    let bounds = geo.bounds();
    let height = bounds.size().y.max(1e-3);
    let flex = geo.points().get::<f32>("flex");
    let rest = geo.positions();
    let h = opts.shutter;
    let at = |i: usize, time: f32| -> Vec3 {
        let p = rest[i];
        let f = match flex {
            Some(flex) => flex[i],
            None => {
                let y = ((p.y - bounds.min.y) / height).clamp(0.0, 1.0);
                y * y
            }
        };
        if f <= 0.0 {
            return p;
        }
        // The blade's foot feels the wind; its tip shows it.
        let foot = Vec3::new(p.x, bounds.min.y + 0.3 * height, p.z);
        let w = env.local(foot, time - 0.08);
        let speed = w.length();
        if speed < 1e-4 {
            return p;
        }
        let reach = (f * height).max(0.03);
        let lean = 0.9 * tanh(env.strength * speed * speed / 90.0);
        let lane = p.x * 3.1 + p.z * 2.3;
        let quick = sway(time * 3.4 + env.phase, lane) * (0.25 + 0.6 * env.wind.turbulence.at(time));
        let angle = lean * (1.0 + quick * env.flutter);
        let across = Vec3::new(-w.z, 0.0, w.x) / speed;
        let push = (w / speed) * (sin(angle) * reach)
            + across * (sway(time * 4.1 + env.phase, lane + 9.0) * 0.25 * env.flutter * lean * reach);
        p + push * f - Vec3::Y * ((1.0 - cos(angle)) * reach * f)
    };
    let moved: Vec<(Vec3, Vec3)> = chunked(rest.len(), |range| {
        range
            .map(|i| {
                let a = at(i, t);
                let v = if h > 0.0 { (at(i, t + h) - a) / h } else { Vec3::ZERO };
                (a, v)
            })
            .collect()
    });
    *out.positions_mut() = moved.iter().map(|m| m.0).collect();
    if h > 0.0 {
        out.points_mut()
            .set(names::V, moved.iter().map(|m| m.1).collect::<Vec<_>>())
            .expect("one velocity per point");
    }
    out
}

fn has_rig(geo: &Geometry) -> bool {
    geo.attribs(AttribClass::Detail).has("wind_joints")
}

/// Whether anything in the geometry or below it answers to the wind by
/// bending itself, rather than just leaning.
fn rigged_below(geo: &Geometry) -> bool {
    has_rig(geo) || geo.instances.prototypes().iter().any(|p| rigged_below(p))
}

type Cache = BTreeMap<(usize, u8, u8), Arc<Geometry>>;

const BINS: usize = 6;

/// Applies the wind to a geometry and everything instanced in it.
fn blow(geo: &Geometry, env: &Env, t: f32, opts: &Options, cache: &mut Cache) -> Geometry {
    if let Some((first, joints)) = read_rig(geo) {
        return bend_rig(geo, first, &joints, env, t, opts);
    }
    let mut out = if geo.num_prims() > 0 && geo.num_points() > 0 {
        bend_flex(geo, env, t, opts)
    } else {
        geo.clone()
    };
    let instances = &geo.instances;
    if instances.is_empty() {
        return out;
    }
    // Packed plants. Rigged ones are bent in a handful of variants (by
    // phase, and by how they are turned to the wind) that the instances
    // share; everything leans about its base with the gust passing over it.
    let h = opts.shutter;
    let ids = instances.attribs.get::<i32>(names::ID);
    let world = Quat::from_rotation_y(env.yaw);
    let heading = |time: f32| world.inverse() * env.wind.heading(time);
    let rigged: Vec<bool> = instances.prototypes().iter().map(|p| rigged_below(p)).collect();
    let mut prototypes: Vec<Arc<Geometry>> = Vec::new();
    let mut slots: BTreeMap<(u32, u8, u8), u32> = BTreeMap::new();
    let mut chosen = Vec::with_capacity(instances.len());
    let mut transforms = Vec::with_capacity(instances.len());
    let (mut velocities, mut spins) = (Vec::new(), Vec::new());
    let variants = opts.variants.clamp(1, 16);
    for (i, (m, &prototype)) in instances.transforms().iter().zip(instances.prototype_ids()).enumerate() {
        let id = ids.map_or(i as i32, |ids| ids[i]) as u32;
        let base = m.w_axis.truncate();
        let is_rigged = rigged[prototype as usize];
        let (variant, bin) = if is_rigged {
            // How the copy is turned decides which way the wind crosses it.
            let x = m.x_axis.truncate();
            let turned = atan2(-x.z, x.x);
            let d = heading(t);
            let from = (atan2(-d.z, d.x) - turned).rem_euclid(TAU);
            (
                (id % variants as u32) as u8,
                ((from / TAU * BINS as f32).round() as usize % BINS) as u8,
            )
        } else {
            (0, 0)
        };
        let slot = *slots.entry((prototype, variant, bin)).or_insert_with(|| {
            let source = &instances.prototypes()[prototype as usize];
            let made = if is_rigged {
                let key = (Arc::as_ptr(source) as usize, variant, bin);
                cache
                    .entry(key)
                    .or_insert_with(|| {
                        // Stand the variant somewhere of its own in the field,
                        // turned so the wind crosses it as it crosses its copies.
                        let across = Vec3::new(-env.wind.heading(t).z, 0.0, env.wind.heading(t).x);
                        let variant_env = Env {
                            origin: across * (4000.0 + 173.0 * variant as f32),
                            yaw: atan2(-env.wind.heading(t).z, env.wind.heading(t).x) - bin as f32 / BINS as f32 * TAU,
                            phase: env.phase + variant as f32 * 5.7,
                            ..*env
                        };
                        Arc::new(blow(source, &variant_env, t, opts, &mut Cache::new()))
                    })
                    .clone()
            } else {
                source.clone()
            };
            prototypes.push(made);
            prototypes.len() as u32 - 1
        });
        chosen.push(slot);
        // The lean of the whole copy about its base.
        let lean_at = |time: f32| -> Quat {
            let w = env.local(base + Vec3::Y * 1.5, time - 0.15);
            let speed = w.length();
            if speed < 1e-4 || opts.lean <= 0.0 {
                return Quat::IDENTITY;
            }
            let lane = rand01(0x1ea4, id) * 53.0;
            let angle = if is_rigged {
                // Trees bend within themselves; the copy only nods with the gust.
                let mean = env.wind.speed.at(time);
                0.02 * opts.lean * tanh((speed * speed - mean * mean) / 120.0)
            } else {
                opts.lean
                    * 0.75
                    * tanh(env.strength * speed * speed / 110.0)
                    * (1.0
                        + env.flutter
                            * (0.2 + 0.5 * env.wind.turbulence.at(time))
                            * sway(time * (2.6 + 1.5 * rand01(0x1ea5, id)) + env.phase, lane))
            };
            let axis = Vec3::Y.cross(w / speed).normalize_or(Vec3::X);
            let twist = if is_rigged {
                0.0
            } else {
                0.25 * angle * env.flutter * sway(time * 3.7 + env.phase, lane + 5.0)
            };
            Quat::from_axis_angle(axis, angle) * Quat::from_rotation_y(twist)
        };
        let now = lean_at(t);
        transforms.push(Mat4::from_rotation_translation(now, base) * Mat4::from_translation(-base) * *m);
        if h > 0.0 {
            velocities.push(Vec3::ZERO);
            spins.push((lean_at(t + h) * now.inverse()).to_scaled_axis() / h);
        }
    }
    out.instances = with_transforms(instances, Some((prototypes, chosen)), transforms);
    if h > 0.0 {
        let attribs = &mut out.instances.attribs;
        attribs.set(names::V, velocities).expect("one velocity per instance");
        attribs.set(names::W, spins).expect("one spin per instance");
    }
    out
}

/// What the `wind` node needs besides the field.
pub struct Blow {
    pub time: f32,
    pub strength: f32,
    pub flutter: f32,
    pub lean: f32,
    pub variants: usize,
    pub shutter: f32,
}

/// Applies the wind to geometry: rigged trees bend limb by limb, loose
/// plants by their `flex`, packed copies lean, all with velocities.
pub fn apply(geo: &Geometry, wind: &Wind, b: &Blow) -> Geometry {
    let env = Env {
        wind,
        origin: Vec3::ZERO,
        yaw: 0.0,
        strength: b.strength,
        flutter: b.flutter,
        phase: 0.0,
    };
    let opts = Options {
        shutter: b.shutter.max(0.0),
        variants: b.variants,
        lean: b.lean,
    };
    blow(geo, &env, b.time, &opts, &mut Cache::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_parse_interpolate_and_integrate() {
        let k = Keys::parse("0:2 4:10 6:10").unwrap();
        assert_eq!(k.at(-1.0), 2.0);
        assert_eq!(k.at(2.0), 6.0);
        assert_eq!(k.at(9.0), 10.0);
        assert!((k.integral(4.0) - 24.0).abs() < 1e-4);
        assert!((k.integral(8.0) - (24.0 + 20.0 + 20.0)).abs() < 1e-4);
        assert_eq!(Keys::parse("7.5").unwrap().at(3.0), 7.5);
        assert!((Keys::parse("3").unwrap().integral(2.0) - 6.0).abs() < 1e-5);
        assert!(Keys::parse("0:1 0:2").is_err());
        assert!(Keys::parse("fast").unwrap_err().contains("seconds:value"));
    }

    fn field() -> Wind {
        Wind {
            speed: Keys::parse("0:2 5:16").unwrap(),
            direction: Keys::constant(90.0),
            gustiness: Keys::constant(0.6),
            turbulence: Keys::constant(0.5),
            gust_size: 30.0,
            seed: 1,
        }
    }

    #[test]
    fn the_field_blows_downwind_follows_its_keys_and_gusts_travel() {
        let wind = field();
        let mut calm = 0.0;
        let mut storm = 0.0;
        for i in 0..200 {
            let x = Vec3::new(i as f32 * 3.7, 8.0, (i * 7 % 13) as f32);
            let (a, b) = (wind.at(x, 0.0), wind.at(x, 6.0));
            assert!(a.x > 0.0 && b.x > 0.0, "the wind blows east");
            calm += a.length();
            storm += b.length();
        }
        assert!((calm / 200.0 - 2.0).abs() < 0.6, "calm {}", calm / 200.0);
        assert!((storm / 200.0 - 16.0).abs() < 4.0, "storm {}", storm / 200.0);
        // A steady wind carries its gusts along: the pattern a second later
        // is the old one moved downwind.
        let steady = Wind {
            speed: Keys::constant(10.0),
            turbulence: Keys::constant(0.0),
            ..field()
        };
        let mut moved = 0.0;
        let mut still = 0.0;
        for i in 0..200 {
            let x = Vec3::new(i as f32 * 5.3, 10.0, i as f32 * 1.7);
            let before = steady.at(x, 3.0).length();
            moved += (steady.at(x + Vec3::X * 7.0, 4.0).length() - before).abs();
            still += (steady.at(x, 4.0).length() - before).abs();
        }
        assert!(moved < still * 0.6, "moved {moved} still {still}");
        // Near the ground the wind is slower.
        assert!(steady.at(Vec3::new(0.0, 0.2, 0.0), 1.0).length() < steady.at(Vec3::new(0.0, 15.0, 0.0), 1.0).length());
    }
}
