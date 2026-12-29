//! The branching generator behind the `tree` node.
//!
//! A tree is grown limb by limb. The trunk either runs to the top (a pine)
//! or forks into boughs (a fig). Every limb sets out at an angle from its
//! parent, is pulled up or down as it grows (gravitropism), wanders a little,
//! and stops where it leaves the crown envelope. The last level of limbs
//! carries sprays of leaves, which are instances of a few shared prototypes.

use super::foliage::{LeafShape, SprayParams, leaf_material, spray};
use crate::util::kit::{Mesh, transport_frames};
use std::f32::consts::TAU;
use std::sync::Arc;
use wurld_core::material::PatternLayer;
use wurld_core::math::{cos, exp, pow, sin};
use wurld_core::{Geometry, Mat4, Material, NoiseSpec, Pattern, PatternSpace, Quat, Rng, Vec3, names};

const GOLDEN: f32 = 2.399_963;

#[derive(Clone, Debug)]
pub struct TreeParams {
    pub height: f32,
    /// Crown diameter as a fraction of the height.
    pub crown_width: f32,
    /// Height where the crown starts, as a fraction of the height.
    pub crown_base: f32,
    pub crown_shape: String,
    pub trunk_radius: f32,
    /// Fraction of the height at which the trunk splits into boughs. 0 keeps one leader to the top.
    pub fork_height: f32,
    pub forks: usize,
    pub stems: usize,
    pub lean: f32,
    pub gnarl: f32,
    pub buttress: f32,
    pub branches: usize,
    pub children: usize,
    pub levels: usize,
    pub branch_angle: f32,
    /// Positive turns branches up as they grow, negative lets them droop.
    pub gravity: f32,
    pub whorl: usize,
    pub leaf: SprayLook,
    /// Sprays per metre of twig.
    pub density: f32,
    pub bark_color: Vec3,
    pub bark_color2: Vec3,
    pub leaf_color: Vec3,
    pub leaf_color2: Vec3,
    pub leaf_gloss: f32,
    pub lod: usize,
    pub seed: u32,
    pub prefix: String,
}

/// The parameters of the leaf sprays that the tree fills in itself.
#[derive(Clone, Debug)]
pub struct SprayLook {
    pub shape: LeafShape,
    pub spray_length: f32,
    pub leaves: usize,
    pub side_twigs: usize,
    pub leaf_length: f32,
    pub leaf_width: f32,
    pub droop: f32,
}

struct Limb {
    path: Vec<Vec3>,
    radii: Vec<f32>,
    level: usize,
    length: f32,
}

impl Limb {
    /// Position, direction and radius at `t` from 0 to 1 along the limb.
    fn at(&self, t: f32) -> (Vec3, Vec3, f32) {
        let n = self.path.len() - 1;
        let f = t.clamp(0.0, 1.0) * n as f32;
        let i = (f.floor() as usize).min(n - 1);
        let u = f - i as f32;
        (
            self.path[i].lerp(self.path[i + 1], u),
            (self.path[i + 1] - self.path[i]).normalize_or(Vec3::Y),
            self.radii[i] + (self.radii[i + 1] - self.radii[i]) * u,
        )
    }
}

/// The space the crown may fill: a shape of revolution about the trunk.
struct Envelope {
    axis_base: Vec3,
    axis_top: Vec3,
    base_y: f32,
    top_y: f32,
    radius: f32,
    shape: Shape,
}

#[derive(Clone, Copy)]
enum Shape {
    Round,
    Dome,
    Cone,
    Column,
    Umbrella,
}

pub const SHAPES: [&str; 5] = ["round", "dome", "cone", "column", "umbrella"];

impl Envelope {
    /// Radius of the crown at `t` from 0 at its base to 1 at its top, as a fraction of the widest.
    fn profile(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self.shape {
            Shape::Round => pow((1.0 - (2.0 * t - 1.0) * (2.0 * t - 1.0)).max(0.0), 0.4),
            Shape::Dome => {
                if t < 0.25 {
                    0.72 + 0.28 * (t / 0.25)
                } else {
                    let u = (t - 0.25) / 0.75;
                    (1.0 - u * u).max(0.0).sqrt()
                }
            }
            Shape::Cone => (1.0 - t).max(0.0) * (0.35 + 0.65 * (t * 12.0).min(1.0)) + 0.03,
            Shape::Column => {
                let u = ((t - 0.6) / 0.4).max(0.0);
                (0.75 + 0.25 * (t * 5.0).min(1.0)) * (1.0 - u * u).max(0.0).sqrt()
            }
            Shape::Umbrella => {
                if t < 0.7 {
                    0.2 + 0.8 * pow(t / 0.7, 1.3)
                } else {
                    let u = (t - 0.7) / 0.3;
                    (1.0 - u * u).max(0.0).sqrt()
                }
            }
        }
    }

    fn inside(&self, p: Vec3) -> bool {
        let t = (p.y - self.base_y) / (self.top_y - self.base_y).max(1e-3);
        if !(0.0..=1.0).contains(&t) {
            return false;
        }
        let whole = ((p.y - self.axis_base.y) / (self.axis_top.y - self.axis_base.y).max(1e-3)).clamp(0.0, 1.0);
        let axis = self.axis_base.lerp(self.axis_top, whole);
        let (dx, dz) = (p.x - axis.x, p.z - axis.z);
        (dx * dx + dz * dz).sqrt() <= self.radius * self.profile(t)
    }

    /// How far a ray travels from `start` before leaving the envelope. A start
    /// below the crown is allowed to climb into it first.
    fn reach(&self, start: Vec3, direction: Vec3, limit: f32) -> f32 {
        let step = (self.top_y - self.base_y).max(0.5) / 40.0;
        let (mut distance, mut entered) = (0.0, self.inside(start));
        while distance < limit {
            distance += step;
            let inside = self.inside(start + direction * distance);
            if inside {
                entered = true;
            } else if entered || distance > limit * 0.5 {
                break;
            }
        }
        if entered { distance } else { 0.0 }
    }
}

/// Where a spray of leaves goes.
struct SprayPlace {
    position: Vec3,
    direction: Vec3,
    scale: f32,
    flex: f32,
}

struct Grower<'a> {
    p: &'a TreeParams,
    envelope: Envelope,
    limbs: Vec<Limb>,
    sprays: Vec<SprayPlace>,
    twig_radius: f32,
}

impl Grower<'_> {
    /// Grows one limb from `start`. `pull` is how strongly it turns up
    /// (positive) or down along its length, in radians-ish per limb.
    #[allow(clippy::too_many_arguments)]
    fn limb(
        &mut self,
        rng: &mut Rng,
        start: Vec3,
        direction: Vec3,
        length: f32,
        r0: f32,
        r1: f32,
        level: usize,
        pull: f32,
    ) -> usize {
        let steps = match (level, self.p.lod) {
            (0, 0) => 10,
            (0, _) => 6,
            (1, 0) => 7,
            (1, _) => 4,
            (2, 0) => 5,
            _ => 3,
        };
        let wander = self.p.gnarl * if level == 0 { 0.2 } else { 1.0 };
        let mut heading = direction.normalize_or(Vec3::Y);
        let mut path = vec![start];
        let mut radii = vec![r0];
        // A slowly turning sideways push gives sweeping curves rather than jitter.
        let mut drift = Quat::from_axis_angle(heading, rng.f32() * TAU) * heading.any_orthonormal_vector();
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            drift = (drift + rng.on_sphere() * 0.8).normalize_or(drift);
            let sideways = (drift - heading * drift.dot(heading)).normalize_or_zero();
            heading = (heading + sideways * (wander * 1.6 / steps as f32) + Vec3::Y * (pull * 1.5 / steps as f32))
                .normalize_or(heading);
            path.push(path[i - 1] + heading * (length / steps as f32));
            radii.push(r1 + (r0 - r1) * pow(1.0 - t, if level == 0 { 0.85 } else { 1.15 }));
        }
        self.limbs.push(Limb {
            path,
            radii,
            level,
            length,
        });
        self.limbs.len() - 1
    }

    fn flex(&self, position: Vec3, radius: f32) -> f32 {
        let height = (position.y / self.p.height.max(0.1)).clamp(0.0, 1.0);
        let thin = 1.0 - (radius / self.p.trunk_radius.max(1e-3)).clamp(0.0, 1.0);
        (0.25 * height * height + 0.75 * thin * thin).clamp(0.0, 1.0)
    }

    /// Adds the children of a limb: more limbs, or leaf sprays at the last level.
    fn branch(&mut self, rng: &mut Rng, parent: usize, count: usize, from: f32) {
        let level = self.limbs[parent].level + 1;
        if level > self.p.levels {
            self.leaves(rng, parent);
            return;
        }
        let parent_length = self.limbs[parent].length;
        let whorl = if level == 1 { self.p.whorl } else { 0 };
        let spin = rng.f32() * TAU;
        for i in 0..count {
            let mut rng = rng.fork(i as u64 + 1);
            // Spread the children along the parent, in tiers if whorled.
            let slot = if whorl > 1 {
                (i / whorl) as f32 * whorl as f32 + 0.5 * whorl as f32
            } else {
                i as f32 + 0.5
            };
            let jitter = if whorl > 1 { 0.0 } else { rng.range(-0.35, 0.35) };
            let t = from + (0.96 - from) * ((slot + jitter) / count as f32).clamp(0.0, 1.0);
            let (position, tangent, radius) = self.limbs[parent].at(t);
            let turn = spin
                + i as f32
                    * if whorl > 1 {
                        TAU / whorl as f32 + 0.37 / whorl as f32
                    } else {
                        GOLDEN
                    }
                + rng.range(-0.25, 0.25);
            let side = Quat::from_axis_angle(tangent, turn) * tangent.any_orthonormal_vector();
            // Lower branches of a leader stand out more; upper ones sweep up.
            let spread = if level == 1 && self.p.fork_height <= 0.0 {
                1.15 - 0.4 * t
            } else {
                1.0
            };
            let angle = ((self.p.branch_angle * spread + rng.range(-9.0, 9.0)).clamp(8.0, 130.0)).to_radians();
            let mut direction = tangent * cos(angle) + side * sin(angle);
            if level > 1 {
                // Side shoots avoid pointing at the ground or back into the trunk.
                direction.y = direction.y.max(-0.35 + 0.5 * self.p.gravity.min(0.0));
            }
            let direction = direction.normalize();
            let room = self.envelope.reach(position, direction, self.p.height);
            let cap = if level == 1 {
                self.p.height
            } else {
                parent_length * (0.75 - 0.3 * t)
            };
            let length = (room * rng.range(0.8, 1.0)).min(cap).max(self.p.height * 0.02);
            if room <= 0.0 && level == 1 {
                continue;
            }
            let r0 = (radius * if level == 1 { 0.5 } else { 0.62 })
                .min(length * 0.045)
                .max(self.twig_radius);
            let pull = self.p.gravity * (0.6 + 0.4 * level as f32);
            let child = self.limb(&mut rng, position, direction, length, r0, self.twig_radius, level, pull);
            let grandchildren =
                ((self.p.children as f32) * (length / (self.p.height * 0.2)).clamp(0.5, 1.6)).round() as usize;
            self.branch(&mut rng, child, grandchildren.max(2), 0.25);
        }
        // The parent's own tip carries leaves too.
        if level > 1 || self.p.fork_height <= 0.0 {
            self.tip(rng, parent);
        }
    }

    fn tip(&mut self, rng: &mut Rng, limb: usize) {
        let (position, direction, radius) = self.limbs[limb].at(1.0);
        if !self.envelope.inside(position) && position.y < self.envelope.base_y {
            return;
        }
        let flex = self.flex(position, radius);
        self.sprays.push(SprayPlace {
            position,
            direction,
            scale: rng.range(0.9, 1.2),
            flex,
        });
    }

    fn leaves(&mut self, rng: &mut Rng, limb: usize) {
        let thin = match self.p.lod {
            0 => 1.0,
            1 => 0.5,
            _ => 0.22,
        };
        let length = self.limbs[limb].length;
        // The distant stand-in keeps little more than the tips.
        let least = if self.p.lod == 2 { 0 } else { 1 };
        let count = ((length * self.p.density * thin).round() as usize).clamp(least, 40);
        let spin = rng.f32() * TAU;
        for i in 0..count {
            let t = 0.25 + 0.75 * (i as f32 + rng.f32()) / count as f32;
            let (position, tangent, radius) = self.limbs[limb].at(t);
            let side = Quat::from_axis_angle(tangent, spin + i as f32 * GOLDEN) * tangent.any_orthonormal_vector();
            let angle = rng.range(25.0f32, 70.0).to_radians();
            // Leaves reach for the light, or hang if the species droops.
            let direction =
                (tangent * cos(angle) + side * sin(angle) + Vec3::Y * (0.35 - 1.3 * self.p.leaf.droop)).normalize();
            let flex = self.flex(position, radius);
            self.sprays.push(SprayPlace {
                position,
                direction,
                scale: rng.range(0.8, 1.25),
                flex,
            });
        }
        self.tip(rng, limb);
    }
}

/// Grows a tree: bark mesh with `flex`, and instanced leaf sprays.
pub fn grow(p: &TreeParams, foliage: Option<Vec<Arc<Geometry>>>) -> Geometry {
    let mut rng = Rng::new(p.seed as u64 ^ 0x7ee5);
    let height = p.height.max(0.2);
    let stems = p.stems.max(1);
    let lean =
        Vec3::new(rng.range(-1.0, 1.0), 0.0, rng.range(-1.0, 1.0)).normalize_or(Vec3::X) * (p.lean * height * 0.25);
    let shape = match p.crown_shape.as_str() {
        "dome" => Shape::Dome,
        "cone" => Shape::Cone,
        "column" => Shape::Column,
        "umbrella" => Shape::Umbrella,
        _ => Shape::Round,
    };
    let twig_radius = (height * 0.0012).clamp(0.004, 0.02);
    let mut grower = Grower {
        p,
        envelope: Envelope {
            axis_base: Vec3::ZERO,
            axis_top: lean + Vec3::Y * height,
            base_y: height * p.crown_base.clamp(0.0, 0.9),
            top_y: height,
            radius: height * p.crown_width * 0.5,
            shape,
        },
        limbs: Vec::new(),
        sprays: Vec::new(),
        twig_radius,
    };
    let forked = p.fork_height > 0.0;
    for stem in 0..stems {
        let mut rng = rng.fork(1000 + stem as u64);
        // Several stems leave the base together and lean apart.
        let (base, splay) = if stems > 1 {
            let a = stem as f32 / stems as f32 * TAU + rng.range(-0.3, 0.3);
            let out = Vec3::new(cos(a), 0.0, sin(a));
            (out * p.trunk_radius * 1.1, out * rng.range(0.25, 0.5))
        } else {
            (Vec3::ZERO, Vec3::ZERO)
        };
        let radius = p.trunk_radius / (stems as f32).sqrt();
        let top = if forked {
            height * p.fork_height.clamp(0.05, 0.9)
        } else {
            height * 0.98
        };
        let direction = (Vec3::Y + splay + lean / height).normalize();
        let trunk_tip = if forked { radius * 0.72 } else { twig_radius * 1.5 };
        let bury = (height * 0.03).min(0.15);
        let trunk = grower.limb(
            &mut rng,
            base - Vec3::Y * bury,
            direction,
            top / direction.y.max(0.3) + bury,
            radius,
            trunk_tip,
            0,
            0.25,
        );
        let share = (p.branches / stems).max(2);
        if forked {
            let forks = p.forks.max(2);
            let (position, tangent, _) = grower.limbs[trunk].at(1.0);
            let spin = rng.f32() * TAU;
            for fork in 0..forks {
                let mut rng = rng.fork(50 + fork as u64);
                let turn = spin + fork as f32 / forks as f32 * TAU + rng.range(-0.3, 0.3);
                let side = Quat::from_axis_angle(tangent, turn) * tangent.any_orthonormal_vector();
                let angle = (p.branch_angle * rng.range(0.45, 0.7)).to_radians();
                let direction = (tangent * cos(angle) + side * sin(angle)).normalize();
                let room = grower.envelope.reach(position, direction, height);
                let length = (room * rng.range(0.85, 1.0)).max(height * 0.1);
                let r0 = trunk_tip * (1.25 / (forks as f32).sqrt()).min(0.95);
                let bough = grower.limb(
                    &mut rng,
                    position,
                    direction,
                    length,
                    r0,
                    twig_radius * 2.0,
                    0,
                    p.gravity * 0.5 + 0.2,
                );
                grower.branch(&mut rng, bough, (share / forks).max(2), 0.2);
                grower.tip(&mut rng, bough);
            }
        } else {
            let from = (p.crown_base * height / top).clamp(0.02, 0.9);
            grower.branch(&mut rng, trunk, share, from);
        }
    }

    // Bark.
    let mut mesh = Mesh::new();
    mesh.define(
        &p.prefix,
        "bark",
        bark_material(p.bark_color, p.bark_color2, p.trunk_radius),
    );
    mesh.group("bark");
    let keep_levels = match p.lod {
        0 => usize::MAX,
        1 => 2,
        _ => 1,
    };
    let fins = 5.0;
    let fin_phase = rng.f32() * TAU;
    for limb in &grower.limbs {
        if limb.level > keep_levels {
            continue;
        }
        let sides = match (limb.level, p.lod) {
            (0, 0) => 12,
            (0, _) => 7,
            (1, 0) => 7,
            (1, _) => 4,
            (2, 0) => 5,
            _ => 3,
        };
        let trunk = limb.level == 0 && limb.path[0].y < 0.0;
        let flare = |y: f32, angle: f32| -> f32 {
            if !trunk {
                return 1.0;
            }
            // Every trunk swells into the ground; buttresses add fins.
            let near = exp(-y.max(0.0) / (height * 0.035 + limb.radii[0] * 0.8));
            let fin = pow(
                (0.5 + 0.5 * cos(angle * fins + fin_phase + 0.7 * sin(angle * 2.0))).max(0.0),
                2.5,
            );
            let tall = exp(-y.max(0.0) / (height * 0.07 * (0.5 + p.buttress)));
            1.0 + 0.28 * near + p.buttress * tall * (0.25 + 2.2 * fin)
        };
        let frames = transport_frames(&limb.path);
        let first = mesh.p.len() as u32;
        for (i, (&centre, &(x, y))) in limb.path.iter().zip(&frames).enumerate() {
            let flex = grower.flex(centre, limb.radii[i]);
            for s in 0..sides {
                let angle = s as f32 / sides as f32 * TAU;
                let r = limb.radii[i] * flare(centre.y, angle);
                mesh.point_flex(centre + (x * cos(angle) + y * sin(angle)) * r, flex);
            }
        }
        let n = sides as u32;
        for i in 0..limb.path.len() as u32 - 1 {
            for s in 0..n {
                let (a, b) = (first + i * n + s, first + i * n + (s + 1) % n);
                mesh.poly(&[a, b, b + n, a + n]);
            }
        }
    }
    let mut geo = mesh.into_geometry();

    // Foliage: a few spray prototypes, instanced.
    let prototypes: Vec<Arc<Geometry>> = match foliage {
        Some(given) if !given.is_empty() => given,
        _ => {
            let leaf = named(&p.prefix, "leaf", leaf_material(p.leaf_color, p.leaf_gloss));
            // Young twigs are greener than the trunk.
            let twig = named(
                &p.prefix,
                "twig",
                mottled(p.bark_color2.lerp(p.leaf_color, 0.5), p.bark_color2, 0.05),
            );
            let params = SprayParams {
                shape: p.leaf.shape,
                length: p.leaf.spray_length,
                leaves: p.leaf.leaves,
                side_twigs: p.leaf.side_twigs,
                leaf_length: p.leaf.leaf_length,
                leaf_width: p.leaf.leaf_width,
                leaf_angle: 50.0,
                droop: p.leaf.droop,
                twig_radius: (twig_radius * 0.5).min(p.leaf.spray_length * 0.007),
                lod: p.lod,
                leaf_material: leaf.name.clone(),
                twig_material: twig.name.clone(),
            };
            (0..3)
                .map(|variant| {
                    let mut proto = spray(&params, p.seed as u64 * 31 + variant).into_geometry();
                    proto.materials.clear();
                    proto.materials.insert(leaf.name.clone(), Arc::new(leaf.clone()));
                    proto.materials.insert(twig.name.clone(), Arc::new(twig.clone()));
                    Arc::new(proto)
                })
                .collect()
        }
    };
    let ids: Vec<u32> = prototypes
        .iter()
        .map(|g| geo.instances.add_prototype(g.clone()))
        .collect();
    let grow_scale = match p.lod {
        0 => 1.0,
        1 => 1.25,
        _ => 2.0,
    };
    let (mut tints, mut flexes, mut instance_ids) = (Vec::new(), Vec::new(), Vec::new());
    let ratio = p.leaf_color2 / p.leaf_color.max(Vec3::splat(1e-3));
    let mut pick = Rng::new(p.seed as u64 ^ 0x1eaf);
    geo.instances.extend(grower.sprays.iter().enumerate().map(|(i, place)| {
        let roll = Quat::from_axis_angle(Vec3::Y, pick.f32() * TAU);
        let rotation = Quat::from_rotation_arc(Vec3::Y, place.direction) * roll;
        // Each spray leans between the two leaf colours.
        tints.push(Vec3::ONE.lerp(ratio, pick.f32()));
        flexes.push(place.flex.max(0.5));
        instance_ids.push(i as i32);
        (
            ids[pick.below(ids.len() as u32) as usize],
            Mat4::from_scale_rotation_translation(Vec3::splat(place.scale * grow_scale), rotation, place.position),
        )
    }));
    if !grower.sprays.is_empty() {
        geo.instances.attribs.set(names::CD, tints).expect("one tint per spray");
        geo.instances.attribs.set("flex", flexes).expect("one weight per spray");
        geo.instances
            .attribs
            .set(names::ID, instance_ids)
            .expect("one id per spray");
    }
    geo
}

fn named(prefix: &str, part: &str, material: Material) -> Material {
    crate::util::kit::named_by_content(prefix, part, material)
}

/// Rough bark with darker furrows running along the trunk.
pub fn bark_material(color: Vec3, furrow: Vec3, trunk_radius: f32) -> Material {
    Material {
        base_color: color,
        roughness: 0.9,
        pattern: Some(PatternLayer {
            pattern: Pattern::Grain {
                scale: (trunk_radius * 0.22).clamp(0.01, 0.12),
                stretch: 9.0,
                seed: 3,
            },
            space: PatternSpace::Object,
            color: furrow,
            roughness: 0.97,
            bump: -0.004,
        }),
        ..Default::default()
    }
}

/// A plain noise-mottled surface, for stalks and stems.
pub fn mottled(color: Vec3, other: Vec3, scale: f32) -> Material {
    Material {
        base_color: color,
        roughness: 0.75,
        pattern: Some(PatternLayer {
            pattern: Pattern::Noise {
                noise: NoiseSpec {
                    frequency: 1.0 / scale.max(1e-3),
                    octaves: 3,
                    ..Default::default()
                },
            },
            space: PatternSpace::Object,
            color: other,
            roughness: 0.85,
            bump: 0.0,
        }),
        ..Default::default()
    }
}
