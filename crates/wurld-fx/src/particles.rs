//! Particles: points that are born, pushed about, collide and die.
//!
//! A particle is a point with `P`, `v` (metres per second), `age` and
//! `life` (seconds), `id`, `pscale` (radius in metres) and `Cd`. Renderers
//! draw a cloud of bare points with `pscale` as spheres, blurred by `v`.
//! `hit` is 1 on the frame a particle strikes something and `dying` is 1 on
//! its last frame, so a second system can be born from those moments.

use crate::sim::{Collider, cone};
use std::sync::Arc;
use wurld_anim::ground::Ground;
use wurld_core::hash::{mix32, rand01};
use wurld_core::math::smoothstep;
use wurld_core::{AttribClass, Geometry, Vec3, names, noise};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// What a particle does when it strikes the ground or a collider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnHit {
    Bounce,
    Stick,
    Die,
    /// Pass through: nothing is solid.
    Ignore,
}

/// Which points of the emitter give birth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmitFrom {
    /// Every point (or the whole surface), all the time.
    All,
    /// Points whose `hit` is 1: where the emitter's own particles struck something.
    Hit,
    /// Points whose `dying` is 1: where the emitter's own particles ended.
    Dying,
}

/// Emission and forces for a particle system.
#[derive(Clone, Debug, PartialEq)]
pub struct ParticleSettings {
    /// Acceleration in metres per second squared.
    pub gravity: Vec3,
    /// Velocity of the air in metres per second. It acts through `drag`.
    pub wind: Vec3,
    /// How quickly a particle takes up the speed of the air, per second.
    pub drag: f32,
    /// Speed of curl-noise swirls in the air, in metres per second.
    pub turbulence: f32,
    /// Size of those swirls in metres.
    pub turbulence_size: f32,
    /// Particles born per second, or per event when emitting from hits or deaths.
    pub rate: f32,
    /// Seconds a particle lives.
    pub life: f32,
    /// Fraction by which lives differ.
    pub life_variation: f32,
    /// Speed at birth in metres per second.
    pub speed: f32,
    pub speed_variation: f32,
    /// Direction at birth.
    pub direction: Vec3,
    /// Half-angle in radians of the cone about the direction.
    pub spread: f32,
    /// Use the emitter's normals as the direction.
    pub along_normal: bool,
    /// Fraction of the emitter's own velocity a particle starts with.
    pub inherit: f32,
    pub emit_from: EmitFrom,
    pub on_hit: OnHit,
    /// Fraction of speed kept along the normal after a bounce.
    pub bounce: f32,
    /// Fraction of speed lost along the surface at a bounce.
    pub friction: f32,
    /// Radius in metres.
    pub size: f32,
    pub size_variation: f32,
    /// How much a particle shrinks over the last part of its life, 0 to 1.
    pub shrink: f32,
    pub color: Vec3,
    /// Colour at the end of life.
    pub color_end: Vec3,
    /// Most particles alive at once.
    pub max: usize,
    pub substeps: u32,
    pub seed: u32,
}

impl Default for ParticleSettings {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            wind: Vec3::ZERO,
            drag: 0.0,
            turbulence: 0.0,
            turbulence_size: 1.0,
            rate: 100.0,
            life: 2.0,
            life_variation: 0.2,
            speed: 3.0,
            speed_variation: 0.2,
            direction: Vec3::Y,
            spread: 0.3,
            along_normal: false,
            inherit: 0.0,
            emit_from: EmitFrom::All,
            on_hit: OnHit::Bounce,
            bounce: 0.4,
            friction: 0.2,
            size: 0.02,
            size_variation: 0.3,
            shrink: 0.0,
            color: Vec3::ONE,
            color_end: Vec3::ONE,
            max: 100_000,
            substeps: 1,
            seed: 0,
        }
    }
}

/// What a simulation carries between frames besides its particles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Emission {
    /// The id the next particle gets.
    pub next_id: u32,
    /// The part of a particle owed from earlier frames.
    pub owed: f32,
}

/// What is solid around the particles.
pub struct World<'a> {
    pub ground: &'a Ground,
    pub colliders: &'a [Collider],
}

/// One particle while it is being stepped.
#[derive(Clone, Copy, Debug)]
struct Particle {
    p: Vec3,
    v: Vec3,
    age: f32,
    life: f32,
    id: u32,
    size: f32,
    hit: bool,
    stuck: bool,
}

/// A place a particle can be born.
struct Site {
    position: Vec3,
    normal: Option<Vec3>,
    velocity: Vec3,
}

/// The emitter as somewhere to draw sites from.
enum Sites<'a> {
    Points {
        geometry: &'a Geometry,
        indices: Vec<u32>,
    },
    /// Triangles and the running total of their areas.
    Surface {
        triangles: Vec<[Vec3; 3]>,
        areas: Vec<f32>,
    },
}

impl Sites<'_> {
    fn new(geometry: &Geometry, from: EmitFrom) -> Sites<'_> {
        let flagged = |name: &str| -> Vec<u32> {
            geometry.points().get::<i32>(name).map_or(Vec::new(), |flags| {
                (0..flags.len() as u32).filter(|&i| flags[i as usize] != 0).collect()
            })
        };
        match from {
            EmitFrom::Hit => Sites::Points {
                geometry,
                indices: flagged("hit"),
            },
            EmitFrom::Dying => Sites::Points {
                geometry,
                indices: flagged("dying"),
            },
            EmitFrom::All => {
                let mut triangles = Vec::new();
                let mut areas = Vec::new();
                let positions = geometry.positions();
                let mut total = 0.0;
                for prim in 0..geometry.num_prims() {
                    if geometry.prim_kind(prim) != wurld_core::PrimKind::Polygon {
                        continue;
                    }
                    let points = geometry.prim_points(prim);
                    for k in 1..points.len().saturating_sub(1) {
                        let t = [
                            positions[points[0] as usize],
                            positions[points[k] as usize],
                            positions[points[k + 1] as usize],
                        ];
                        let area = (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5;
                        if area > 0.0 {
                            total += area;
                            triangles.push(t);
                            areas.push(total);
                        }
                    }
                }
                if triangles.is_empty() {
                    Sites::Points {
                        geometry,
                        indices: (0..geometry.num_points() as u32).collect(),
                    }
                } else {
                    Sites::Surface { triangles, areas }
                }
            }
        }
    }

    fn len(&self) -> usize {
        match self {
            Sites::Points { indices, .. } => indices.len(),
            Sites::Surface { triangles, .. } => triangles.len(),
        }
    }

    /// The site for the random numbers `r`, or point `which` of a point emitter.
    fn site(&self, which: Option<usize>, r: [f32; 3]) -> Site {
        match self {
            Sites::Points { geometry, indices } => {
                let i = indices[which
                    .unwrap_or((r[0] * indices.len() as f32) as usize)
                    .min(indices.len() - 1)] as usize;
                let points = geometry.points();
                Site {
                    position: geometry.positions()[i],
                    normal: points.get::<Vec3>(names::N).map(|n| n[i]),
                    velocity: points.get::<Vec3>(names::V).map_or(Vec3::ZERO, |v| v[i]),
                }
            }
            Sites::Surface { triangles, areas } => {
                let total = areas[areas.len() - 1];
                let t = triangles[areas.partition_point(|a| *a < r[0] * total).min(triangles.len() - 1)];
                // A uniform point of the triangle.
                let (mut u, mut v) = (r[1], r[2]);
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                Site {
                    position: t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v,
                    normal: Some((t[1] - t[0]).cross(t[2] - t[0]).normalize_or(Vec3::Y)),
                    velocity: Vec3::ZERO,
                }
            }
        }
    }
}

fn read(particles: &Geometry) -> Vec<Particle> {
    let points = particles.points();
    let n = particles.num_points();
    let get = |name: &str| points.get::<f32>(name);
    let (v, age, life, size) = (points.get::<Vec3>(names::V), get("age"), get("life"), get("size"));
    let (id, stuck) = (points.get::<i32>(names::ID), points.get::<i32>("stuck"));
    (0..n)
        .map(|i| Particle {
            p: particles.positions()[i],
            v: v.map_or(Vec3::ZERO, |v| v[i]),
            age: age.map_or(0.0, |a| a[i]),
            life: life.map_or(1.0, |l| l[i]),
            id: id.map_or(i as u32, |id| id[i] as u32),
            size: size.map_or(0.02, |s| s[i]),
            hit: false,
            stuck: stuck.is_some_and(|s| s[i] != 0),
        })
        .collect()
}

fn write(particles: &[Particle], settings: &ParticleSettings, dt: f32) -> Geometry {
    let mut geometry = Geometry::from_points(particles.iter().map(|p| p.p).collect());
    let fraction = |p: &Particle| (p.age / p.life.max(1e-6)).clamp(0.0, 1.0);
    let points = geometry.points_mut();
    let set = |points: &mut wurld_core::AttribSet, name: &str, f: &dyn Fn(&Particle) -> f32| {
        points
            .set(name, particles.iter().map(f).collect::<Vec<f32>>())
            .expect("one value per particle");
    };
    set(points, "age", &|p| p.age);
    set(points, "life", &|p| p.life);
    set(points, "size", &|p| p.size);
    set(points, names::PSCALE, &|p| {
        p.size * (1.0 - settings.shrink * smoothstep(0.5, 1.0, fraction(p)))
    });
    let flags = |f: &dyn Fn(&Particle) -> bool| particles.iter().map(|p| i32::from(f(p))).collect::<Vec<i32>>();
    points
        .set(names::V, particles.iter().map(|p| p.v).collect::<Vec<Vec3>>())
        .expect("one value per particle");
    points
        .set(names::ID, particles.iter().map(|p| p.id as i32).collect::<Vec<i32>>())
        .expect("one value per particle");
    points
        .set(
            names::CD,
            particles
                .iter()
                .map(|p| settings.color.lerp(settings.color_end, fraction(p)))
                .collect::<Vec<Vec3>>(),
        )
        .expect("one value per particle");
    points.set("hit", flags(&|p| p.hit)).expect("one value per particle");
    points
        .set("dying", flags(&|p| p.age + dt >= p.life))
        .expect("one value per particle");
    points
        .set("stuck", flags(&|p| p.stuck))
        .expect("one value per particle");
    geometry
}

/// Moves one particle by `h` seconds.
fn advance(p: &mut Particle, settings: &ParticleSettings, world: &World, time: f32, h: f32) {
    if p.stuck {
        return;
    }
    let mut air = settings.wind;
    if settings.turbulence != 0.0 {
        let q = p.p / settings.turbulence_size.max(1e-3) + Vec3::new(0.0, time * 0.3, 0.0);
        air += noise::curl3(q, settings.seed ^ 0x51ed_270b) * settings.turbulence;
    }
    // Drag pulls the velocity towards the air's. The implicit form is stable for any drag.
    let pull = settings.drag * h;
    p.v = (p.v + settings.gravity * h + air * pull) / (1.0 + pull);
    p.p += p.v * h;
    if settings.on_hit == OnHit::Ignore {
        return;
    }
    let mut contact: Option<Vec3> = None;
    let floor = world.ground.height(p.p.x, p.p.z);
    if p.p.y < floor + p.size {
        p.p.y = floor + p.size;
        contact = Some(world.ground.normal(p.p.x, p.p.z));
    }
    for collider in world.colliders {
        if let Some((out, normal)) = collider.push_out(p.p, p.size) {
            p.p = out;
            contact = Some(normal);
        }
    }
    let Some(normal) = contact else { return };
    let into = p.v.dot(normal);
    if into >= 0.0 {
        return;
    }
    p.hit = true;
    match settings.on_hit {
        OnHit::Bounce => {
            let along = p.v - normal * into;
            p.v = along * (1.0 - settings.friction).clamp(0.0, 1.0) - normal * into * settings.bounce;
        }
        OnHit::Stick => {
            p.v = Vec3::ZERO;
            p.stuck = true;
        }
        OnHit::Die => p.life = p.age,
        OnHit::Ignore => {}
    }
}

/// Advances a particle system by one frame of `dt` seconds ending at
/// `time`: removes the dead, moves and collides the living, and emits new
/// particles from `emitter`. Returns the particles and what to carry on.
pub fn step_particles(
    particles: Option<&Geometry>,
    emitter: Option<&Geometry>,
    world: &World,
    settings: &ParticleSettings,
    carried: Emission,
    time: f32,
    dt: f32,
) -> (Geometry, Emission) {
    let mut alive: Vec<Particle> = particles.map(read).unwrap_or_default();
    alive.retain(|p| p.age + dt < p.life);
    let substeps = settings.substeps.max(1);
    let h = dt / substeps as f32;
    for p in &mut alive {
        for step in 0..substeps {
            advance(p, settings, world, time - dt + h * step as f32, h);
        }
        p.age += dt;
    }
    let mut carried = carried;
    let Some(emitter) = emitter.filter(|e| e.num_points() > 0) else {
        return (write(&alive, settings, dt), carried);
    };
    let sites = Sites::new(emitter, settings.emit_from);
    if sites.len() == 0 {
        return (write(&alive, settings, dt), carried);
    }
    // Who is born this frame, and where: (site, how many).
    let births: Vec<(Option<usize>, u32)> = match settings.emit_from {
        EmitFrom::All => {
            carried.owed += settings.rate.max(0.0) * dt;
            let n = carried.owed.floor();
            carried.owed -= n;
            vec![(None, n as u32)]
        }
        EmitFrom::Hit | EmitFrom::Dying => (0..sites.len())
            .map(|i| {
                // A whole number each, and the fraction as a chance.
                let whole = settings.rate.max(0.0).floor();
                let chance = settings.rate.max(0.0) - whole;
                let extra = rand01(settings.seed ^ 0x2545_f491, carried.next_id.wrapping_add(i as u32)) < chance;
                (Some(i), whole as u32 + u32::from(extra))
            })
            .collect(),
    };
    for (which, count) in births {
        for _ in 0..count {
            if alive.len() >= settings.max {
                break;
            }
            let id = carried.next_id;
            carried.next_id = carried.next_id.wrapping_add(1);
            let seed = mix32(settings.seed ^ id.wrapping_mul(0x9e37_79b9));
            let r = |k: u32| rand01(seed, k);
            let site = sites.site(which, [r(0), r(1), r(2)]);
            let axis = match (settings.along_normal, site.normal) {
                (true, Some(normal)) => normal,
                _ => settings.direction,
            };
            let speed = settings.speed * (1.0 + (r(5) * 2.0 - 1.0) * settings.speed_variation);
            let mut p = Particle {
                p: site.position,
                v: cone(axis, settings.spread, r(3), r(4)) * speed + site.velocity * settings.inherit,
                age: 0.0,
                life: (settings.life * (1.0 + (r(6) * 2.0 - 1.0) * settings.life_variation)).max(dt),
                id,
                size: (settings.size * (1.0 + (r(7) * 2.0 - 1.0) * settings.size_variation)).max(1e-5),
                hit: false,
                stuck: false,
            };
            // Born at some moment within the frame, not all at its start.
            let since = r(8) * dt;
            advance(&mut p, settings, world, time - since, since);
            p.age = since;
            alive.push(p);
        }
    }
    (write(&alive, settings, dt), carried)
}

/// Each particle as a streak: a line from where it was `seconds` ago to
/// where it is, as wide as the particle at its head and tapering to a point.
pub fn streaks(particles: &Geometry, seconds: f32, min_length: f32) -> Geometry {
    let points = particles.points();
    let n = particles.num_points();
    let (v, radius, color) = (
        points.get::<Vec3>(names::V),
        points.get::<f32>(names::PSCALE),
        points.get::<Vec3>(names::CD),
    );
    let mut out = Geometry::new();
    let (mut widths, mut colors) = (Vec::with_capacity(n * 2), Vec::with_capacity(n * 2));
    for i in 0..n {
        let head = particles.positions()[i];
        let velocity = v.map_or(Vec3::ZERO, |v| v[i]);
        let mut tail = velocity * seconds;
        if tail.length() < min_length {
            tail = velocity.normalize_or(Vec3::Y) * min_length;
        }
        let first = out.add_points([head - tail, head]);
        out.add_polyline(&[first, first + 1]);
        let width = radius.map_or(0.02, |r| r[i]) * 2.0;
        widths.extend([width * 0.15, width]);
        let c = color.map_or(Vec3::ONE, |c| c[i]);
        colors.extend([c, c]);
    }
    out.points_mut().set("width", widths).expect("one width per point");
    out.points_mut().set(names::CD, colors).expect("one colour per point");
    if let Some(material) = particles
        .attribs(AttribClass::Detail)
        .strings(names::MATERIAL)
        .filter(|m| !m.is_empty())
    {
        out.prims_mut().set_constant_str(names::MATERIAL, material.get(0));
        out.materials = particles.materials.clone();
    }
    out
}

/// Gives geometry the material wired into the optional `material` input:
/// on its primitives if it has any, otherwise as the detail attribute that
/// renderers read for clouds of points.
pub(crate) fn set_material(c: &wurld_graph::Cook, geometry: &mut Geometry) -> Result<(), wurld_graph::CookError> {
    let Some(material) = c.opt::<Arc<wurld_core::Material>>("material")? else {
        return Ok(());
    };
    if geometry.num_prims() > 0 {
        geometry.prims_mut().set_constant_str(names::MATERIAL, &material.name);
    } else {
        let detail = geometry.attribs_mut(AttribClass::Detail);
        detail.resize(1);
        detail.set_constant_str(names::MATERIAL, &material.name);
    }
    geometry.materials.insert(material.name.clone(), material);
    Ok(())
}

/// Adds the optional `material` input that [`set_material`] reads.
pub(crate) fn material_input(def: NodeDef) -> NodeDef {
    def.optional_input("material", ValueType::Material)
}

pub fn register(registry: &mut Registry) {
    registry.add(
        crate::sim::ground_inputs(
            NodeDef::new(
                "particles",
                "fx",
                "A particle system: points born from an emitter's points or surface, pushed by gravity, wind and turbulence, bouncing on the ground and colliders, dying of age. They render as small balls of their own colour, or of the `material` wired in (one that glows, for sparks). Wire another particle system in as the emitter with `emit_from` `hit` or `dying` for sparks off impacts and bursts.",
            )
            .optional_input("emitter", ValueType::Geometry)
            .optional_input("collider", ValueType::Geometry)
            .optional_input("material", ValueType::Material),
        )
        .param(crate::sim::start_param(0))
        .param(ParamDef::float("rate", 100.0).range(0.0, 100_000.0).doc("Particles born per second; with `emit_from` `hit` or `dying`, particles born per event."))
        .param(ParamDef::choice("emit_from", &["all", "hit", "dying"]).doc("`all`: the emitter's surface, or its points if it has no polygons. `hit` and `dying`: only the emitter's points marked as having struck something or as ending, which another particle system marks."))
        .param(ParamDef::float("life", 2.0).range(0.01, 600.0).doc("Seconds a particle lives."))
        .param(ParamDef::float("life_variation", 0.2).range(0.0, 1.0).doc("Fraction by which lives differ."))
        .param(ParamDef::float("speed", 3.0).range(0.0, 200.0).doc("Speed at birth, in metres per second."))
        .param(ParamDef::float("speed_variation", 0.2).range(0.0, 1.0).doc("Fraction by which starting speeds differ."))
        .param(ParamDef::vec3("direction", [0.0, 1.0, 0.0]).doc("Direction particles set off in."))
        .param(ParamDef::float("spread", 15.0).range(0.0, 180.0).doc("Half-angle in degrees of the cone of directions: 0 is a jet, 90 a hemisphere, 180 every way."))
        .param(ParamDef::bool("along_normal", false).doc("Set off along the emitter's surface normal (or its points' `N`) instead of `direction`."))
        .param(ParamDef::float("inherit", 0.0).range(0.0, 2.0).doc("Fraction of the emitter point's own velocity `v` that a particle starts with."))
        .param(ParamDef::vec3("gravity", [0.0, -9.81, 0.0]).doc("Acceleration in metres per second squared."))
        .param(ParamDef::vec3("wind", [0.0, 0.0, 0.0]).doc("Velocity of the air in metres per second. It moves particles through `drag`."))
        .param(ParamDef::float("drag", 0.0).range(0.0, 50.0).doc("How quickly a particle takes up the speed of the air, per second: 0 for a stone, 1 for a leaf, 10 for smoke."))
        .param(ParamDef::float("turbulence", 0.0).range(0.0, 20.0).doc("Speed of swirls in the air, in metres per second. Needs `drag`."))
        .param(ParamDef::float("turbulence_size", 1.0).range(0.01, 100.0).doc("Size of the swirls in metres."))
        .param(ParamDef::choice("on_hit", &["bounce", "stick", "die", "ignore"]).doc("What a particle does at the ground or a collider."))
        .param(ParamDef::float("bounce", 0.4).range(0.0, 1.0).doc("Fraction of speed kept after a bounce."))
        .param(ParamDef::float("friction", 0.2).range(0.0, 1.0).doc("Fraction of speed lost along the surface at each bounce."))
        .param(ParamDef::float("size", 0.02).range(0.0001, 10.0).doc("Radius of a particle in metres."))
        .param(ParamDef::float("size_variation", 0.3).range(0.0, 1.0).doc("Fraction by which sizes differ."))
        .param(ParamDef::float("shrink", 0.0).range(0.0, 1.0).doc("How much a particle shrinks over the second half of its life: 1 shrinks to nothing."))
        .param(ParamDef::color("color", [1.0, 1.0, 1.0]).doc("Colour at birth."))
        .param(ParamDef::color("color_end", [1.0, 1.0, 1.0]).doc("Colour at the end of life."))
        .param(ParamDef::int("max", 100_000).range(0.0, 2_000_000.0).doc("Most particles alive at once."))
        .param(ParamDef::int("substeps", 1).range(1.0, 16.0).doc("Steps per frame. More for fast particles and thin colliders."))
        .param(ParamDef::int("seed", 0).doc("Changes every random choice."))
        .feedback()
        .cook(|c| {
            let settings = ParticleSettings {
                gravity: c.vec3("gravity"),
                wind: c.vec3("wind"),
                drag: c.f32("drag"),
                turbulence: c.f32("turbulence"),
                turbulence_size: c.f32("turbulence_size"),
                rate: c.f32("rate"),
                life: c.f32("life"),
                life_variation: c.f32("life_variation"),
                speed: c.f32("speed"),
                speed_variation: c.f32("speed_variation"),
                direction: c.vec3("direction"),
                spread: c.f32("spread").to_radians(),
                along_normal: c.bool("along_normal"),
                inherit: c.f32("inherit"),
                emit_from: match c.str("emit_from") {
                    "hit" => EmitFrom::Hit,
                    "dying" => EmitFrom::Dying,
                    _ => EmitFrom::All,
                },
                on_hit: match c.str("on_hit") {
                    "stick" => OnHit::Stick,
                    "die" => OnHit::Die,
                    "ignore" => OnHit::Ignore,
                    _ => OnHit::Bounce,
                },
                bounce: c.f32("bounce"),
                friction: c.f32("friction"),
                size: c.f32("size"),
                size_variation: c.f32("size_variation"),
                shrink: c.f32("shrink"),
                color: c.vec3("color"),
                color_end: c.vec3("color_end"),
                max: c.usize("max"),
                substeps: c.usize("substeps") as u32,
                seed: c.seed("seed"),
            };
            let ground = crate::sim::ground(c)?;
            let colliders = crate::sim::colliders(c)?;
            let world = World { ground: &ground, colliders: &colliders };
            let emitter = c.opt::<Arc<Geometry>>("emitter")?;
            let previous = c.previous::<Arc<Geometry>>();
            let carried = c.state::<Emission>().copied().unwrap_or_default();
            let (dt, time) = (crate::sim::frame_seconds(c), c.time() as f32);
            let (mut particles, carried) = step_particles(previous.as_deref(), emitter.as_deref(), &world, &settings, carried, time, dt);
            c.set_state(carried);
            set_material(c, &mut particles)?;
            Ok(particles.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "emitter",
            "fx",
            "Points to emit from: a single point, a ring, a disc, a ball or a box of them, with normals pointing outwards (up for a disc). Wire it into `particles` or `smoke`. The points themselves do not render.",
        )
        .param(ParamDef::choice("shape", &["point", "ring", "disc", "sphere", "box"]).doc("How the points are laid out. A `ring` is its edge only; `disc`, `sphere` and `box` are filled."))
        .param(ParamDef::vec3("position", [0.0, 0.0, 0.0]).doc("Middle of the emitter, in metres."))
        .param(ParamDef::float("radius", 0.5).range(0.0, 1000.0).doc("Radius of the ring, disc or sphere, in metres."))
        .param(ParamDef::vec3("size", [1.0, 1.0, 1.0]).doc("Extent of the box, in metres."))
        .param(ParamDef::int("count", 32).range(1.0, 100_000.0).doc("Number of points. A `point` is always one."))
        .param(ParamDef::int("seed", 0).doc("Changes where the points of a disc, sphere or box fall."))
        .cook(|c| {
            let (centre, radius, seed) = (c.vec3("position"), c.f32("radius"), c.seed("seed"));
            let shape = c.str("shape");
            let count = if shape == "point" { 1 } else { c.usize("count").max(1) };
            let (mut positions, mut normals) = (Vec::with_capacity(count), Vec::with_capacity(count));
            for i in 0..count as u32 {
                let r = |k: u32| rand01(mix32(seed ^ i.wrapping_mul(0x9e37_79b9)), k);
                let angle = std::f32::consts::TAU * if shape == "ring" { i as f32 / count as f32 } else { r(0) };
                let round = Vec3::new(wurld_core::math::cos(angle), 0.0, wurld_core::math::sin(angle));
                let (offset, normal) = match shape {
                    "ring" => (round * radius, round),
                    "disc" => (round * radius * r(1).sqrt(), Vec3::Y),
                    "sphere" => {
                        let direction = cone(Vec3::Y, std::f32::consts::PI, r(1), r(0));
                        (direction * radius * wurld_core::math::pow(r(2), 1.0 / 3.0), direction)
                    }
                    "box" => {
                        let offset = (Vec3::new(r(0), r(1), r(2)) - 0.5) * c.vec3("size");
                        (offset, offset.normalize_or(Vec3::Y))
                    }
                    _ => (Vec3::ZERO, Vec3::Y),
                };
                positions.push(centre + offset);
                normals.push(normal);
            }
            let mut out = Geometry::from_points(positions);
            out.points_mut().set(names::N, normals)?;
            Ok(out.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "streaks",
            "fx",
            "Draws each particle as a streak along its velocity, the way a spark, a raindrop or a tracer looks to a camera: a line as wide as the particle at its head, tapering behind.",
        )
        .input("particles", ValueType::Geometry)
        .param(ParamDef::float("exposure", 0.04).range(0.0, 2.0).doc("Seconds of travel each streak covers: a long exposure draws long streaks."))
        .param(ParamDef::float("min_length", 0.0).range(0.0, 10.0).doc("Shortest streak in metres, so slow particles stay visible."))
        .cook(|c| Ok(streaks(&*c.geometry("particles")?, c.f32("exposure"), c.f32("min_length")).into())),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(settings: &ParticleSettings, emitter: &Geometry, frames: u32) -> Geometry {
        let ground = Ground::Flat(0.0);
        let world = World {
            ground: &ground,
            colliders: &[],
        };
        let (dt, mut carried) = (1.0 / 24.0, Emission::default());
        let mut particles = None;
        for frame in 0..frames {
            let (next, state) = step_particles(
                particles.as_ref(),
                Some(emitter),
                &world,
                settings,
                carried,
                frame as f32 * dt,
                dt,
            );
            (particles, carried) = (Some(next), state);
        }
        particles.unwrap()
    }

    fn nozzle() -> Geometry {
        Geometry::from_points(vec![Vec3::new(0.0, 1.0, 0.0)])
    }

    #[test]
    fn a_fountain_reaches_a_steady_number_and_stays_above_ground() {
        let settings = ParticleSettings {
            rate: 240.0,
            life: 1.0,
            life_variation: 0.0,
            ..Default::default()
        };
        let particles = run(&settings, &nozzle(), 72);
        let n = particles.num_points();
        assert!((225..=245).contains(&n), "{n} alive");
        let size = particles.points().get::<f32>(names::PSCALE).unwrap();
        assert!(particles.positions().iter().zip(size).all(|(p, s)| p.y >= s - 1e-4));
        particles.validate().unwrap();
        // Ids rise and never repeat.
        let ids = particles.points().get::<i32>(names::ID).unwrap();
        assert!(ids.windows(2).all(|w| w[1] > w[0]));
        // The same run gives the same particles.
        assert_eq!(run(&settings, &nozzle(), 72), particles);
    }

    #[test]
    fn a_particle_follows_a_parabola() {
        let settings = ParticleSettings {
            rate: 24.0,
            life: 10.0,
            life_variation: 0.0,
            speed: 5.0,
            speed_variation: 0.0,
            spread: 0.0,
            max: 1,
            substeps: 8,
            ..Default::default()
        };
        let particles = run(&settings, &nozzle(), 13);
        let age = particles.points().get::<f32>("age").unwrap()[0];
        let expected = 1.0 + 5.0 * age - 0.5 * 9.81 * age * age;
        assert!(
            (particles.positions()[0].y - expected).abs() < 0.03,
            "{} against {expected}",
            particles.positions()[0].y
        );
    }

    #[test]
    fn particles_bounce_stick_or_die_on_the_ground() {
        let down = ParticleSettings {
            direction: Vec3::NEG_Y,
            spread: 0.0,
            life: 3.0,
            rate: 48.0,
            ..Default::default()
        };
        let bounced = run(
            &ParticleSettings {
                on_hit: OnHit::Bounce,
                ..down.clone()
            },
            &nozzle(),
            30,
        );
        let v = bounced.points().get::<Vec3>(names::V).unwrap();
        assert!(v.iter().any(|v| v.y > 0.5), "some are on their way up again");
        let stuck = run(
            &ParticleSettings {
                on_hit: OnHit::Stick,
                ..down.clone()
            },
            &nozzle(),
            30,
        );
        let flags = stuck.points().get::<i32>("stuck").unwrap();
        let v = stuck.points().get::<Vec3>(names::V).unwrap();
        assert!(flags.iter().filter(|f| **f != 0).count() > 10);
        assert!(flags.iter().zip(v).all(|(f, v)| *f == 0 || *v == Vec3::ZERO));
        let died = run(
            &ParticleSettings {
                on_hit: OnHit::Die,
                ..down.clone()
            },
            &nozzle(),
            30,
        );
        assert!(died.num_points() < stuck.num_points() / 2);
        assert!(died.positions().iter().all(|p| p.y > 0.0));
        let through = run(
            &ParticleSettings {
                on_hit: OnHit::Ignore,
                ..down
            },
            &nozzle(),
            30,
        );
        assert!(through.positions().iter().any(|p| p.y < -1.0));
    }

    #[test]
    fn drag_brings_particles_to_the_speed_of_the_wind() {
        let settings = ParticleSettings {
            gravity: Vec3::ZERO,
            wind: Vec3::new(2.0, 0.0, 0.0),
            drag: 4.0,
            speed: 0.0,
            life: 5.0,
            ..Default::default()
        };
        let particles = run(&settings, &nozzle(), 96);
        let (v, age) = (
            particles.points().get::<Vec3>(names::V).unwrap(),
            particles.points().get::<f32>("age").unwrap(),
        );
        for (v, age) in v.iter().zip(age).filter(|(_, age)| **age > 2.0) {
            assert!((v.x - 2.0).abs() < 0.01 && *age < 5.0);
        }
    }

    #[test]
    fn surfaces_emit_over_their_area_along_their_normals() {
        let mut plate = Geometry::new();
        let first = plate.add_points([
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(0.0, 2.0, 4.0),
            Vec3::new(4.0, 2.0, 4.0),
            Vec3::new(4.0, 2.0, 0.0),
        ]);
        plate.add_polygon(&[first, first + 1, first + 2, first + 3]);
        let settings = ParticleSettings {
            along_normal: true,
            spread: 0.0,
            gravity: Vec3::ZERO,
            rate: 480.0,
            ..Default::default()
        };
        let particles = run(&settings, &plate, 12);
        let b = particles.bounds();
        assert!(
            b.min.x > -0.03 && b.max.x < 4.03 && b.size().x > 3.0 && b.size().z > 3.0,
            "{b:?}"
        );
        let v = particles.points().get::<Vec3>(names::V).unwrap();
        assert!(v.iter().all(|v| v.y > 2.0 && v.x.abs() < 1e-3));
    }

    #[test]
    fn a_second_system_is_born_where_the_first_strikes() {
        let ground = Ground::Flat(0.0);
        let world = World {
            ground: &ground,
            colliders: &[],
        };
        let rain = ParticleSettings {
            direction: Vec3::NEG_Y,
            spread: 0.0,
            on_hit: OnHit::Die,
            rate: 48.0,
            life: 5.0,
            ..Default::default()
        };
        let splash = ParticleSettings {
            emit_from: EmitFrom::Hit,
            rate: 6.0,
            speed: 1.5,
            spread: 1.0,
            life: 0.5,
            ..Default::default()
        };
        let dt = 1.0 / 24.0;
        let (mut drops, mut drop_state, mut spray, mut spray_state) =
            (None, Emission::default(), None, Emission::default());
        let mut most = 0;
        for frame in 0..40 {
            let time = frame as f32 * dt;
            let (next, state) = step_particles(drops.as_ref(), Some(&nozzle()), &world, &rain, drop_state, time, dt);
            let (next_spray, state_spray) =
                step_particles(spray.as_ref(), Some(&next), &world, &splash, spray_state, time, dt);
            let hits = next
                .points()
                .get::<i32>("hit")
                .unwrap()
                .iter()
                .filter(|h| **h != 0)
                .count();
            if frame < 5 {
                assert_eq!((hits, next_spray.num_points()), (0, 0));
            }
            most = most.max(next_spray.num_points());
            (drops, drop_state, spray, spray_state) = (Some(next), state, Some(next_spray), state_spray);
        }
        assert!(most >= 12, "at most {most} droplets of spray");
        assert!(spray.unwrap().positions().iter().all(|p| p.y < 0.5));
    }

    #[test]
    fn emitters_lay_out_points_with_normals() {
        let mut registry = Registry::new();
        register(&mut registry);
        assert!(
            ["particles", "emitter", "streaks"]
                .iter()
                .all(|n| registry.get(n).is_some())
        );
    }

    #[test]
    fn streaks_trail_behind_their_particles() {
        let particles = run(
            &ParticleSettings {
                spread: 0.0,
                ..Default::default()
            },
            &nozzle(),
            6,
        );
        let lines = streaks(&particles, 0.1, 0.0);
        assert_eq!(
            (lines.num_prims(), lines.num_points()),
            (particles.num_points(), particles.num_points() * 2)
        );
        let v = particles.points().get::<Vec3>(names::V).unwrap();
        #[allow(clippy::needless_range_loop)]
        for i in 0..particles.num_points() {
            let (tail, head) = (lines.positions()[i * 2], lines.positions()[i * 2 + 1]);
            assert_eq!(head, particles.positions()[i]);
            assert!((head - tail).distance(v[i] * 0.1) < 1e-4);
        }
        lines.validate().unwrap();
    }
}
