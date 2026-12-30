//! Turns a grown [`Skeleton`] into geometry: one continuous tube per limb
//! with a collar where it leaves its parent, a flared and rooted base, bark
//! relief where the mesh is fine enough to hold it, instanced clusters of
//! leaves, and the wind rig (see `wind.rs`).

use super::bark::bark;
use super::foliage::leaf_material;
use super::grow::{NONE, STUB, Skeleton};
use super::leaves::{Soup, Sprig, poinciana_bloom, spray};
use super::par_map;
use super::species::{LeafKind, Species};
use crate::util::kit::{named_by_content, transport_frames};
use std::f32::consts::TAU;
use std::sync::Arc;
use wurld_core::hash::rand01;
use wurld_core::math::{atan2, cos, exp, pow, sin, smoothstep};
use wurld_core::{AttribClass, Geometry, Mat4, Material, PrimKind, Quat, Vec2, Vec3, names};

#[derive(Clone, Debug)]
pub struct SkinParams {
    /// 0 hero, 1 mid, 2 far, 3 distant.
    pub lod: usize,
    /// Scales the fineness of the bark mesh at `lod` 0.
    pub detail: f32,
    /// Fraction of the leaves kept: 0 is a winter tree.
    pub foliage: f32,
    /// Fraction of the sunlit sprays that are in flower, and the colour of the flowers.
    pub bloom: f32,
    pub bloom_color: Vec3,
    pub prefix: String,
    pub seed: u32,
}

/// What was made, for `wurld cook` and the tests.
#[derive(Clone, Copy, Debug, Default)]
pub struct TreeStats {
    pub nodes: usize,
    pub wood_triangles: usize,
    pub leaf_triangles: usize,
    pub leaf_instances: usize,
    pub height: f32,
    pub trunk_radius: f32,
}

/// One wind joint: a limb that bends about its base.
#[derive(Clone, Copy, Debug)]
pub struct Joint {
    pub pivot: Vec3,
    pub tip: Vec3,
    /// Index of the parent joint, or -1.
    pub parent: i32,
    /// Where on the parent it is attached, 0 at the parent's base to 1 at its tip.
    pub attach: f32,
    /// Natural frequency in hertz.
    pub frequency: f32,
    /// Radians of bend at the tip per (metre per second) squared of wind.
    pub compliance: f32,
    pub phase: f32,
}

#[derive(Default)]
struct Part {
    p: Vec<Vec3>,
    cd: Vec<Vec3>,
    u: Vec<f32>,
    joint: i32,
    index: Vec<u32>,
    count: Vec<u8>,
}

/// Samples along a limb's centre line.
struct Rail {
    c: Vec<Vec3>,
    r: Vec<f32>,
    s: Vec<f32>,
}

struct Flare {
    /// Radius of the trunk at the ground.
    radius: f32,
    amount: f32,
    lobes: Vec<(f32, f32)>,
    /// Height the buttress fins reach, in metres.
    fins: f32,
}

impl Flare {
    /// How much wider the trunk is at height `y` in the compass direction `angle`.
    fn factor(&self, y: f32, angle: f32) -> f32 {
        let y = y.max(0.0);
        let mut lobe = 0.0f32;
        for &(centre, size) in &self.lobes {
            let d = (angle - centre + TAU * 1.5).rem_euclid(TAU) - TAU * 0.5;
            let c = cos(d.clamp(-0.9, 0.9) * (TAU * 0.25 / 0.9));
            lobe = lobe.max(size * c * c);
        }
        let near = exp(-y / (self.radius * 1.9 + 0.02));
        let mut f = 1.0 + self.amount * near * (0.35 + 0.9 * lobe);
        if self.fins > 0.0 {
            let t = (1.0 - y / self.fins).max(0.0);
            f += pow(lobe, 2.2) * t * t * (self.fins * 0.42 / self.radius.max(0.02));
        }
        f
    }
}

struct TubeLook<'a> {
    sp: &'a Species,
    lod: usize,
    detail: f32,
    seed: u32,
    flare: Option<&'a Flare>,
    /// Colour multiplier (dead wood is grey).
    tone: Vec3,
    /// Close the end flat, as a broken stub.
    blunt: bool,
}

fn sides_for(radius: f32, lod: usize, detail: f32) -> usize {
    let (edge, least, most) = match lod {
        0 => (
            0.011 * (1.0 + 3.2 * smoothstep(0.16, 0.02, radius)) / detail.max(0.1),
            if radius < 0.004 { 4 } else { 5 },
            288,
        ),
        1 => (0.035, if radius < 0.006 { 3 } else { 4 }, 64),
        2 => (0.12, 3, 12),
        _ => (0.3, 3, 7),
    };
    let n = ((TAU * radius / edge).round() as usize).clamp(least, most);
    if n > 8 { n / 4 * 4 } else { n }
}

/// Joins two rings of points with different counts into a band.
fn bridge(part: &mut Part, a: u32, na: usize, b: u32, nb: usize) {
    if na == nb {
        for i in 0..na as u32 {
            let j = (i + 1) % na as u32;
            part.index.extend_from_slice(&[a + i, a + j, b + j, b + i]);
            part.count.push(4);
        }
        return;
    }
    let (mut i, mut j) = (0usize, 0usize);
    while i < na || j < nb {
        // Advance on whichever ring is behind, by angle.
        let next_a = (i + 1) as f32 / na as f32;
        let next_b = (j + 1) as f32 / nb as f32;
        if j >= nb || (i < na && next_a <= next_b) {
            part.index
                .extend_from_slice(&[a + (i % na) as u32, a + ((i + 1) % na) as u32, b + (j % nb) as u32]);
            i += 1;
        } else {
            part.index
                .extend_from_slice(&[a + (i % na) as u32, b + ((j + 1) % nb) as u32, b + (j % nb) as u32]);
            j += 1;
        }
        part.count.push(3);
    }
}

/// Sweeps rings along a rail. `u` gives the wind weight of a point from its
/// distance along the rail.
fn tube(part: &mut Part, rail: &Rail, look: &TubeLook, u: impl Fn(f32) -> f32) {
    let n = rail.c.len();
    if n < 2 {
        return;
    }
    let frames = transport_frames(&rail.c);
    let mut previous: Option<(u32, usize)> = None;
    let relief = look.lod <= 1;
    for i in 0..n {
        let (centre, radius, s) = (rail.c[i], rail.r[i], rail.s[i]);
        let last = i + 1 == n;
        let sides = sides_for(radius, look.lod, look.detail);
        if last && !look.blunt {
            let (start, count) = previous.expect("a rail has two samples");
            let (_, colour) = bark(&look.sp.bark, Vec2::new(radius, 0.0), s, radius, look.seed);
            let tip = part.p.len() as u32;
            part.p.push(centre);
            part.cd.push(colour * look.tone);
            part.u.push(u(s));
            for k in 0..count as u32 {
                part.index
                    .extend_from_slice(&[start + k, start + (k + 1) % count as u32, tip]);
                part.count.push(3);
            }
            break;
        }
        let (x, y) = frames[i];
        let first = part.p.len() as u32;
        let fine = smoothstep(9.0, 22.0, sides as f32);
        let simple = radius < look.sp.bark.mature * 0.12 || !relief;
        for k in 0..sides {
            let angle = k as f32 / sides as f32 * TAU;
            let out = x * cos(angle) + y * sin(angle);
            let mut r = radius;
            if let Some(flare) = look.flare {
                r *= flare.factor(centre.y, atan2(out.z, out.x));
            }
            let (height, colour) = if simple && k > 0 {
                (0.0, *part.cd.last().expect("the ring has a first point"))
            } else if simple {
                // One colour for the ring: the mean of the bark round it, so a
                // coarse limb is not striped by whichever crack a sample fell in.
                let mut mean = Vec3::ZERO;
                for j in 0..5 {
                    let a = (j as f32 + 0.37) / 5.0 * TAU;
                    mean += bark(
                        &look.sp.bark,
                        Vec2::new(cos(a), sin(a)) * r,
                        s + 0.21 * j as f32 * r,
                        radius,
                        look.seed,
                    )
                    .1;
                }
                (0.0, mean / 5.0 * look.tone)
            } else {
                let around = Vec2::new(cos(angle), sin(angle)) * r;
                let (h, c) = bark(&look.sp.bark, around, s, radius, look.seed);
                (h, c * look.tone)
            };
            part.p.push(centre + out * (r + height * fine).max(radius * 0.3));
            part.cd.push(colour);
            part.u.push(u(s));
        }
        if let Some((start, count)) = previous {
            bridge(part, start, count, first, sides);
        }
        if last {
            // A broken end: a ragged cone sunk into the stub.
            let tip = part.p.len() as u32;
            part.p
                .push(centre - (rail.c[i] - rail.c[i - 1]).normalize_or_zero() * (radius * 0.6));
            part.cd.push(look.sp.bark.color2.lerp(Vec3::new(0.35, 0.28, 0.2), 0.5));
            part.u.push(u(s));
            for k in 0..sides as u32 {
                part.index
                    .extend_from_slice(&[first + k, first + (k + 1) % sides as u32, tip]);
                part.count.push(3);
            }
        }
        previous = Some((first, sides));
    }
}

fn catmull(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * (2.0 * p1 + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
}

/// Meshes a grown tree.
pub fn skin(sk: &Skeleton, sp: &Species, p: &SkinParams) -> (Geometry, TreeStats) {
    let nodes = &sk.nodes;
    let lod = p.lod.min(3);
    let mut axis_nodes: Vec<Vec<u32>> = vec![Vec::new(); sk.axes.len()];
    for (i, node) in nodes.iter().enumerate() {
        axis_nodes[node.axis as usize].push(i as u32);
    }
    // Distance of every node along its own axis.
    let mut along = vec![0.0f32; nodes.len()];
    let mut axis_length = vec![0.0f32; sk.axes.len()];
    for (a, list) in axis_nodes.iter().enumerate() {
        let mut at = match sk.axes[a].attach {
            NONE => list.first().map_or(Vec3::ZERO, |&i| nodes[i as usize].pos),
            attach => nodes[attach as usize].pos,
        };
        let mut s = 0.0;
        for &i in list {
            s += nodes[i as usize].pos.distance(at);
            at = nodes[i as usize].pos;
            along[i as usize] = s;
        }
        axis_length[a] = s;
    }
    let trunk_radius = nodes
        .iter()
        .filter(|n| n.parent == NONE)
        .fold(0.0f32, |r, n| r.max(n.radius));
    // The bough (limb off the trunk) each axis belongs to, and the few
    // small twigs that have died and stand bare. A parent axis always
    // comes before its children.
    let mut bough: Vec<u32> = (0..sk.axes.len() as u32).collect();
    let mut dead_twig = vec![false; sk.axes.len()];
    for (a, axis) in sk.axes.iter().enumerate() {
        if axis.attach == NONE {
            continue;
        }
        let pa = nodes[axis.attach as usize].axis as usize;
        if axis.order >= 2 {
            bough[a] = bough[pa];
        }
        dead_twig[a] = dead_twig[pa]
            || (axis.order >= 2
                && (2..=16).contains(&axis_nodes[a].len())
                && rand01(p.seed ^ 0xdead, a as u32) < sp.deadwood);
    }

    // Wind joints: limbs that matter at this level of detail. Lesser twigs
    // ride on the limb they grow from.
    let mut joints: Vec<Joint> = Vec::new();
    let mut joint_of: Vec<(i32, Option<f32>)> = vec![(-1, None); sk.axes.len()];
    for (a, list) in axis_nodes.iter().enumerate() {
        let axis = &sk.axes[a];
        let Some(&first) = list.first() else { continue };
        let base_radius = nodes[first as usize].radius;
        let (parent, attach) = match axis.attach {
            NONE => (-1, 0.0),
            attach => {
                let pa = nodes[attach as usize].axis as usize;
                let (j, fixed) = joint_of[pa];
                (j, fixed.unwrap_or(along[attach as usize] / axis_length[pa].max(1e-4)))
            }
        };
        let own = axis.attach == NONE
            || match lod {
                0 | 1 => list.len() >= 2 || axis.order <= 1,
                2 => base_radius >= sp.twig_radius * 2.6 && list.len() >= 3,
                _ => axis.order <= 1 && base_radius >= trunk_radius * 0.05,
            };
        if !own || nodes[first as usize].state == STUB {
            joint_of[a] = (parent, Some(attach));
            continue;
        }
        let pivot = match axis.attach {
            NONE => nodes[first as usize].pos,
            attach => nodes[attach as usize].pos,
        };
        let tip = nodes[*list.last().expect("checked") as usize].pos;
        let length = axis_length[a].max(pivot.distance(tip)).max(0.02);
        let slender = (length / base_radius.max(1e-4)).clamp(8.0, 220.0);
        joints.push(Joint {
            pivot,
            tip,
            parent,
            attach,
            frequency: (400.0 * sp.stiffness.sqrt() * base_radius / (length * length)).clamp(0.22, 9.0),
            compliance: 1.6e-7 * slender * slender / sp.stiffness.max(0.05),
            phase: rand01(p.seed ^ 0x3157, a as u32) * 64.0,
        });
        joint_of[a] = (joints.len() as i32 - 1, None);
    }

    // Which limbs are meshed at this level of detail.
    let least = match lod {
        0 | 1 => 0.0,
        2 => sp.twig_radius * 1.7,
        _ => (trunk_radius * 0.07).max(sp.twig_radius * 3.0),
    };
    let flare = (sp.flare > 0.0 || sp.buttress > 0.0).then(|| {
        let count = 5 + (p.seed % 3) as usize;
        let spin = rand01(p.seed, 77) * TAU;
        Flare {
            radius: trunk_radius,
            amount: sp.flare,
            lobes: (0..count)
                .map(|i| {
                    (
                        (spin + (i as f32 + rand01(p.seed, 80 + i as u32) * 0.6) / count as f32 * TAU).rem_euclid(TAU),
                        0.45 + 0.55 * rand01(p.seed, 90 + i as u32),
                    )
                })
                .collect(),
            fins: sp.buttress * sk.height,
        }
    });
    let work: Vec<usize> = (0..sk.axes.len())
        .filter(|&a| {
            axis_nodes[a]
                .first()
                .is_some_and(|&first| sk.axes[a].attach == NONE || nodes[first as usize].radius >= least)
        })
        .collect();
    let stride = match lod {
        0 => 1,
        1 => 2,
        2 => 3,
        _ => 5,
    };
    let mut parts = par_map(&work, |_, &a| {
        let list = &axis_nodes[a];
        let axis = &sk.axes[a];
        let trunk = axis.attach == NONE;
        let stub = nodes[list[0] as usize].state == STUB;
        // Control points: the attachment, then the nodes.
        let (mut q, mut qr): (Vec<Vec3>, Vec<f32>) = (Vec::new(), Vec::new());
        let parent_radius = if trunk {
            0.0
        } else {
            let attach = &nodes[axis.attach as usize];
            q.push(attach.pos);
            qr.push(nodes[list[0] as usize].radius);
            attach.radius
        };
        let thin = nodes[list[0] as usize].radius < 0.012 || lod >= 2;
        for (k, &i) in list.iter().enumerate() {
            let keep = !thin || stride == 1 || k % stride == stride - 1 || k + 1 == list.len() || trunk;
            if keep {
                q.push(nodes[i as usize].pos);
                qr.push(nodes[i as usize].radius);
            }
        }
        if trunk {
            // Carry the trunk into the ground.
            let down = (q[0] - q.get(1).copied().unwrap_or(q[0] + Vec3::Y)).normalize_or(Vec3::NEG_Y);
            q.insert(0, q[0] + down * (qr[0] * 0.9 + 0.08));
            qr.insert(0, qr[0]);
        }
        let mut rail = Rail {
            c: vec![q[0]],
            r: vec![qr[0]],
            s: vec![0.0],
        };
        let mut s = 0.0;
        for k in 0..q.len() - 1 {
            let length = q[k].distance(q[k + 1]);
            if length < 1e-5 {
                continue;
            }
            let radius = 0.5 * (qr[k] + qr[k + 1]);
            let mut want = if thin {
                f32::MAX
            } else if lod == 0 {
                (TAU * radius / sides_for(radius, 0, p.detail) as f32 * 1.5).max(0.006)
            } else {
                (radius * 2.5).max(0.05)
            };
            if !thin && lod <= 1 {
                if trunk && s < qr[0] * 5.0 {
                    want = want.min(qr[0] * 0.22);
                } else if !trunk && s < parent_radius * 2.6 {
                    want = want.min(parent_radius * 0.45);
                }
            }
            let pieces = ((length / want).ceil() as usize).clamp(1, 96);
            let (before, after) = (q[k.saturating_sub(1)], q[(k + 2).min(q.len() - 1)]);
            for piece in 1..=pieces {
                let t = piece as f32 / pieces as f32;
                let at = if pieces == 1 {
                    q[k + 1]
                } else {
                    catmull(before, q[k], q[k + 1], after, t)
                };
                let here = s + length * t;
                let mut r = qr[k] + (qr[k + 1] - qr[k]) * t;
                if !trunk {
                    // The collar: a limb swells where it joins its parent.
                    let swell = 1.0 + 0.55 * exp(-here / (parent_radius * 0.9 + 0.004));
                    r = (r * swell).min(parent_radius * 0.93);
                    // It starts narrow inside the parent, so no rim shows through.
                    r *= 0.45 + 0.55 * smoothstep(0.0, parent_radius, here);
                }
                rail.c.push(at);
                rail.r.push(r);
                rail.s.push(here);
            }
            s += length;
        }
        let mut part = Part::default();
        let (joint, fixed) = joint_of[a];
        part.joint = joint;
        let total = axis_length[a].max(1e-4);
        let offset = if trunk { rail.s[1.min(rail.s.len() - 1)] } else { 0.0 };
        let look = TubeLook {
            sp,
            lod,
            detail: p.detail,
            seed: p.seed.wrapping_add(a as u32 * 7919),
            flare: if trunk { flare.as_ref() } else { None },
            tone: if stub {
                Vec3::new(0.62, 0.6, 0.58)
            } else if dead_twig[a] {
                Vec3::new(0.8, 0.76, 0.72)
            } else {
                Vec3::ONE
            },
            blunt: stub,
        };
        tube(&mut part, &rail, &look, |s| match fixed {
            Some(u) => u,
            None => ((s - offset) / total).clamp(0.0, 1.0),
        });
        part
    });

    // Surface roots, where the trunk flares.
    if let Some(flare) = flare
        .as_ref()
        .filter(|f| lod <= 2 && trunk_radius > 0.05 && f.amount > 0.15)
    {
        for (i, &(angle, size)) in flare.lobes.iter().enumerate() {
            let out = Vec3::new(cos(angle), 0.0, sin(angle));
            let side = Vec3::new(-out.z, 0.0, out.x);
            let reach = trunk_radius * (1.5 + 2.4 * size) * (0.6 + flare.amount);
            let wobble = rand01(p.seed, 300 + i as u32) - 0.5;
            let steps = if lod == 0 { 18 } else { 7 };
            let mut rail = Rail {
                c: Vec::new(),
                r: Vec::new(),
                s: Vec::new(),
            };
            for k in 0..=steps {
                let t = k as f32 / steps as f32;
                let d = trunk_radius * 0.7 + reach * t;
                // A root is a broad ridge running out of the flare and sinking
                // into the soil, more under the ground than over it.
                let r = trunk_radius * (0.42 + 0.22 * size) * pow(1.0 - t, 1.5) + 0.006;
                rail.c.push(
                    out * d
                        + side * (reach * 0.3 * wobble * sin(t * 4.0))
                        + Vec3::Y * (trunk_radius * 0.55 * (1.0 - t) * (1.0 - t) - r * (0.25 + 0.6 * t)),
                );
                rail.r.push(r);
                rail.s.push(d);
            }
            let mut part = Part {
                joint: -1,
                ..Default::default()
            };
            let look = TubeLook {
                sp,
                lod,
                detail: p.detail,
                seed: p.seed.wrapping_add(i as u32 * 104_729),
                flare: None,
                tone: Vec3::splat(0.9),
                blunt: false,
            };
            tube(&mut part, &rail, &look, |_| 0.0);
            parts.push(part);
        }
    }

    // One geometry.
    let total_points: usize = parts.iter().map(|part| part.p.len()).sum();
    let mut positions = Vec::with_capacity(total_points + joints.len() * 2);
    let mut colours = Vec::with_capacity(total_points + joints.len() * 2);
    let mut flex = Vec::with_capacity(total_points + joints.len() * 2);
    let mut owner: Vec<i32> = Vec::with_capacity(total_points + joints.len() * 2);
    for part in &parts {
        positions.extend_from_slice(&part.p);
        colours.extend_from_slice(&part.cd);
        flex.extend_from_slice(&part.u);
        owner.extend(std::iter::repeat_n(part.joint, part.p.len()));
    }
    let first_joint = positions.len();
    let mut data = vec![Vec3::ZERO; first_joint];
    for joint in &joints {
        positions.extend_from_slice(&[joint.pivot, joint.tip]);
        colours.extend_from_slice(&[Vec3::ONE; 2]);
        flex.extend_from_slice(&[joint.attach, 0.0]);
        owner.extend_from_slice(&[joint.parent, -1]);
        data.extend_from_slice(&[Vec3::new(joint.frequency, joint.compliance, joint.phase), Vec3::ZERO]);
    }
    let mut geo = Geometry::from_points(positions);
    geo.points_mut().set(names::CD, colours).expect("one colour per point");
    geo.points_mut().set("flex", flex).expect("one weight per point");
    geo.points_mut().set("wind_joint", owner).expect("one joint per point");
    geo.points_mut().set("wind_data", data).expect("one row per point");
    let mut wood_triangles = 0;
    let mut offset = 0u32;
    let mut face = [0u32; 4];
    for part in &parts {
        let mut start = 0;
        for &count in &part.count {
            let count = count as usize;
            for (slot, &i) in face.iter_mut().zip(&part.index[start..start + count]) {
                *slot = i + offset;
            }
            geo.add_prim(PrimKind::Polygon, &face[..count]);
            wood_triangles += count - 2;
            start += count;
        }
        offset += part.p.len() as u32;
    }
    drop(parts);
    let bark_material = named_by_content(
        &p.prefix,
        "bark",
        Material {
            base_color: Vec3::ONE,
            roughness: 0.92,
            ..Default::default()
        },
    );
    let bark_name = bark_material.name.clone();
    geo.prims_mut().set_constant_str(names::MATERIAL, &bark_material.name);
    geo.group_mut(AttribClass::Prim, "bark").fill(1);
    geo.materials
        .insert(bark_material.name.clone(), Arc::new(bark_material));
    let detail = geo.attribs_mut(AttribClass::Detail);
    detail.set("wind_first", vec![first_joint as i32]).expect("one value");
    detail.set("wind_joints", vec![joints.len() as i32]).expect("one value");

    // Leaves: a few clusters, instanced on every leafy node.
    let needle = matches!(sp.leaf.kind, LeafKind::Needle | LeafKind::Bristle);
    let mut leaf = leaf_material(sp.leaf.color, sp.leaf.gloss);
    if needle {
        leaf.subsurface = 0.15;
    } else {
        // A broad leaf passes about as much light as it turns back, and
        // yellower: what lights a crown from within against the sun.
        leaf.subsurface = 0.5;
        leaf.subsurface_color = Vec3::new(0.85, 1.0, 0.3);
    }
    // A species' leaf colour is what the leaf turns back (its reflectance: a green leaf
    // measures about 0.05 in red and blue and 0.10 to 0.15 in green). The surface shares
    // its base colour between turning back and letting through, so the base is that much
    // more; left as the colour itself, a leaf reflected half of what it should, a crown
    // lost most of the light that scatters about inside it, and shaded foliage went black.
    leaf.base_color = (sp.leaf.color / (1.0 - leaf.subsurface)).min(Vec3::splat(0.95));
    let leaf = named_by_content(&p.prefix, "leaf", leaf);
    let variants = if lod >= 2 { 3 } else { 6 };
    let cluster_length = sp.internode * 0.9;
    let mut cluster_triangles = Vec::new();
    let bark_arc = geo.materials.get(&bark_name).cloned().expect("just added");
    let prototypes: Vec<u32> = (0..variants)
        .map(|v| {
            let mut wood = Soup::default();
            let soup = spray(
                &sp.leaf,
                cluster_length,
                lod,
                p.seed as u64 * 31 + v as u64,
                Some(Sprig {
                    wood: &mut wood,
                    colour: sp.bark.twig,
                    radius: sp.twig_radius * 0.62,
                }),
            );
            cluster_triangles.push(soup.triangles() + wood.triangles());
            let mut proto = soup.into_geometry(&leaf.name);
            proto.materials.insert(leaf.name.clone(), Arc::new(leaf.clone()));
            if wood.triangles() > 0 {
                proto.merge(&wood.into_geometry(&bark_name)).expect("two meshes");
                proto.materials.insert(bark_name.clone(), bark_arc.clone());
            }
            geo.instances.add_prototype(Arc::new(proto))
        })
        .collect();
    // Flowering shoots live on the sunlit outside of the crown. Poinciana
    // petals, centres and stalks carry their own colours on the points.
    let bloom = p.bloom.clamp(0.0, 1.0);
    let feather = sp.leaf.kind == LeafKind::Feather;
    let flowers: Vec<(u32, usize)> = if bloom > 0.0 && !needle {
        let petal = named_by_content(
            &p.prefix,
            "flower",
            Material {
                base_color: if feather { Vec3::ONE } else { p.bloom_color },
                roughness: 0.6,
                subsurface: 0.4,
                subsurface_color: Vec3::new(1.0, 0.7, 0.45),
                double_sided: true,
                ..Default::default()
            },
        );
        (0..variants)
            .map(|v| {
                let seed = p.seed as u64 * 31 + v as u64;
                let soup = if feather {
                    poinciana_bloom(&sp.leaf, cluster_length, lod, seed, p.bloom_color)
                } else {
                    spray(&sp.leaf, cluster_length, lod.max(1), seed, None)
                };
                let triangles = soup.triangles();
                let mut proto = soup.into_geometry(&petal.name);
                proto.materials.insert(petal.name.clone(), Arc::new(petal.clone()));
                (geo.instances.add_prototype(Arc::new(proto)), triangles)
            })
            .collect()
    } else {
        Vec::new()
    };
    let (keep, grow) = match lod {
        0 | 1 => (1.0, 1.0),
        2 => (0.36, 1.5),
        _ => (0.11, 2.6),
    };
    let keep = keep * p.foliage.clamp(0.0, 1.0);
    let ratio = sp.leaf.color_sun / sp.leaf.color.max(Vec3::splat(1e-3));
    let (mut tints, mut ids, mut weights, mut owners) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut placed = Vec::new();
    let mut leaf_triangles = 0;
    // No two trees, boughs or sprays are the same green: each leans a
    // little to yellow or to blue, and is a little lighter or darker.
    let vary = sp.leaf.vary;
    let shade_of = |hue: f32, tone: f32| Vec3::new(1.0 + 0.34 * hue, 1.0 + 0.06 * hue, 1.0 - 0.4 * hue) * (1.0 + tone);
    let tree_shade = shade_of(
        (rand01(p.seed ^ 0x7ee, 1) - 0.5) * 0.5 * vary,
        (rand01(p.seed ^ 0x7ee, 2) - 0.5) * 0.2 * vary,
    );
    // Epicormic twigs: leafy shoots straight out of old bark.
    let mut sprouts: Vec<(usize, Vec3, Vec3)> = Vec::new();
    if sp.epicormic > 0.0 && lod <= 2 {
        for (i, node) in nodes.iter().enumerate() {
            if node.parent == NONE
                || node.state == STUB
                || node.radius < (sp.twig_radius * 14.0).max(0.03)
                || sk.axes[node.axis as usize].order > 1
                || node.pos.y < 0.8
                || rand01(p.seed ^ 0xe91c, i as u32) >= sp.epicormic
            {
                continue;
            }
            let from = nodes[node.parent as usize].pos;
            let dir = (node.pos - from).normalize_or(Vec3::Y);
            let turn = rand01(p.seed ^ 0xe91c, i as u32 + 0x4000_0000) * TAU;
            let out = Quat::from_axis_angle(dir, turn) * dir.any_orthonormal_vector();
            sprouts.push((
                i,
                node.pos + out * (node.radius * 0.8),
                (out + Vec3::Y * 0.7).normalize(),
            ));
        }
    }
    for (i, node) in nodes.iter().enumerate() {
        if node.parent == NONE || node.state == STUB || dead_twig[node.axis as usize] {
            continue;
        }
        let h = |k: u32| rand01(p.seed ^ 0x1eaf, i as u32 * 8 + k);
        // Older needles thin out; last year's wood carries leafy spurs.
        let years = sk.age - node.year.min(sk.age);
        let aged = if years < sp.leaf.years {
            pow(0.8, years as f32)
        } else if years == sp.leaf.years {
            sp.leaf.spurs * node.light.clamp(0.0, 1.0).sqrt()
        } else {
            0.0
        };
        if h(0) >= keep * aged {
            continue;
        }
        let from = nodes[node.parent as usize].pos;
        let dir = (node.pos - from).normalize_or(Vec3::Y);
        let up = (Vec3::Y - dir * dir.y).normalize_or(dir.any_orthonormal_vector());
        let roll = Quat::from_axis_angle(dir, (h(1) - 0.5) * if dir.y.abs() > 0.9 { TAU } else { 1.2 });
        let z = roll * up;
        let x = dir.cross(z);
        // Shade leaves are larger and darker; sun leaves smaller and yellower.
        let sun = pow(node.light.clamp(0.0, 1.0), 1.5);
        let size = grow * (1.1 - 0.22 * sun) * (0.85 + 0.3 * h(2));
        let variant = (h(3) * variants as f32) as usize % variants;
        let (joint, fixed) = joint_of[node.axis as usize];
        let b = bough[node.axis as usize];
        let bough_shade = shade_of(
            (rand01(p.seed ^ 0xb0f, b * 2) - 0.5) * 0.45 * vary,
            (rand01(p.seed ^ 0xb0f, b * 2 + 1) - 0.5) * 0.24 * vary,
        );
        let spray_shade = shade_of((h(5) - 0.5) * 0.5 * vary, (h(4) - 0.5) * 0.3);
        // Far leaves are larger and flatter and would catch more light.
        let far = [1.0, 1.0, 0.94, 0.86][lod];
        let flowering = !flowers.is_empty() && h(6) < bloom * (0.25 + 0.75 * sun);
        tints.push(if flowering {
            Vec3::splat(0.8 + 0.4 * h(4))
        } else {
            Vec3::ONE.lerp(ratio, sun) * tree_shade * bough_shade * spray_shade * far
        });
        ids.push(i as i32);
        owners.push(joint);
        weights.push(fixed.unwrap_or(along[i] / axis_length[node.axis as usize].max(1e-4)));
        let (prototype, triangles) = if flowering {
            flowers[variant]
        } else {
            (prototypes[variant], cluster_triangles[variant])
        };
        leaf_triangles += triangles;
        placed.push((
            prototype,
            Mat4::from_cols(
                (x * size).extend(0.0),
                (dir * size).extend(0.0),
                (z * size).extend(0.0),
                from.extend(1.0),
            ),
        ));
    }
    for (k, &(i, at, dir)) in sprouts.iter().enumerate() {
        let h = |j: u32| rand01(p.seed ^ 0x5b0a, k as u32 * 4 + j);
        if h(0) >= keep.max(0.5) * p.foliage.clamp(0.0, 1.0) {
            continue;
        }
        let node = &nodes[i];
        let z = (Vec3::Y - dir * dir.y).normalize_or(dir.any_orthonormal_vector());
        let x = dir.cross(z);
        let size = grow * (0.6 + 0.5 * h(1));
        let variant = (h(2) * variants as f32) as usize % variants;
        let (joint, fixed) = joint_of[node.axis as usize];
        tints.push(tree_shade * (0.8 + 0.3 * h(3)));
        ids.push(i as i32);
        owners.push(joint);
        weights.push(fixed.unwrap_or(along[i] / axis_length[node.axis as usize].max(1e-4)));
        leaf_triangles += cluster_triangles[variant];
        placed.push((
            prototypes[variant],
            Mat4::from_cols(
                (x * size).extend(0.0),
                (dir * size).extend(0.0),
                (z * size).extend(0.0),
                at.extend(1.0),
            ),
        ));
    }
    let leaf_instances = placed.len();
    geo.instances.extend(placed);
    if leaf_instances > 0 {
        let attribs = &mut geo.instances.attribs;
        attribs.set(names::CD, tints).expect("one tint per cluster");
        attribs.set(names::ID, ids).expect("one id per cluster");
        attribs.set("flex", weights).expect("one weight per cluster");
        attribs.set("wind_joint", owners).expect("one joint per cluster");
    }
    let stats = TreeStats {
        nodes: nodes.len(),
        wood_triangles,
        leaf_triangles,
        leaf_instances,
        height: sk.height,
        trunk_radius,
    };
    (geo, stats)
}

#[cfg(test)]
mod tests {
    use crate::testing::cook_geometry;
    use wurld_core::AttribClass;

    #[test]
    fn poinciana_counts_the_instanced_flowers_in_the_crown() {
        let tree = cook_geometry(
            r#"{ "out": { "type": "tree_grow", "params": {
                "species": "poinciana", "age": 12, "lod": 2, "bloom": 1, "seed": 5
            } } }"#,
        );
        let sprays = tree.instances.prototypes();
        let ids = tree.instances.prototype_ids();
        let triangles: Vec<_> = sprays.iter().map(|p| p.tri_mesh().indices.len()).collect();
        let actual: usize = ids.iter().map(|&i| triangles[i as usize]).sum();
        let detail = tree.attribs(AttribClass::Detail);
        assert_eq!(detail.get::<i32>("tree_leaf_triangles").unwrap()[0] as usize, actual);
        assert!(ids.iter().any(|&i| {
            sprays[i as usize]
                .materials
                .keys()
                .any(|name| name.contains("/flower-"))
        }));
    }
}
