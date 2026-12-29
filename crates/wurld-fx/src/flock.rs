//! Flocking birds: boids that keep together, keep apart, and wheel about
//! a home, drawn as simple birds beating their wings.

use crate::sim::{frame_seconds, ground, ground_inputs, start_param};
use std::sync::Arc;
use wurld_anim::ground::Ground;
use wurld_core::hash::{mix32, rand01};
use wurld_core::math::{atan2, cos, sin};
use wurld_core::{AttribClass, Geometry, Instances, Mat4, Quat, Vec3, names, noise};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// One bird.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bird {
    pub position: Vec3,
    pub velocity: Vec3,
    /// Lean into the turn, in radians, for drawing.
    pub bank: f32,
}

/// How a flock behaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlockSettings {
    /// Middle of the air the flock keeps to.
    pub home: Vec3,
    /// How far from home birds range before turning back, in metres.
    pub range: f32,
    /// Cruising speed in metres per second.
    pub speed: f32,
    /// Distance birds keep from each other, in metres.
    pub separation: f32,
    /// How far a bird sees its neighbours, in metres.
    pub sight: f32,
    /// Pull towards the middle of the neighbours.
    pub cohesion: f32,
    /// Pull towards the neighbours' heading.
    pub alignment: f32,
    /// Push away from neighbours that are too near.
    pub avoidance: f32,
    /// Random wandering.
    pub wander: f32,
    /// Lowest birds fly above the ground, in metres.
    pub clearance: f32,
    /// Hardest a bird can turn, in metres per second squared.
    pub agility: f32,
    pub seed: u32,
}

impl Default for FlockSettings {
    fn default() -> Self {
        Self {
            home: Vec3::new(0.0, 15.0, 0.0),
            range: 20.0,
            speed: 9.0,
            separation: 1.2,
            sight: 6.0,
            cohesion: 1.0,
            alignment: 1.0,
            avoidance: 1.5,
            wander: 1.0,
            clearance: 3.0,
            agility: 14.0,
            seed: 0,
        }
    }
}

/// A flock gathered loosely about its home, flying round it.
pub fn start(count: usize, settings: &FlockSettings) -> Vec<Bird> {
    (0..count as u32)
        .map(|i| {
            let s = mix32(settings.seed ^ i.wrapping_mul(0x9e37_79b9));
            let r = |k: u32| rand01(s, k) * 2.0 - 1.0;
            let offset = Vec3::new(r(0), r(1) * 0.3, r(2)) * settings.range * 0.4;
            // Round the home, all the same way, so the flock starts as one.
            let round = Vec3::new(-offset.z, 0.0, offset.x).normalize_or(Vec3::X);
            let velocity = (round + Vec3::new(r(3), r(4) * 0.3, r(5)) * 0.3).normalize_or(Vec3::X) * settings.speed;
            Bird {
                position: settings.home + offset,
                velocity,
                bank: 0.0,
            }
        })
        .collect()
}

/// Advances the flock by `dt` seconds ending at `time`. `lead`, if given,
/// is a place the flock is drawn to instead of its home.
pub fn step_flock(
    birds: &[Bird],
    ground: &Ground,
    lead: Option<Vec3>,
    settings: &FlockSettings,
    time: f32,
    dt: f32,
) -> Vec<Bird> {
    let home = lead.unwrap_or(settings.home);
    let speed = settings.speed.max(0.1);
    birds
        .iter()
        .enumerate()
        .map(|(i, bird)| {
            let (mut middle, mut heading, mut apart, mut seen) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 0.0f32);
            for (j, other) in birds.iter().enumerate() {
                let between = other.position - bird.position;
                let distance = between.length();
                if i == j || distance > settings.sight {
                    continue;
                }
                middle += other.position;
                heading += other.velocity;
                seen += 1.0;
                if distance < settings.separation && distance > 1e-5 {
                    apart -= between / distance * (settings.separation / distance - 1.0);
                }
            }
            let mut want = Vec3::ZERO;
            if seen > 0.0 {
                want += (middle / seen - bird.position) * settings.cohesion * 0.5;
                want += (heading / seen - bird.velocity) * settings.alignment * 0.6;
            }
            want += apart * settings.avoidance * speed;
            // Home: nothing inside the range, a growing pull beyond it.
            let away = bird.position - home;
            let beyond = (away.length() / settings.range.max(0.1) - 0.7).max(0.0);
            want -= away.normalize_or(Vec3::ZERO) * beyond * beyond * speed * 4.0;
            // Stay level on the whole, and clear of the ground.
            want.y -= bird.velocity.y * 0.8;
            let low = ground.height(bird.position.x, bird.position.z) + settings.clearance - bird.position.y;
            if low > -settings.clearance {
                want.y += (low + settings.clearance) / settings.clearance.max(0.1) * speed * 1.5;
            }
            // Each bird's own restlessness, smooth in time.
            let at = Vec3::new(i as f32 * 3.7, time * 0.35, settings.seed as f32 * 0.001);
            want += noise::curl3(at, settings.seed ^ 0x3c6e_f372) * settings.wander * speed * 0.3;
            let turn = want.clamp_length_max(settings.agility);
            let mut velocity = bird.velocity + turn * dt;
            let pace = velocity.length().clamp(speed * 0.7, speed * 1.35);
            velocity = velocity.normalize_or(Vec3::X) * pace;
            // Lean into the turn: sideways acceleration against gravity.
            let level = Vec3::new(velocity.x, 0.0, velocity.z).normalize_or(Vec3::X);
            let sideways = turn.dot(Vec3::new(level.z, 0.0, -level.x));
            let lean = atan2(sideways, 9.81).clamp(-1.1, 1.1);
            Bird {
                position: bird.position + velocity * dt,
                velocity,
                bank: bird.bank + (lean - bird.bank) * (6.0 * dt).min(1.0),
            }
        })
        .collect()
}

/// A simple bird facing +Z with its wings at `beat` (-1 fully down, 1
/// fully up): a body, a tail and two-part wings, `span` metres tip to tip.
pub fn bird(span: f32, beat: f32, color: Vec3) -> Geometry {
    let mut g = Geometry::new();
    let s = span;
    // Body: a long diamond.
    let (nose, tail) = (Vec3::new(0.0, 0.0, 0.2 * s), Vec3::new(0.0, 0.0, -0.18 * s));
    let ring = [
        Vec3::new(0.035 * s, 0.0, 0.03 * s),
        Vec3::new(0.0, 0.03 * s, 0.03 * s),
        Vec3::new(-0.035 * s, 0.0, 0.03 * s),
        Vec3::new(0.0, -0.03 * s, 0.03 * s),
    ];
    let first = g.add_points([nose, tail].into_iter().chain(ring));
    for k in 0..4u32 {
        let (a, b) = (first + 2 + k, first + 2 + (k + 1) % 4);
        g.add_polygon(&[first, a, b]);
        g.add_polygon(&[first + 1, b, a]);
    }
    // Tail fan.
    let fan = g.add_points([
        tail,
        Vec3::new(0.05 * s, 0.0, -0.3 * s),
        Vec3::new(-0.05 * s, 0.0, -0.3 * s),
    ]);
    g.add_polygon(&[fan, fan + 1, fan + 2]);
    // Wings: the inner half swings at the shoulder, the outer half bends a little more.
    let inner = beat * 0.6;
    let outer = inner + beat * 0.5 - 0.15;
    for side in [1.0f32, -1.0] {
        let shoulder = Vec3::new(0.03 * s * side, 0.01 * s, 0.05 * s);
        let elbow = shoulder + Vec3::new(cos(inner) * side, sin(inner), 0.0) * 0.22 * s;
        let tip = elbow + Vec3::new(cos(outer) * side, sin(outer), -0.25) * 0.25 * s;
        let chord = Vec3::new(0.0, 0.0, -0.13 * s);
        let w = g.add_points([shoulder, elbow, elbow + chord * 0.8, shoulder + chord, tip]);
        let (quad, tri) = ([w, w + 1, w + 2, w + 3], [w + 1, w + 4, w + 2]);
        if side > 0.0 {
            g.add_polygon(&[quad[3], quad[2], quad[1], quad[0]]);
            g.add_polygon(&[tri[2], tri[1], tri[0]]);
        } else {
            g.add_polygon(&quad);
            g.add_polygon(&tri);
        }
    }
    let n = g.num_points();
    g.points_mut()
        .set(names::CD, vec![color; n])
        .expect("one colour per point");
    g
}

/// The flock as instances: `shape` on every bird if given, else a simple
/// bird in one of `POSES` wing positions, each bird at its own point in
/// the beat. Instances carry `id` and `v`.
pub fn draw(
    birds: &[Bird],
    shape: Option<&Arc<Geometry>>,
    span: f32,
    flaps: f32,
    color: Vec3,
    time: f32,
    seed: u32,
) -> Geometry {
    const POSES: usize = 8;
    let mut instances = Instances::default();
    let prototypes: Vec<u32> = match shape {
        Some(shape) => vec![instances.add_prototype(shape.clone())],
        None => (0..POSES)
            .map(|k| {
                instances.add_prototype(Arc::new(bird(
                    span,
                    sin(k as f32 / POSES as f32 * std::f32::consts::TAU),
                    color,
                )))
            })
            .collect(),
    };
    for (i, b) in birds.iter().enumerate() {
        let phase = (time * flaps + rand01(seed ^ 0x7ed5_5d16, i as u32)).rem_euclid(1.0);
        let prototype = prototypes[((phase * prototypes.len() as f32) as usize).min(prototypes.len() - 1)];
        let level = Vec3::new(b.velocity.x, 0.0, b.velocity.z);
        let yaw = atan2(b.velocity.x, b.velocity.z);
        let pitch = -atan2(b.velocity.y, level.length());
        let turn = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(-b.bank);
        instances.push(prototype, Mat4::from_rotation_translation(turn, b.position));
    }
    instances
        .attribs
        .set(names::ID, (0..birds.len() as i32).collect::<Vec<_>>())
        .expect("one id per bird");
    instances
        .attribs
        .set(names::V, birds.iter().map(|b| b.velocity).collect::<Vec<_>>())
        .expect("one velocity per bird");
    let mut out = Geometry::new();
    out.instances = instances;
    // Which way the flock as a whole is going, for a camera that follows it.
    let heading = (birds.iter().map(|b| b.velocity).sum::<Vec3>() * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
    let detail = out.attribs_mut(AttribClass::Detail);
    detail.resize(1);
    detail.set("heading", vec![heading]).expect("one heading");
    out
}

pub fn register(registry: &mut Registry) {
    registry.add(
        ground_inputs(
            NodeDef::new(
                "flock",
                "fx",
                "A flock of birds wheeling about in the air: each keeps near its neighbours, flies the way they fly, and keeps a little apart. Drawn as simple birds beating their wings, or as copies of `bird` if something is wired. Wire `lead` to draw the flock after a moving thing.",
            )
            .optional_input("bird", ValueType::Geometry)
            .optional_input("lead", ValueType::Geometry),
        )
        .param(start_param(-48))
        .param(ParamDef::int("count", 60).range(1.0, 3000.0).doc("Number of birds."))
        .param(ParamDef::vec3("home", [0.0, 15.0, 0.0]).doc("Middle of the air the flock keeps to, in metres."))
        .param(ParamDef::float("range", 20.0).range(1.0, 2000.0).doc("How far from home the birds go before they turn back, in metres."))
        .param(ParamDef::float("speed", 9.0).range(0.1, 60.0).doc("Cruising speed in metres per second: 9 for starlings, 15 for swifts, 2 for fish."))
        .param(ParamDef::float("separation", 1.2).range(0.05, 50.0).doc("Distance birds keep from each other, in metres."))
        .param(ParamDef::float("sight", 6.0).range(0.5, 200.0).doc("How far a bird sees its neighbours, in metres. Larger makes one tight flock, smaller several loose ones."))
        .param(ParamDef::float("cohesion", 1.0).range(0.0, 5.0).doc("How strongly birds close up on their neighbours."))
        .param(ParamDef::float("alignment", 1.0).range(0.0, 5.0).doc("How strongly birds turn to fly the way their neighbours fly."))
        .param(ParamDef::float("wander", 1.0).range(0.0, 5.0).doc("How restless each bird is."))
        .param(ParamDef::float("clearance", 3.0).range(0.0, 500.0).doc("Lowest the birds fly above the ground, in metres."))
        .param(ParamDef::float("span", 0.4).range(0.02, 10.0).doc("Wing span of the built-in bird, in metres."))
        .param(ParamDef::float("flaps", 4.0).range(0.0, 30.0).doc("Wing beats per second of the built-in bird."))
        .param(ParamDef::color("color", [0.06, 0.06, 0.07]).doc("Colour of the built-in bird."))
        .param(ParamDef::int("seed", 0).doc("Changes where the birds start and how they wander."))
        .feedback()
        .cook(|c| {
            let settings = FlockSettings {
                home: c.vec3("home"),
                range: c.f32("range"),
                speed: c.f32("speed"),
                separation: c.f32("separation"),
                sight: c.f32("sight"),
                cohesion: c.f32("cohesion"),
                alignment: c.f32("alignment"),
                wander: c.f32("wander"),
                clearance: c.f32("clearance"),
                seed: c.seed("seed"),
                ..Default::default()
            };
            let count = c.usize("count");
            let time = c.time() as f32;
            let lead = c.opt::<Arc<Geometry>>("lead")?.map(|g| g.bounds()).filter(|b| !b.is_empty()).map(|b| b.centre());
            let birds = match c.state::<Vec<Bird>>().filter(|b| b.len() == count) {
                None => start(count, &settings),
                Some(before) => step_flock(before, &ground(c)?, lead, &settings, time, frame_seconds(c)),
            };
            let shape = c.opt::<Arc<Geometry>>("bird")?;
            let out = draw(&birds, shape.as_ref(), c.f32("span"), c.f32("flaps"), c.vec3("color"), time, settings.seed);
            c.set_state(birds);
            Ok(out.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fly(frames: usize, settings: &FlockSettings) -> Vec<Bird> {
        let ground = Ground::Flat(0.0);
        let mut birds = start(80, settings);
        for frame in 0..frames {
            birds = step_flock(&birds, &ground, None, settings, frame as f32 / 24.0, 1.0 / 24.0);
        }
        birds
    }

    #[test]
    fn the_flock_stays_together_near_home_above_the_ground() {
        let settings = FlockSettings::default();
        let birds = fly(600, &settings);
        for b in &birds {
            assert!(
                b.position.is_finite() && b.position.distance(settings.home) < settings.range * 1.6,
                "strayed to {:?}",
                b.position
            );
            assert!(b.position.y > 1.0, "low at {}", b.position.y);
            let pace = b.velocity.length();
            assert!(pace >= settings.speed * 0.69 && pace <= settings.speed * 1.36);
            assert!(b.bank.abs() <= 1.11);
        }
        assert!(fly(100, &settings) == fly(100, &settings));
    }

    #[test]
    fn birds_fly_the_way_their_neighbours_do_and_keep_apart() {
        let settings = FlockSettings::default();
        let birds = fly(400, &settings);
        // Neighbours head roughly the same way.
        let (mut agree, mut pairs, mut closest) = (0.0, 0.0, f32::INFINITY);
        for (i, a) in birds.iter().enumerate() {
            for b in &birds[i + 1..] {
                let d = a.position.distance(b.position);
                closest = closest.min(d);
                if d < settings.sight * 0.5 {
                    agree += a.velocity.normalize().dot(b.velocity.normalize());
                    pairs += 1.0;
                }
            }
        }
        assert!(
            pairs > 20.0 && agree / pairs > 0.7,
            "agreement {} over {pairs} pairs",
            agree / pairs
        );
        assert!(closest > 0.15, "two birds {closest} m apart");
    }

    #[test]
    fn a_lead_draws_the_flock_after_it() {
        let settings = FlockSettings::default();
        let ground = Ground::Flat(0.0);
        let mut birds = start(40, &settings);
        let lead = Vec3::new(80.0, 15.0, 0.0);
        for frame in 0..480 {
            birds = step_flock(&birds, &ground, Some(lead), &settings, frame as f32 / 24.0, 1.0 / 24.0);
        }
        let middle = birds.iter().map(|b| b.position).sum::<Vec3>() / 40.0;
        assert!(middle.distance(lead) < settings.range, "the flock is at {middle:?}");
    }

    #[test]
    fn birds_are_drawn_facing_the_way_they_fly() {
        let model = bird(0.4, 0.5, Vec3::ONE);
        model.validate().unwrap();
        let b = model.bounds();
        assert!(
            (b.size().x - 0.4).abs() < 0.12 && b.max.z > 0.07 && b.min.z < -0.1,
            "{b:?}"
        );
        let east = Bird {
            position: Vec3::new(5.0, 10.0, 0.0),
            velocity: Vec3::new(9.0, 0.0, 0.0),
            bank: 0.0,
        };
        let drawn = draw(&[east], None, 0.4, 4.0, Vec3::ONE, 0.3, 0);
        drawn.validate().unwrap();
        assert_eq!((drawn.instances.len(), drawn.instances.prototypes().len()), (1, 8));
        let nose = drawn.instances.transforms()[0].transform_point3(Vec3::new(0.0, 0.0, 0.2 * 0.4));
        assert!(nose.distance(Vec3::new(5.08, 10.0, 0.0)) < 1e-4, "{nose:?}");
        let heading = drawn.attribs(AttribClass::Detail).get::<Vec3>("heading").unwrap()[0];
        assert!(heading.distance(Vec3::X) < 1e-5);
    }
}
