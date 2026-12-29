//! Weather and air that needs no simulation: rain, snow and dust.
//!
//! Each is a function of time. A drop or flake lives in a box, falls
//! through it and starts again at the top somewhere else, so the box is
//! always full and any frame can be cooked alone. Put the box round the
//! camera, or round the part of the place the shot sees.

use crate::particles::{material_input, set_material};
use crate::sim::{ground, ground_inputs, time_param};
use wurld_anim::ground::Ground;
use wurld_core::hash::{mix32, rand01};
use wurld_core::math::{cos, sin};
use wurld_core::{Geometry, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry};

/// A box of weather.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherBox {
    pub centre: Vec3,
    pub size: Vec3,
    pub count: usize,
    pub seed: u32,
}

impl WeatherBox {
    fn min(&self) -> Vec3 {
        self.centre - self.size * 0.5
    }

    /// Wraps a position into the box sideways.
    fn wrap(&self, p: Vec3) -> Vec3 {
        let (min, size) = (self.min(), self.size.max(Vec3::splat(1e-3)));
        Vec3::new(
            min.x + (p.x - min.x).rem_euclid(size.x),
            p.y,
            min.z + (p.z - min.z).rem_euclid(size.z),
        )
    }
}

/// Where a falling thing is: its place, how long it has been falling this
/// time round, and a seed that changes each time it starts again.
fn fall(area: &WeatherBox, index: u32, time: f32, speed: f32, wind: Vec3) -> (Vec3, f32, u32) {
    let seed = mix32(area.seed ^ index.wrapping_mul(0x9e37_79b9));
    let height = area.size.y.max(1e-3);
    let period = height / speed.max(1e-3);
    let turns = time / period + rand01(seed, 0);
    let (lap, since) = (turns.floor(), (turns - turns.floor()) * period);
    let lap_seed = mix32(seed ^ (lap as i64 as u32).wrapping_mul(0x85eb_ca6b));
    let top = area.min()
        + Vec3::new(
            rand01(lap_seed, 1) * area.size.x,
            height,
            rand01(lap_seed, 2) * area.size.z,
        );
    let p = top + (Vec3::NEG_Y * speed + wind * Vec3::new(1.0, 0.0, 1.0)) * since;
    (area.wrap(p), since, lap_seed)
}

/// Rain at `time`: each drop a streak `exposure` seconds long. Drops stop
/// at the ground and, with `splash` above 0, throw up a few droplets there.
#[allow(clippy::too_many_arguments)]
pub fn rain(
    area: &WeatherBox,
    ground: &Ground,
    time: f32,
    speed: f32,
    wind: Vec3,
    exposure: f32,
    width: f32,
    splash: f32,
) -> Geometry {
    let mut out = Geometry::new();
    let mut widths = Vec::new();
    let velocity = Vec3::NEG_Y * speed + wind * Vec3::new(1.0, 0.0, 1.0);
    let mut streak = |out: &mut Geometry, head: Vec3, tail: Vec3, width: f32| {
        let first = out.add_points([tail, head]);
        out.add_polyline(&[first, first + 1]);
        widths.extend([width * 0.3, width]);
    };
    for i in 0..area.count as u32 {
        let (p, since, seed) = fall(area, i, time, speed, wind);
        let floor = ground.height(p.x, p.z);
        if p.y >= floor {
            let tail = p - velocity * exposure;
            streak(
                &mut out,
                p,
                Vec3::new(tail.x, tail.y.min(area.min().y + area.size.y), tail.z),
                width,
            );
            continue;
        }
        if splash <= 0.0 {
            continue;
        }
        // Below the ground: it landed a moment ago. Where, and how long since?
        let after = (floor - p.y) / speed.max(1e-3);
        if after > 0.14 || after > since {
            continue;
        }
        let landed = p - velocity * after;
        let landed = Vec3::new(landed.x, ground.height(landed.x, landed.z), landed.z);
        for k in 0..3 {
            let angle = rand01(seed, 10 + k) * std::f32::consts::TAU;
            let out_speed = (0.3 + rand01(seed, 20 + k) * 0.5) * splash;
            let v = Vec3::new(
                cos(angle) * out_speed,
                (0.7 + rand01(seed, 30 + k) * 0.6) * splash,
                sin(angle) * out_speed,
            );
            let at = |t: f32| landed + v * t + Vec3::NEG_Y * 4.905 * t * t;
            let head = at(after);
            if head.y >= landed.y {
                streak(&mut out, head, at((after - exposure * 0.5).max(0.0)), width * 0.7);
            }
        }
    }
    out.points_mut().set("width", widths).expect("one width per point");
    out
}

/// Snow at `time`: flakes as points with `pscale`, drifting as they fall.
/// Flakes vanish at the ground.
pub fn snow(area: &WeatherBox, ground: &Ground, time: f32, speed: f32, wind: Vec3, drift: f32, size: f32) -> Geometry {
    let (mut positions, mut velocities, mut radii, mut ids) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..area.count as u32 {
        let seed = mix32(area.seed ^ i.wrapping_mul(0x9e37_79b9) ^ 0x1234_5678);
        // Each flake falls at its own speed and wanders on its own beat.
        let own_speed = speed * (0.7 + 0.6 * rand01(seed, 0));
        let (p, since, _) = fall(area, i, time, own_speed, wind);
        let (rate, phase) = (0.6 + rand01(seed, 1) * 1.2, rand01(seed, 2) * std::f32::consts::TAU);
        let wander = |t: f32| Vec3::new(sin(t * rate + phase), 0.0, cos(t * rate * 0.83 + phase * 1.7)) * drift;
        let p = area.wrap(p + wander(since));
        if p.y < ground.height(p.x, p.z) {
            continue;
        }
        let swing = (wander(since + 0.01) - wander(since)) / 0.01;
        positions.push(p);
        velocities.push(Vec3::NEG_Y * own_speed + wind * Vec3::new(1.0, 0.0, 1.0) + swing);
        radii.push(size * (0.6 + 0.8 * rand01(seed, 3)));
        ids.push(i as i32);
    }
    cloud(positions, velocities, radii, ids)
}

/// Motes of dust or pollen hanging in the air at `time`: points with
/// `pscale` that wander about where they started and slide with the wind.
pub fn dust(area: &WeatherBox, time: f32, wind: Vec3, wander: f32, size: f32) -> Geometry {
    let (mut positions, mut velocities, mut radii, mut ids) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let min = area.min();
    let height = area.size.y.max(1e-3);
    for i in 0..area.count as u32 {
        let seed = mix32(area.seed ^ i.wrapping_mul(0x9e37_79b9) ^ 0x0d05_7a11);
        let r = |k: u32| rand01(seed, k);
        let home = min + Vec3::new(r(0), r(1), r(2)) * area.size;
        // Three slow circles of different rates: a path that never quite repeats.
        let at = |t: f32| {
            let mut offset = Vec3::ZERO;
            for k in 0..3u32 {
                let (rate, phase) = (0.15 + r(10 + k) * 0.5, r(20 + k) * std::f32::consts::TAU);
                let axis = Vec3::new(r(30 + k) - 0.5, r(40 + k) - 0.5, r(50 + k) - 0.5).normalize_or(Vec3::X);
                let (a, b) = axis.any_orthonormal_pair();
                offset += (a * sin(t * rate + phase) + b * cos(t * rate + phase)) * wander / (k + 1) as f32;
            }
            let p = area.wrap(home + wind * t + offset);
            Vec3::new(p.x, min.y + (p.y + wind.y * t - min.y).rem_euclid(height), p.z)
        };
        let p = at(time);
        positions.push(p);
        velocities.push((at(time + 0.02) - p) / 0.02);
        radii.push(size * (0.5 + r(3)));
        ids.push(i as i32);
    }
    cloud(positions, velocities, radii, ids)
}

fn cloud(positions: Vec<Vec3>, velocities: Vec<Vec3>, radii: Vec<f32>, ids: Vec<i32>) -> Geometry {
    let mut out = Geometry::from_points(positions);
    let points = out.points_mut();
    points.set(names::V, velocities).expect("one value per point");
    points.set(names::PSCALE, radii).expect("one value per point");
    points.set(names::ID, ids).expect("one value per point");
    out
}

fn area_params(def: NodeDef, count: i64, size: [f64; 3], centre: [f64; 3]) -> NodeDef {
    def.param(time_param())
        .param(
            ParamDef::int("count", count)
                .range(0.0, 1_000_000.0)
                .doc("How many there are in the box at once."),
        )
        .param(
            ParamDef::vec3("size", size)
                .doc("Extent of the box of weather in metres. Make it just large enough to fill the shot."),
        )
        .param(ParamDef::vec3("centre", centre).doc("Middle of the box, in metres."))
        .param(ParamDef::int("seed", 0).doc("Changes where everything is."))
}

fn area(c: &wurld_graph::Cook) -> WeatherBox {
    WeatherBox {
        centre: c.vec3("centre"),
        size: c.vec3("size").max(Vec3::splat(1e-3)),
        count: c.usize("count"),
        seed: c.seed("seed"),
    }
}

fn paint(c: &wurld_graph::Cook, geometry: &mut Geometry) -> Result<(), wurld_graph::CookError> {
    let n = geometry.num_points();
    geometry.points_mut().set(names::CD, vec![c.vec3("color"); n])?;
    set_material(c, geometry)
}

fn look_params(def: NodeDef, color: [f64; 3]) -> NodeDef {
    material_input(def)
        .param(ParamDef::color("color", color).doc("Colour of each one, unless a `material` is wired in."))
}

pub fn register(registry: &mut Registry) {
    registry.add(
        look_params(
            ground_inputs(area_params(
                NodeDef::new(
                    "rain",
                    "fx",
                    "Rain filling a box: each drop a thin streak, slanted by the wind, stopping at the ground with a small splash. Needs no simulation, so any frame cooks alone.",
                ),
                6000,
                [30.0, 15.0, 30.0],
                [0.0, 7.5, 0.0],
            ))
            .param(ParamDef::float("speed", 8.0).range(0.5, 30.0).doc("Speed drops fall at, in metres per second: 2 for drizzle, 9 for heavy rain."))
            .param(ParamDef::vec3("wind", [1.5, 0.0, 0.0]).doc("Sideways velocity of the air in metres per second, which slants the rain."))
            .param(ParamDef::float("exposure", 0.03).range(0.001, 0.5).doc("Seconds of fall each streak covers, like a camera's shutter."))
            .param(ParamDef::float("width", 0.004).range(0.0005, 0.1).doc("Thickness of a streak in metres. Real drops are 2 mm; wider reads better from far off."))
            .param(ParamDef::float("splash", 1.0).range(0.0, 4.0).doc("Height of the droplets thrown up where a drop lands, as a scale. 0 for none.")),
            [0.75, 0.8, 0.85],
        )
        .cook(|c| {
            let mut out = rain(&area(c), &ground(c)?, c.f32("time"), c.f32("speed"), c.vec3("wind"), c.f32("exposure"), c.f32("width"), c.f32("splash"));
            paint(c, &mut out)?;
            Ok(out.into())
        }),
    );
    registry.add(
        look_params(
            ground_inputs(area_params(
                NodeDef::new(
                    "snow",
                    "fx",
                    "Snow filling a box: flakes as points that fall slowly, each at its own pace, swinging from side to side and sliding with the wind. Needs no simulation.",
                ),
                5000,
                [30.0, 12.0, 30.0],
                [0.0, 6.0, 0.0],
            ))
            .param(ParamDef::float("speed", 1.2).range(0.1, 10.0).doc("Speed flakes fall at, in metres per second."))
            .param(ParamDef::vec3("wind", [0.5, 0.0, 0.2]).doc("Sideways velocity of the air in metres per second."))
            .param(ParamDef::float("drift", 0.25).range(0.0, 3.0).doc("How far a flake swings to each side as it falls, in metres."))
            .param(ParamDef::float("flake", 0.006).range(0.0005, 0.2).doc("Radius of a flake in metres.")),
            [0.95, 0.96, 1.0],
        )
        .cook(|c| {
            let mut out = snow(&area(c), &ground(c)?, c.f32("time"), c.f32("speed"), c.vec3("wind"), c.f32("drift"), c.f32("flake"));
            paint(c, &mut out)?;
            Ok(out.into())
        }),
    );
    registry.add(
        look_params(
            area_params(
                NodeDef::new(
                    "dust",
                    "fx",
                    "Motes hanging in the air: dust in a sunbeam, pollen, embers, midges. Points that wander about where they are and slide with the wind. Needs no simulation.",
                ),
                2000,
                [10.0, 4.0, 10.0],
                [0.0, 2.0, 0.0],
            )
            .param(ParamDef::vec3("wind", [0.1, 0.02, 0.0]).doc("Velocity of the air in metres per second. A small upward part makes motes rise."))
            .param(ParamDef::float("wander", 0.3).range(0.0, 5.0).doc("How far a mote strays from its path, in metres."))
            .param(ParamDef::float("mote", 0.003).range(0.0002, 0.2).doc("Radius of a mote in metres.")),
            [1.0, 0.95, 0.85],
        )
        .cook(|c| {
            let mut out = dust(&area(c), c.f32("time"), c.vec3("wind"), c.f32("wander"), c.f32("mote"));
            paint(c, &mut out)?;
            Ok(out.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Aabb;

    const AREA: WeatherBox = WeatherBox {
        centre: Vec3::new(0.0, 5.0, 0.0),
        size: Vec3::new(20.0, 10.0, 20.0),
        count: 2000,
        seed: 3,
    };

    fn inside(geometry: &Geometry, slack: f32) -> bool {
        let b = Aabb::new(
            AREA.centre - AREA.size * 0.5 - slack,
            AREA.centre + AREA.size * 0.5 + slack,
        );
        geometry
            .positions()
            .iter()
            .all(|p| p.cmpge(b.min).all() && p.cmple(b.max).all())
    }

    #[test]
    fn rain_fills_its_box_and_falls_at_its_speed() {
        let ground = Ground::Flat(-100.0);
        let wind = Vec3::new(2.0, 0.0, 0.0);
        let a = rain(&AREA, &ground, 3.0, 8.0, wind, 0.02, 0.004, 0.0);
        assert_eq!(a.num_prims(), 2000);
        assert!(inside(&a, 0.5));
        a.validate().unwrap();
        // Spread through the whole height, not in a sheet.
        let heights = a.positions().iter().filter(|p| p.y > 5.0).count();
        assert!(
            (1500..2500).contains(&heights),
            "{heights} of 4000 points in the top half"
        );
        // A little later most drops are lower by speed times time, and downwind.
        let b = rain(&AREA, &ground, 3.05, 8.0, wind, 0.02, 0.004, 0.0);
        let moved: Vec<Vec3> = a.positions().iter().zip(b.positions()).map(|(a, b)| *b - *a).collect();
        let falling = moved
            .iter()
            .filter(|d| (d.y + 0.4).abs() < 1e-3 && (d.x - 0.1).abs() < 1e-3)
            .count();
        assert!(falling > 3700, "{falling} of 4000");
        assert_eq!(rain(&AREA, &ground, 3.0, 8.0, wind, 0.02, 0.004, 0.0), a);
    }

    #[test]
    fn rain_stops_at_the_ground_and_splashes() {
        let ground = Ground::Flat(4.0);
        let dry = rain(&AREA, &ground, 1.0, 8.0, Vec3::ZERO, 0.02, 0.004, 0.0);
        assert!(dry.num_prims() < 1400 && dry.num_prims() > 1000);
        let head = |g: &Geometry, prim: usize| g.positions()[g.prim_points(prim)[1] as usize];
        assert!((0..dry.num_prims()).all(|p| head(&dry, p).y >= 4.0));
        let wet = rain(&AREA, &ground, 1.0, 8.0, Vec3::ZERO, 0.02, 0.004, 1.0);
        let splashes = wet.num_prims() - dry.num_prims();
        assert!(splashes > 20, "{splashes} splash droplets");
        // Splash droplets stay within a hand's breadth of the ground.
        assert!(wet.positions().iter().all(|p| p.y >= 4.0 - 1e-4));
        assert!(wet.positions().iter().filter(|p| p.y < 4.1).count() >= splashes);
    }

    #[test]
    fn snow_drifts_down_slowly() {
        let ground = Ground::Flat(0.0);
        let a = snow(&AREA, &ground, 10.0, 1.0, Vec3::ZERO, 0.3, 0.005);
        assert!(a.num_points() > 1900 && inside(&a, 0.5));
        let v = a.points().get::<Vec3>(names::V).unwrap();
        assert!(v.iter().all(|v| v.y < -0.6 && v.y > -1.4 && v.length() < 2.0));
        assert!(
            a.points()
                .get::<f32>(names::PSCALE)
                .unwrap()
                .iter()
                .all(|r| *r > 0.002 && *r < 0.008)
        );
        assert_eq!(snow(&AREA, &ground, 10.0, 1.0, Vec3::ZERO, 0.3, 0.005), a);
        a.validate().unwrap();
    }

    #[test]
    fn dust_wanders_without_leaving() {
        let a = dust(&AREA, 5.0, Vec3::new(0.2, 0.05, 0.0), 0.4, 0.003);
        let b = dust(&AREA, 5.5, Vec3::new(0.2, 0.05, 0.0), 0.4, 0.003);
        assert_eq!(a.num_points(), 2000);
        assert!(inside(&a, 1.0) && inside(&b, 1.0));
        let v = a.points().get::<Vec3>(names::V).unwrap();
        let slow = v.iter().filter(|v| v.length() < 1.0).count();
        assert!(slow > 1950, "{slow} motes are slow");
        assert_ne!(a.positions(), b.positions());
    }
}
