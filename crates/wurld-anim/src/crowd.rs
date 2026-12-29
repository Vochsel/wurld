//! Crowds: many figures walking paths and standing about, each with its own
//! body, clip, pace and timing.
//!
//! A crowd is a pure function of time. Nothing is simulated, so any frame
//! can be cooked on its own and gives what playing up to it would have.
//! Each walker's place is its start plus its speed times the time, folded
//! onto its path; people who come close step aside from each other by an
//! amount that depends only on how near they are at that moment.

use crate::clip;
use crate::ground::Ground;
use crate::nodes::{stand, time_param};
use crate::path::{Ends, Path};
use crate::skin::{SkinMethod, skin_with};
use std::collections::BTreeMap;
use std::sync::Arc;
use wurld_core::hash::{mix32, rand01};
use wurld_core::{Clip, Geometry, Instances, Mat4, Skeleton, Vec3};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// How a crowd is laid out and moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrowdSettings {
    pub count: usize,
    pub seed: u32,
    /// Fraction by which walkers' speeds differ from their clip's own speed.
    pub speed_variation: f32,
    /// Fraction by which heights differ.
    pub scale_variation: f32,
    /// Width of the band along each path that people walk in, in metres.
    pub spread: f32,
    /// Room people keep between each other, in metres.
    pub space: f32,
    /// Fraction of people who stand about instead of walking.
    pub standing: f32,
    /// Whether people walk the paths in both directions.
    pub both_ways: bool,
    /// What walkers do at the end of an open path.
    pub ends: Ends,
}

impl Default for CrowdSettings {
    fn default() -> Self {
        Self {
            count: 12,
            seed: 0,
            speed_variation: 0.15,
            scale_variation: 0.06,
            spread: 2.0,
            space: 0.7,
            standing: 0.0,
            both_ways: true,
            ends: Ends::Turn,
        }
    }
}

/// One person of a crowd at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Agent {
    /// Where they stand. The height is the path's; the ground is applied later.
    pub position: Vec3,
    /// The way they face, level and of unit length.
    pub direction: Vec3,
    pub scale: f32,
    pub walking: bool,
    /// Index into the walking clips, or the standing clips, by `walking`.
    pub clip: usize,
    /// Seconds into their clip.
    pub clip_time: f32,
    /// Random bits of their own, for choosing a body.
    pub variant: u32,
}

/// The crowd at `time`. `walk_speeds` holds the speed each walking clip was
/// made for, in metres per second, and `standing_clips` the number of clips
/// to stand with; people are shared out among them. With no walking clips
/// everyone stands, and with no standing clips everyone walks.
pub fn agents(
    paths: &[Path],
    walk_speeds: &[f32],
    standing_clips: usize,
    time: f32,
    settings: &CrowdSettings,
) -> Vec<Agent> {
    let total: f32 = paths.iter().map(Path::length).sum();
    if paths.is_empty() || total <= 0.0 || (walk_speeds.is_empty() && standing_clips == 0) {
        return Vec::new();
    }
    let standing = if walk_speeds.is_empty() {
        1.0
    } else if standing_clips == 0 {
        0.0
    } else {
        settings.standing
    };
    // Where each person would be with nobody else about, and the level
    // direction to their path's right, which is the way they step aside.
    let mut people: Vec<(Agent, Vec3)> = (0..settings.count as u32)
        .map(|i| {
            let seed = mix32(settings.seed ^ i.wrapping_mul(0x9e37_79b9));
            let r = |k: u32| rand01(seed, k);
            // A path, by length, so long paths are not emptier than short ones.
            let mut along = r(0) * total;
            let mut path = &paths[0];
            for candidate in paths {
                path = candidate;
                if along < candidate.length() {
                    break;
                }
                along -= candidate.length();
            }
            let along = along.min(path.length());
            let scale = 1.0 + (r(1) * 2.0 - 1.0) * settings.scale_variation;
            let lane = (r(2) - 0.5) * settings.spread;
            let walking = r(3) >= standing;
            let variant = mix32(seed ^ 0x85eb_ca6b);
            let (position, direction, clip, clip_time) = if walking {
                let clip = (r(4) * walk_speeds.len() as f32) as usize % walk_speeds.len();
                let natural = (walk_speeds[clip] * scale).max(0.05);
                let speed = natural * (1.0 + (r(5) * 2.0 - 1.0) * settings.speed_variation);
                let ends = if path.closed { Ends::Loop } else { settings.ends };
                let reverse = settings.both_ways && r(6) < 0.5;
                let covered = speed * time;
                let (position, direction) = match (reverse, ends) {
                    // Going the other way round a loop.
                    (true, Ends::Loop) => {
                        let (p, d) = path.travel(along - covered, ends);
                        (p, -d)
                    }
                    // On a there-and-back path, the other way is half a lap on.
                    (true, _) => path.travel(2.0 * path.length() - along + covered, Ends::Turn),
                    (false, _) => path.travel(along + covered, ends),
                };
                // The clip plays with the ground covered, so feet do not slide.
                (position, direction, clip, r(7) * 10.0 + covered / natural)
            } else {
                let (position, direction) = path.at(along);
                // Standing people gather beside the path, facing any way.
                let angle = r(5) * std::f32::consts::TAU;
                let facing = Vec3::new(wurld_core::math::sin(angle), 0.0, wurld_core::math::cos(angle));
                let aside = Vec3::new(direction.z, 0.0, -direction.x) * lane;
                let clip = (r(4) * standing_clips as f32) as usize % standing_clips;
                (position + aside, facing, clip, r(7) * 20.0 + time)
            };
            let level = (direction * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
            // The path's own right, whichever way this person walks it.
            let (_, forward) = path.at(path.wrap(along, Ends::Stop).0);
            let right = Vec3::new(-forward.z, 0.0, forward.x).normalize_or(Vec3::X);
            let position = if walking { position + right * lane } else { position };
            let agent = Agent {
                position,
                direction: level,
                scale,
                walking,
                clip,
                clip_time,
                variant,
            };
            (agent, right)
        })
        .collect();
    // Stepping aside. Each walker moves across its path, away from whoever
    // is near, more the nearer they are. It depends only on where people
    // are now, so it needs no memory and is smooth in time.
    let reach = settings.space * 3.0;
    if settings.space > 0.0 {
        let base: Vec<Vec3> = people.iter().map(|(a, _)| a.position).collect();
        for (i, (agent, right)) in people.iter_mut().enumerate() {
            if !agent.walking {
                continue;
            }
            let mut aside = 0.0;
            for (j, other) in base.iter().enumerate() {
                let gap = (base[i] - *other) * Vec3::new(1.0, 0.0, 1.0);
                let distance = gap.length();
                if i == j || distance >= reach {
                    continue;
                }
                let across = gap.dot(*right);
                // Dead ahead: the lower index goes right, the other left.
                let side = if across.abs() > 1e-3 {
                    across.signum()
                } else if i < j {
                    1.0
                } else {
                    -1.0
                };
                let near = 1.0 - distance / reach;
                aside += side * near * near * settings.space * 0.6;
            }
            agent.position += *right * aside.clamp(-settings.space * 1.5, settings.space * 1.5);
        }
    }
    people.into_iter().map(|(agent, _)| agent).collect()
}

/// The inputs of the crowd node, gathered.
pub struct Cast<'a> {
    pub bodies: &'a [Arc<Geometry>],
    pub skeleton: &'a Skeleton,
    pub walks: &'a [Arc<Clip>],
    pub stands: &'a [Arc<Clip>],
    /// Poses each clip is cut into, shared between people. 0 gives everyone their own.
    pub poses: usize,
    pub method: SkinMethod,
    /// How much people's colours differ: 0 leaves the bodies as made.
    pub tint: f32,
}

/// Builds the crowd as packed instances: one posed body per prototype,
/// placed where each agent stands on the ground. Instances carry `agent`
/// (the person's number), `walking` (1 or 0) and, with a tint, `Cd`.
pub fn build(crowd: &[Agent], cast: &Cast, ground: &Ground) -> Result<Geometry, wurld_core::GeometryError> {
    let mut instances = Instances::default();
    let mut shared: BTreeMap<(usize, bool, usize, usize), u32> = BTreeMap::new();
    let (mut ids, mut walking, mut tints) = (Vec::new(), Vec::new(), Vec::new());
    for (i, agent) in crowd.iter().enumerate() {
        let body = agent.variant as usize % cast.bodies.len();
        let clip = if agent.walking {
            &cast.walks[agent.clip]
        } else {
            &cast.stands[agent.clip]
        };
        let duration = clip.duration.max(1e-3);
        // With shared poses, the time snaps to the nearest of them.
        let (step, time) = if cast.poses > 0 {
            let phase = (agent.clip_time / duration).rem_euclid(1.0);
            let step = ((phase * cast.poses as f32 + 0.5) as usize) % cast.poses;
            (step, step as f32 / cast.poses as f32 * duration)
        } else {
            (i, agent.clip_time)
        };
        let key = if cast.poses > 0 {
            (body, agent.walking, agent.clip, step)
        } else {
            (usize::MAX, false, 0, i)
        };
        let prototype = match shared.get(&key) {
            Some(prototype) => *prototype,
            None => {
                let pose = clip::sample_in_place(clip, cast.skeleton, time);
                let posed = skin_with(&cast.bodies[body], cast.skeleton, &pose, cast.method, &Mat4::IDENTITY)?;
                let prototype = instances.add_prototype(Arc::new(posed));
                shared.insert(key, prototype);
                prototype
            }
        };
        let y = ground.height(agent.position.x, agent.position.z);
        instances.push(
            prototype,
            stand(agent.position, y, agent.direction) * Mat4::from_scale(Vec3::splat(agent.scale)),
        );
        ids.push(i as i32);
        walking.push(i32::from(agent.walking));
        tints.push(
            Vec3::ONE
                - Vec3::new(
                    rand01(agent.variant, 1),
                    rand01(agent.variant, 2),
                    rand01(agent.variant, 3),
                ) * cast.tint,
        );
    }
    if cast.tint > 0.0 {
        instances.attribs.set(wurld_core::names::CD, tints)?;
    }
    instances.attribs.set("agent", ids)?;
    instances.attribs.set("walking", walking)?;
    let mut geometry = Geometry::new();
    geometry.instances = instances;
    Ok(geometry)
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "crowd",
            "rig",
            "A crowd: people walking along paths and standing about, each with a body, a clip, a pace, a size and a timing of their own, stepping aside from each other as they pass. Clips that travel are walked; clips that stay put are stood with. Any frame cooks on its own.",
        )
        .multi_input("characters", ValueType::Geometry)
        .input("skeleton", ValueType::Skeleton)
        .multi_input("clips", ValueType::Clip)
        .input("paths", ValueType::Geometry)
        .optional_input("ground", ValueType::Any)
        .param(time_param())
        .param(ParamDef::int("count", 12).range(0.0, 2000.0).doc("Number of people."))
        .param(ParamDef::float("standing", 0.25).range(0.0, 1.0).doc("Fraction of people who stand beside the paths instead of walking, if a clip that stays in place is wired."))
        .param(ParamDef::float("spread", 2.0).range(0.0, 30.0).doc("Width of the band along each path that people use, in metres."))
        .param(ParamDef::float("space", 0.7).range(0.0, 3.0).doc("Room people keep between each other when they pass, in metres. 0 lets them walk through each other."))
        .param(ParamDef::float("speed_variation", 0.15).range(0.0, 0.5).doc("How much walking speeds differ, as a fraction. Each person's clip plays to match their speed."))
        .param(ParamDef::float("scale_variation", 0.06).range(0.0, 0.3).doc("How much heights differ, as a fraction."))
        .param(ParamDef::float("tint_variation", 0.35).range(0.0, 1.0).doc("How much people's colours differ: each instance is tinted by its own `Cd`. 0 leaves the bodies as made."))
        .param(ParamDef::bool("both_ways", true).doc("People walk the paths in both directions."))
        .param(ParamDef::choice("ends", &["turn", "loop"]).doc("At the end of an open path: turn round and walk back, or start again at the beginning. Closed paths are walked round."))
        .param(ParamDef::int("poses", 0).range(0.0, 64.0).doc("0 gives every person their own pose, which is smooth. A number shares that many poses per clip between people, which is far lighter for hundreds of distant figures but steps slightly."))
        .param(ParamDef::choice("method", &["linear", "dual_quaternion"]).doc("How the bodies are skinned: `linear` is fast, `dual_quaternion` keeps volume at twisted joints."))
        .param(ParamDef::int("seed", 0).doc("Changes who is where."))
        .cook(|c| {
            let bodies = c.all::<Arc<Geometry>>("characters")?;
            let skeleton = c.get::<Arc<Skeleton>>("skeleton")?;
            let clips = c.all::<Arc<Clip>>("clips")?;
            if bodies.is_empty() || clips.is_empty() {
                return Err("a crowd needs at least one character and one clip".into());
            }
            // Clips that cover ground are walks; the rest are for standing.
            let (walks, stands): (Vec<_>, Vec<_>) = clips.into_iter().partition(|clip| clip::natural_speed(clip, &skeleton) > 0.1);
            let speeds: Vec<f32> = walks.iter().map(|clip| clip::natural_speed(clip, &skeleton)).collect();
            let paths = Path::all(&*c.geometry("paths")?);
            if paths.is_empty() {
                return Err("the input `paths` has no curves".into());
            }
            let settings = CrowdSettings {
                count: c.usize("count"),
                seed: c.seed("seed"),
                speed_variation: c.f32("speed_variation"),
                scale_variation: c.f32("scale_variation"),
                spread: c.f32("spread"),
                space: c.f32("space"),
                standing: c.f32("standing"),
                both_ways: c.bool("both_ways"),
                ends: Ends::from_name(c.str("ends")),
            };
            let crowd = agents(&paths, &speeds, stands.len(), c.f32("time"), &settings);
            let cast = Cast {
                bodies: &bodies,
                skeleton: &skeleton,
                walks: &walks,
                stands: &stands,
                poses: c.usize("poses"),
                method: if c.str("method") == "dual_quaternion" { SkinMethod::DualQuaternion } else { SkinMethod::Linear },
                tint: c.f32("tint_variation"),
            };
            let ground = Ground::from_value(c.value("ground"), 0.0)?;
            Ok(build(&crowd, &cast, &ground)?.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procedural::{IdleSettings, WalkSettings, humanoid, idle_clip, mannequin, walk_clip};

    fn street() -> Vec<Path> {
        vec![Path::new(vec![Vec3::ZERO, Vec3::new(0.0, 0.0, 40.0)], false).unwrap()]
    }

    #[test]
    fn crowds_are_a_function_of_time_alone() {
        let settings = CrowdSettings {
            count: 30,
            standing: 0.3,
            ..Default::default()
        };
        let a = agents(&street(), &[1.4, 1.1], 1, 7.3, &settings);
        let b = agents(&street(), &[1.4, 1.1], 1, 7.3, &settings);
        assert_eq!(a, b);
        assert_eq!(a.len(), 30);
        assert!(a.iter().any(|p| p.walking) && a.iter().any(|p| !p.walking));
        let other = agents(&street(), &[1.4, 1.1], 1, 7.3, &CrowdSettings { seed: 9, ..settings });
        assert_ne!(a, other);
    }

    #[test]
    fn walkers_cover_ground_at_their_own_pace_and_stay_near_the_path() {
        let settings = CrowdSettings {
            count: 20,
            space: 0.0,
            ..Default::default()
        };
        let (dt, speed) = (0.5, 1.4);
        let before = agents(&street(), &[speed], 0, 3.0, &settings);
        let after = agents(&street(), &[speed], 0, 3.0 + dt, &settings);
        let mut turned = 0;
        for (a, b) in before.iter().zip(&after) {
            assert!(a.walking && a.position.x.abs() <= settings.spread * 0.5 + 1e-3);
            assert!((0.0..=40.0).contains(&a.position.z));
            if a.direction.dot(b.direction) < 0.0 {
                turned += 1;
                continue;
            }
            let pace = a.position.distance(b.position) / dt;
            assert!(
                (pace / (speed * a.scale) - 1.0).abs() <= settings.speed_variation + 0.02,
                "pace {pace}"
            );
            // The clip advances by the ground covered over the clip's own speed.
            let played = (b.clip_time - a.clip_time) * speed * a.scale;
            assert!(
                (played - pace * dt).abs() < 0.02,
                "the clip plays {played} m for {} m walked",
                pace * dt
            );
            assert_eq!(b.position.z > a.position.z, a.direction.z > 0.0);
        }
        assert!(turned < 4);
        assert!(before.iter().any(|a| a.direction.z > 0.0) && before.iter().any(|a| a.direction.z < 0.0));
    }

    /// The closest any two people come over a minute.
    fn closest(settings: &CrowdSettings) -> f32 {
        let mut closest = f32::INFINITY;
        for step in 0..600 {
            let crowd = agents(&street(), &[1.4], 0, step as f32 * 0.1, settings);
            for (i, a) in crowd.iter().enumerate() {
                for b in &crowd[i + 1..] {
                    closest = closest.min(a.position.distance(b.position));
                }
            }
        }
        closest
    }

    #[test]
    fn people_step_aside_from_each_other() {
        // One narrow lane walked both ways: without care, people pass through each other.
        let through = CrowdSettings {
            count: 8,
            spread: 0.0,
            space: 0.0,
            speed_variation: 0.3,
            ..Default::default()
        };
        assert!(closest(&through) < 0.1);
        let aside = CrowdSettings { space: 0.7, ..through };
        assert!(closest(&aside) > 0.5, "closest pass {}", closest(&aside));
    }

    #[test]
    fn stepping_aside_is_smooth() {
        let settings = CrowdSettings {
            count: 16,
            spread: 0.5,
            ..Default::default()
        };
        for step in 0..300 {
            let t = step as f32 * 0.1;
            let now = agents(&street(), &[1.4], 0, t, &settings);
            let next = agents(&street(), &[1.4], 0, t + 1.0 / 30.0, &settings);
            for (a, b) in now.iter().zip(&next) {
                // Turning at the end of the street aside, nobody jumps.
                if a.direction.dot(b.direction) > 0.0 {
                    assert!(
                        a.position.distance(b.position) < 0.25,
                        "a jump of {} m at {t}",
                        a.position.distance(b.position)
                    );
                }
            }
        }
    }

    #[test]
    fn a_crowd_is_built_of_instances_on_the_ground() {
        let skeleton = humanoid(1.75);
        let body = Arc::new(mannequin(&skeleton, 6, [Vec3::ONE; 4]));
        let walk = Arc::new(walk_clip(&skeleton, &WalkSettings::default()));
        let idle = Arc::new(idle_clip(&skeleton, &IdleSettings::default()));
        let settings = CrowdSettings {
            count: 40,
            standing: 0.3,
            ..Default::default()
        };
        let speed = clip::natural_speed(&walk, &skeleton);
        let crowd = agents(&street(), &[speed], 1, 2.0, &settings);
        let cast = |poses| Cast {
            bodies: std::slice::from_ref(&body),
            skeleton: &skeleton,
            walks: std::slice::from_ref(&walk),
            stands: std::slice::from_ref(&idle),
            poses,
            method: SkinMethod::Linear,
            tint: 0.3,
        };
        let own = build(&crowd, &cast(0), &Ground::Flat(3.0)).unwrap();
        assert_eq!((own.instances.len(), own.instances.prototypes().len()), (40, 40));
        own.validate().unwrap();
        let shared = build(&crowd, &cast(8), &Ground::Flat(3.0)).unwrap();
        assert_eq!(shared.instances.len(), 40);
        assert!(shared.instances.prototypes().len() <= 16);
        // Everyone stands on the ground: the lowest point of each body is at its level.
        let bounds = shared.bounds();
        assert!((bounds.min.y - 3.0).abs() < 0.08, "feet at {}", bounds.min.y);
        assert!(bounds.max.y > 4.5 && bounds.max.y < 5.1);
    }
}
