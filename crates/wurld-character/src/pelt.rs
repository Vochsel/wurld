//! Hair that grows on moving skin: moustaches, beards, stubble and fur.

use crate::hair::{Strands, roots};
use crate::head::Head;
use crate::sdf::{gradient, par_map};
use serde::{Deserialize, Serialize};
use wurld_core::hash::rand01;
use wurld_core::math::{cos, sin, smoothstep};
use wurld_core::noise::perlin3;
use wurld_core::{Geometry, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Region {
    Moustache,
    /// Jaw, chin and cheeks below the cheekbones.
    Beard,
    /// The whole head and body, but for the eyes, nose and lips.
    Fur,
}

/// One growth of hair on the skin. Lengths are in centimetres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pelt {
    pub region: Region,
    pub strands: usize,
    pub tufts: usize,
    pub length: f32,
    pub radius: f32,
    /// How tightly strands gather into tufts, 0 to 1.
    #[serde(default = "half")]
    pub clump: f32,
    /// Size of the curl.
    #[serde(default)]
    pub curl: f32,
    /// How far hairs stand up, 0 (flat) to 1.
    #[serde(default = "half")]
    pub lift: f32,
    /// Pigment, 0 (white) to 1 (black), and the red share of it.
    pub melanin: f32,
    #[serde(default)]
    pub redness: f32,
    /// Dye over the pigment, and a second colour for the belly and face.
    #[serde(default = "white")]
    pub dye: Vec3,
    #[serde(default = "white")]
    pub dye_light: Vec3,
}

fn half() -> f32 {
    0.5
}
fn white() -> Vec3 {
    Vec3::ONE
}

/// Grown strands with the points of skin they stand on.
#[derive(Clone, Debug, Default)]
pub struct Grown {
    pub strands: Strands,
    pub roots: Vec<Vec3>,
    pub colors: Vec<Vec3>,
}

const POINTS: usize = 9;

impl Pelt {
    /// How much grows at a point of the head, 0 to 1.
    fn density(&self, head: &Head, p: Vec3) -> f32 {
        let s = &head.shape;
        let y = p.y - head.mouth_y(p.x.clamp(-4.0, 4.0));
        let wobble = 0.4 * perlin3(p * 0.8, 61);
        let front = smoothstep(1.0, 4.0, p.z);
        let bare_lips = 1.0 - smoothstep(0.0, 0.3, head.lips(p));
        let skin_only =
            if p.z < head.mouth_depth(p.x) - 1.6 && p.x.abs() < s.mouth_width * 1.4 && y.abs() < 2.4 && p.z > 0.0 {
                0.0
            } else {
                1.0
            };
        match self.region {
            Region::Moustache => {
                let half = s.mouth_width * 1.15;
                let top = head.nose.y + s.mouth_drop - 0.75 * s.nose_tip - 0.5 * s.nose_droop - 0.5;
                let high = top.max(0.9) * (1.0 - 0.5 * (p.x / half) * (p.x / half));
                front
                    * bare_lips
                    * smoothstep(half, half - 0.5, p.x.abs())
                    * smoothstep(0.25, 0.45, y)
                    * smoothstep(high + 0.2, high - 0.2, y)
            }
            Region::Beard => {
                // Up the jaw to the ears, clear of the cheeks and the lips.
                let line = -0.4 + 0.10 * (p.x.abs() - 3.0).max(0.0) * (p.x.abs() - 3.0).max(0.0) + wobble;
                let side = smoothstep(-3.6, -1.6, p.z);
                let below = smoothstep(-s.chin_drop - s.chin * 1.2 - 2.4, -s.chin_drop - 1.6, p.y);
                let mouth = smoothstep(
                    1.0,
                    1.25,
                    ((p.x / (s.mouth_width + 0.5)).powi2() + (y / (2.0 * s.lower_lip + 0.55)).powi2()).sqrt() + 0.12,
                );
                smoothstep(line + 0.3, line - 0.4, y) * side * below * bare_lips * mouth * skin_only
            }
            Region::Fur => {
                let e = head.around_eye(p);
                let nose = ((p - head.nose - Vec3::Z * s.nose_tip * 0.7)
                    / Vec3::new(s.nose_width + 1.0, s.nose_tip + 0.5, s.nose_tip + 1.4))
                .length();
                bare_lips
                    * skin_only
                    * smoothstep(s.eye_radius + 0.25, s.eye_radius + 0.7, e.radius)
                    * smoothstep(0.8, 1.05, nose)
            }
        }
    }

    /// Which way the hair lies, how long it is, and how light, at a point of the head.
    fn lie(&self, head: &Head, p: Vec3) -> (Vec3, f32, f32) {
        let side = p.x / (p.x.abs() + 0.4);
        match self.region {
            Region::Moustache => {
                let t = (p.x.abs() / (head.shape.mouth_width * 1.1)).min(1.0);
                (Vec3::new(side * 0.95, -0.75 + 0.35 * t, 0.42), 0.75 + 0.45 * t, 0.0)
            }
            Region::Beard => {
                let chin = smoothstep(5.5, 0.5, p.x.abs()) * smoothstep(-2.0, 4.0, p.z);
                (
                    Vec3::new(-0.10 * side, -1.0, 0.10 + 0.25 * chin),
                    0.35 + 0.65 * chin,
                    0.0,
                )
            }
            Region::Fur => {
                // Away from the middle of the face, then down the body.
                let from = p - Vec3::new(0.0, -2.0, head.eye.z + 3.0);
                let face = smoothstep(3.0, 7.0, p.z) * smoothstep(9.0, 4.0, from.length());
                let lie = (from.normalize_or(Vec3::Y) * Vec3::new(1.0, 1.0, 0.6)).lerp(
                    Vec3::new(side * 0.2, -1.0, -0.1),
                    smoothstep(5.0, 13.0, from.length()) * 0.8,
                );
                // Short round the mouth and combed away from it, so that nothing hangs over it like teeth.
                let wide = head.shape.mouth_width;
                let y = p.y - head.mouth_y(p.x.clamp(-wide, wide));
                let beyond = Vec3::new((p.x.abs() - wide).max(0.0), y, 0.0).length();
                let mouth = smoothstep(2.4, 0.5, beyond) * smoothstep(1.0, 4.0, p.z);
                let away = Vec3::new(side, if y > 0.0 { 0.7 } else { -0.7 }, 0.0);
                (lie.lerp(away, mouth), (1.0 - 0.66 * face) * (1.0 - 0.72 * mouth), face)
            }
        }
    }

    /// Grows on a mesh in head space. `sd` is the surface it must stay out of.
    pub fn grow_on(
        &self,
        mesh: &Geometry,
        seed: u32,
        sd: &(impl Fn(Vec3) -> f32 + Sync),
        density: impl Fn(Vec3) -> f32,
        lie: impl Fn(Vec3) -> (Vec3, f32, f32) + Sync + Send,
    ) -> Grown {
        let tufts = roots(mesh, self.tufts, seed + 10, &density);
        let guide = |root: Vec3, id: u32| -> [Vec3; POINTS] {
            let r = |k: u32| rand01(seed + 20 + k, id);
            let (comb, long, _) = lie(root);
            let n = gradient(sd, root, 0.08).normalize_or(Vec3::Y);
            let step = self.length * long * (0.75 + 0.5 * r(0)) / (POINTS - 1) as f32;
            let loose = (Vec3::new(r(1), r(2), r(3)) - 0.5) * 0.7;
            let flat = |v: Vec3, n: Vec3| (v - n * v.dot(n)).normalize_or(v);
            let mut dir = (flat(comb + loose, n) + n * (0.25 + 1.5 * self.lift)).normalize();
            let mut p = root - n * 0.04;
            let mut out = [p; POINTS];
            for slot in out.iter_mut().skip(1) {
                p += dir * step;
                let n = gradient(sd, p, 0.08).normalize_or(Vec3::Y);
                let depth = 0.10 + 0.4 * self.lift * step - sd(p);
                if depth > 0.0 {
                    p += n * depth * 0.7;
                }
                dir = (dir + (comb + loose + Vec3::NEG_Y * 0.25) * 0.30 * (1.2 - self.lift)).normalize();
                *slot = p;
            }
            let (phase, turns) = (r(5) * std::f32::consts::TAU, 1.1 + 0.8 * r(6));
            for i in 1..POINTS {
                let t = i as f32 / (POINTS - 1) as f32;
                let a = phase + turns * std::f32::consts::TAU * t;
                let along = (out[i] - out[i - 1]).normalize_or(Vec3::Y);
                let (u, v) = along.any_orthonormal_pair();
                out[i] += (u * (cos(a) - cos(phase)) + v * (sin(a) - sin(phase))) * self.curl * t;
            }
            out
        };
        let guides = par_map(tufts.len(), |i| guide(tufts[i], i as u32));
        // A grid over the tufts, so that finding the nearest stays quick.
        let near = Nearest::new(&tufts);
        let own = roots(mesh, self.strands, seed + 50, &density);
        let grown = par_map(own.len(), |i| {
            let r = |k: u32| rand01(seed + 60 + k, i as u32);
            let root = own[i];
            let g = near.find(&tufts, root + (Vec3::new(r(0), r(1), r(2)) - 0.5) * 0.25);
            let (spine, offset) = (&guides[g], root - tufts[g]);
            let hold = self.clump * (0.7 + 0.5 * r(3));
            let cut = 0.7 + 0.3 * r(4);
            let wild = (Vec3::new(r(5), r(6), r(7)) - 0.5) * self.length * 0.28;
            let line: [Vec3; POINTS] = std::array::from_fn(|k| {
                let t = k as f32 / (POINTS - 1) as f32;
                let at = t * cut * (POINTS - 1) as f32;
                let j = (at as usize).min(POINTS - 2);
                spine[j].lerp(spine[j + 1], at - j as f32) + offset * (1.0 - hold * t) + wild * t * t
            });
            let light = lie(root).2;
            let tone = 0.85 + 0.3 * rand01(seed + 70, g as u32);
            (
                line,
                self.radius * (0.7 + 0.6 * r(8)),
                self.dye.lerp(self.dye_light, light) * tone,
            )
        });
        let mut all = Grown {
            strands: Strands {
                per_strand: POINTS,
                ..Default::default()
            },
            roots: own,
            colors: Vec::new(),
        };
        for (line, radius, color) in grown {
            all.strands.points.extend(line);
            all.strands.radius.push(radius);
            all.colors.extend([color.min(Vec3::ONE); POINTS]);
        }
        all
    }

    /// Grows on the head.
    pub fn grow(&self, head: &Head, skin: &Geometry, seed: u32) -> Grown {
        self.grow_on(
            skin,
            seed,
            &|p| head.skin(p),
            |p| self.density(head, p),
            |p| self.lie(head, p),
        )
    }
}

/// Buckets of points for nearest-point lookups.
struct Nearest {
    cell: f32,
    buckets: std::collections::HashMap<[i32; 3], Vec<u32>>,
}

impl Nearest {
    fn key(cell: f32, p: Vec3) -> [i32; 3] {
        (p / cell).floor().to_array().map(|v| v as i32)
    }

    fn new(points: &[Vec3]) -> Self {
        let bounds = wurld_core::Aabb::from_points(points);
        // About two points to a cell of surface.
        let size = bounds.size().max(Vec3::splat(0.1));
        let area = size.x * size.y + size.y * size.z + size.z * size.x;
        let cell = (area * 4.0 / points.len().max(1) as f32).sqrt().max(0.05);
        let mut buckets: std::collections::HashMap<[i32; 3], Vec<u32>> = Default::default();
        for (i, p) in points.iter().enumerate() {
            buckets.entry(Self::key(cell, *p)).or_default().push(i as u32);
        }
        Self { cell, buckets }
    }

    fn find(&self, points: &[Vec3], p: Vec3) -> usize {
        let k = Self::key(self.cell, p);
        let mut best = (f32::MAX, 0usize);
        for ring in 0..12i32 {
            for x in -ring..=ring {
                for y in -ring..=ring {
                    for z in -ring..=ring {
                        if x.abs().max(y.abs()).max(z.abs()) != ring {
                            continue;
                        }
                        for &i in self.buckets.get(&[k[0] + x, k[1] + y, k[2] + z]).into_iter().flatten() {
                            let d = points[i as usize].distance_squared(p);
                            if (d, i as usize) < best {
                                best = (d, i as usize);
                            }
                        }
                    }
                }
            }
            // Anything in a farther ring is at least this far away.
            if best.0.sqrt() <= ring as f32 * self.cell {
                break;
            }
        }
        best.1
    }
}

trait Squared {
    fn powi2(self) -> f32;
}
impl Squared for f32 {
    fn powi2(self) -> f32 {
        self * self
    }
}
