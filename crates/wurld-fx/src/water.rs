//! Water disturbed: rings spreading on a surface, and the spray of a splash.
//! Both are functions of time and need no simulation.

use crate::particles::{material_input, set_material};
use crate::sim::{cone, time_param};
use std::sync::Arc;
use wurld_core::hash::{mix32, rand01};
use wurld_core::math::{cos, exp};
use wurld_core::{Geometry, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// How rings look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RippleSettings {
    /// Height of a fresh ring in metres.
    pub amplitude: f32,
    /// Distance between crests in metres.
    pub wavelength: f32,
    /// Speed rings spread at, in metres per second.
    pub speed: f32,
    /// Seconds a ring lasts.
    pub life: f32,
}

impl Default for RippleSettings {
    fn default() -> Self {
        Self {
            amplitude: 0.02,
            wavelength: 0.3,
            speed: 0.6,
            life: 4.0,
        }
    }
}

/// A place and time something touched the water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub position: Vec3,
    pub time: f32,
    /// Scales the height of its rings.
    pub strength: f32,
}

/// Height of the water at `p` and `time` from the drops' rings: a short
/// train of crests travelling outwards from each drop, lower as the ring
/// grows and as it ages.
pub fn ripple_height(p: Vec3, time: f32, drops: &[Drop], settings: &RippleSettings) -> f32 {
    let wavelength = settings.wavelength.max(1e-3);
    let mut height = 0.0;
    for drop in drops {
        let age = time - drop.time;
        if age <= 0.0 || age >= settings.life {
            continue;
        }
        let r = (p - drop.position).truncate_y().length();
        let front = settings.speed * age;
        // Behind the front: the train of crests, a few wavelengths long.
        let behind = (r - front) / wavelength;
        if !(-4.0..1.0).contains(&behind) {
            continue;
        }
        let train = exp(-(behind + 1.0) * (behind + 1.0) / 2.5);
        let fade = (1.0 - age / settings.life) * (1.0 - age / settings.life);
        let spread = 1.0 / (1.0 + r / wavelength * 0.35);
        height += drop.strength * settings.amplitude * train * fade * spread * cos(std::f32::consts::TAU * behind);
    }
    height
}

trait Level {
    fn truncate_y(self) -> Vec3;
}

impl Level for Vec3 {
    fn truncate_y(self) -> Vec3 {
        Vec3::new(self.x, 0.0, self.z)
    }
}

/// The drops still making rings at `time` when they fall at random over a
/// rectangle at `rate` per second, as rain does on a pond.
pub fn random_drops(min: Vec3, max: Vec3, rate: f32, time: f32, life: f32, seed: u32) -> Vec<Drop> {
    if rate <= 0.0 {
        return Vec::new();
    }
    let (first, last) = (((time - life) * rate).floor() as i64, (time * rate).floor() as i64);
    (first..=last)
        .map(|k| {
            let s = mix32(seed ^ (k as u32).wrapping_mul(0x9e37_79b9));
            Drop {
                position: Vec3::new(
                    min.x + rand01(s, 0) * (max.x - min.x),
                    min.y,
                    min.z + rand01(s, 1) * (max.z - min.z),
                ),
                time: k as f32 / rate,
                strength: 0.5 + rand01(s, 2) * 0.5,
            }
        })
        .collect()
}

/// A splash at `seconds` after something hits water at `position`:
/// droplets thrown up in a crown, as points with `pscale` and `v`, gone
/// when they fall back to the level they left.
pub fn splash(position: Vec3, seconds: f32, count: usize, speed: f32, spread: f32, size: f32, seed: u32) -> Geometry {
    let (mut positions, mut velocities, mut radii, mut ids) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    if seconds >= 0.0 {
        for i in 0..count as u32 {
            let s = mix32(seed ^ i.wrapping_mul(0x9e37_79b9) ^ 0x5b1a_54a1);
            let r = |k: u32| rand01(s, k);
            // A crown: most droplets leave near the edge of the cone, a few straight up.
            let lean = spread * (0.35 + 0.65 * r(0).sqrt());
            let direction = cone(Vec3::Y, lean, 1.0, r(1))
                .lerp(cone(Vec3::Y, lean, r(2), r(1)), 0.25)
                .normalize_or(Vec3::Y);
            let v0 = direction * speed * (0.45 + 0.55 * r(3));
            let p = position + v0 * seconds + Vec3::NEG_Y * 4.905 * seconds * seconds;
            if p.y < position.y {
                continue;
            }
            positions.push(p);
            velocities.push(v0 + Vec3::NEG_Y * 9.81 * seconds);
            radii.push(size * (0.4 + 1.2 * r(4) * r(4)));
            ids.push(i as i32);
        }
    }
    let mut out = Geometry::from_points(positions);
    let points = out.points_mut();
    points.set(names::V, velocities).expect("one value per point");
    points.set(names::PSCALE, radii).expect("one value per point");
    points.set(names::ID, ids).expect("one value per point");
    out
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "ripples",
            "fx",
            "Rings spreading on water. Moves the points of a surface up and down as drops land: at the points of `drops` if wired (each at its `time` attribute, or at time 0), otherwise at random over the surface like rain on a pond. Needs no simulation.",
        )
        .input("surface", ValueType::Geometry)
        .optional_input("drops", ValueType::Geometry)
        .param(time_param())
        .param(ParamDef::float("rate", 3.0).range(0.0, 500.0).doc("Drops per second landing at random over the surface, when nothing is wired into `drops`."))
        .param(ParamDef::float("repeat", 0.0).range(0.0, 60.0).doc("For wired drops: seconds between repeats of each drop. 0 lets each fall once."))
        .param(ParamDef::float("amplitude", 0.02).range(0.0, 2.0).doc("Height of a fresh ring in metres."))
        .param(ParamDef::float("wavelength", 0.3).range(0.01, 20.0).doc("Distance between crests in metres."))
        .param(ParamDef::float("speed", 0.6).range(0.01, 20.0).doc("Speed the rings spread at, in metres per second."))
        .param(ParamDef::float("life", 4.0).range(0.1, 60.0).doc("Seconds a ring lasts before it has faded."))
        .param(ParamDef::int("seed", 0).doc("Changes where random drops land."))
        .cook(|c| {
            let mut surface = (*c.geometry("surface")?).clone();
            let settings = RippleSettings {
                amplitude: c.f32("amplitude"),
                wavelength: c.f32("wavelength"),
                speed: c.f32("speed"),
                life: c.f32("life"),
            };
            let (time, seed) = (c.f32("time"), c.seed("seed"));
            let drops = match c.opt::<Arc<Geometry>>("drops")? {
                Some(points) => {
                    let times = points.points().get::<f32>("time");
                    let repeat = c.f32("repeat");
                    let mut drops = Vec::new();
                    for (i, &position) in points.positions().iter().enumerate() {
                        let first = times.map_or(0.0, |t| t[i]);
                        if repeat <= 0.0 {
                            drops.push(Drop { position, time: first, strength: 1.0 });
                            continue;
                        }
                        // Every repeat that is still making rings.
                        let offset = first + rand01(seed, i as u32) * repeat * f32::from(times.is_none());
                        let newest = ((time - offset) / repeat).floor();
                        let mut k = newest;
                        while k >= 0.0 && time - (offset + k * repeat) < settings.life {
                            drops.push(Drop { position, time: offset + k * repeat, strength: 1.0 });
                            k -= 1.0;
                        }
                    }
                    drops
                }
                None => {
                    let b = surface.bounds();
                    random_drops(b.min, b.max, c.f32("rate"), time, settings.life, seed)
                }
            };
            for p in surface.positions_mut() {
                p.y += ripple_height(*p, time, &drops, &settings);
            }
            if surface.points().has(names::N) {
                surface.compute_normals();
            }
            Ok(surface.into())
        }),
    );
    registry.add(
        material_input(NodeDef::new(
            "splash",
            "fx",
            "The spray of something hitting water: droplets thrown up in a crown that arc over and fall back. Points with a size, ready to render, in their colour or the `material` wired in. Pair it with `ripples` at the same place and time. Needs no simulation.",
        ))
        .param(time_param())
        .param(ParamDef::vec3("position", [0.0, 0.0, 0.0]).doc("Where it hits the water, in metres. Droplets vanish when they fall back to this height."))
        .param(ParamDef::int("count", 150).range(0.0, 100_000.0).doc("Number of droplets."))
        .param(ParamDef::float("speed", 3.5).range(0.0, 50.0).doc("Speed of the fastest droplets, in metres per second: 2 for a pebble, 6 for a dive."))
        .param(ParamDef::float("spread", 35.0).range(0.0, 89.0).doc("Half-angle of the crown in degrees: small throws droplets straight up, large throws them outwards."))
        .param(ParamDef::float("droplet", 0.008).range(0.0005, 1.0).doc("Radius of a typical droplet in metres."))
        .param(ParamDef::color("color", [0.85, 0.9, 0.95]).doc("Colour of the droplets."))
        .param(ParamDef::int("seed", 0).doc("Changes the spray."))
        .cook(|c| {
            let mut out = splash(c.vec3("position"), c.f32("time"), c.usize("count"), c.f32("speed"), c.f32("spread").to_radians(), c.f32("droplet"), c.seed("seed"));
            let n = out.num_points();
            out.points_mut().set(names::CD, vec![c.vec3("color"); n])?;
            set_material(c, &mut out)?;
            Ok(out.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_spreads_at_its_speed_and_fades() {
        let settings = RippleSettings::default();
        let drops = [Drop {
            position: Vec3::ZERO,
            time: 1.0,
            strength: 1.0,
        }];
        // Nothing before the drop, nothing after its life.
        assert_eq!(ripple_height(Vec3::X, 0.9, &drops, &settings), 0.0);
        assert_eq!(ripple_height(Vec3::X, 5.1, &drops, &settings), 0.0);
        // The disturbance is near the front and nowhere ahead of it.
        let profile = |time: f32| -> Vec<f32> {
            (0..400)
                .map(|i| ripple_height(Vec3::new(i as f32 * 0.01, 0.0, 0.0), time, &drops, &settings).abs())
                .collect()
        };
        let furthest = |time: f32| profile(time).iter().rposition(|h| *h > 1e-5).unwrap() as f32 * 0.01;
        let (a, b) = (furthest(2.0), furthest(4.0));
        assert!((b - a - 2.0 * settings.speed).abs() < 0.05, "front at {a} then {b}");
        assert!(a <= settings.speed + settings.wavelength + 0.01);
        // Rings get lower as they spread, and never exceed the amplitude.
        let peak = |time: f32| profile(time).into_iter().fold(0.0f32, f32::max);
        assert!(peak(1.5) > peak(3.0) && peak(3.0) > peak(4.5) && peak(1.5) <= settings.amplitude);
    }

    #[test]
    fn random_drops_keep_coming() {
        let at = |time: f32| random_drops(Vec3::ZERO, Vec3::new(10.0, 0.0, 10.0), 5.0, time, 4.0, 1);
        let (a, b) = (at(20.0), at(20.1));
        assert!((20..=21).contains(&a.len()));
        // The drops still ringing at both moments are the same drops.
        assert!(a.iter().filter(|d| b.contains(d)).count() >= 19);
        assert!(
            a.iter()
                .all(|d| d.time <= 20.0 && d.time >= 15.8 && (0.0..=10.0).contains(&d.position.x))
        );
    }

    #[test]
    fn a_splash_rises_arcs_and_falls_back() {
        let at = |seconds: f32| splash(Vec3::new(0.0, 1.0, 0.0), seconds, 200, 4.0, 0.6, 0.01, 0);
        assert_eq!(at(-0.1).num_points(), 0);
        assert_eq!(at(0.0).num_points(), 200);
        let (early, peak, late) = (at(0.1), at(0.3), at(2.0));
        early.validate().unwrap();
        assert!(peak.bounds().max.y > early.bounds().max.y && peak.bounds().max.y < 1.0 + 16.0 / 19.62 + 0.01);
        assert!(peak.bounds().size().x > 0.5, "it opens outwards");
        assert_eq!(late.num_points(), 0);
        assert!(early.positions().iter().all(|p| p.y >= 1.0));
    }
}
