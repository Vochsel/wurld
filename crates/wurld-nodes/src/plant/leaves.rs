//! Leaves for the tree grower, by species: lobed oak leaves, hanging sickle
//! gum leaves, hand-shaped plane leaves, feathers, needles. A crown is made
//! of *clusters*: the leaves of one length of shoot, built once in a few
//! variants and instanced on every leafy node.
//!
//! A cluster lives in its own frame: the shoot runs along +Y from the
//! origin, and +Z is the side that will face the sky.

use super::species::{LeafKind, LeafSpec};
use std::f32::consts::{PI, TAU};
use wurld_core::math::{cos, pow, sin};
use wurld_core::{Geometry, PrimKind, Quat, Rng, Vec3, names};

/// Points with colours, and polygons over them.
#[derive(Default)]
pub struct Soup {
    pub p: Vec<Vec3>,
    pub cd: Vec<Vec3>,
    pub flex: Vec<f32>,
    pub index: Vec<u32>,
    pub count: Vec<u8>,
}

impl Soup {
    pub(super) fn point(&mut self, p: Vec3, cd: Vec3, flex: f32) -> u32 {
        self.p.push(p);
        self.cd.push(cd);
        self.flex.push(flex);
        self.p.len() as u32 - 1
    }

    pub(super) fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.index.extend_from_slice(&[a, b, c]);
        self.count.push(3);
    }

    pub(super) fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.index.extend_from_slice(&[a, b, c, d]);
        self.count.push(4);
    }

    pub fn triangles(&self) -> usize {
        self.count.iter().map(|&c| c as usize - 2).sum()
    }

    pub fn into_geometry(self, material: &str) -> Geometry {
        let mut geo = Geometry::from_points(self.p);
        geo.points_mut().set(names::CD, self.cd).expect("one colour per point");
        geo.points_mut().set("flex", self.flex).expect("one weight per point");
        let mut start = 0;
        for &count in &self.count {
            geo.add_prim(PrimKind::Polygon, &self.index[start..start + count as usize]);
            start += count as usize;
        }
        geo.prims_mut().set_constant_str(names::MATERIAL, material);
        geo
    }
}

/// Half-widths of a blade to the left and right at `t` from stalk to tip,
/// as fractions of the leaf's full width.
fn profile(kind: LeafKind, t: f32, phase: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    let both = |w: f32| (0.5 * w, 0.5 * w);
    match kind {
        LeafKind::Lobed => {
            // Narrow at the stalk, widest past the middle, with rounded lobes
            // that do not quite pair up across the midrib.
            let body = pow(sin(PI * pow(t, 0.85)), 0.6) * (0.45 + 0.55 * pow(t, 0.6));
            let lobe = |shift: f32| {
                let c = cos(TAU * 3.6 * pow(t, 0.9) + shift);
                0.62 + 0.38 * c.abs() * c.signum().max(-0.55)
            };
            (0.5 * body * lobe(phase), 0.5 * body * lobe(phase + 0.9))
        }
        LeafKind::Ovate => both(pow(sin(PI * pow(t, 0.62)), 0.9)),
        LeafKind::Toothed => {
            let body = (t * 3.4).min(pow(1.0 - t, 0.8) * 1.3).min(1.0);
            let tooth = 1.0 - 0.12 * (0.5 + 0.5 * cos(t * 40.0));
            both(body * tooth)
        }
        LeafKind::Lance => both(pow(sin(PI * pow(t, 0.55)), 1.3)),
        LeafKind::Sickle => both(pow(sin(PI * pow(t, 0.45)), 1.25)),
        LeafKind::Glossy => both(pow(sin(PI * pow(t, 0.72)), 0.62) * (1.0 - 0.55 * t * t * t)),
        _ => both(sin(PI * t)),
    }
}

struct Blade {
    kind: LeafKind,
    length: f32,
    width: f32,
    petiole: f32,
    /// Radians the blade bends back along its length.
    curl: f32,
    /// Radians it bends sideways in its own plane.
    sweep: f32,
    /// Radians each half is raised about the midrib.
    fold: f32,
    rows: usize,
    colour: Vec3,
    phase: f32,
}

/// Adds one leaf: a stalk, then a blade of `rows` cross sections.
fn blade(out: &mut Soup, base: Vec3, along: Vec3, face: Vec3, b: &Blade) {
    let along = along.normalize_or(Vec3::Y);
    let mut side = along.cross(face).normalize_or(along.any_orthonormal_vector());
    let mut face = side.cross(along);
    let mut dir = along;
    let stalk_colour = b.colour * Vec3::new(1.25, 1.15, 0.7);
    let stalk = b.length * b.petiole;
    let first = out.point(base, stalk_colour, 0.55);
    let mut at = base + dir * stalk;
    let rows = b.rows.max(1);
    let mut previous: Option<[u32; 3]> = None;
    // A narrow stalk: two points at its end that the blade starts from.
    let neck = b.width * 0.035;
    let mut neck_row = [0u32; 3];
    if stalk > 0.0 {
        neck_row = [
            out.point(at - side * neck, stalk_colour, 0.7),
            out.point(at, stalk_colour, 0.7),
            out.point(at + side * neck, stalk_colour, 0.7),
        ];
        out.tri(first, neck_row[2], neck_row[0]);
    }
    for row in 1..=rows {
        let t = row as f32 / (rows + 1) as f32;
        let step = b.length / (rows + 1) as f32;
        let bend = Quat::from_axis_angle(side, b.curl / (rows + 1) as f32)
            * Quat::from_axis_angle(face, b.sweep / (rows + 1) as f32);
        dir = (bend * dir).normalize();
        face = (bend * face).normalize();
        side = dir.cross(face).normalize_or(side);
        at += dir * step;
        let (left, right) = profile(b.kind, t, b.phase);
        // The edge ripples a little, more on big soft leaves.
        let ripple = b.fold * 0.35 * sin(t * 9.0 + b.phase * 3.0);
        let lift = |half: f32, sign: f32| {
            side * (sign * half * b.width * cos(b.fold + ripple * sign))
                + face * (half * b.width * sin(b.fold + ripple * sign))
        };
        let shade = 0.92 + 0.16 * t;
        let flex = 0.7 + 0.3 * t;
        let current = [
            out.point(at + lift(left, -1.0), b.colour * shade, flex),
            out.point(at, b.colour * (shade * 1.08), flex),
            out.point(at + lift(right, 1.0), b.colour * shade, flex),
        ];
        match previous {
            None if stalk > 0.0 => {
                out.quad(neck_row[1], neck_row[2], current[2], current[1]);
                out.quad(neck_row[0], neck_row[1], current[1], current[0]);
            }
            None => {
                out.tri(first, current[2], current[1]);
                out.tri(first, current[1], current[0]);
            }
            Some(p) => {
                out.quad(p[1], p[2], current[2], current[1]);
                out.quad(p[0], p[1], current[1], current[0]);
            }
        }
        previous = Some(current);
    }
    let bend = Quat::from_axis_angle(side, b.curl / (rows + 1) as f32);
    let tip = out.point(at + (bend * dir) * (b.length / (rows + 1) as f32), b.colour * 1.05, 1.0);
    let p = previous.expect("a blade has rows");
    out.tri(p[1], p[2], tip);
    out.tri(p[0], p[1], tip);
}

/// A hand-shaped leaf: five pointed lobes round the end of the stalk.
#[allow(clippy::too_many_arguments)]
fn palmate(out: &mut Soup, base: Vec3, along: Vec3, face: Vec3, b: &Blade, points: usize) {
    let along = along.normalize_or(Vec3::Y);
    let side = along.cross(face).normalize_or(along.any_orthonormal_vector());
    let face = side.cross(along);
    let stalk_colour = b.colour * Vec3::new(1.25, 1.15, 0.7);
    let root = out.point(base, stalk_colour, 0.5);
    let centre_at = base + along * (b.length * b.petiole);
    let neck = b.width * 0.02;
    let a = out.point(centre_at - side * neck, stalk_colour, 0.7);
    let c = out.point(centre_at + side * neck, stalk_colour, 0.7);
    out.tri(root, c, a);
    let centre = out.point(centre_at, b.colour * 1.1, 0.7);
    let lobes: [(f32, f32); 5] = [(0.0, 1.0), (0.95, 0.86), (-0.95, 0.86), (1.95, 0.5), (-1.95, 0.5)];
    let reach = |phi: f32| {
        let mut r: f32 = 0.3;
        for (centre, length) in lobes {
            let d = ((phi - centre).abs() / 0.5).min(1.0);
            r = r.max(length * (1.0 - pow(d, 1.25) * 0.66));
        }
        r * b.length * (1.0 - b.petiole)
    };
    let points = points.max(7);
    let mut ring = Vec::with_capacity(points * 2);
    for i in 0..points {
        let phi = -2.5 + 5.0 * i as f32 / (points - 1) as f32;
        let r = reach(phi);
        let flat = along * cos(phi) + side * sin(phi);
        let cup = b.fold * 0.6;
        let inner = centre_at + flat * (r * 0.5) + face * (r * 0.5 * sin(cup));
        let outer =
            centre_at + flat * (r * cos(b.curl * 0.5)) + face * (r * (sin(cup) * 0.6 - sin(b.curl * 0.5) * 0.6));
        ring.push((out.point(inner, b.colour, 0.85), out.point(outer, b.colour * 0.94, 1.0)));
    }
    for pair in ring.windows(2) {
        out.tri(centre, pair[1].0, pair[0].0);
        out.quad(pair[0].0, pair[1].0, pair[1].1, pair[0].1);
    }
}

/// The spine carries opposite rows of pinnae. Each short, folded strip
/// stands for a few adjacent pairs of pinnules, leaving gaps between groups.
fn feather(out: &mut Soup, base: Vec3, along: Vec3, face: Vec3, b: &Blade, lod: usize) {
    let side = along.cross(face).normalize_or(along.any_orthonormal_vector());
    let face = side.cross(along);
    let pairs = [8, 7, 5, 4][lod];
    let ribs = [4, 3, 2, 1][lod];
    let spine = |t: f32| base + (along * t + (side * b.sweep + face * (0.5 * b.curl)) * (t * t)) * b.length;
    let rib = |i: usize| spine(i as f32 / ribs as f32);
    for i in 0..ribs {
        let a = rib(i);
        let z = rib(i + 1);
        stalk(out, a, z, side * (b.length * 0.0035), b.colour * 0.67);
    }
    let step = b.length * (1.0 - b.petiole) / pairs as f32;
    for i in 0..pairs {
        let t = (i as f32 + 0.5) / pairs as f32;
        let f = (b.petiole + (1.0 - b.petiole) * t) * ribs as f32;
        let k = f as usize;
        let dir = (rib(k + 1) - rib(k)).normalize_or(along);
        let at = rib(k).lerp(rib(k + 1), f.fract());
        let reach = 0.5 * b.width * pow(sin(PI * pow(t, 0.86)), 0.6).max(0.3);
        // Keep a divided edge on the longer middle pinnae for the mid mesh.
        let groups = match lod {
            0 => 2,
            1 if i == 2 || i == 4 => 2,
            _ => 1,
        };
        for sign in [-1.0f32, 1.0] {
            let wave = sin(b.phase + 3.6 * i as f32 + sign);
            let across = side * sign + dir * (0.21 + 0.32 * t + 0.16 * wave) - face * (0.23 + 0.13 * wave);
            let pinna = across.normalize() * (reach * (1.0 + 0.12 * wave));
            let start = at + dir * (step * (0.08 * wave + 0.052 * sign));
            let width = dir * (step * (0.32 + 0.046 * wave)) + face * (step * b.fold * 0.21);
            let tone = b.colour * (0.85 + 0.16 * t + 0.12 * wave);
            for j in 0..groups {
                let u = j as f32 / groups as f32;
                let end = (j + 1) as f32 / groups as f32;
                let back = start + pinna * u;
                let tip = start + pinna * end - face * (reach * end * 0.09);
                let half = width * (1.0 - 0.26 * u);
                let far = width * (1.04 - 0.38 * end);
                let a = out.point(back - half, tone * 0.82, 0.68 + u * 0.28);
                let b = out.point(back + half, tone, 0.68 + u * 0.28);
                let c = out.point(tip + far, tone * 1.14, 0.68 + end * 0.28);
                let d = out.point(tip - far, tone, 0.68 + end * 0.28);
                if sign > 0.0 {
                    out.quad(a, d, c, b);
                } else {
                    out.quad(a, b, c, d);
                }
            }
        }
    }
}

/// A thin tapered ribbon. Both the leaf and petal materials are two-sided.
fn stalk(out: &mut Soup, base: Vec3, tip: Vec3, half: Vec3, colour: Vec3) {
    let a = out.point(base - half, colour, 0.46);
    let b = out.point(base + half, colour, 0.46);
    let c = out.point(tip + half * 0.78, colour * 1.16, 0.71);
    let d = out.point(tip - half * 0.78, colour * 1.16, 0.71);
    out.quad(a, b, c, d);
}

/// A royal poinciana raceme. Each bloom sits on a separate stalk and
/// has four red petals and a longer, paler upper petal. One green leaf
/// remains below it. Baking the colours together keeps one draw material.
pub(super) fn poinciana_bloom(leaf: &LeafSpec, length: f32, lod: usize, seed: u64, colour: Vec3) -> Soup {
    let under = LeafSpec {
        per_node: 1,
        sprigs: 0,
        ..leaf.clone()
    };
    let mut out = spray(&under, length, lod, seed, None);
    for cd in &mut out.cd {
        *cd *= leaf.color * 1.8;
    }
    let mut rng = Rng::new(seed ^ 0xface_1eaf);
    let count = [8, 6, 3, 2][lod];
    let steps = [5, 3, 2, 1][lod];
    let stem = Vec3::new(rng.range(-0.4, 0.4), 0.72, 0.78).normalize();
    let across = stem.cross(Vec3::Z).normalize();
    let base = Vec3::Y * (length * 0.74);
    let axis = stem * rng.range(0.12, 0.155);
    let green = Vec3::new(0.16, 0.23, 0.045);
    stalk(&mut out, base, base + axis, across * 0.002, green);
    let spin = rng.f32() * TAU;
    for i in 0..count {
        let turn = spin + i as f32 * 2.399_963 + rng.range(-0.25, 0.25);
        let radial = across * cos(turn) + stem.cross(across) * sin(turn);
        let face = (stem * rng.range(0.38, 1.25) + radial).normalize();
        let from = base + axis * ((i + 1) as f32 / count as f32);
        let at = from + face * rng.range(0.054, 0.085);
        let up = Vec3::Z.reject_from_normalized(face).normalize_or(across);
        let side = face.cross(up);
        stalk(&mut out, from, at, side * 0.0014, green);
        let radius = rng.range(0.046, 0.063);
        let scarlet = colour * Vec3::new(rng.range(0.82, 1.08), rng.range(0.46, 1.08), 0.86);
        let throat = out.point(at, scarlet.lerp(Vec3::new(1.0, 0.29, 0.025), 0.32), 0.71);
        for k in 0..5 {
            let a = k as f32 * (TAU / 5.0) + rng.range(-0.11, 0.11);
            let dir = up * cos(a) + side * sin(a);
            let tangent = face.cross(dir);
            let r = radius * if k == 0 { 1.12 } else { rng.range(0.91, 1.03) };
            let tint = if k == 0 {
                scarlet.lerp(Vec3::new(1.0, 0.73, 0.31), rng.range(0.28, 0.66))
            } else {
                scarlet
            };
            let cup = rng.range(-0.06, 0.31);
            let mut previous = 0;
            for j in 0..=steps {
                let arc = (2.0 * j as f32 / steps as f32 - 1.0) * if steps == 1 { 1.0 } else { 1.97 };
                let edge = dir * (0.68 + 0.34 * cos(arc)) + tangent * (0.39 * sin(arc));
                let lift = cup + 0.12 * sin(arc) - 0.1 * cos(arc);
                let p = out.point(at + (edge + face * lift) * r, tint * (1.0 + 0.11 * sin(arc)), 0.96);
                if j > 0 {
                    out.tri(throat, previous, p);
                }
                previous = p;
            }
        }
        // Raised golden centre, small enough to merge to a single face afar.
        let centre = at + face * (radius * 0.14);
        let gold = Vec3::new(1.0, 0.56, 0.045);
        let rim = [up, side, -up, -side].map(|d| out.point(centre + d * (radius * 0.18), gold, 0.78));
        if lod <= 1 {
            let peak = out.point(centre + face * (radius * 0.16), Vec3::new(1.0, 0.82, 0.28), 0.8);
            for j in 0..4 {
                out.tri(peak, rim[j], rim[(j + 1) % 4]);
            }
        } else {
            out.quad(rim[0], rim[1], rim[2], rim[3]);
        }
    }
    out
}

/// A twiglet: a thin three-sided stem from `base` that lifts a little
/// towards +Z, the sky side of the spray.
fn twiglet(out: &mut Soup, base: Vec3, dir: Vec3, length: f32, radius: f32, colour: Vec3) -> Vec3 {
    let side = dir.cross(Vec3::Z).normalize_or(dir.any_orthonormal_vector());
    let up = side.cross(dir);
    let mid = base + dir * (length * 0.5) - Vec3::Z * (length * 0.04);
    let tip = base + (dir + Vec3::Z * 0.12).normalize() * length;
    let mut rings = [[0u32; 3]; 2];
    for (ring, (at, r)) in rings.iter_mut().zip([(base, radius), (mid, radius * 0.72)]) {
        for (k, slot) in ring.iter_mut().enumerate() {
            let a = k as f32 / 3.0 * TAU;
            *slot = out.point(at + (side * cos(a) + up * sin(a)) * r, colour, 0.5);
        }
    }
    let end = out.point(tip, colour * 1.1, 0.7);
    for k in 0..3 {
        let j = (k + 1) % 3;
        out.quad(rings[0][k], rings[0][j], rings[1][j], rings[1][k]);
        out.tri(rings[1][k], rings[1][j], end);
    }
    tip
}

/// The wood a spray of leaves is built on: its twiglets are added to
/// `wood` in this colour and thickness.
pub struct Sprig<'a> {
    pub wood: &'a mut Soup,
    pub colour: Vec3,
    pub radius: f32,
}

/// The leaves of one length of shoot. `length` is the length of the shoot
/// they sit on; `lod` 0 is every leaf in full, 3 a few flat blades.
#[cfg(test)]
pub fn cluster(leaf: &LeafSpec, length: f32, lod: usize, seed: u64) -> Soup {
    spray(leaf, length, lod, seed, None)
}

/// The same, with the twiglets the leaves sit on: a shoot does not carry
/// its leaves in a line but on short side twigs, gathered towards their
/// ends, which is what masses a crown into boughs. The leaves are placed
/// alike with or without `sprig`, so far trees keep the shape and lose only
/// the wood.
pub fn spray(leaf: &LeafSpec, length: f32, lod: usize, seed: u64, mut sprig: Option<Sprig>) -> Soup {
    let mut out = Soup::default();
    let mut rng = Rng::new(seed ^ 0x1eaf_5eed);
    let needle = matches!(leaf.kind, LeafKind::Needle | LeafKind::Bristle);
    if needle {
        let (keep, fat) = match lod {
            0 => (1.0, 1.7),
            1 => (0.5, 2.6),
            2 => (0.18, 5.0),
            _ => (0.06, 9.0),
        };
        let count = ((leaf.per_node as f32 * keep).ceil() as usize).max(4);
        let spin = rng.f32() * TAU;
        if lod >= 1 {
            // From any distance the needles of a shoot close into a brush:
            // crossed blades stand in for the mass the thinned needles leave out.
            let reach = leaf.length * sin(leaf.angle.to_radians()) * [0.0, 0.62, 0.8, 0.95][lod.min(3)];
            let lift = leaf.length * cos(leaf.angle.to_radians());
            let blades = if lod >= 3 { 1 } else { 2 };
            for k in 0..blades {
                let turn = spin + k as f32 * PI / blades as f32 + if blades == 1 { PI * 0.5 } else { 0.0 };
                let wide = Vec3::new(cos(turn), 0.0, sin(turn)) * reach;
                let shade = Vec3::splat(0.62 + 0.12 * k as f32);
                let low = out.point(Vec3::ZERO, shade * 0.8, 0.5);
                let (l, r) = (
                    out.point(Vec3::Y * (length * 0.3 + lift * 0.5) - wide, shade, 0.8),
                    out.point(Vec3::Y * (length * 0.3 + lift * 0.5) + wide, shade, 0.8),
                );
                let (l2, r2) = (
                    out.point(Vec3::Y * (length + lift * 0.6) - wide * 0.8, shade * 1.1, 1.0),
                    out.point(Vec3::Y * (length + lift * 0.6) + wide * 0.8, shade * 1.1, 1.0),
                );
                let tip = out.point(Vec3::Y * (length + lift), shade * 1.15, 1.0);
                out.tri(low, r, l);
                out.quad(l, r, r2, l2);
                out.tri(l2, r2, tip);
            }
        }
        for i in 0..count {
            let t = (i as f32 + rng.f32()) / count as f32;
            let turn = spin + i as f32 * 2.399_963;
            let out_dir = Vec3::new(cos(turn), 0.0, sin(turn));
            let angle = (leaf.angle + rng.range(-12.0, 12.0)).to_radians();
            // Needles sweep forward along the shoot and lift towards the light.
            let dir = (Vec3::Y * cos(angle) + out_dir * sin(angle) + Vec3::Z * 0.22).normalize();
            let across = dir.cross(out_dir.cross(dir)).cross(dir).normalize_or(Vec3::X);
            let across = Quat::from_axis_angle(dir, rng.f32() * PI) * across;
            let size = leaf.length * rng.range(0.8, 1.15);
            let tone = rng.range(0.78, 1.2);
            let colour = Vec3::new(tone * rng.range(0.9, 1.15), tone, tone * rng.range(0.85, 1.05));
            let base = Vec3::Y * (length * t);
            let half = across * (leaf.width * fat * 0.5);
            let a = out.point(base - half, colour * 0.85, 0.7);
            let b = out.point(base + half, colour * 0.85, 0.7);
            let c = out.point(base + dir * size, colour * 1.1, 1.0);
            out.tri(a, b, c);
        }
        return out;
    }
    let (keep, grow) = match lod {
        0 | 1 => (1.0, 1.0),
        2 => (0.6, 1.3),
        _ => (0.34, 1.75),
    };
    // The stems of the spray: the shoot itself, then its twiglets, which
    // lie out to the sides more than above and below.
    let spin = rng.f32() * TAU;
    let mut stems: Vec<(Vec3, Vec3, f32)> = vec![(Vec3::ZERO, Vec3::Y, length)];
    for j in 0..leaf.sprigs {
        let t = 0.2 + 0.75 * (j as f32 + rng.f32()) / leaf.sprigs as f32;
        let turn = spin * 1.7 + j as f32 * 2.399_963 + rng.range(-0.5, 0.5);
        let around = (Vec3::X * cos(turn) + Vec3::Z * (0.55 * sin(turn) + 0.15)).normalize();
        let angle = rng.range(38.0f32, 68.0).to_radians();
        let dir = (Vec3::Y * cos(angle) + around * sin(angle)).normalize();
        let reach = length * rng.range(0.55, 1.25);
        let base = Vec3::Y * (length * t);
        let tip = match sprig.as_mut() {
            Some(s) if lod <= 1 => twiglet(s.wood, base, dir, reach, s.radius, s.colour),
            _ => base + (dir + Vec3::Z * 0.12).normalize() * reach,
        };
        stems.push((base, (tip - base).normalize_or(dir), reach));
    }
    let count = ((leaf.per_node as f32 * keep * (1.0 + 0.22 * leaf.sprigs as f32)).ceil() as usize).max(1);
    for i in 0..count {
        // The shoot keeps a little under its share of the leaves.
        let (stem_base, stem, stem_length) = stems[if i % (stems.len() + 1) == 0 { 0 } else { i % stems.len() }];
        let even = 0.2 + 0.8 * (i as f32 + rng.f32() * 0.7) / count as f32;
        let tip = 1.0 - 0.55 * rng.f32() * rng.f32();
        let t = even + (tip - even) * leaf.tufted;
        let turn = spin + i as f32 * 2.399_963 + rng.range(-0.4, 0.4);
        let across = stem.cross(Vec3::Z).normalize_or(Vec3::X);
        let lift = across.cross(stem);
        let out_dir = across * cos(turn) + lift * sin(turn);
        let angle = (leaf.angle + rng.range(-14.0, 14.0)).to_radians();
        // Leaves lie in layered sprays rather than a star about the shoot.
        let mut dir = stem * cos(angle) + (across * cos(turn) + lift * (0.4 * sin(turn))) * sin(angle);
        // Leaves turn to the light or hang, by species.
        dir = (dir + Vec3::Z * (0.25 - 1.5 * leaf.droop)).normalize();
        let up = (Vec3::Z - dir * dir.z).normalize_or(out_dir);
        let hanging = out_dir.cross(dir).cross(dir).normalize_or(up);
        let twist = Quat::from_axis_angle(dir, rng.range(-0.5, 0.5) * (0.4 + leaf.curl));
        let face = twist * up.lerp(hanging, (leaf.droop - 0.35).clamp(0.0, 0.65)).normalize_or(up);
        // A compound leaf already covers a broad area. Its extra pairs keep
        // the canopy full as the grower spaces out the distant shoots.
        let scale = if leaf.kind == LeafKind::Feather {
            [1.0, 1.0, 1.16, 1.47][lod.min(3)]
        } else {
            grow
        };
        let size = scale * rng.range(0.72, 1.15);
        let tone = rng.range(0.8, 1.2);
        // A few leaves yellow or brown a little.
        let warm = pow(rng.f32(), 6.0) * 0.6;
        // And no two are quite the same green.
        let hue = rng.range(-0.5, 0.5) * leaf.vary;
        let colour = Vec3::new(
            tone * (1.0 + 0.9 * warm) * (1.0 + 0.3 * hue),
            tone * (1.0 + 0.25 * warm),
            tone * (1.0 - 0.3 * warm) * (1.0 - 0.35 * hue),
        );
        let rows = match (leaf.kind, lod) {
            (LeafKind::Lobed, 0) => 13,
            (LeafKind::Lobed, 1) => 7,
            (LeafKind::Toothed, 0) => 6,
            (_, 0) => 5,
            (_, 1) => 3,
            (_, 2) => 2,
            _ => 1,
        };
        let b = Blade {
            kind: leaf.kind,
            length: leaf.length * size,
            width: leaf.width * size,
            petiole: leaf.petiole,
            curl: leaf.curl * rng.range(0.2, 1.3),
            sweep: if leaf.kind == LeafKind::Sickle {
                rng.range(0.35, 0.9) * if rng.chance(0.5) { 1.0 } else { -1.0 }
            } else {
                rng.range(-0.15, 0.15)
            },
            fold: if lod >= 3 {
                0.1
            } else {
                rng.range(0.1, 0.45) * (0.5 + leaf.curl)
            },
            rows,
            colour,
            phase: rng.f32() * TAU,
        };
        let base = stem_base + stem * (stem_length * t);
        match leaf.kind {
            LeafKind::Palmate if lod < 3 => palmate(&mut out, base, dir, face, &b, [23, 13, 9][lod]),
            LeafKind::Feather => feather(&mut out, base, dir, face, &b, lod.min(3)),
            _ => blade(&mut out, base, dir, face, &b),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::species::{NAMES, Species};
    use super::*;

    #[test]
    fn poinciana_racemes_keep_greenery_and_petals_at_every_detail() {
        let tree = Species::named("poinciana");
        let scarlet = Vec3::new(0.78, 0.11, 0.02);
        for (lod, budget) in [360, 210, 72, 38].into_iter().enumerate() {
            let bloom = poinciana_bloom(&tree.leaf, tree.internode, lod, 5, scarlet);
            let leaves = cluster(&tree.leaf, tree.internode, lod, 5);
            assert!(bloom.triangles() <= budget && leaves.triangles() <= budget);
            assert!(bloom.cd.iter().any(|c| c.y > c.x * 1.6), "green leaf");
            assert!(bloom.cd.iter().any(|c| c.x > 0.5 && c.y < 0.14), "scarlet petal");
            assert!(bloom.cd.iter().any(|c| c.x > 0.9 && c.y > 0.5), "gold centre");
            for soup in [bloom, leaves] {
                assert!(soup.flex.iter().all(|w| (0.0..=1.0).contains(w)));
                let geo = soup.into_geometry("foliage");
                geo.validate().unwrap();
                for i in 0..geo.num_prims() {
                    assert!(geo.prim_area_normal(i).length_squared() > 0.0, "lod {lod}, face {i}");
                }
            }
        }
    }

    #[test]
    fn every_species_has_leaves_at_every_detail() {
        for name in NAMES {
            let sp = Species::named(name);
            let mut before = usize::MAX;
            for lod in 0..4 {
                let soup = cluster(&sp.leaf, sp.internode, lod, 3);
                let triangles = soup.triangles();
                assert!(triangles > 0 && triangles <= before, "{name} lod {lod}: {triangles}");
                before = triangles;
                let reach = soup.p.iter().fold(0.0f32, |m, p| m.max(p.length()));
                assert!(
                    reach < (sp.leaf.length * 2.2 + sp.internode) * 2.0,
                    "{name}: a leaf reaches {reach} m"
                );
                soup.into_geometry("leaf").validate().unwrap();
            }
        }
    }
}
