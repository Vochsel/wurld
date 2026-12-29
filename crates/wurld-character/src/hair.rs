//! Hair as strands: a scalp of clumped locks, brows and lashes.
//!
//! A few hundred guides are grown over the skull, and each strand follows the
//! nearest one, drawing in towards it along its length. Lengths are in
//! centimetres in head space.

use crate::face::FaceRig;
use crate::head::{EyePoint, Head};
use crate::sdf::{gradient, par_map};
use serde::{Deserialize, Serialize};
use wurld_core::hash::rand01;
use wurld_core::math::{cos, exp, pow, sin, smoothstep};
use wurld_core::noise::perlin3;
use wurld_core::{Geometry, Vec3};

/// How a head of hair is cut and combed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HairStyle {
    pub strands: usize,
    /// Points along each strand. Tight curls need more.
    pub points: usize,
    /// Number of locks.
    pub locks: usize,
    /// Length on top, over the forehead, at the sides and at the nape.
    pub top: f32,
    pub fringe: f32,
    pub sides: f32,
    pub nape: f32,
    /// Which way the fringe is swept: 1 to the character's left, -1 to the right.
    pub sweep: f32,
    /// Combs the front back over the head, 0 to 1.
    pub back: f32,
    /// Stands the hair straight out, as an afro does, 0 to 1.
    pub stand: f32,
    /// Raises the hairline over the forehead, in centimetres.
    pub hairline: f32,
    /// Clears the top of the head, 0 to 1.
    pub bald: f32,
    /// Radius of a bun that all the hair is drawn up into. 0 is none.
    pub bun: f32,
    /// How far the hair stands off the head.
    pub lift: f32,
    /// Size and tightness of the waves.
    pub wave: f32,
    pub wave_length: f32,
    /// How tightly strands gather towards the tips of their lock, 0 to 1.
    pub clump: f32,
    /// How unruly it is, 0 to 1.
    pub mess: f32,
    /// Strand radius at the root. Real hair is about 0.004.
    pub radius: f32,
    pub seed: u32,
}

impl Default for HairStyle {
    fn default() -> Self {
        Self {
            strands: 90_000,
            points: 15,
            locks: 1500,
            top: 10.5,
            fringe: 7.5,
            sides: 7.5,
            nape: 5.0,
            sweep: 1.0,
            back: 0.0,
            stand: 0.0,
            hairline: 0.0,
            bald: 0.0,
            bun: 0.0,
            lift: 1.5,
            wave: 0.30,
            wave_length: 7.0,
            clump: 0.72,
            mess: 0.50,
            radius: 0.0046,
            seed: 7,
        }
    }
}

/// Many strands with the same number of points each.
#[derive(Clone, Debug, Default)]
pub struct Strands {
    pub points: Vec<Vec3>,
    pub per_strand: usize,
    /// Radius at the root of each strand; the tips taper off.
    pub radius: Vec<f32>,
}

impl Strands {
    pub fn len(&self) -> usize {
        self.radius.len()
    }

    pub fn is_empty(&self) -> bool {
        self.radius.is_empty()
    }

    /// Curves in the space of `place`, which maps a point given its strand
    /// and how far along it is (0 to 1),
    /// with thicknesses scaled by `unit`.
    pub fn geometry(
        &self,
        material: &str,
        unit: f32,
        place: impl Fn(usize, f32, Vec3) -> Vec3 + Sync + Send,
    ) -> Geometry {
        let n = self.per_strand;
        let positions = par_map(self.points.len(), |i| {
            place(i / n, (i % n) as f32 / (n - 1) as f32, self.points[i])
        });
        let mut geo = Geometry::from_points(positions);
        let mut ids = Vec::with_capacity(n);
        for s in 0..self.len() {
            ids.clear();
            ids.extend((s * n) as u32..((s + 1) * n) as u32);
            geo.add_polyline(&ids);
        }
        let widths = (0..self.points.len())
            .map(|i| {
                let t = (i % n) as f32 / (n - 1) as f32;
                2.0 * self.radius[i / n] * unit * (1.0 - 0.8 * t * t * t)
            })
            .collect();
        geo.points_mut().set("width", widths).expect("one radius per point");
        geo.prims_mut().set_constant_str("material", material);
        geo
    }
}

/// Roots spread evenly over the triangles of a mesh, where `density` allows.
pub(crate) fn roots(skin: &Geometry, count: usize, seed: u32, density: impl Fn(Vec3) -> f32) -> Vec<Vec3> {
    let tri = skin.tri_mesh();
    let mut total = 0.0f64;
    let cumulative: Vec<f64> = tri
        .indices
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| tri.positions[i as usize]);
            let d = density((a + b + c) / 3.0);
            total += ((b - a).cross(c - a).length() * 0.5 * d) as f64;
            total
        })
        .collect();
    (0..count as u32)
        .map(|i| {
            let r = |k: u32| rand01(seed + k, i);
            // Stratified, so there are no bald patches.
            let pick = (i as f64 + r(0) as f64) / count as f64 * total;
            let t = tri.indices[cumulative.partition_point(|c| *c < pick).min(cumulative.len() - 1)];
            let [a, b, c] = t.map(|i| tri.positions[i as usize]);
            let (mut u, mut v) = (r(1), r(2));
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            a + (b - a) * u + (c - a) * v
        })
        .collect()
}

impl HairStyle {
    /// How much hair grows at a point of the scalp, 0 to 1.
    fn density(&self, head: &Head, p: Vec3) -> f32 {
        let wobble = 0.35 * perlin3(p * 0.9, 41);
        // High over the forehead, down in front of the ears, low at the nape.
        let front = head.shape.skull_lift + 3.1 + self.hairline - 0.018 * p.x * p.x;
        let (nape, sideburn) = (-6.5, -1.2);
        let a = smoothstep(4.6, 2.2, p.z);
        let b = smoothstep(-2.0, -4.5, p.z);
        let line = (front + (sideburn - front) * a) * (1.0 - b) + nape * b;
        // Leave the ears clear.
        let ear = (p - Vec3::new(p.x.signum() * head.side, -1.2, -1.4))
            / (Vec3::new(4.0, 3.6, 2.6) * head.shape.ear.max(0.5));
        let clear = smoothstep(0.75, 1.0, ear.length());
        let crown = smoothstep(
            head.shape.skull_lift + 1.5,
            head.shape.skull_lift - 0.5,
            p.y + wobble * 2.0,
        );
        smoothstep(-0.25, 0.45, p.y + wobble - line) * clear * (1.0 - self.bald * (1.0 - crown))
    }

    /// Where a bun sits: on the crown, towards the back.
    fn bun_at(&self, head: &Head) -> Vec3 {
        let s = &head.shape;
        let d = Vec3::new(0.0, 0.80, -0.60);
        Vec3::new(0.0, s.skull_lift, -1.3) + d * s.skull + d * self.bun * 0.62
    }

    fn length_at(&self, p: Vec3) -> f32 {
        let front = smoothstep(1.5, 6.0, p.z) * smoothstep(5.0, 8.0, p.y);
        let side = smoothstep(5.5, 1.0, p.y);
        let nape = smoothstep(0.0, -5.0, p.y) * smoothstep(-2.0, -5.0, p.z);
        let l = self.top + (self.fringe - self.top) * front;
        let l = l + (self.sides - l) * side;
        l + (self.nape - l) * nape
    }

    /// Grows one guide from the scalp.
    fn guide(&self, head: &Head, root: Vec3, id: u32) -> Vec<Vec3> {
        let r = |k: u32| rand01(self.seed * 97 + k, id);
        let sd = |p: Vec3| head.scalp(p);
        let crown = Vec3::new(-1.6 * self.sweep, 13.0, -3.6);
        let length = self.length_at(root) * (0.78 + 0.44 * r(0));
        let length = if self.bun > 0.0 {
            (self.bun_at(head) - root).length() * 1.22
        } else {
            length
        };
        let step = length / (self.points - 1) as f32;
        let normal = gradient(&sd, root, 0.1).normalize_or(Vec3::Y);
        let away = root - crown;
        // Away from the crown with a slight swirl; the front goes forwards and sideways.
        let front = smoothstep(1.0, 6.5, root.z) * smoothstep(3.0, 7.0, root.y);
        let mut comb = away + normal.cross(away) * 0.35 * self.sweep;
        comb = comb
            .normalize_or(Vec3::Z)
            .lerp(Vec3::new(0.95 * self.sweep, -0.10, 0.62), front * 0.72);
        comb = comb.lerp(
            Vec3::new(root.x * 0.05, 0.75, -0.75),
            self.back * smoothstep(-3.0, 2.0, root.z),
        );
        let bun = self.bun_at(head);
        if self.bun > 0.0 {
            comb = (bun - root).normalize_or(Vec3::Y);
        }
        comb += (Vec3::new(r(1), r(2), r(3)) - 0.5) * 1.3 * self.mess;
        let flat = |v: Vec3, n: Vec3| (v - n * v.dot(n)).normalize_or(v);
        let up = (root - Vec3::new(0.0, head.shape.skull_lift - 3.0, -1.3)).normalize_or(Vec3::Y);
        let mut dir = (flat(comb, normal) + normal * (0.55 + 0.5 * self.lift * r(4))).normalize();
        let layer = 0.25 + self.lift * (0.25 + 0.75 * r(5)) * smoothstep(-6.0, 6.0, root.y);
        let mut p = root - normal * 0.05;
        let mut out = vec![p; self.points];
        for (i, slot) in out.iter_mut().enumerate().skip(1) {
            let t = i as f32 / (self.points - 1) as f32;
            p += dir * step;
            let n = gradient(&sd, p, 0.1).normalize_or(Vec3::Y);
            let keep = layer * smoothstep(0.0, 0.35, t) * (1.0 - 0.35 * t);
            let depth = keep - sd(p);
            if depth > 0.0 {
                p += n * depth * 0.6;
            }
            let bend = Vec3::new(
                perlin3(root * 0.35 + Vec3::Y * t * 1.6, 51),
                perlin3(root * 0.35 + Vec3::Y * t * 1.6, 52),
                perlin3(root * 0.35 + Vec3::Y * t * 1.6, 53),
            );
            if self.bun > 0.0 {
                comb = (bun - p).normalize_or(Vec3::Y);
                dir = flat(comb, n * smoothstep(0.75, 0.2, t));
                if p.distance(bun) < self.bun * 0.6 {
                    dir *= 0.05;
                }
            } else {
                let falling = flat(comb, n) * 0.55 + Vec3::NEG_Y * (0.30 + 0.85 * t) * (1.0 - 0.7 * self.back);
                let goal = falling.lerp(up * 1.6, self.stand) + bend * 0.9 * self.mess;
                dir = (dir + goal * 0.42).normalize();
            }
            *slot = p;
        }
        // Waves: a slow helix that opens towards the tip.
        let phase = r(6) * std::f32::consts::TAU;
        let turn = std::f32::consts::TAU / (self.wave_length * (0.8 + 0.4 * r(7)));
        let hand = if r(8) < 0.5 { -1.0 } else { 1.0 };
        let straight = out.clone();
        for i in 1..self.points {
            let t = i as f32 / (self.points - 1) as f32;
            let along = (straight[i] - straight[i - 1]).normalize_or(Vec3::Y);
            let u = along.cross(Vec3::new(0.3, 0.2, 0.93)).normalize_or(Vec3::X);
            let v = along.cross(u);
            let a = phase + hand * turn * step * i as f32;
            let size = self.wave * smoothstep(0.05, 0.6, t);
            out[i] += (u * (cos(a) - cos(phase)) + v * (sin(a) - sin(phase))) * size;
        }
        out
    }

    /// Grows the whole head of hair on a skin mesh in head space.
    pub fn grow(&self, head: &Head, skin: &Geometry) -> Strands {
        let guide_roots = roots(skin, self.locks, self.seed * 1000, |p| self.density(head, p));
        let guides = par_map(guide_roots.len(), |i| self.guide(head, guide_roots[i], i as u32));
        let child_roots = roots(skin, self.strands, self.seed * 1000 + 50, |p| self.density(head, p));
        let strands = par_map(child_roots.len(), |i| {
            let r = |k: u32| rand01(self.seed * 31 + 7 + k, i as u32);
            let root = child_roots[i];
            // Fuzzy borders between locks.
            let feel = root + (Vec3::new(r(0), r(1), r(2)) - 0.5) * 0.7;
            let near = |p: &Vec3| p.distance_squared(feel);
            let g = (0..guides.len())
                .min_by(|a, b| near(&guide_roots[*a]).total_cmp(&near(&guide_roots[*b])))
                .unwrap_or(0);
            let guide = &guides[g];
            let offset = root - guide_roots[g];
            let stray = pow(r(3), 14.0);
            let clump = self.clump * (0.75 + 0.35 * r(4)) * (1.0 - 0.8 * stray);
            let cut = 0.80 + 0.20 * r(5);
            let mut out = vec![Vec3::ZERO; self.points];
            for (k, slot) in out.iter_mut().enumerate() {
                let t = k as f32 / (self.points - 1) as f32;
                let at = t * cut * (self.points - 1) as f32;
                let j = (at as usize).min(self.points - 2);
                let spine = guide[j].lerp(guide[j + 1], at - j as f32);
                let hold = 1.0 - clump * pow(t, 0.75);
                let own = Vec3::new(rand01(61, i as u32), rand01(62, i as u32), rand01(63, i as u32)) * 40.0;
                let q = own + Vec3::Y * t * 2.4;
                let wander = Vec3::new(perlin3(q, 64), perlin3(q, 65), perlin3(q, 66))
                    * t
                    * (0.10 + 0.22 * self.mess + 2.4 * stray);
                *slot = spine + offset * hold + wander;
            }
            (out, self.radius * (0.75 + 0.5 * r(6)))
        });
        let bun = par_map(if self.bun > 0.0 { self.strands / 5 } else { 0 }, |i| {
            // Strands wound round a ball, mostly the same way.
            let r = |k: u32| rand01(self.seed * 53 + 80 + k, i as u32);
            let centre = self.bun_at(head);
            let lock = (r(0) * 26.0).floor();
            let q = |k: u32| rand01(self.seed * 53 + 90 + k, lock as u32) - 0.5;
            let axis = Vec3::new(1.1 * q(0), 0.80 + 0.6 * q(1), -0.6 + 1.1 * q(2)).normalize();
            let (u, v) = axis.any_orthonormal_pair();
            let tilt = 1.5 * q(3) + 0.32 * (r(1) - 0.5);
            let size = self.bun * (0.93 + 0.10 * r(2) + 0.10 * q(4) - 0.5 * (r(1) - 0.5) * (r(1) - 0.5));
            let (start, sweep) = (std::f32::consts::TAU * r(3), 2.4);
            let line = (0..self.points)
                .map(|k| {
                    let a = start + sweep * k as f32 / (self.points - 1) as f32;
                    let ring = (u * cos(a) + v * sin(a)) * (1.0 - 0.5 * tilt * tilt).max(0.2) + axis * tilt;
                    centre + ring.normalize() * size
                })
                .collect::<Vec<_>>();
            (line, self.radius * (0.75 + 0.5 * r(6)))
        });
        let mut all = Strands {
            per_strand: self.points,
            ..Default::default()
        };
        for (points, radius) in strands.into_iter().chain(bun) {
            all.points.extend(points);
            all.radius.push(radius);
        }
        all
    }
}

/// Shape of the eyebrows, in centimetres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Brows {
    /// Hairs in each brow.
    pub hairs: usize,
    pub thickness: f32,
    pub height: f32,
    pub arch: f32,
    pub length: f32,
}

impl Default for Brows {
    fn default() -> Self {
        Self {
            hairs: 1500,
            thickness: 0.52,
            height: 1.2,
            arch: 0.75,
            length: 0.95,
        }
    }
}

const BROW_POINTS: usize = 6;

impl Brows {
    pub fn grow(&self, head: &Head) -> Strands {
        let eye = head.eye;
        let base = eye.y + head.shape.eye_radius + self.height;
        let hairs = par_map(self.hairs * 2, |i| {
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let r = |k: u32| rand01(700 + k, i as u32);
            let t = r(0);
            let across = r(1) + r(2) - 1.0;
            let line = |t: f32| {
                (
                    eye.x - 2.45 + 5.3 * t,
                    base + self.arch * (1.0 - 3.2 * (t - 0.58) * (t - 0.58)) - self.arch,
                )
            };
            let (x, y) = line(t);
            let width = self.thickness * smoothstep(-0.25, 0.2, t) * (1.0 - 0.72 * smoothstep(0.45, 1.0, t));
            let y = y + across * width;
            // Upright by the nose, then lying along the brow; the edges comb inwards.
            let lean = smoothstep(0.0, 0.32, t);
            let angle = 1.25 * (1.0 - lean) + 0.18 * lean - across * 0.42 - 0.55 * smoothstep(0.55, 1.0, t)
                + 0.30 * (r(3) - 0.5);
            let len = self.length * (0.6 + 0.6 * r(4)) * (1.0 - 0.35 * smoothstep(0.7, 1.0, t));
            let mut out = [Vec3::ZERO; BROW_POINTS];
            for (k, slot) in out.iter_mut().enumerate() {
                let s = k as f32 / (BROW_POINTS - 1) as f32;
                let (px, py) = (x + cos(angle - 0.35 * s) * len * s, y + sin(angle - 0.35 * s) * len * s);
                let p = head.front(px, py);
                let height = -0.02 + (0.10 + 0.07 * r(5)) * sin(s * 2.2);
                let n = Vec3::new(0.25 * px / eye.x, 0.2, 1.0).normalize();
                let q = p + n * height;
                *slot = Vec3::new(q.x * side, q.y, q.z);
            }
            (out, 0.0075 * (0.8 + 0.5 * r(6)))
        });
        let mut all = Strands {
            per_strand: BROW_POINTS,
            ..Default::default()
        };
        for (points, radius) in hairs {
            all.points.extend(points);
            all.radius.push(radius);
        }
        all
    }
}

/// Eyelashes, which remember where on which lid they grow.
#[derive(Clone, Debug, Default)]
pub struct Lashes {
    pub strands: Strands,
    /// Bearing of each root around its eye, and whether it is on the upper lid.
    roots: Vec<(f32, bool)>,
}

const LASH_POINTS: usize = 7;

impl Lashes {
    pub fn grow(head: &Head, length: f32) -> Self {
        let mut all = Lashes {
            strands: Strands {
                per_strand: LASH_POINTS,
                ..Default::default()
            },
            roots: Vec::new(),
        };
        let r0 = head.shape.eye_radius;
        for side in [1.0f32, -1.0] {
            for (upper, count, long) in [(true, 150u32, length), (false, 70, length * 0.42)] {
                for i in 0..count {
                    let id = i + 1000 * u32::from(upper) + if side > 0.0 { 0 } else { 5000 };
                    let r = |k: u32| rand01(800 + k, id);
                    let t = (i as f32 + 0.2 + 0.6 * r(0)) / count as f32;
                    let azimuth = -0.66 + 1.46 * t;
                    let (up, low) = head.lid_margins(azimuth);
                    let sign = if upper { 1.0 } else { -1.0 };
                    let from = if upper { up + 0.012 } else { low - 0.012 };
                    let len = long * (0.65 + 0.35 * r(1)) * (0.45 + 0.65 * smoothstep(-0.1, 0.75, t));
                    // Lashes gather in little points and fan out to the sides.
                    let tuft = ((t * count as f32 / 6.0).floor() + 0.5) * 6.0 / count as f32;
                    let fan = (azimuth - 0.05) * 0.24 + (tuft - t) * 1.2 + 0.05 * (r(2) - 0.5);
                    for k in 0..LASH_POINTS {
                        let s = k as f32 / (LASH_POINTS - 1) as f32;
                        let rise = sign * len * (0.02 * s + 0.40 * s * s);
                        let out = len * (1.0 * s - 0.14 * s * s);
                        let radius = r0 + 0.20 + out;
                        all.strands.points.push(head.from_eye(
                            EyePoint {
                                azimuth: azimuth + fan * s,
                                elevation: from + rise / radius,
                                radius,
                            },
                            side,
                        ));
                    }
                    all.strands
                        .radius
                        .push(0.0095 * (0.8 + 0.4 * r(3)) * if upper { 1.0 } else { 0.7 });
                    all.roots.push((azimuth, upper));
                }
            }
        }
        all
    }

    pub fn place(&self, rig: &FaceRig, strand: usize, p: Vec3) -> Vec3 {
        let (azimuth, upper) = self.roots[strand];
        rig.lash_point(p, azimuth, upper)
    }
}

/// The colour that light takes from a fibre with these pigments, for
/// renderers without a fibre model. `melanin` runs from 0 (white) to 1
/// (black); `redness` is the share of it that is red.
pub fn hair_color(melanin: f32, redness: f32) -> Vec3 {
    let amount = -(1.0 - melanin * 0.97).ln_det();
    let sigma =
        (Vec3::new(0.419, 0.697, 1.37) * (1.0 - redness) + Vec3::new(0.187, 0.4, 1.05) * redness) * amount * 1.6;
    Vec3::new(exp(-sigma.x), exp(-sigma.y), exp(-sigma.z))
}

trait LnDet {
    fn ln_det(self) -> f32;
}
impl LnDet for f32 {
    fn ln_det(self) -> f32 {
        wurld_core::math::ln(self)
    }
}
