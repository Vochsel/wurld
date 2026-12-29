//! Hands, trousers, shoes, and the bare body of a creature.
//!
//! Hands are sculpted round the wrist with the fingers along +X, the back up
//! and the thumb towards +Z; feet round the ankle with the toes along +Z. The
//! right side is the mirror image. Everything is in centimetres.

use crate::character::CharacterSpec;
use crate::knit;
use crate::pelt::{Grown, Region};
use crate::rig::{Finger, Hang, Skeleton};
use crate::sdf::{chain, cone, ellipsoid, gradient, mesh, par_map, smax, smin, sphere};
use serde::{Deserialize, Serialize};
use wurld_core::math::{cos, sin, smoothstep};
use wurld_core::noise::perlin3;
use wurld_core::{Aabb, Geometry, Vec3};

/// Below this height, as sculpted, clothes hang on the legs.
pub const LEG_LINE: f32 = -43.0;
const HIP: Vec3 = Vec3::new(4.8, -47.0, -3.0);

/// Proportions and clothes from the wrists and the waist down.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Figure {
    /// Hip to ankle, in centimetres before `build`.
    pub legs: f32,
    /// Size of the hands and of the feet. 1 is a child's.
    pub hands: f32,
    pub feet: f32,
    /// Length of the fingers against the palm.
    pub fingers: f32,
    /// How far the belly stands out, 0 to 1.
    pub belly: f32,
    pub trousers: Trousers,
    pub shoes: Shoes,
}

impl Default for Figure {
    fn default() -> Self {
        Self {
            legs: 34.0,
            hands: 1.0,
            feet: 1.0,
            fingers: 1.0,
            belly: 0.0,
            trousers: Trousers::default(),
            shoes: Shoes::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Trousers {
    pub color: Vec3,
    /// Colour of the turned-up hem.
    pub cuff: Vec3,
    /// Colour of the stitching.
    pub thread: Vec3,
    /// Width of the leg at the thigh and at the ankle.
    pub thigh: f32,
    pub ankle: f32,
    /// Turns up the hem.
    pub turned_up: bool,
    /// Dungarees: a bib and braces over the jumper.
    pub bib: bool,
}

impl Default for Trousers {
    fn default() -> Self {
        Self {
            color: Vec3::new(0.030, 0.062, 0.145),
            cuff: Vec3::new(0.17, 0.24, 0.35),
            thread: Vec3::new(0.62, 0.33, 0.10),
            thigh: 4.9,
            ankle: 3.7,
            turned_up: true,
            bib: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shoes {
    pub color: Vec3,
    pub sole: Vec3,
    pub laces: Vec3,
    /// A rubber toe cap, as on canvas shoes.
    pub cap: bool,
}

impl Default for Shoes {
    fn default() -> Self {
        Self {
            color: Vec3::new(0.50, 0.045, 0.03),
            sole: Vec3::new(0.74, 0.70, 0.62),
            laces: Vec3::new(0.80, 0.77, 0.70),
            cap: true,
        }
    }
}

/// A sculpted piece and the bones it hangs on.
pub struct Piece {
    pub geo: Geometry,
    pub hang: Hang,
    pub material: String,
}

/// Fur on a piece.
pub struct Coat {
    pub grown: Grown,
    pub hang: Hang,
    pub material: String,
}

impl Figure {
    pub fn skeleton(&self) -> Skeleton {
        let ankle = Vec3::new(HIP.x + 1.1, HIP.y - self.legs, HIP.z - 0.3);
        Skeleton {
            waist: Vec3::new(0.0, -37.0, -3.0),
            shoulder: knit::SHOULDER,
            elbow: knit::ELBOW,
            wrist: knit::WRIST,
            hip: HIP,
            knee: HIP.lerp(ankle, 0.5) + Vec3::Z * 0.4,
            ankle,
            floor: ankle.y - GROUND * self.feet,
        }
    }

    /// The five fingers of the left hand at rest, thumb first.
    pub fn digits(&self) -> [Finger; 5] {
        let s = self.hands;
        let finger = |z: f32, long: f32, fan: f32, x: f32| {
            let (base, d) = (Vec3::new(x, 0.05, z), Vec3::new(cos(fan), 0.0, sin(fan)));
            let long = long * self.fingers;
            Finger {
                joints: [base * s, (base + d * long * 0.42) * s, (base + d * long * 0.74) * s],
                tip: (base + d * long) * s,
                axis: Vec3::NEG_Z,
                fan,
            }
        };
        let t = [
            Vec3::new(1.0, -0.35, 1.5),
            Vec3::new(2.45, -0.62, 2.85),
            Vec3::new(3.65, -0.75, 3.55),
            Vec3::new(4.70, -0.78, 3.95),
        ];
        [
            Finger {
                joints: [t[0] * s, t[1] * s, t[2] * s],
                tip: t[3] * s,
                axis: Vec3::new(0.35, 0.75, -0.55).normalize(),
                fan: 0.35,
            },
            finger(1.95, 3.7, 0.15, 4.15),
            finger(0.66, 4.05, 0.05, 4.35),
            finger(-0.66, 3.75, -0.05, 4.2),
            finger(-1.85, 3.0, -0.17, 3.85),
        ]
    }
}

/// Height of the ankle over the ground, for feet of size 1.
const GROUND: f32 = 5.6;
/// Radii of the thumb and fingers at the knuckle and the tip.
const THICK: [(f32, f32); 5] = [(0.92, 0.66), (0.66, 0.54), (0.68, 0.55), (0.65, 0.53), (0.58, 0.47)];

/// The left hand.
struct Hand {
    digits: [Finger; 5],
    size: f32,
}

impl Hand {
    fn skin(&self, p: Vec3) -> f32 {
        let s = self.size;
        let q = p / s;
        let palm = ellipsoid(q, Vec3::new(2.4, -0.05, 0.0), Vec3::new(3.0, 1.15, 2.75));
        let heel = ellipsoid(q, Vec3::new(1.0, -0.45, 1.15), Vec3::new(1.9, 0.95, 1.25));
        let wrist = cone(q, Vec3::new(-4.0, 0.1, 0.0), Vec3::new(0.6, 0.0, 0.0), 1.75, 1.6);
        let mut palm = smin(smin(palm, heel, 1.0), wrist, 2.2);
        // A soft hollow in the middle of the palm.
        palm += 0.22 * smoothstep(1.9, 0.0, (q - Vec3::new(2.6, -1.2, -0.2)).length());
        let mut fingers = f32::MAX;
        for (i, f) in self.digits.iter().enumerate() {
            let (a, b) = THICK[i];
            let r = |t: f32| a + (b - a) * t;
            let d = chain(
                q,
                &[
                    (f.joints[0] / s, r(0.0)),
                    (f.joints[1] / s, r(0.38)),
                    (f.joints[2] / s, r(0.72)),
                    (f.tip / s - (f.tip - f.joints[2]).normalize() * b * 0.6, r(1.0)),
                ],
                0.25,
            );
            if i == 0 {
                palm = smin(palm, d, 0.9);
            } else {
                fingers = smin(fingers, d, 0.10);
            }
        }
        let mut d = smin(palm, fingers, 0.75);
        // Creases under the joints, and two across the palm.
        if q.y < 0.3 {
            let under = smoothstep(0.1, -0.3, q.y);
            let line = |x: f32| smoothstep(0.17, 0.0, x.abs());
            for f in &self.digits[1..] {
                let (a, b) = (f.joints[0] / s, f.tip / s);
                let way = (b - a).normalize();
                let c = q - a;
                if (c - way * c.dot(way)).z.abs() < 0.62 {
                    for (joint, ahead) in f.joints.into_iter().zip([0.45, 0.0, 0.0]) {
                        d += 0.05 * under * line((q - joint / s).dot(way) - ahead);
                    }
                }
            }
            let across = smoothstep(2.4, 1.6, q.z.abs()) * under;
            d += 0.05 * across * (line(q.x - 3.35 - 0.10 * q.z * q.z) + line(q.x - 2.45 + 0.22 * q.z));
        }
        for f in 0..5 {
            d -= 0.045 * self.nail(q, f);
        }
        d * s
    }

    /// How much of a point, in units of the hand's size, is on the nail of a finger.
    fn nail(&self, q: Vec3, i: usize) -> f32 {
        let f = &self.digits[i];
        let (tip, last) = (f.tip / self.size, f.joints[2] / self.size);
        let along = (tip - last).normalize();
        let up = if i == 0 { Vec3::new(-0.28, 0.72, 0.62) } else { Vec3::Y };
        let up = (up - along * up.dot(along)).normalize();
        let r = THICK[i].1;
        let c = q - (tip - along * r * 0.62);
        let (x, y, z) = (
            c.dot(along) / (r * 0.95),
            c.dot(up),
            c.dot(along.cross(up)) / (r * 0.74),
        );
        // A rounded square, on the back of the finger only.
        let e = (x * x * x * x + z * z * z * z).sqrt().sqrt();
        smoothstep(1.04, 0.92, e) * smoothstep(0.1 * r, 0.45 * r, y)
    }

    fn color(&self, p: Vec3, base: Vec3, flush: Vec3) -> Vec3 {
        let q = p / self.size;
        let mut pink = 0.10 + 0.10 * perlin3(p * 0.7, 81);
        let mut nail = 0.0f32;
        for (i, f) in self.digits.iter().enumerate() {
            pink += 0.42 * smoothstep(1.5, 0.2, (q - f.tip / self.size).length());
            pink += 0.16 * smoothstep(1.1, 0.2, (q - f.joints[1] / self.size - Vec3::Y * 0.5).length());
            pink += 0.12 * smoothstep(1.2, 0.2, (q - f.joints[0] / self.size - Vec3::Y * 0.8).length());
            nail = nail.max(self.nail(q, i));
        }
        pink += 0.22 * smoothstep(0.2, -1.0, q.y);
        let c = base.lerp(flush, pink.min(0.7)) * (0.97 + 0.06 * perlin3(p * 2.5, 82));
        // Nails are paler and pinker than the skin round them.
        c.lerp(
            base.lerp(flush, 0.35) * 0.75 + Vec3::new(0.21, 0.13, 0.115),
            nail * 0.75,
        )
    }
}

/// The left shoe, of size 1.
struct Shoe {
    laces: Vec<[Vec3; 3]>,
    style: Shoes,
}

/// Distance in plan to the outline of the sole.
fn footprint(p: Vec3) -> f32 {
    chain(
        Vec3::new(p.x, 0.0, p.z),
        &[
            (Vec3::new(-0.1, 0.0, -1.6), 2.45),
            (Vec3::new(0.0, 0.0, 2.2), 2.35),
            (Vec3::new(-0.15, 0.0, 6.0), 3.05),
        ],
        1.5,
    )
}

fn upper(p: Vec3) -> f32 {
    let foot = chain(
        p,
        &[
            (Vec3::new(-0.1, -2.9, -1.3), 2.5),
            (Vec3::new(0.0, -2.8, 2.0), 2.45),
            (Vec3::new(-0.1, -4.0, 6.2), 2.95),
        ],
        2.5,
    );
    let shaft = cone(p, Vec3::new(0.0, -2.2, -0.9), Vec3::new(0.0, 1.0, -0.9), 2.45, 2.75);
    let d = smin(foot, shaft, 2.4);
    smax(d, -(p.y + 4.6), 0.3)
}

impl Shoe {
    fn new(style: Shoes) -> Self {
        // Laces lie across the tongue, from the toe cap to the ankle.
        let top = |x: f32, z: f32| {
            let mut y = 4.0;
            for _ in 0..40 {
                y -= upper(Vec3::new(x, y, z)) * 0.8;
            }
            Vec3::new(x, y + 0.02, z)
        };
        let laces = (0..4)
            .map(|i| {
                let z = 4.4 - 0.92 * i as f32;
                let w = 1.15 - 0.05 * i as f32;
                [top(-w, z), top(0.0, z + 0.22) + Vec3::Y * 0.10, top(w, z)]
            })
            .collect();
        Self { laces, style }
    }

    /// The distance, and the colour of the part it belongs to.
    fn at(&self, p: Vec3) -> (f32, Vec3) {
        let up = upper(p);
        let mut best = (up, self.style.color);
        let mut add = |d: f32, c: Vec3| {
            if d < best.0 {
                best = (d, c);
            }
        };
        let print = footprint(p);
        let sole = smax(print - 0.38, (p.y + 4.75).abs() - 0.82, 0.35);
        let groove = 0.06 * smoothstep(0.16, 0.05, (p.y + 4.35).abs());
        let grip = 0.07 * smoothstep(-4.9, -5.1, p.y) * (0.5 + 0.5 * sin(p.z * 5.0));
        add(sole + groove + grip, self.style.sole);
        if self.style.cap {
            // The rubber cap over the toes, with a raised edge.
            let edge = p.z - 6.3 + 0.10 * p.x * p.x;
            add(smax(up - 0.13, -edge, 0.12), self.style.sole);
        }
        // Eyelet stays either side of the laces, and the collar.
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let stay = (m.x - 1.55).abs() - 0.42;
        let stay = smax(smax(up - 0.09, stay, 0.1), (p.z - 3.0).abs() - 2.2, 0.1);
        if p.y > -3.0 {
            add(stay, self.style.color * 0.72);
        }
        add(smax(up - 0.16, (p.y - 0.9).abs() - 0.35, 0.2), self.style.color * 0.72);
        for l in &self.laces {
            add(
                chain(p, &[(l[0], 0.19), (l[1], 0.21), (l[2], 0.19)], 0.1),
                self.style.laces,
            );
        }
        // The bow.
        let knot = self.laces[3][1] + Vec3::new(0.0, 0.18, -0.1);
        let bow = chain(
            m,
            &[
                (knot, 0.24),
                (knot + Vec3::new(1.0, 0.42, 0.25), 0.17),
                (knot + Vec3::new(1.75, 0.10, 0.75), 0.17),
                (knot + Vec3::new(1.35, -0.12, 1.0), 0.17),
                (knot + Vec3::new(0.3, 0.05, 0.15), 0.17),
            ],
            0.12,
        );
        let ends = chain(
            m,
            &[
                (knot, 0.2),
                (knot + Vec3::new(0.75, -0.05, 1.1), 0.15),
                (knot + Vec3::new(1.15, -0.75, 1.9), 0.15),
            ],
            0.12,
        );
        add(smin(bow, ends, 0.08), self.style.laces);
        best
    }
}

/// A creature's left foot, of size 1: broad, with three toes.
fn paw(p: Vec3) -> f32 {
    let mut d = ellipsoid(p, Vec3::new(0.0, -3.4, 1.8), Vec3::new(3.7, 2.4, 5.0));
    d = smin(
        d,
        cone(p, Vec3::new(0.0, -2.6, -0.6), Vec3::new(0.0, 2.0, -0.6), 3.0, 3.2),
        2.5,
    );
    for i in 0..3 {
        let a = (i as f32 - 1.0) * 0.42;
        let c = Vec3::new(sin(a) * 6.6, -4.05, 0.4 + cos(a) * 6.0);
        d = smin(d, sphere(p, c, 1.55), 0.8);
    }
    smax(d, -(p.y + GROUND - 0.1), 0.4)
}

fn paw_claws(p: Vec3) -> f32 {
    (0..3).fold(f32::MAX, |d, i| {
        let a = (i as f32 - 1.0) * 0.42;
        let c = Vec3::new(sin(a) * 7.7, -4.2, 0.4 + cos(a) * 7.1);
        let out = Vec3::new(sin(a), -0.35, cos(a));
        d.min(cone(p, c, c + out * 1.5, 0.72, 0.16))
    })
}

impl Trousers {
    /// Distance in plan, on the front or the back, to the bib and braces.
    fn bib(p: Vec3) -> f32 {
        let x = p.x.abs();
        let waist = -39.5 - p.y;
        if p.z > -3.0 {
            // The bib narrows towards the top; braces run from its corners over the shoulders.
            let bib = smax((x - 5.0 - 0.10 * (-28.0 - p.y)).max(-9.0), p.y + 27.5, 1.2);
            let strap = smax((x - 4.35).abs() - 0.85, -27.8 - p.y, 0.1);
            (-waist).min(bib).min(strap)
        } else {
            // Braces cross towards the middle of the back.
            let t = smoothstep(-17.0, -36.0, p.y);
            let strap = (x - 4.35 + 2.6 * t).abs() - 0.85;
            (-waist).min(strap)
        }
    }

    /// Distance to the trousers. `folds` is 0 for a bare leg.
    fn cloth(&self, sk: &Skeleton, belly: f32, p: Vec3, folds: f32) -> f32 {
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let down = ((sk.hip.y - p.y) / (sk.hip.y - sk.ankle.y)).clamp(-0.2, 1.2);
        let hem = sk.ankle.y + 1.2;
        let thigh = self.thigh;
        let knee = thigh + (self.ankle - thigh) * 0.62;
        let leg = chain(
            m,
            &[
                (sk.hip + Vec3::new(-0.1, 0.0, 0.0), thigh),
                (sk.knee, knee),
                (sk.ankle + Vec3::Y * 0.5, self.ankle),
            ],
            2.0,
        );
        let seat = ellipsoid(p, Vec3::new(0.0, -44.5, -3.1), Vec3::new(9.5, 7.2, 6.9));
        let mut d = smin(leg, seat, 3.2);
        // Folds gather at the crotch, behind the knee and above the hem.
        let broad = perlin3(Vec3::new(p.x * 0.22, p.y * 0.30, p.z * 0.22), 74);
        let rings = perlin3(Vec3::new(p.x * 0.20, p.y * 0.85 + 0.25 * m.x, p.z * 0.24), 75);
        let gather = smoothstep(0.55, 0.95, down)
            + 0.7 * smoothstep(0.22, 0.02, (down - 0.48).abs())
            + 0.6 * smoothstep(0.25, 0.0, (down - 0.05).abs());
        let fine = perlin3(Vec3::new(p.x * 0.55, p.y * 1.1 + 0.5 * m.x, p.z * 0.55), 83);
        d += folds * (0.30 * broad + 0.55 * rings * gather + 0.12 * fine * (0.4 + gather));
        d = smax(d, hem - p.y, 0.25);
        if folds > 0.0 {
            if self.turned_up {
                let ring = smax(d - 0.34, (p.y - hem - 1.5).abs() - 1.45, 0.25);
                d = d.min(ring);
            } else {
                d = d.min(smax(d - 0.10, (p.y - hem - 0.6).abs() - 0.6, 0.1));
            }
            if self.bib {
                let shell = knit::torso(p, belly) - 0.62;
                d = smin(d, smax(shell, Self::bib(p), 0.18), 0.5);
            } else {
                d = smax(d, p.y + 40.5, 0.3);
            }
        } else {
            d = smax(d, p.y + 40.5, 0.3);
        }
        d
    }

    fn color_at(&self, sk: &Skeleton, p: Vec3, folds: f32) -> Vec3 {
        let hem = sk.ankle.y + 1.2;
        let mut c = self.color;
        // Worn paler on the knees, the seat and along raised folds.
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let knee = smoothstep(6.0, 1.0, (m - sk.knee - Vec3::Z * 3.5).length());
        let worn =
            0.35 * knee + 0.25 * perlin3(p * 0.30, 76) + 0.22 * perlin3(Vec3::new(p.x * 3.0, p.y * 0.4, p.z * 3.0), 77);
        c *= 1.0 + worn * 0.8 * folds;
        if self.turned_up && p.y < hem + 2.95 {
            c = self.cuff * (1.0 + 0.2 * perlin3(p * 1.5, 78));
        }
        c
    }

    /// Lines of stitching: points off the cloth, each with the direction to reach it.
    fn seams(&self, sk: &Skeleton) -> Vec<Seam> {
        let mut out: Vec<Seam> = Vec::new();
        let mut line = |from: From, points: Vec<Vec3>, both: bool| {
            let points: Seam = points
                .into_iter()
                .map(|p| match from {
                    From::Front => (p, Vec3::NEG_Z),
                    From::Side => (p, Vec3::NEG_X),
                    From::Round(c) => (p, (c - p).normalize_or(Vec3::NEG_Z)),
                })
                .collect();
            if both {
                let m = Vec3::new(-1.0, 1.0, 1.0);
                out.push(points.iter().map(|(p, d)| (*p * m, *d * m)).collect());
            }
            out.push(points);
        };
        let steps = |n: usize, f: &dyn Fn(f32) -> Vec3| (0..=n).map(|i| f(i as f32 / n as f32)).collect::<Vec<_>>();
        let hem = sk.ankle.y + if self.turned_up { 4.3 } else { 1.9 };
        // Down the outside of each leg, in two rows.
        for z in [-0.22f32, 0.22] {
            line(
                From::Side,
                steps(60, &|t| {
                    let y = -43.0 + (hem + 43.0) * t;
                    let k = ((sk.hip.y - y) / (sk.hip.y - sk.ankle.y)).clamp(0.0, 1.0);
                    let c = sk.hip.lerp(sk.ankle, k);
                    Vec3::new(c.x + 11.0, y, c.z + z)
                }),
                true,
            );
        }
        // Front pockets: a curve from the waist to the side.
        for r in [0.0f32, 0.4] {
            line(
                From::Front,
                steps(16, &|t| {
                    let a = t * 1.45;
                    Vec3::new(10.0 - (4.6 + r) * cos(a), -46.0 - (3.6 + r) * sin(a), 11.0)
                }),
                true,
            );
        }
        // Round the hem.
        let ankle = sk.ankle;
        let at = if self.turned_up { ankle.y + 3.7 } else { ankle.y + 1.75 };
        line(
            From::Round(Vec3::new(ankle.x, at, ankle.z)),
            steps(40, &|t| {
                let a = t * std::f32::consts::TAU;
                let r = self.ankle + 0.8;
                Vec3::new(ankle.x + r * sin(a), at, ankle.z + r * cos(a))
            }),
            true,
        );
        if self.bib {
            line(
                From::Front,
                steps(20, &|t| Vec3::new(4.4 * (t * 2.0 - 1.0), -28.2, 11.0)),
                false,
            );
            line(
                From::Front,
                steps(20, &|t| Vec3::new(4.55 + 0.95 * t, -28.4 - 10.5 * t, 11.0)),
                true,
            );
            // A pocket on the bib.
            line(
                From::Front,
                steps(48, &|t| {
                    let s = t * 4.0;
                    let k = s - s.floor();
                    let (x, y) = match s as usize {
                        0 => (-2.6 + 5.2 * k, 0.0),
                        1 => (2.6, -4.6 * k),
                        2 => (2.6 - 5.2 * k, -4.6),
                        _ => (-2.6, -4.6 + 4.6 * k),
                    };
                    Vec3::new(x, -30.6 + y, 11.0)
                }),
                false,
            );
            line(
                From::Front,
                steps(50, &|t| Vec3::new(8.0 - 16.0 * t, -39.9, 11.0)),
                false,
            );
        } else {
            // The fly.
            line(
                From::Front,
                steps(12, &|t| Vec3::new(0.9 - 0.9 * t * t, -41.5 - 5.0 * t, 11.0)),
                false,
            );
        }
        out
    }
}

/// Points off a surface, with the direction to it from each.
type Seam = Vec<(Vec3, Vec3)>;

/// Where a line of stitching is seen from.
#[derive(Clone, Copy)]
enum From {
    Front,
    Side,
    Round(Vec3),
}

/// Moves a point along a direction until it meets a surface.
fn drop_to(f: &impl Fn(Vec3) -> f32, mut p: Vec3, dir: Vec3) -> Vec3 {
    for _ in 0..60 {
        p += dir * (f(p) - 0.03).clamp(-1.0, 1.0) * 0.7;
    }
    p
}

/// Dashes of thread along lines on a surface.
fn stitch(lines: &[Seam], f: &(impl Fn(Vec3) -> f32 + Sync), color: Vec3) -> Geometry {
    let laid = par_map(lines.len(), |i| {
        lines[i].iter().map(|(p, d)| drop_to(f, *p, *d)).collect::<Vec<Vec3>>()
    });
    let mut geo = Geometry::new();
    let mut width = Vec::new();
    for line in &laid {
        let mut walked = vec![0.0f32];
        for w in line.windows(2) {
            walked.push(walked[walked.len() - 1] + (w[1] - w[0]).length());
        }
        let long = walked[walked.len() - 1];
        let at = |s: f32| {
            let j = walked.partition_point(|w| *w < s).clamp(1, line.len() - 1);
            let t = (s - walked[j - 1]) / (walked[j] - walked[j - 1]).max(1e-5);
            line[j - 1].lerp(line[j], t)
        };
        let dashes = (long / 0.52) as usize;
        for d in 0..dashes {
            let s = d as f32 * 0.52;
            let ids: Vec<u32> = (0..4)
                .map(|k| {
                    let t = k as f32 / 3.0;
                    let p = at((s + 0.38 * t).min(long));
                    let sunk = if k == 0 || k == 3 { -0.05 } else { 0.0 };
                    let n = gradient(f, p, 0.05).normalize_or(Vec3::Y);
                    width.push(0.095);
                    geo.add_point(p + n * sunk)
                })
                .collect();
            geo.add_polyline(&ids);
        }
    }
    geo.points_mut().set("width", width).expect("one width per point");
    paint(&mut geo, |_| color);
    geo
}

fn paint(geo: &mut Geometry, f: impl Fn(Vec3) -> Vec3 + Sync + Send) {
    let colors = par_map(geo.num_points(), |i| f(geo.positions()[i]));
    geo.points_mut().set("Cd", colors).expect("one colour per point");
}

/// Remembers where the points were sculpted, for textures. In metres.
fn remember(geo: &mut Geometry) {
    let rest = geo.positions().iter().map(|p| *p * crate::character::UNIT).collect();
    geo.points_mut().set("rest", rest).expect("one rest position per point");
}

fn boxed(min: [f32; 3], max: [f32; 3]) -> Aabb {
    Aabb::new(Vec3::from(min), Vec3::from(max))
}

const SIDES: [f32; 2] = [1.0, -1.0];

fn flip(side: f32) -> Vec3 {
    Vec3::new(side, 1.0, 1.0)
}

/// Everything below the neck but the knitting.
pub struct Body {
    pub pieces: Vec<Piece>,
    pub coats: Vec<Coat>,
    pub skeleton: Skeleton,
    pub digits: [Finger; 5],
}

impl Body {
    /// Sculpts the body. `detail` is the size of the skin's quads.
    pub fn build(spec: &CharacterSpec, detail: f32) -> Self {
        let figure = &spec.figure;
        let (skeleton, digits) = (figure.skeleton(), figure.digits());
        let mut body = Self {
            pieces: Vec::new(),
            coats: Vec::new(),
            skeleton,
            digits,
        };
        let hand = Hand {
            digits,
            size: figure.hands,
        };
        let s = figure.hands;
        let creature = spec.sweater.is_none();
        let (base, flush) = (spec.complexion.base, spec.complexion.flush);
        for side in SIDES {
            let f = |p: Vec3| hand.skin(p * flip(side));
            let (a, b) = (-4.6 * s, (4.4 + 4.6 * figure.fingers) * s);
            let bounds = boxed(
                [if side > 0.0 { a } else { -b }, -3.0 * s, -3.6 * s],
                [if side > 0.0 { b } else { -a }, 2.6 * s, 5.4 * s],
            );
            let mut geo = mesh(&f, bounds, (detail * 0.9).clamp(0.10, 0.16) * s.max(0.8));
            paint(&mut geo, |p| hand.color(p * flip(side), base, flush));
            remember(&mut geo);
            if creature {
                body.fur(spec, &geo, &f, Hang::Hand(side), 0.55, |p| {
                    let q = p * flip(side) / s;
                    let mut bare = smoothstep(-0.2, 0.5, q.y);
                    for f in &hand.digits {
                        bare *= smoothstep(1.0, 2.0, (q - f.tip / s).length());
                    }
                    bare
                });
            }
            body.add(geo, Hang::Hand(side), "skin");
        }
        if creature {
            body.creature(spec);
        } else {
            body.clothe(spec, detail);
        }
        body
    }

    fn add(&mut self, geo: Geometry, hang: Hang, material: &str) {
        self.pieces.push(Piece {
            geo,
            hang,
            material: material.into(),
        });
    }

    fn clothe(&mut self, spec: &CharacterSpec, detail: f32) {
        let (figure, sk) = (&spec.figure, self.skeleton);
        let (wear, belly) = (figure.trousers, figure.belly);
        let cloth = |p: Vec3| wear.cloth(&sk, belly, p, 1.0);
        let top = if wear.bib { -13.0 } else { -39.0 };
        let bounds = boxed([-15.0, sk.ankle.y - 1.0, -13.0], [15.0, top, 13.0]);
        let mut geo = mesh(&cloth, bounds, (detail * 1.8).clamp(0.20, 0.40));
        paint(&mut geo, |p| wear.color_at(&sk, p, 1.0));
        remember(&mut geo);
        self.add(geo, Hang::Legs, "cloth");
        self.add(stitch(&wear.seams(&sk), &cloth, wear.thread), Hang::Legs, "yarn");
        if wear.bib {
            // Brass buttons where the braces meet the bib.
            for side in SIDES {
                let c = drop_to(&cloth, Vec3::new(4.2 * side, -28.6, 11.0), Vec3::NEG_Z);
                let n = gradient(&cloth, c, 0.1).normalize_or(Vec3::Z);
                let button = |p: Vec3| {
                    let h = (p - c).dot(n);
                    let r = (p - c - n * h).length();
                    smax(r - 0.78, h.abs() - 0.16, 0.12) + 0.08 * smoothstep(0.55, 0.45, r)
                };
                let r = Vec3::splat(1.2);
                let mut geo = mesh(&button, Aabb::new(c - r, c + r), 0.09);
                paint(&mut geo, |_| Vec3::ONE);
                self.add(geo, Hang::Torso, "brass");
            }
        }

        let shoe = Shoe::new(figure.shoes);
        let s = figure.feet;
        for side in SIDES {
            let bounds = boxed([-4.4 * s, -5.9 * s, -5.2 * s], [4.4 * s, 2.6 * s, 10.2 * s]);
            let mut geo = mesh(
                &|p| shoe.at(p * flip(side) / s).0 * s,
                bounds,
                (detail * 0.9).clamp(0.10, 0.18) * s,
            );
            paint(&mut geo, |p| {
                let p = p * flip(side) / s;
                shoe.at(p).1 * (0.96 + 0.10 * perlin3(p * 0.8, 79))
            });
            remember(&mut geo);
            self.add(geo, Hang::Foot(side), "shoe");
        }
    }

    fn creature(&mut self, spec: &CharacterSpec) {
        let (sk, belly) = (self.skeleton, spec.figure.belly);
        let base = spec.complexion.base;
        let bare = |mut geo: Geometry| {
            paint(&mut geo, |_| base);
            remember(&mut geo);
            geo
        };
        let pale = |p: Vec3| {
            smoothstep(6.4, 4.6, ((p.x * p.x) + 0.10 * (p.y + 32.0) * (p.y + 32.0)).sqrt()) * smoothstep(0.0, 2.0, p.z)
        };
        let torso = |p: Vec3| smax(knit::torso(p, belly).min(knit::neck(p)), -46.5 - p.y, 1.0);
        let geo = bare(mesh(&torso, boxed([-17.0, -49.0, -14.0], [17.0, -12.0, 13.0]), 0.35));
        self.fur_lit(spec, &geo, &torso, Hang::Torso, 1.35, |_| 1.0, pale);
        self.add(geo, Hang::Torso, "skin");
        for side in SIDES {
            let arm = |p: Vec3| knit::sleeve(p * flip(side));
            let (a, b) = (3.0 * side, 24.0 * side);
            let geo = bare(mesh(&arm, boxed([a.min(b), -57.0, -9.0], [a.max(b), -14.0, 4.0]), 0.35));
            self.fur(spec, &geo, &arm, Hang::Arm(side), 1.2, |_| 1.0);
            self.add(geo, Hang::Arm(side), "skin");
        }
        let wear = Trousers {
            bib: false,
            turned_up: false,
            ..spec.figure.trousers
        };
        let legs = |p: Vec3| wear.cloth(&sk, belly, p, 0.0);
        let geo = bare(mesh(
            &legs,
            boxed([-15.0, sk.ankle.y - 1.0, -13.0], [15.0, -39.0, 8.0]),
            0.35,
        ));
        self.fur(spec, &geo, &legs, Hang::Legs, 1.2, |_| 1.0);
        self.add(geo, Hang::Legs, "skin");
        let s = spec.figure.feet;
        for side in SIDES {
            let foot = |p: Vec3| paw(p * flip(side) / s) * s;
            let bounds = boxed([-6.5 * s, -6.5 * s, -5.0 * s], [6.5 * s, 5.8 * s, 10.0 * s]);
            let geo = bare(mesh(&foot, bounds, 0.28));
            self.fur(spec, &geo, &foot, Hang::Foot(side), 0.8, |p| {
                smoothstep(-5.0, -4.2, p.y / s)
            });
            self.add(geo, Hang::Foot(side), "skin");
            let mut claws = mesh(
                &|p| paw_claws(p * flip(side) / s) * s,
                boxed([-6.5 * s, -6.5 * s, 3.0 * s], [6.5 * s, -2.0 * s, 10.5 * s]),
                0.16,
            );
            let horn = spec.horns.map_or(Vec3::splat(0.4), |h| h.color);
            paint(&mut claws, |_| horn * 0.8);
            self.add(claws, Hang::Foot(side), "horn");
        }
    }

    fn fur(
        &mut self,
        spec: &CharacterSpec,
        geo: &Geometry,
        sd: &(impl Fn(Vec3) -> f32 + Sync),
        hang: Hang,
        long: f32,
        density: impl Fn(Vec3) -> f32,
    ) {
        self.fur_lit(spec, geo, sd, hang, long, density, |_| 0.0);
    }

    /// Grows the character's fur on a piece. The number of hairs follows its area.
    #[allow(clippy::too_many_arguments)]
    fn fur_lit(
        &mut self,
        spec: &CharacterSpec,
        geo: &Geometry,
        sd: &(impl Fn(Vec3) -> f32 + Sync),
        hang: Hang,
        long: f32,
        density: impl Fn(Vec3) -> f32,
        light: impl Fn(Vec3) -> f32 + Sync + Send,
    ) {
        let area: f32 = (0..geo.num_prims()).map(|i| geo.prim_area_normal(i).length()).sum();
        for (i, p) in spec.pelts.iter().enumerate().filter(|(_, p)| p.region == Region::Fur) {
            // The head, about 1900 square centimetres, has the number the spec gives.
            let share = area / 1900.0;
            let mut pelt = p.clone();
            pelt.length *= long;
            pelt.strands = (p.strands as f32 * share) as usize;
            pelt.tufts = (p.tufts as f32 * share).max(8.0) as usize;
            let (seed, along) = (
                6000 + 100 * (i + self.coats.len() * 10) as u32,
                matches!(hang, Hang::Hand(_)),
            );
            let lie = |q: Vec3| {
                let comb = match hang {
                    Hang::Hand(side) => Vec3::new(side, 0.1, 0.0),
                    Hang::Foot(_) => Vec3::new(q.x * 0.10, -0.35, 1.0),
                    _ => Vec3::new(q.x * 0.03, -1.0, 0.05),
                };
                let wisp = if along { 0.8 } else { 1.0 };
                (comb, wisp, light(q))
            };
            let grown = pelt.grow_on(geo, seed, sd, &density, lie);
            self.coats.push(Coat {
                grown,
                hang,
                material: format!("pelt{i}"),
            });
        }
    }
}
