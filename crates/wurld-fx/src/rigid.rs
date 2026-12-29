//! Breaking things and letting the pieces fall: a voronoi fracture, and
//! rigid debris that tumbles, bounces and comes to rest.

use crate::sim::{Collider, colliders, frame_seconds, ground, ground_inputs, start_param};
use std::sync::Arc;
use wurld_anim::ground::Ground;
use wurld_core::hash::{mix32, rand01};
use wurld_core::math::Mat3;
use wurld_core::{Aabb, AttribClass, Geometry, PrimKind, Quat, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// The prim attribute that says which piece a face belongs to.
pub const PIECE: &str = "piece";

/// A convex solid as its faces, each a loop of corners seen anticlockwise from outside.
type Solid = Vec<Vec<Vec3>>;

fn box_solid(b: &Aabb) -> Solid {
    let c = |x: bool, y: bool, z: bool| {
        Vec3::new(
            if x { b.max.x } else { b.min.x },
            if y { b.max.y } else { b.min.y },
            if z { b.max.z } else { b.min.z },
        )
    };
    vec![
        vec![
            c(false, false, false),
            c(false, false, true),
            c(false, true, true),
            c(false, true, false),
        ],
        vec![
            c(true, false, false),
            c(true, true, false),
            c(true, true, true),
            c(true, false, true),
        ],
        vec![
            c(false, false, false),
            c(true, false, false),
            c(true, false, true),
            c(false, false, true),
        ],
        vec![
            c(false, true, false),
            c(false, true, true),
            c(true, true, true),
            c(true, true, false),
        ],
        vec![
            c(false, false, false),
            c(false, true, false),
            c(true, true, false),
            c(true, false, false),
        ],
        vec![
            c(false, false, true),
            c(true, false, true),
            c(true, true, true),
            c(false, true, true),
        ],
    ]
}

/// Cuts a convex solid with a plane, keeping the side the normal points
/// away from, and closes the cut with a new face. Returns whether the
/// last face of the result is that new face.
fn clip(solid: &Solid, point: Vec3, normal: Vec3) -> (Solid, bool) {
    let eps = 1e-5;
    let mut out = Solid::new();
    let mut cut: Vec<Vec3> = Vec::new();
    for face in solid {
        let mut kept = Vec::with_capacity(face.len() + 2);
        for k in 0..face.len() {
            let (a, b) = (face[k], face[(k + 1) % face.len()]);
            let (da, db) = ((a - point).dot(normal), (b - point).dot(normal));
            if da <= eps {
                kept.push(a);
            }
            if (da > eps && db < -eps) || (da < -eps && db > eps) {
                let crossing = a + (b - a) * (da / (da - db));
                kept.push(crossing);
                cut.push(crossing);
            }
        }
        if kept.len() >= 3 {
            out.push(kept);
        }
    }
    // Points of faces lying on the plane are part of the cut's outline too.
    for face in &out {
        for p in face {
            if (*p - point).dot(normal).abs() <= eps {
                cut.push(*p);
            }
        }
    }
    if cut.len() < 3 {
        return (out, false);
    }
    // The new face: the cut points in order round their middle, seen from outside.
    let middle = cut.iter().sum::<Vec3>() / cut.len() as f32;
    let (a, b) = normal.any_orthonormal_pair();
    let (a, b) = if a.cross(b).dot(normal) > 0.0 { (a, b) } else { (b, a) };
    let mut ring: Vec<(f32, Vec3)> = cut
        .iter()
        .map(|p| (wurld_core::math::atan2((*p - middle).dot(b), (*p - middle).dot(a)), *p))
        .collect();
    ring.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut face: Vec<Vec3> = Vec::new();
    for (_, p) in ring {
        if face.iter().all(|q| q.distance(p) > 1e-4) {
            face.push(p);
        }
    }
    if face.len() < 3 {
        return (out, false);
    }
    out.push(face);
    (out, true)
}

/// How to break something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fracture {
    pub pieces: usize,
    pub seed: u32,
    /// Where it was struck. Pieces are smaller and more numerous near here.
    pub impact: Vec3,
    /// How strongly the pieces crowd round the impact: 0 breaks evenly.
    pub focus: f32,
    /// Width of the cracks between pieces, in metres.
    pub gap: f32,
    /// Break up the box around the geometry instead of its own shape.
    pub bounds: bool,
}

/// Breaks a convex shape into voronoi cells: each piece is the part of
/// the shape nearer to one of a set of random points than to any other.
/// The result has unshared points per piece, the prim attribute `piece`,
/// and the prim group `inside` on the newly cut faces. A shape that is
/// not convex is broken as if it were, so use `bounds` for those.
pub fn fracture(geometry: &Geometry, how: &Fracture) -> Geometry {
    let bounds = geometry.bounds();
    let mut out = Geometry::new();
    if bounds.is_empty() {
        return out;
    }
    let mut whole: Solid = Vec::new();
    if !how.bounds {
        for prim in (0..geometry.num_prims()).filter(|&p| geometry.prim_kind(p) == PrimKind::Polygon) {
            whole.push(
                geometry
                    .prim_points(prim)
                    .iter()
                    .map(|&i| geometry.positions()[i as usize])
                    .collect(),
            );
        }
    }
    if whole.len() < 4 {
        whole = box_solid(&bounds);
    }
    let size = bounds.size();
    let seeds: Vec<Vec3> = (0..how.pieces.max(1) as u32)
        .map(|i| {
            let s = mix32(how.seed ^ i.wrapping_mul(0x9e37_79b9));
            let even = bounds.min + Vec3::new(rand01(s, 0), rand01(s, 1), rand01(s, 2)) * size;
            // Towards the impact, more so for most of them, so cells are small there.
            let pull = how.focus.clamp(0.0, 1.0) * (1.0 - rand01(s, 3) * rand01(s, 3));
            let near = how.impact.clamp(bounds.min, bounds.max);
            even.lerp(near, pull)
        })
        .collect();
    let (mut piece_of, mut inside) = (Vec::new(), Vec::new());
    let material = geometry
        .prims()
        .strings(names::MATERIAL)
        .filter(|m| !m.is_empty())
        .map(|m| m.get(0).to_owned());
    let mut pieces = 0;
    for (i, &seed) in seeds.iter().enumerate() {
        let mut cell = whole.clone();
        let mut cut_faces = vec![false; cell.len()];
        for (j, &other) in seeds.iter().enumerate() {
            let between = other - seed;
            if i == j || between.length_squared() < 1e-10 {
                continue;
            }
            // Keep the flags of the faces that survive, in order.
            let normal = between.normalize();
            let point = (seed + other) * 0.5;
            let eps = 1e-5;
            let survives: Vec<bool> = cell
                .iter()
                .zip(&cut_faces)
                .filter(|(face, _)| {
                    let mut kept = 0;
                    for k in 0..face.len() {
                        let (a, b) = (face[k], face[(k + 1) % face.len()]);
                        let (da, db) = ((a - point).dot(normal), (b - point).dot(normal));
                        kept +=
                            usize::from(da <= eps) + usize::from((da > eps && db < -eps) || (da < -eps && db > eps));
                    }
                    kept >= 3
                })
                .map(|(_, flag)| *flag)
                .collect();
            let (next, capped) = clip(&cell, point, normal);
            cut_faces = survives;
            if capped {
                cut_faces.push(true);
            }
            cell = next;
            if cell.len() < 4 {
                break;
            }
        }
        if cell.len() < 4 {
            continue;
        }
        let count: usize = cell.iter().map(Vec::len).sum();
        let centre = cell.iter().flatten().sum::<Vec3>() / count as f32;
        for (face, cut) in cell.iter().zip(&cut_faces) {
            // Shrink towards the middle of the piece to open the cracks.
            let first = out.add_points(face.iter().map(|p| {
                let away = *p - centre;
                let length = away.length();
                if length > 1e-6 {
                    centre + away * ((length - how.gap * 0.5).max(length * 0.5) / length)
                } else {
                    *p
                }
            }));
            out.add_polygon(&(first..first + face.len() as u32).collect::<Vec<_>>());
            piece_of.push(pieces);
            inside.push(i32::from(*cut));
        }
        pieces += 1;
    }
    out.prims_mut().set(PIECE, piece_of).expect("one piece per face");
    *out.group_mut(AttribClass::Prim, "inside") = inside;
    if let Some(material) = material {
        out.prims_mut().set_constant_str(names::MATERIAL, &material);
        if let Some(found) = geometry.materials.get(&material) {
            out.materials.insert(material, found.clone());
        }
    }
    out
}

/// One rigid piece.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub position: Vec3,
    pub rotation: Quat,
    pub velocity: Vec3,
    /// Angular velocity in radians per second about the world axes.
    pub spin: Vec3,
    /// Where the piece's centre was in the input, which its points are measured from.
    pub rest: Vec3,
    /// Half the size of the box around the piece, in its own frame.
    pub half: Vec3,
    pub mass: f32,
    /// Steps in a row it has been touching something and nearly still.
    pub quiet: u32,
    pub asleep: bool,
}

impl Body {
    /// One over the moment of inertia, applied to a world vector.
    fn turn(&self, torque: Vec3) -> Vec3 {
        let s = self.half * self.half * 4.0;
        let inertia = Vec3::new(s.y + s.z, s.x + s.z, s.x + s.y) * (self.mass / 12.0);
        let local = self.rotation.conjugate() * torque;
        self.rotation * (local / inertia.max(Vec3::splat(1e-9)))
    }

    /// The corners of the piece's box in the world.
    fn corners(&self) -> [Vec3; 8] {
        let h = self.half;
        [
            Vec3::new(-h.x, -h.y, -h.z),
            Vec3::new(h.x, -h.y, -h.z),
            Vec3::new(-h.x, h.y, -h.z),
            Vec3::new(h.x, h.y, -h.z),
            Vec3::new(-h.x, -h.y, h.z),
            Vec3::new(h.x, -h.y, h.z),
            Vec3::new(-h.x, h.y, h.z),
            Vec3::new(h.x, h.y, h.z),
        ]
        .map(|c| self.position + self.rotation * c)
    }

    /// Changes the motion by an impulse at a point of the piece.
    fn push(&mut self, at: Vec3, impulse: Vec3) {
        self.velocity += impulse / self.mass;
        self.spin += self.turn((at - self.position).cross(impulse));
    }

    /// Velocity of a point of the piece.
    fn velocity_at(&self, at: Vec3) -> Vec3 {
        self.velocity + self.spin.cross(at - self.position)
    }

    /// How hard the piece resists a push at a point along a direction.
    fn resistance(&self, at: Vec3, n: Vec3) -> f32 {
        let r = at - self.position;
        1.0 / self.mass + self.turn(r.cross(n)).cross(r).dot(n)
    }
}

/// Which piece each point of a fractured geometry belongs to, and the
/// number of pieces. Without a `piece` attribute everything is one piece.
fn pieces_of(geometry: &Geometry) -> (Vec<u32>, usize) {
    let mut of = vec![0u32; geometry.num_points()];
    let Some(piece) = geometry.prims().get::<i32>(PIECE) else {
        return (of, usize::from(geometry.num_points() > 0));
    };
    let mut count = 0;
    for (prim, &id) in piece.iter().enumerate().take(geometry.num_prims()) {
        let id = id.max(0) as u32;
        count = count.max(id as usize + 1);
        for &point in geometry.prim_points(prim) {
            of[point as usize] = id;
        }
    }
    (of, count)
}

/// How pieces are thrown at the start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blast {
    /// Where the blast comes from.
    pub origin: Vec3,
    /// Speed given to pieces next to the origin, in metres per second.
    pub speed: f32,
    /// Distance at which the blast has half its strength, in metres.
    pub reach: f32,
    /// Extra upward speed.
    pub lift: f32,
    /// Random tumbling, in radians per second.
    pub spin: f32,
    pub seed: u32,
}

/// The bodies of a geometry's pieces at rest where the geometry has them, then thrown by `blast`.
pub fn bodies(geometry: &Geometry, density: f32, blast: &Blast) -> Vec<Body> {
    let (of, count) = pieces_of(geometry);
    let mut boxes = vec![Aabb::default(); count];
    for (i, p) in geometry.positions().iter().enumerate() {
        boxes[of[i] as usize].add(*p);
    }
    boxes
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let (centre, size) = if b.is_empty() {
                (Vec3::ZERO, Vec3::splat(0.01))
            } else {
                (b.centre(), b.size().max(Vec3::splat(0.004)))
            };
            let s = mix32(blast.seed ^ (i as u32).wrapping_mul(0x9e37_79b9));
            let r = |k: u32| rand01(s, k) * 2.0 - 1.0;
            let away = centre - blast.origin;
            let distance = away.length();
            let strength = blast.speed / (1.0 + distance / blast.reach.max(1e-3));
            Body {
                position: centre,
                rotation: Quat::IDENTITY,
                velocity: away.normalize_or(Vec3::Y) * strength * (0.75 + 0.25 * r(0))
                    + Vec3::Y * blast.lift * (0.5 + 0.5 * rand01(s, 1)),
                spin: Vec3::new(r(2), r(3), r(4)) * blast.spin,
                rest: centre,
                half: size * 0.5,
                mass: (size.x * size.y * size.z * density).max(1e-4),
                quiet: 0,
                asleep: false,
            }
        })
        .collect()
}

/// How debris behaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebrisSettings {
    pub gravity: Vec3,
    /// Fraction of speed kept in a bounce.
    pub bounce: f32,
    /// Grip on what it lands on: 0 is ice, 1 is rubber.
    pub friction: f32,
    /// Pieces knock each other apart (as balls, roughly).
    pub collide: bool,
    pub substeps: u32,
}

impl Default for DebrisSettings {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            bounce: 0.3,
            friction: 0.6,
            collide: true,
            substeps: 4,
        }
    }
}

/// Advances rigid pieces by `dt` seconds: they fall, strike the ground
/// and colliders with the corners of their boxes, tumble and settle.
pub fn step_debris(bodies: &mut [Body], ground: &Ground, solids: &[Collider], settings: &DebrisSettings, dt: f32) {
    let substeps = settings.substeps.max(1);
    let h = dt / substeps as f32;
    for _ in 0..substeps {
        for body in bodies.iter_mut().filter(|b| !b.asleep) {
            body.velocity += settings.gravity * h;
            body.spin *= 1.0 - (0.2 * h).min(1.0);
            body.position += body.velocity * h;
            let turn = body.spin * h;
            let angle = turn.length();
            if angle > 1e-9 {
                body.rotation = (Quat::from_axis_angle(turn / angle, angle) * body.rotation).normalize();
            }
            // Corners against the ground and the colliders.
            let mut touching = false;
            let mut out = Vec3::ZERO;
            for corner in body.corners() {
                let mut contacts: Vec<(Vec3, f32)> = Vec::new();
                let depth = ground.height(corner.x, corner.z) - corner.y;
                if depth > 0.0 {
                    contacts.push((ground.normal(corner.x, corner.z), depth));
                }
                for solid in solids {
                    if let Some((free, normal)) = solid.push_out(corner, 0.0) {
                        contacts.push((normal, free.distance(corner)));
                    }
                }
                for (normal, depth) in contacts {
                    touching = true;
                    if depth * normal.dot(normal) > out.dot(normal) {
                        out += normal * (depth - out.dot(normal));
                    }
                    let v = body.velocity_at(corner);
                    let into = v.dot(normal);
                    if into >= 0.0 {
                        continue;
                    }
                    // Slow impacts do not bounce, or nothing would ever rest.
                    let bounce = if into < -1.0 { settings.bounce } else { 0.0 };
                    let j = -(1.0 + bounce) * into / body.resistance(corner, normal);
                    body.push(corner, normal * j);
                    let slide = v - normal * into;
                    let speed = slide.length();
                    if speed > 1e-5 {
                        let along = slide / speed;
                        let grip = (speed / body.resistance(corner, along)).min(settings.friction * j);
                        body.push(corner, -along * grip);
                    }
                }
            }
            body.position += out;
            // Something lying on the ground loses its last rocking quickly.
            if touching && body.velocity.length() < 0.6 && body.spin.length() < 2.5 {
                body.spin *= 1.0 - (10.0 * h).min(1.0);
                body.velocity *= 1.0 - (3.0 * h).min(1.0);
            }
            let still = body.velocity.length() < 0.2 && body.spin.length() < 0.8;
            body.quiet = if touching && still { body.quiet + 1 } else { 0 };
            if body.quiet > 6 * substeps {
                (body.asleep, body.velocity, body.spin) = (true, Vec3::ZERO, Vec3::ZERO);
            }
        }
        if settings.collide {
            for i in 0..bodies.len() {
                for j in i + 1..bodies.len() {
                    if bodies[i].asleep && bodies[j].asleep {
                        continue;
                    }
                    // Each piece as the ball that fits inside its box.
                    let (ra, rb) = (bodies[i].half.min_element(), bodies[j].half.min_element());
                    let between = bodies[j].position - bodies[i].position;
                    let distance = between.length();
                    if distance >= ra + rb || distance < 1e-6 {
                        continue;
                    }
                    let normal = between / distance;
                    let (ma, mb) = (bodies[i].mass, bodies[j].mass);
                    let overlap = ra + rb - distance;
                    let (wa, wb) = if bodies[i].asleep {
                        (0.0, 1.0)
                    } else if bodies[j].asleep {
                        (1.0, 0.0)
                    } else {
                        (mb / (ma + mb), ma / (ma + mb))
                    };
                    bodies[i].position -= normal * overlap * wa;
                    bodies[j].position += normal * overlap * wb;
                    let closing = (bodies[j].velocity - bodies[i].velocity).dot(normal);
                    if closing < 0.0 {
                        let impulse = normal * (-(1.0 + settings.bounce) * closing / (1.0 / ma + 1.0 / mb));
                        if !bodies[i].asleep {
                            bodies[i].velocity -= impulse / ma;
                        }
                        if !bodies[j].asleep {
                            bodies[j].velocity += impulse / mb;
                        }
                        // A real knock wakes a sleeper.
                        if closing < -0.5 {
                            for k in [i, j] {
                                (bodies[k].asleep, bodies[k].quiet) = (false, 0);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The geometry with each piece moved to where its body is.
pub fn place(geometry: &Geometry, bodies: &[Body]) -> Geometry {
    let (of, _) = pieces_of(geometry);
    let mut out = geometry.clone();
    let turns: Vec<Mat3> = bodies.iter().map(|b| Mat3::from_quat(b.rotation)).collect();
    for (i, p) in out.positions_mut().iter_mut().enumerate() {
        if let Some(body) = bodies.get(of[i] as usize) {
            *p = body.position + turns[of[i] as usize] * (*p - body.rest);
        }
    }
    if let Some(normals) = out.points_mut().get_mut::<Vec3>(names::N) {
        for (i, n) in normals.iter_mut().enumerate() {
            if let Some(turn) = turns.get(of[i] as usize) {
                *n = *turn * *n;
            }
        }
    }
    let velocities: Vec<Vec3> = (0..out.num_points())
        .map(|i| {
            bodies
                .get(of[i] as usize)
                .map_or(Vec3::ZERO, |b| b.velocity_at(out.positions()[i]))
        })
        .collect();
    out.points_mut()
        .set(names::V, velocities)
        .expect("one velocity per point");
    out
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "fracture",
            "fx",
            "Breaks a solid into pieces along voronoi cells, crowded round a point of impact if wanted. Each piece is closed, with its faces marked by the prim attribute `piece` and its cut faces in the group `inside`. Works on convex shapes (a box, a slab, a ball, a column); for others it breaks up their bounding box. Wire the result into `debris`.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::int("pieces", 24).range(1.0, 2000.0).doc("Number of pieces."))
        .param(ParamDef::vec3("impact", [0.0, 0.0, 0.0]).doc("Where it was struck, in metres. Only matters with `focus`."))
        .param(ParamDef::float("focus", 0.0).range(0.0, 1.0).doc("How strongly the pieces crowd round the impact: 0 breaks evenly, 0.8 gives small shards there and large slabs far off."))
        .param(ParamDef::float("gap", 0.0).range(0.0, 1.0).doc("Width of the cracks between pieces, in metres."))
        .param(ParamDef::bool("bounds", false).doc("Break up the box around the input instead of its own shape. Use this for shapes that are not convex."))
        .param(ParamDef::int("seed", 0).doc("Changes the pattern of cracks."))
        .cook(|c| {
            let how = Fracture {
                pieces: c.usize("pieces"),
                seed: c.seed("seed"),
                impact: c.vec3("impact"),
                focus: c.f32("focus"),
                gap: c.f32("gap"),
                bounds: c.bool("bounds"),
            };
            Ok(fracture(&*c.geometry("in")?, &how).into())
        }),
    );
    registry.add(
        ground_inputs(
            NodeDef::new(
                "debris",
                "fx",
                "Rigid pieces that are thrown, fall, tumble, bounce and come to rest. Takes geometry whose faces carry `piece` (from `fracture`); without it the whole geometry is one body. Nothing moves before `start_frame`, so the thing stays whole until then.",
            )
            .input("pieces", ValueType::Geometry)
            .optional_input("collider", ValueType::Geometry),
        )
        .param(start_param(0))
        .param(ParamDef::vec3("blast_origin", [0.0, 0.0, 0.0]).doc("Where the blast that throws the pieces comes from, in metres."))
        .param(ParamDef::float("blast", 0.0).range(0.0, 200.0).doc("Speed given to pieces beside the blast, in metres per second. 0 lets them simply fall."))
        .param(ParamDef::float("blast_reach", 2.0).range(0.01, 200.0).doc("Distance at which the blast has half its strength, in metres."))
        .param(ParamDef::float("lift", 0.0).range(-50.0, 50.0).doc("Extra upward speed given to every piece, in metres per second."))
        .param(ParamDef::float("spin", 2.0).range(0.0, 50.0).doc("Random tumbling the pieces start with, in radians per second."))
        .param(ParamDef::vec3("gravity", [0.0, -9.81, 0.0]).doc("Acceleration in metres per second squared."))
        .param(ParamDef::float("bounce", 0.3).range(0.0, 1.0).doc("Fraction of speed kept in a bounce: 0.1 for masonry, 0.6 for something springy."))
        .param(ParamDef::float("friction", 0.6).range(0.0, 2.0).doc("Grip on what the pieces land on: 0 slides like ice."))
        .param(ParamDef::bool("collide", true).doc("Pieces knock against each other, treated roughly as balls."))
        .param(ParamDef::int("substeps", 4).range(1.0, 32.0).doc("Steps per frame. More for small fast pieces."))
        .param(ParamDef::int("seed", 0).doc("Changes how the pieces are thrown."))
        .feedback()
        .cook(|c| {
            let pieces = c.get::<Arc<Geometry>>("pieces")?;
            let blast = Blast {
                origin: c.vec3("blast_origin"),
                speed: c.f32("blast"),
                reach: c.f32("blast_reach"),
                lift: c.f32("lift"),
                spin: c.f32("spin"),
                seed: c.seed("seed"),
            };
            let settings = DebrisSettings {
                gravity: c.vec3("gravity"),
                bounce: c.f32("bounce"),
                friction: c.f32("friction"),
                collide: c.bool("collide"),
                substeps: c.usize("substeps") as u32,
            };
            let (_, count) = pieces_of(&pieces);
            let state = match c.state::<Vec<Body>>().filter(|b| b.len() == count) {
                // The first frame shows the pieces where they start.
                None => bodies(&pieces, 1000.0, &blast),
                Some(before) => {
                    let mut state = before.clone();
                    step_debris(&mut state, &ground(c)?, &colliders(c)?, &settings, frame_seconds(c));
                    state
                }
            };
            let out = place(&pieces, &state);
            c.set_state(state);
            Ok(out.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slab() -> Geometry {
        let mut g = Geometry::new();
        for face in box_solid(&Aabb::new(Vec3::new(-1.0, 0.0, -0.1), Vec3::new(1.0, 2.0, 0.1))) {
            let first = g.add_points(face.iter().copied());
            g.add_polygon(&(first..first + 4).collect::<Vec<_>>());
        }
        g
    }

    /// Volume of a closed mesh from its faces.
    fn volume(g: &Geometry, piece: Option<i32>) -> f32 {
        let of = g.prims().get::<i32>(PIECE);
        let mut total = 0.0;
        for prim in 0..g.num_prims() {
            if piece.is_some() && of.map(|p| p[prim]) != piece {
                continue;
            }
            let points = g.prim_points(prim);
            let a = g.positions()[points[0] as usize];
            for k in 1..points.len() - 1 {
                total += a.dot(g.positions()[points[k] as usize].cross(g.positions()[points[k + 1] as usize])) / 6.0;
            }
        }
        total
    }

    fn how(pieces: usize) -> Fracture {
        Fracture {
            pieces,
            seed: 1,
            impact: Vec3::new(0.0, 1.0, 0.0),
            focus: 0.0,
            gap: 0.0,
            bounds: false,
        }
    }

    #[test]
    fn the_pieces_of_a_slab_fill_it_exactly() {
        let broken = fracture(&slab(), &how(20));
        broken.validate().unwrap();
        let piece = broken.prims().get::<i32>(PIECE).unwrap();
        assert_eq!(piece.iter().max(), Some(&19));
        assert!(
            (volume(&broken, None) - 0.8).abs() < 1e-3,
            "volume {}",
            volume(&broken, None)
        );
        // Every piece is closed and the right way out: its own volume is positive.
        for p in 0..20 {
            assert!(volume(&broken, Some(p)) > 1e-5, "piece {p}");
        }
        // Cut faces are marked; the outside of the slab is not.
        let inside = broken.group(AttribClass::Prim, "inside").unwrap();
        #[allow(clippy::needless_range_loop)]
        for prim in 0..broken.num_prims() {
            let on_skin = broken.prim_points(prim).iter().all(|&i| {
                let p = broken.positions()[i as usize];
                (p.z.abs() - 0.1).abs() < 1e-4
                    || (p.x.abs() - 1.0).abs() < 1e-4
                    || p.y.abs() < 1e-4
                    || (p.y - 2.0).abs() < 1e-4
            });
            assert!(inside[prim] == 1 || on_skin);
        }
        assert!(inside.contains(&1) && inside.contains(&0));
        assert!(fracture(&slab(), &how(20)) == broken);
    }

    #[test]
    fn focus_makes_small_pieces_at_the_impact_and_gaps_open_cracks() {
        let even = fracture(&slab(), &how(40));
        let focused = fracture(&slab(), &Fracture { focus: 0.9, ..how(40) });
        let smallest = |g: &Geometry| (0..40).map(|p| volume(g, Some(p))).fold(f32::INFINITY, f32::min);
        assert!(smallest(&focused) < smallest(&even) * 0.5);
        let cracked = fracture(&slab(), &Fracture { gap: 0.02, ..how(20) });
        assert!(volume(&cracked, None) < 0.78);
    }

    #[test]
    fn a_box_falls_and_comes_to_rest_on_the_ground() {
        let mut cube = Geometry::new();
        for face in box_solid(&Aabb::new(Vec3::new(-0.2, 2.0, -0.2), Vec3::new(0.2, 2.4, 0.2))) {
            let first = cube.add_points(face.iter().copied());
            cube.add_polygon(&(first..first + 4).collect::<Vec<_>>());
        }
        let blast = Blast {
            origin: Vec3::ZERO,
            speed: 0.0,
            reach: 1.0,
            lift: 0.0,
            spin: 3.0,
            seed: 4,
        };
        let mut state = bodies(&cube, 1000.0, &blast);
        assert_eq!(state.len(), 1);
        let ground = Ground::Flat(0.0);
        let settings = DebrisSettings::default();
        let mut lowest: f32 = 10.0;
        for frame in 0..240 {
            step_debris(&mut state, &ground, &[], &settings, 1.0 / 24.0);
            let placed = place(&cube, &state);
            lowest = lowest.min(placed.bounds().min.y);
            if frame == 6 {
                assert!(state[0].velocity.y < -2.0 && !state[0].asleep);
            }
        }
        assert!(lowest > -0.05, "it sank to {lowest}");
        let body = &state[0];
        assert!(
            body.asleep,
            "still moving at {:?} spinning {:?}",
            body.velocity, body.spin
        );
        // Resting flat: its centre is half its height above the ground.
        assert!((body.position.y - 0.2).abs() < 0.04, "resting at {}", body.position.y);
        let placed = place(&cube, &state);
        placed.validate().unwrap();
        // Rigid: every edge is as long as it was.
        for prim in 0..cube.num_prims() {
            let (a, b) = (cube.prim_points(prim)[0] as usize, cube.prim_points(prim)[1] as usize);
            assert!((placed.positions()[a].distance(placed.positions()[b]) - 0.4).abs() < 1e-3);
        }
    }

    #[test]
    fn a_blast_throws_the_pieces_of_a_wall_outwards() {
        let broken = fracture(&slab(), &how(30));
        let blast = Blast {
            origin: Vec3::new(0.0, 1.0, -0.5),
            speed: 8.0,
            reach: 1.0,
            lift: 1.0,
            spin: 4.0,
            seed: 2,
        };
        let mut state = bodies(&broken, 2000.0, &blast);
        assert!(
            place(&broken, &state)
                .positions()
                .iter()
                .zip(broken.positions())
                .all(|(a, b)| a.distance(*b) < 1e-5)
        );
        let ground = Ground::Flat(0.0);
        for _ in 0..200 {
            step_debris(&mut state, &ground, &[], &DebrisSettings::default(), 1.0 / 24.0);
        }
        let placed = place(&broken, &state);
        let b = placed.bounds();
        assert!(b.min.y > -0.05 && b.max.y < 1.2, "{b:?}");
        assert!(b.max.z > 1.5, "thrown to {}", b.max.z);
        let asleep = state.iter().filter(|b| b.asleep).count();
        assert!(asleep >= 24, "{asleep} of 30 at rest");
        assert!(
            state
                .iter()
                .all(|b| b.position.is_finite() && b.velocity.length() < 20.0)
        );
    }
}
