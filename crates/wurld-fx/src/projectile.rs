//! Things thrown, hit and dropped: a flight worked out from its launch.
//!
//! A flight is a function of time, so nothing is simulated between cooks:
//! the path is stepped from the launch to the moment asked for, 240 times
//! a second, which is exact enough for a ball and quick for any shot.

use crate::sim::{ground, ground_inputs, time_param};
use std::sync::Arc;
use wurld_anim::ground::Ground;
use wurld_anim::keys::bearing;
use wurld_core::math::{cos, ln, sin};
use wurld_core::{AttribClass, Geometry, Mat4, Quat, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// Radius of a golf ball in metres.
pub const GOLF_BALL: f32 = 0.0214;

/// How a thrown thing flies and lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch {
    pub start: Vec3,
    pub velocity: Vec3,
    /// Downward acceleration in metres per second squared.
    pub gravity: f32,
    /// Air drag per metre: deceleration is this times the speed squared.
    /// About 0.005 for a golf ball, 0.02 for a football, 0 for none.
    pub drag: f32,
    /// Fraction of speed kept in a bounce.
    pub bounce: f32,
    /// Fraction of speed along the ground lost in a bounce.
    pub friction: f32,
    /// Deceleration while rolling, in metres per second squared.
    pub roll: f32,
    pub radius: f32,
}

impl Default for Launch {
    fn default() -> Self {
        Self {
            start: Vec3::new(0.0, 1.0, 0.0),
            velocity: Vec3::new(0.0, 6.0, -6.0),
            gravity: 9.81,
            drag: 0.0,
            bounce: 0.5,
            friction: 0.3,
            roll: 2.0,
            radius: 0.1,
        }
    }
}

/// Where a flying thing is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub position: Vec3,
    pub velocity: Vec3,
    /// Radians it has turned by rolling along the ground.
    pub rolled: f32,
    /// On the ground, rolling or at rest.
    pub grounded: bool,
}

/// The flight `seconds` after launch.
pub fn flight(launch: &Launch, ground: &Ground, seconds: f32) -> Flight {
    const STEP: f32 = 1.0 / 240.0;
    let mut f = Flight {
        position: launch.start,
        velocity: launch.velocity,
        rolled: 0.0,
        grounded: false,
    };
    let seconds = seconds.clamp(0.0, 600.0);
    let steps = (seconds / STEP).floor() as u32;
    for step in 0..=steps {
        let h = if step == steps {
            seconds - steps as f32 * STEP
        } else {
            STEP
        };
        if h <= 0.0 {
            break;
        }
        let floor = ground.height(f.position.x, f.position.z) + launch.radius;
        if f.grounded {
            // Rolling: follow the ground, pulled by its slope, slowed by the turf.
            let normal = ground.normal(f.position.x, f.position.z);
            let downhill = Vec3::NEG_Y * launch.gravity - normal * (Vec3::NEG_Y * launch.gravity).dot(normal);
            let speed = f.velocity.length();
            let slowing = if speed > 1e-4 {
                -f.velocity / speed * launch.roll.min(speed / h)
            } else {
                Vec3::ZERO
            };
            f.velocity += (downhill + slowing) * h;
            // A ball too slow for the slope to move comes to rest.
            if f.velocity.length() < launch.roll * h && downhill.length() < launch.roll {
                f.velocity = Vec3::ZERO;
            }
            let moved = f.velocity * Vec3::new(1.0, 0.0, 1.0) * h;
            f.position += moved;
            f.position.y = ground.height(f.position.x, f.position.z) + launch.radius;
            f.rolled += moved.length() / launch.radius.max(1e-4);
            continue;
        }
        let speed = f.velocity.length();
        let acceleration = Vec3::NEG_Y * launch.gravity - f.velocity * speed * launch.drag;
        f.position += f.velocity * h + acceleration * (0.5 * h * h);
        f.velocity += acceleration * h;
        if f.position.y < floor && step > 0 {
            let floor = ground.height(f.position.x, f.position.z) + launch.radius;
            f.position.y = floor;
            let normal = ground.normal(f.position.x, f.position.z);
            let into = f.velocity.dot(normal);
            if into < 0.0 {
                let along = (f.velocity - normal * into) * (1.0 - launch.friction).clamp(0.0, 1.0);
                let up = -into * launch.bounce;
                // Too small a hop to see: it rolls from here.
                if up < 0.35 {
                    f.grounded = true;
                    f.velocity = along;
                } else {
                    f.velocity = along + normal * up;
                }
            }
        }
    }
    f
}

/// The flight of a golf ball as the legacy course drew it: how far along
/// its line it has run and how high it is above the line from tee to
/// landing, `seconds` after impact, for a shot of `distance` metres in
/// all. A drive carries most of the way, bounces twice and runs out; a
/// `chip` is lofted, lands sooner and runs further. Returns the run, the
/// height, the carry and the time in the air.
pub fn golf_flight(seconds: f32, distance: f32, chip: bool) -> (f32, f32, f32, f32) {
    let pick = |drive: f32, lofted: f32| if chip { lofted } else { drive };
    // Backspin pushes the apex beyond half the carry; drag slows the ball along the way.
    let apex = distance * pick(0.128, 0.198);
    let duration = (8.0 * apex / 9.81).sqrt() * pick(1.18, 1.04);
    let t = (seconds / duration.max(1e-6)).clamp(0.0, 1.0);
    let drag = pick(0.794, 0.195);
    let carry = distance * pick(0.945, 0.827);
    let forward = carry * ln(1.0 + drag * t) / ln(1.0 + drag);
    let climb = 4.0 * apex * t * (1.0 - t) * (0.88 + 0.24 * t);
    let after = (seconds - duration).max(0.0);
    let interval = pick(0.504, 0.316);
    let hop = |time: f32, span: f32| (4.905 * time * (span - time)).max(0.0);
    let up = climb + hop(after, interval) + hop(after - interval, interval * 0.472);
    let coast = (after / pick(2.135, 1.71)).clamp(0.0, 1.0);
    let run = forward + (distance - carry) * (1.0 - (1.0 - coast) * (1.0 - coast));
    (run, up, carry, duration)
}

/// A golf shot over real ground: the ball's centre `seconds` after it is
/// struck from `from` along the level direction `direction`. The arc is
/// measured from the line between the tee and where the ball lands, so a
/// drive uphill peaks above the slope it plays over.
pub fn golf_ball(seconds: f32, from: Vec3, direction: Vec3, distance: f32, chip: bool, ground: &Ground) -> Flight {
    let direction = (direction * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::NEG_Z);
    let at = |seconds: f32| {
        let (run, up, carry, _) = golf_flight(seconds, distance, chip);
        let floor = |p: Vec3| ground.height(p.x, p.z) + GOLF_BALL;
        let p = from + direction * run;
        let turf = floor(p);
        let y = if run < carry {
            let (base, landing) = (from.y.max(floor(from)), floor(from + direction * carry));
            turf.max(base + (landing - base) * (run / carry.max(1e-6)) + up)
        } else {
            turf + up
        };
        (Vec3::new(p.x, y, p.z), run, y <= turf + 1e-4)
    };
    let seconds = seconds.max(0.0);
    let (position, run, grounded) = at(seconds);
    let (later, ..) = at(seconds + 1.0 / 240.0);
    Flight {
        position,
        velocity: (later - position) * 240.0,
        rolled: run / GOLF_BALL,
        grounded,
    }
}

pub fn register(registry: &mut Registry) {
    registry.add(
        ground_inputs(
            NodeDef::new(
                "projectile",
                "fx",
                "Throws something: a ball, a stone, a shell. It flies under gravity and drag, bounces on the ground and rolls to rest. `golf` mode is a golf shot of a given length, with the flight, two bounces and run of a real drive or chip. Gives the thing in flight, or its whole path as a curve for a camera or a tracer.",
            )
            .optional_input("geometry", ValueType::Geometry),
        )
        .param(time_param())
        .param(ParamDef::choice("mode", &["launch", "golf"]).doc("`launch`: from a speed and angle. `golf`: a golf shot that travels `distance` in all."))
        .param(ParamDef::vec3("start", [0.0, 1.0, 0.0]).doc("Where it starts, in metres. In golf mode the ball starts on the ground under this point."))
        .param(ParamDef::float("bearing", 0.0).range(0.0, 360.0).doc("Compass bearing it sets off on, in degrees: 0 is north (-Z), 90 east."))
        .param(ParamDef::float("elevation", 40.0).range(-90.0, 90.0).doc("Launch: degrees above level that it sets off at."))
        .param(ParamDef::float("speed", 12.0).range(0.0, 1000.0).doc("Launch: speed in metres per second."))
        .param(ParamDef::float("gravity", 9.81).range(0.0, 100.0).doc("Launch: downward acceleration in metres per second squared."))
        .param(ParamDef::float("drag", 0.0).range(0.0, 1.0).doc("Launch: air drag per metre. 0.005 suits a golf ball, 0.02 a football, 0.1 a shuttlecock."))
        .param(ParamDef::float("bounce", 0.5).range(0.0, 1.0).doc("Launch: fraction of speed kept in a bounce."))
        .param(ParamDef::float("friction", 0.3).range(0.0, 1.0).doc("Launch: fraction of speed along the ground lost in a bounce."))
        .param(ParamDef::float("roll", 2.0).range(0.0, 50.0).doc("Launch: how hard the ground slows it as it rolls, in metres per second squared. 1 is a putting green, 5 long grass."))
        .param(ParamDef::float("radius", 0.0214).range(0.001, 10.0).doc("Radius in metres, which keeps it that far above the ground. The default is a golf ball."))
        .param(ParamDef::float("distance", 200.0).range(1.0, 400.0).doc("Golf: length of the shot in metres, flight and run together."))
        .param(ParamDef::bool("chip", false).doc("Golf: a lofted shot that lands sooner and runs out further."))
        .param(ParamDef::bool("spin", true).doc("Turn the geometry as it rolls along the ground."))
        .param(ParamDef::choice("output", &["object", "path"]).doc("`object`: the thing where it is now. `path`: a curve of the flight from the start to `path_seconds`."))
        .param(ParamDef::float("path_seconds", 8.0).range(0.1, 120.0).doc("Seconds of flight the path covers."))
        .param(ParamDef::float("path_width", 0.0).range(0.0, 10.0).doc("If above 0, the path is given this `width` in metres, so it renders as a tracer."))
        .cook(|c| {
            let ground = ground(c)?;
            let direction = bearing(c.f32("bearing"));
            let radius = c.f32("radius");
            let golf = c.str("mode") == "golf";
            let at = |seconds: f32| -> Flight {
                if golf {
                    golf_ball(seconds, c.vec3("start"), direction, c.f32("distance"), c.bool("chip"), &ground)
                } else {
                    let elevation = c.f32("elevation").to_radians();
                    let launch = Launch {
                        start: c.vec3("start"),
                        velocity: (direction * cos(elevation) + Vec3::Y * sin(elevation)) * c.f32("speed"),
                        gravity: c.f32("gravity"),
                        drag: c.f32("drag"),
                        bounce: c.f32("bounce"),
                        friction: c.f32("friction"),
                        roll: c.f32("roll"),
                        radius,
                    };
                    flight(&launch, &ground, seconds)
                }
            };
            if c.str("output") == "path" {
                let steps = ((c.f32("path_seconds") * 30.0).ceil() as u32).clamp(2, 4000);
                let mut out = Geometry::new();
                let first = out.add_points((0..=steps).map(|i| at(i as f32 / 30.0).position));
                out.add_polyline(&(first..=first + steps).collect::<Vec<_>>());
                if c.f32("path_width") > 0.0 {
                    out.points_mut().set("width", vec![c.f32("path_width"); steps as usize + 1])?;
                }
                return Ok(out.into());
            }
            let now = at(c.f32("time"));
            let mut out = match c.opt::<Arc<Geometry>>("geometry")? {
                Some(geometry) => {
                    let mut geometry = (*geometry).clone();
                    let level = (now.velocity * Vec3::new(1.0, 0.0, 1.0)).normalize_or(direction);
                    // Rolling forward turns the top towards the direction of travel.
                    let turn = if c.bool("spin") { Quat::from_axis_angle(Vec3::Y.cross(level).normalize_or(Vec3::X), now.rolled) } else { Quat::IDENTITY };
                    geometry.transform(&Mat4::from_rotation_translation(turn, now.position));
                    geometry
                }
                None => {
                    let mut ball = Geometry::from_points(vec![now.position]);
                    ball.points_mut().set(names::PSCALE, vec![radius])?;
                    ball.points_mut().set(names::V, vec![now.velocity])?;
                    ball
                }
            };
            let detail = out.attribs_mut(AttribClass::Detail);
            detail.resize(1);
            detail.set("heading", vec![(now.velocity * Vec3::new(1.0, 0.0, 1.0)).normalize_or(direction)])?;
            detail.set(names::V, vec![now.velocity])?;
            Ok(out.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_throw_without_drag_is_a_parabola() {
        let launch = Launch {
            start: Vec3::new(0.0, 50.0, 0.0),
            velocity: Vec3::new(3.0, 10.0, 0.0),
            ..Default::default()
        };
        let ground = Ground::Flat(0.0);
        for t in [0.0f32, 0.5, 1.3, 2.0] {
            let f = flight(&launch, &ground, t);
            let expected = Vec3::new(3.0 * t, 50.0 + 10.0 * t - 4.905 * t * t, 0.0);
            assert!(
                f.position.distance(expected) < 0.03,
                "{:?} against {expected:?} at {t}",
                f.position
            );
            assert!(!f.grounded);
        }
    }

    #[test]
    fn it_bounces_lower_each_time_and_rolls_to_rest() {
        let launch = Launch {
            start: Vec3::new(0.0, 0.1, 0.0),
            velocity: Vec3::new(4.0, 8.0, 0.0),
            ..Default::default()
        };
        let ground = Ground::Flat(0.0);
        let heights: Vec<f32> = (0..300)
            .map(|i| flight(&launch, &ground, i as f32 / 30.0).position.y)
            .collect();
        assert!(heights.iter().all(|y| *y >= 0.1 - 1e-4));
        // Each hop is lower than the one before.
        let peaks: Vec<f32> = heights
            .windows(3)
            .filter(|w| w[1] > w[0] && w[1] >= w[2] && w[1] > 0.15)
            .map(|w| w[1])
            .collect();
        assert!(
            peaks.len() >= 2 && peaks.windows(2).all(|w| w[1] < w[0] * 0.6),
            "{peaks:?}"
        );
        let (end, later) = (flight(&launch, &ground, 30.0), flight(&launch, &ground, 40.0));
        assert!(end.grounded && end.velocity == Vec3::ZERO && end.position == later.position);
        assert!(end.position.x > 6.0 && end.rolled > 1.0);
    }

    #[test]
    fn drag_shortens_the_flight() {
        let ground = Ground::Flat(0.0);
        let clean = Launch {
            velocity: Vec3::new(30.0, 20.0, 0.0),
            bounce: 0.0,
            roll: 50.0,
            ..Default::default()
        };
        let far = flight(&clean, &ground, 20.0).position.x;
        let short = flight(&Launch { drag: 0.02, ..clean }, &ground, 20.0).position.x;
        assert!(short < far * 0.7 && short > 10.0, "{short} against {far}");
    }

    #[test]
    fn a_drive_matches_the_legacy_course() {
        // Values from legacy/src/engine/ball.js ballFlight(seconds, 200).
        let (run, up, carry, duration) = golf_flight(0.0, 200.0, false);
        assert_eq!((run, up), (0.0, 0.0));
        assert!(
            (carry - 189.0).abs() < 1e-3 && (duration - 5.391).abs() < 0.01,
            "{carry} {duration}"
        );
        let (run, up, ..) = golf_flight(duration * 0.5, 200.0, false);
        assert!((up - 25.6).abs() < 0.2 && (run - 108.2).abs() < 1.0, "{run} {up}");
        // It lands, hops twice and runs out to the full distance.
        let (run, up, ..) = golf_flight(duration + 0.252, 200.0, false);
        assert!(up > 0.25 && up < 0.4 && run > 189.0);
        let (run, up, ..) = golf_flight(duration + 5.0, 200.0, false);
        assert!((run - 200.0).abs() < 1e-3 && up == 0.0);
        // A chip is higher for its length and runs further.
        let (_, _, chip_carry, _) = golf_flight(0.0, 40.0, true);
        assert!((chip_carry - 33.08).abs() < 0.01);
    }

    #[test]
    fn a_golf_ball_plays_over_the_ground() {
        let ground = Ground::Flat(2.0);
        let from = Vec3::new(5.0, 0.0, 5.0);
        let start = golf_ball(0.0, from, Vec3::NEG_Z, 180.0, false, &ground);
        assert!(
            (start.position.y - 2.0 - GOLF_BALL).abs() < 1e-4 && start.velocity.z < -30.0 && start.velocity.y > 10.0
        );
        let mut top: f32 = 0.0;
        for i in 0..400 {
            let f = golf_ball(i as f32 * 0.03, from, Vec3::NEG_Z, 180.0, false, &ground);
            assert!(f.position.y >= 2.0 + GOLF_BALL - 1e-4 && (f.position.x - 5.0).abs() < 1e-4);
            top = top.max(f.position.y);
        }
        assert!((top - 2.0 - 180.0 * 0.128).abs() < 1.0, "apex {top}");
        let end = golf_ball(12.0, from, Vec3::NEG_Z, 180.0, false, &ground);
        assert!((end.position.z - (5.0 - 180.0)).abs() < 1e-2 && end.grounded);
    }
}
