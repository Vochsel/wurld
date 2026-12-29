//! The skeleton: how a body is held, and where every point of it goes.
//!
//! A [`Stance`] says where the hips, chest, hands and feet are. Elbows and
//! knees follow by themselves, so the same stance fits every build. Stances
//! mix, which is how a performance moves from one to the next.

use serde::{Deserialize, Serialize};
use wurld_core::math::Mat3;
use wurld_core::math::{acos, sin, smoothstep};
use wurld_core::{Quat, Vec3};

/// Mirrors left and right.
const MIRROR: Vec3 = Vec3::new(-1.0, 1.0, 1.0);

/// Bend of the fingers: 0 is flat, 1 is a fist.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fingers {
    /// Thumb, index, middle, ring and little finger.
    pub curl: [f32; 5],
    /// How far the fingers fan out, -1 to 1.
    pub spread: f32,
    /// Swings the thumb across the palm, 0 to 1.
    pub across: f32,
}

impl Default for Fingers {
    fn default() -> Self {
        Self {
            curl: [0.20, 0.20, 0.27, 0.33, 0.38],
            spread: -0.35,
            across: 0.25,
        }
    }
}

/// One arm. Directions are the character's own: x out to that side, y up, z ahead.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Arm {
    /// The wrist, from the shoulder, in arm lengths.
    pub wrist: Vec3,
    /// Where the elbow points.
    pub elbow: Vec3,
    /// Where the fingers point.
    pub fingers: Vec3,
    /// Where the palm faces.
    pub palm: Vec3,
    pub hand: Fingers,
}

impl Default for Arm {
    fn default() -> Self {
        Self {
            wrist: Vec3::new(0.25, -0.94, 0.12),
            elbow: Vec3::new(0.35, 0.0, -1.0),
            fingers: Vec3::new(0.12, -1.0, 0.22),
            palm: Vec3::new(-1.0, -0.12, -0.25),
            hand: Fingers::default(),
        }
    }
}

/// One leg.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Leg {
    /// The ankle, from where it stands at rest, in leg lengths: x out, y up, z ahead.
    pub foot: Vec3,
    /// Turn of the foot in degrees: toes out, toes up.
    pub turn: [f32; 2],
    /// Where the knee points.
    pub knee: Vec3,
}

impl Default for Leg {
    fn default() -> Self {
        Self {
            foot: Vec3::ZERO,
            turn: [14.0, 0.0],
            knee: Vec3::new(0.22, 0.0, 1.0),
        }
    }
}

/// How the whole body is held.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stance {
    /// The hips, from where they are at rest, in leg lengths.
    pub hips: Vec3,
    /// Turn of the hips in degrees: yaw to the character's left, pitch forwards, roll to the left.
    pub hips_turn: Vec3,
    /// Turn of the chest on the hips, in the same order.
    pub chest: Vec3,
    /// How far each shoulder is raised, in centimetres: left, right.
    pub shrug: [f32; 2],
    /// Left, then right.
    pub arms: [Arm; 2],
    pub legs: [Leg; 2],
}

impl Default for Stance {
    fn default() -> Self {
        Self {
            hips: Vec3::new(0.0, -0.012, 0.0),
            hips_turn: Vec3::ZERO,
            chest: Vec3::ZERO,
            shrug: [0.0; 2],
            arms: [Arm::default(); 2],
            legs: [Leg::default(); 2],
        }
    }
}

const FIST: Fingers = Fingers {
    curl: [0.75, 1.0, 1.0, 1.0, 1.0],
    spread: -1.0,
    across: 0.9,
};
const OPEN: Fingers = Fingers {
    curl: [0.0, 0.04, 0.02, 0.05, 0.08],
    spread: 0.8,
    across: 0.0,
};

/// What one arm can be told to do.
pub const GESTURES: [&str; 11] = [
    "relaxed", "wave", "wave_out", "hip", "point", "thumb", "cheer", "present", "shy", "fist", "behind",
];

/// The arm of a named gesture.
fn gesture(name: &str) -> Option<Arm> {
    let v = Vec3::new;
    let arm = |wrist, elbow, fingers, palm, hand| Arm {
        wrist,
        elbow,
        fingers,
        palm,
        hand,
    };
    Some(match name {
        "relaxed" => Arm::default(),
        "wave" => arm(
            v(0.50, 0.30, 0.28),
            v(0.6, -1.0, -0.2),
            v(-0.12, 1.0, 0.05),
            v(0.0, 0.0, 1.0),
            OPEN,
        ),
        "wave_out" => arm(
            v(0.66, 0.22, 0.26),
            v(0.6, -1.0, -0.2),
            v(0.50, 1.0, 0.05),
            v(0.0, 0.0, 1.0),
            OPEN,
        ),
        "hip" => arm(
            v(0.20, -0.70, 0.12),
            v(1.0, 0.1, -0.55),
            v(-0.75, -0.65, 0.35),
            v(-0.35, -0.2, -0.85),
            FIST,
        ),
        "point" => arm(
            v(0.78, 0.06, 0.46),
            v(0.3, -1.0, -0.2),
            v(0.86, 0.12, 0.48),
            v(0.3, -0.9, 0.3),
            Fingers {
                curl: [0.7, 0.0, 0.95, 1.0, 1.0],
                spread: -0.4,
                across: 0.8,
            },
        ),
        "thumb" => arm(
            v(0.16, -0.22, 0.60),
            v(0.7, -1.0, -0.3),
            v(-0.42, 0.12, 0.9),
            v(-0.9, 0.0, -0.42),
            Fingers {
                curl: [-0.5, 1.0, 1.0, 1.0, 1.0],
                spread: -1.0,
                across: 0.0,
            },
        ),
        "cheer" => arm(
            v(0.52, 0.80, 0.12),
            v(1.0, -0.2, -0.2),
            v(0.25, 1.0, 0.0),
            v(-0.2, 0.0, 1.0),
            OPEN,
        ),
        "present" => arm(
            v(0.62, -0.28, 0.52),
            v(0.3, -1.0, -0.3),
            v(0.75, 0.10, 0.6),
            v(-0.1, 1.0, 0.1),
            Fingers {
                curl: [0.05, 0.12, 0.16, 0.2, 0.24],
                spread: 0.2,
                across: 0.0,
            },
        ),
        "shy" => arm(
            v(-0.28, -0.72, 0.42),
            v(1.0, -0.2, -0.4),
            v(-0.85, -0.45, 0.25),
            v(-0.1, 0.1, -1.0),
            Fingers {
                curl: [0.3, 0.45, 0.5, 0.5, 0.5],
                spread: -0.8,
                across: 0.5,
            },
        ),
        "fist" => arm(
            v(0.24, -0.38, 0.52),
            v(0.8, -0.8, -0.4),
            v(-0.2, 0.75, 0.65),
            v(-0.9, 0.1, -0.3),
            FIST,
        ),
        "behind" => arm(
            v(-0.05, -0.72, -0.48),
            v(1.0, 0.0, -0.5),
            v(-0.95, -0.3, -0.1),
            v(0.0, 0.1, -1.0),
            Fingers::default(),
        ),
        _ => return None,
    })
}

impl Stance {
    /// Reads a stance written as `right wave, left hip, chest 8 0 0`.
    ///
    /// `left`, `right` and `both` take a gesture; `weight` leans on one leg
    /// (-1 right, 1 left); `walk` takes a phase from 0 to 1; `hips`, `turn` and
    /// `chest` take three numbers; `shrug` and `feet` (apart) and `jump` (height) take one. `sit` puts the character on a knee-high seat.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut s = Self::default();
        for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let mut words = part.split_whitespace();
            let verb = words.next().unwrap_or_default();
            let rest: Vec<&str> = words.collect();
            let number = |i: usize| -> Result<f32, String> {
                rest.get(i)
                    .ok_or(format!("`{part}`: a number is missing"))?
                    .parse()
                    .map_err(|_| format!("`{part}`: `{}` is not a number", rest[i]))
            };
            match verb {
                "left" | "right" | "both" => {
                    let name = rest.first().copied().unwrap_or_default();
                    let arm =
                        gesture(name).ok_or_else(|| format!("`{part}`: the gestures are {}", GESTURES.join(", ")))?;
                    for (side, slot) in s.arms.iter_mut().enumerate() {
                        if verb == "both" || (verb == "left") == (side == 0) {
                            *slot = arm;
                        }
                    }
                }
                "weight" => {
                    let w = number(0)?.clamp(-1.0, 1.0);
                    s.hips.x += 0.085 * w;
                    s.hips.y -= 0.012 * w.abs();
                    s.hips_turn.z -= 5.5 * w;
                    s.chest.z += 8.5 * w;
                    // The free foot steps out, and its knee softens.
                    let free = usize::from(w > 0.0);
                    s.legs[free].foot += Vec3::new(0.10, 0.0, 0.07) * w.abs();
                    s.legs[free].turn[0] += 16.0 * w.abs();
                }
                "hips" => s.hips += Vec3::new(number(0)?, number(1)?, number(2)?),
                "turn" => s.hips_turn += Vec3::new(number(0)?, number(1)?, number(2)?),
                "chest" => s.chest += Vec3::new(number(0)?, number(1)?, number(2)?),
                "shrug" => s.shrug = [number(0)?; 2],
                "feet" => {
                    let apart = number(0)?;
                    s.legs.iter_mut().for_each(|l| l.foot.x += apart);
                }
                "jump" => {
                    let up = number(0)?;
                    s.hips.y += up;
                    for leg in &mut s.legs {
                        leg.foot.y += up * 0.85;
                        leg.turn[1] -= 28.0 * smoothstep(0.0, 0.2, up);
                    }
                }
                "sit" => {
                    s.hips += Vec3::new(0.0, -0.52, -0.42);
                    s.chest.y += 4.0;
                    for leg in &mut s.legs {
                        leg.foot += Vec3::new(0.05, 0.0, 0.06);
                    }
                }
                "walk" => s.walk(number(0)?),
                _ => return Err(format!("`{part}`: `{verb}` is not something a body can do")),
            }
        }
        Ok(s)
    }

    /// Takes the hips, legs and swinging arms to a phase of a walk, 0 to 1 for two steps.
    pub fn walk(&mut self, phase: f32) {
        const TAU: f32 = std::f32::consts::TAU;
        // Phase 0 has the left foot under the body, which is where a walk can start.
        let phase = phase + 0.3;
        self.hips.y -= 0.035 + 0.022 * wurld_core::math::cos(2.0 * TAU * phase);
        self.hips_turn.x -= 7.0 * sin(TAU * phase + 1.57);
        self.chest.x += 12.0 * sin(TAU * phase + 1.57);
        self.chest.y += 4.0;
        for side in 0..2 {
            let t = (phase + 0.5 * side as f32).rem_euclid(1.0);
            // On the ground for the first 0.6 of the cycle, sliding back; then through the air.
            let leg = &mut self.legs[side];
            leg.turn[0] = 5.0;
            if t < 0.6 {
                let u = t / 0.6;
                leg.foot.z += 0.36 - 0.72 * u;
                leg.turn[1] += 20.0 * smoothstep(0.18, 0.0, u) - 34.0 * smoothstep(0.66, 1.0, u);
                leg.foot.y += 0.11 * smoothstep(0.66, 1.0, u);
            } else {
                let u = (t - 0.6) / 0.4;
                leg.foot.z += -0.36 + 0.72 * smoothstep(0.0, 1.0, u);
                leg.foot.y += 0.11 * (1.0 - smoothstep(0.0, 1.0, u)) + 0.16 * sin(std::f32::consts::PI * u);
                leg.turn[1] += -34.0 + 54.0 * smoothstep(0.0, 0.9, u);
            }
            let swing = -sin(TAU * t + 1.57);
            let arm = &mut self.arms[side];
            if *arm == Arm::default() {
                arm.wrist = Vec3::new(0.20, -0.86 + 0.06 * swing, 0.14 + 0.40 * swing);
                arm.fingers = Vec3::new(0.0, -0.8 + 0.3 * swing, 0.35 + 0.5 * swing);
                arm.hand.curl = [0.35, 0.5, 0.55, 0.6, 0.6];
            }
        }
    }

    /// Part of the way from this stance to another.
    pub fn mix(&self, to: &Self, t: f32) -> Self {
        let f = |a: f32, b: f32| a + (b - a) * t;
        let v = |a: Vec3, b: Vec3| a.lerp(b, t);
        let arm = |a: &Arm, b: &Arm| Arm {
            wrist: v(a.wrist, b.wrist),
            elbow: v(a.elbow.normalize_or(Vec3::NEG_Z), b.elbow.normalize_or(Vec3::NEG_Z)),
            fingers: v(a.fingers.normalize_or(Vec3::NEG_Y), b.fingers.normalize_or(Vec3::NEG_Y)),
            palm: v(a.palm.normalize_or(Vec3::NEG_X), b.palm.normalize_or(Vec3::NEG_X)),
            hand: Fingers {
                curl: std::array::from_fn(|i| f(a.hand.curl[i], b.hand.curl[i])),
                spread: f(a.hand.spread, b.hand.spread),
                across: f(a.hand.across, b.hand.across),
            },
        };
        let leg = |a: &Leg, b: &Leg| Leg {
            foot: v(a.foot, b.foot),
            turn: std::array::from_fn(|i| f(a.turn[i], b.turn[i])),
            knee: v(a.knee, b.knee),
        };
        Self {
            hips: v(self.hips, to.hips),
            hips_turn: v(self.hips_turn, to.hips_turn),
            chest: v(self.chest, to.chest),
            shrug: std::array::from_fn(|i| f(self.shrug[i], to.shrug[i])),
            arms: std::array::from_fn(|i| arm(&self.arms[i], &to.arms[i])),
            legs: std::array::from_fn(|i| leg(&self.legs[i], &to.legs[i])),
        }
    }
}

/// A turn in degrees: yaw, pitch, roll.
pub fn turn(d: Vec3) -> Quat {
    Quat::from_rotation_y(d.x.to_radians())
        * Quat::from_rotation_x(d.y.to_radians())
        * Quat::from_rotation_z(-d.z.to_radians())
}

/// Which bones a piece of the body hangs on. Pieces of the right side are
/// sculpted mirrored; hands and feet are sculpted round the wrist and the ankle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hang {
    Torso,
    /// 1 is the character's left, -1 the right.
    Arm(f32),
    Legs,
    Hand(f32),
    Foot(f32),
}

/// The joints at rest, for the left side, in centimetres in head space.
#[derive(Clone, Copy, Debug)]
pub struct Skeleton {
    pub waist: Vec3,
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub wrist: Vec3,
    pub hip: Vec3,
    pub knee: Vec3,
    pub ankle: Vec3,
    /// Height of the ground.
    pub floor: f32,
}

/// Joints of a finger: the knuckle, then two more, the direction it points, and the way it bends.
#[derive(Clone, Copy, Debug)]
pub struct Finger {
    pub joints: [Vec3; 3],
    pub tip: Vec3,
    pub axis: Vec3,
    /// Direction the finger fans out in.
    pub fan: f32,
}

/// Two bones and the joint between them, posed.
#[derive(Clone, Copy, Debug)]
struct Limb {
    rest: [Vec3; 3],
    joint: [Vec3; 3],
    upper: Quat,
    lower: Quat,
}

/// The rotation that takes direction `a0` and side `n0` to `a1` and `n1`.
fn aim(a0: Vec3, n0: Vec3, a1: Vec3, n1: Vec3) -> Quat {
    let frame = |a: Vec3, n: Vec3| {
        let a = a.normalize_or(Vec3::NEG_Y);
        let n = (n - a * a.dot(n)).normalize_or(a.any_orthonormal_vector());
        Mat3::from_cols(a, n, a.cross(n))
    };
    Quat::from_mat3(&(frame(a1, n1) * frame(a0, n0).transpose())).normalize()
}

impl Limb {
    /// Bends two bones so that the end reaches `goal`, with the middle towards `pole`.
    fn reach(rest: [Vec3; 3], rest_pole: Vec3, start: Vec3, goal: Vec3, pole: Vec3) -> Self {
        let (a, b) = ((rest[1] - rest[0]).length(), (rest[2] - rest[1]).length());
        let to = goal - start;
        let dir = to.normalize_or(Vec3::NEG_Y);
        let far = to.length().clamp((a - b).abs() + 0.2 * b, (a + b) * 0.9995);
        let bend = acos(((a * a + far * far - b * b) / (2.0 * a * far)).clamp(-1.0, 1.0));
        let side = (pole - dir * dir.dot(pole)).normalize_or(dir.any_orthonormal_vector());
        let mid = start + (dir * wurld_core::math::cos(bend) + side * sin(bend)) * a;
        let end = start + dir * far;
        let hinge = dir.cross(side);
        let rest_dir = (rest[2] - rest[0]).normalize_or(Vec3::NEG_Y);
        let rest_hinge = rest_dir.cross(rest_pole).normalize_or(Vec3::X);
        Self {
            rest,
            joint: [start, mid, end],
            upper: aim(rest[1] - rest[0], rest_hinge, mid - start, hinge),
            lower: aim(rest[2] - rest[1], rest_hinge, end - mid, hinge),
        }
    }

    /// Carries a point on the limb, bending round the joint over `soft` centimetres.
    fn carry(&self, p: Vec3, soft: f32) -> (Vec3, Quat) {
        let along = (self.rest[2] - self.rest[0]).normalize_or(Vec3::NEG_Y);
        let w = smoothstep(-soft, soft, (p - self.rest[1]).dot(along));
        let q = self.upper.slerp(self.lower, w);
        (self.joint[1] + q * (p - self.rest[1]), q)
    }
}

/// Everything about one side of a posed body, in mirrored space for the right.
#[derive(Clone, Copy, Debug)]
struct Side {
    arm: Limb,
    leg: Limb,
    palm: Quat,
    /// The hand's frame if it did not turn on the wrist.
    stub: Quat,
    foot: Quat,
    hand: Fingers,
    pelvis: (Vec3, Quat),
    torso: Quat,
}

/// A skeleton in a stance: where every point of the body goes.
#[derive(Clone, Copy, Debug)]
pub struct Posed {
    bones: Skeleton,
    fingers: [Finger; 5],
    build: Vec3,
    breath: f32,
    pelvis: (Vec3, Quat),
    chest: Quat,
    shrug: [f32; 2],
    sides: [Side; 2],
}

fn mirror(q: Quat) -> Quat {
    Quat::from_xyzw(q.x, -q.y, -q.z, q.w)
}

/// How far the body sits below where it was sculpted.
const LOWER: f32 = 0.5;

/// Fits the standard sculpt to a build.
pub fn fit(build: Vec3, p: Vec3) -> Vec3 {
    let c = Vec3::new(0.0, -15.0, -3.0);
    c + (p - c) * build - Vec3::Y * LOWER
}

impl Skeleton {
    /// The skeleton of a build.
    pub fn fitted(&self, build: Vec3) -> Self {
        let f = |p| fit(build, p);
        let ankle = f(self.ankle);
        Self {
            waist: f(self.waist),
            shoulder: f(self.shoulder),
            elbow: f(self.elbow),
            wrist: f(self.wrist),
            hip: f(self.hip),
            knee: f(self.knee),
            ankle,
            floor: ankle.y - (self.ankle.y - self.floor),
        }
    }
}

impl Posed {
    /// Poses the skeleton `rest` (as sculpted) of a body with a build.
    /// `inside` is the distance to the clothed torso as sculpted: hands stay out of it.
    pub fn new(
        rest: &Skeleton,
        fingers: &[Finger; 5],
        build: Vec3,
        breath: f32,
        s: &Stance,
        inside: impl Fn(Vec3) -> f32,
    ) -> Self {
        let bones = rest.fitted(build);
        let reach = bones.hip.y - bones.ankle.y;
        let pelvis_turn = turn(s.hips_turn);
        let centre = Vec3::new(0.0, bones.hip.y, bones.hip.z);
        // `to + q * (p - centre)`, kept as the image of the origin.
        let pelvis = (centre + s.hips * reach - pelvis_turn * centre, pelvis_turn);
        let chest = pelvis_turn * turn(s.chest);
        let mut posed = Self {
            bones,
            fingers: *fingers,
            build,
            breath,
            pelvis,
            chest,
            shrug: s.shrug,
            sides: [Side {
                arm: Limb {
                    rest: [Vec3::ZERO; 3],
                    joint: [Vec3::ZERO; 3],
                    upper: Quat::IDENTITY,
                    lower: Quat::IDENTITY,
                },
                leg: Limb {
                    rest: [Vec3::ZERO; 3],
                    joint: [Vec3::ZERO; 3],
                    upper: Quat::IDENTITY,
                    lower: Quat::IDENTITY,
                },
                palm: Quat::IDENTITY,
                stub: Quat::IDENTITY,
                foot: Quat::IDENTITY,
                hand: Fingers::default(),
                pelvis,
                torso: pelvis_turn,
            }; 2],
        };
        for (i, side) in [1.0f32, -1.0].into_iter().enumerate() {
            let m = Vec3::new(side, 1.0, 1.0);
            let q = |q: Quat| if side < 0.0 { mirror(q) } else { q };
            let (arm, leg) = (&s.arms[i], &s.legs[i]);
            let turn_chest = q(chest);
            let shoulder = posed.torso(rest.shoulder * m).0 * m;
            let long = (bones.elbow - bones.shoulder).length() + (bones.wrist - bones.elbow).length();
            // Keep the wrist outside the body, whatever the build.
            let mut wrist = bones.shoulder + arm.wrist * long;
            let c = Vec3::new(0.0, -15.0, -3.0);
            for _ in 0..12 {
                let raw = c + (wrist + Vec3::Y * LOWER - c) / build;
                let d = inside(raw) * build.min_element() - 3.0;
                if d >= 0.0 {
                    break;
                }
                let e = 0.2;
                let g = |v: Vec3| inside(raw + v * e) - inside(raw - v * e);
                let out = Vec3::new(g(Vec3::X), 0.0, g(Vec3::Z)) / build;
                wrist -= out.normalize_or(Vec3::Z) * d.max(-2.0);
            }
            let goal = shoulder + turn_chest * (wrist - bones.shoulder);
            let posed_arm = Limb::reach(
                [bones.shoulder, bones.elbow, bones.wrist],
                Vec3::NEG_Z,
                shoulder,
                goal,
                turn_chest * arm.elbow,
            );
            let hand_frame = |along: Vec3, back: Vec3| aim(Vec3::X, Vec3::Y, along, back);
            let back = turn_chest * -arm.palm;
            let palm = hand_frame(turn_chest * arm.fingers, back);
            let stub = hand_frame(posed_arm.joint[2] - posed_arm.joint[1], back);

            let pelvis_m = (pelvis.0 * m, q(pelvis.1));
            let hip = pelvis_m.0 + pelvis_m.1 * bones.hip;
            let ankle = bones.ankle + leg.foot * reach;
            let posed_leg = Limb::reach(
                [bones.hip, bones.knee, bones.ankle],
                Vec3::Z,
                hip,
                ankle,
                pelvis_m.1 * leg.knee,
            );
            posed.sides[i] = Side {
                arm: posed_arm,
                leg: posed_leg,
                palm,
                stub,
                foot: Quat::from_rotation_y(leg.turn[0].to_radians())
                    * Quat::from_rotation_x(-leg.turn[1].to_radians()),
                hand: arm.hand,
                pelvis: pelvis_m,
                torso: q(pelvis.1),
            };
        }
        posed
    }

    /// Where the head's own space goes: it rides on the chest.
    pub fn head(&self) -> (Vec3, Quat) {
        let w = self.bones.waist;
        (self.pelvis.0 + self.pelvis.1 * w - self.chest * w, self.chest)
    }

    /// Height of the ground.
    pub fn floor(&self) -> f32 {
        self.bones.floor
    }

    fn torso(&self, raw: Vec3) -> (Vec3, Quat) {
        let up = smoothstep(-26.0, -20.0, raw.y) * smoothstep(4.0, 9.0, raw.x.abs());
        let lift = self.shrug[usize::from(raw.x < 0.0)] * up;
        // Breathing lifts the chest and shoulders a little.
        let w = smoothstep(-13.0, -20.0, raw.y) * smoothstep(-42.0, -30.0, raw.y);
        let p = fit(self.build, raw);
        let p = p + Vec3::new(p.x * 0.012, 0.32, 0.30) * (w * self.breath) + Vec3::Y * lift;
        let waist = self.bones.waist;
        let q = self
            .pelvis
            .1
            .slerp(self.chest, smoothstep(waist.y - 5.0, waist.y + 9.0, p.y));
        (self.pelvis.0 + self.pelvis.1 * waist + q * (p - waist), q)
    }

    fn legs(&self, side: &Side, p: Vec3) -> (Vec3, Quat) {
        let hip = side.leg.rest[0];
        let size = self.build.x.max(1.0);
        if p.y > (hip.y + side.leg.rest[1].y) * 0.5 {
            let w = smoothstep(hip.y + 3.5 * self.build.y, hip.y - 5.0 * size, p.y);
            let q = side.torso.slerp(side.leg.upper, w);
            (side.pelvis.0 + side.pelvis.1 * hip + q * (p - hip), q)
        } else {
            side.leg.carry(p, 4.0 * size)
        }
    }

    fn fingers(&self, side: &Side, p: Vec3) -> (Vec3, Quat) {
        let mut best = (f32::MAX, 0usize);
        for (i, f) in self.fingers.iter().enumerate() {
            let mut last = f.joints[0];
            for next in [f.joints[1], f.joints[2], f.tip] {
                let d = crate::sdf::cone(p, last, next, 0.0, 0.0);
                if d < best.0 {
                    best = (d, i);
                }
                last = next;
            }
        }
        let (i, f) = (best.1, &self.fingers[best.1]);
        let h = &side.hand;
        let (mut p, mut q, rest) = (p, Quat::IDENTITY, p);
        let bends = if i == 0 { [0.45, 0.9, 1.1] } else { [1.5, 1.75, 1.15] };
        for k in (0..3).rev() {
            let (joint, before) = (
                f.joints[k],
                if k == 0 {
                    f.joints[1] - f.joints[0]
                } else {
                    f.joints[k] - f.joints[k - 1]
                },
            );
            let ahead = [f.joints[1], f.joints[2], f.tip][k] - joint;
            let way = (before.normalize_or(Vec3::X) + ahead.normalize_or(Vec3::X)).normalize_or(Vec3::X);
            let soft = 0.13 * (f.tip - f.joints[0]).length();
            let w = smoothstep(-soft, soft, (rest - joint).dot(way));
            let mut r = Quat::from_axis_angle(f.axis, h.curl[i] * bends[k] * w);
            if k == 0 {
                r = Quat::from_rotation_y(-f.fan * h.spread * w) * r;
                if i == 0 {
                    // The thumb swings in front of the palm.
                    r = Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.35).normalize(), h.across * 0.9 * w) * r;
                }
            }
            p = joint + r * (p - joint);
            q = r * q;
        }
        (p, q)
    }

    /// Where a point of a piece goes, and how it is turned.
    pub fn place(&self, hang: Hang, raw: Vec3) -> (Vec3, Quat) {
        let sided = |side: f32, f: &dyn Fn(&Side, Vec3) -> (Vec3, Quat)| {
            if side > 0.0 {
                f(&self.sides[0], raw)
            } else {
                let (p, q) = f(&self.sides[1], raw * MIRROR);
                (p * MIRROR, mirror(q))
            }
        };
        match hang {
            Hang::Torso => self.torso(raw),
            Hang::Arm(side) => sided(side, &|s, p| s.arm.carry(fit(self.build, p), 2.6)),
            Hang::Hand(side) => sided(side, &|s, p| {
                let (p, q) = self.fingers(s, p);
                let r = s.stub.slerp(s.palm, smoothstep(-1.6, 0.4, p.x));
                (s.arm.joint[2] + r * p, r * q)
            }),
            Hang::Foot(side) => sided(side, &|s, p| (s.leg.joint[2] + s.foot * p, s.foot)),
            Hang::Legs => {
                if raw.y > self.leg_line() {
                    return self.torso(raw);
                }
                let p = fit(self.build, raw);
                let w = smoothstep(-1.1, 1.1, raw.x);
                let left = || self.legs(&self.sides[0], p);
                let right = || {
                    let (p, q) = self.legs(&self.sides[1], p * MIRROR);
                    (p * MIRROR, mirror(q))
                };
                if w >= 1.0 {
                    left()
                } else if w <= 0.0 {
                    right()
                } else {
                    let (a, b) = (right(), left());
                    (a.0.lerp(b.0, w), a.1.slerp(b.1, w))
                }
            }
        }
    }

    /// The height, as sculpted, above which trousers go with the torso.
    fn leg_line(&self) -> f32 {
        crate::body::LEG_LINE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Figure;

    fn posed(text: &str, build: Vec3) -> (Skeleton, Posed) {
        let figure = Figure::default();
        let rest = figure.skeleton();
        let s = Stance::read(text).unwrap();
        let p = Posed::new(&rest, &figure.digits(), build, 0.0, &s, |p| crate::knit::torso(p, 0.0));
        (rest, p)
    }

    #[test]
    fn bones_keep_their_length_and_the_feet_stay_down() {
        for build in [Vec3::ONE, Vec3::new(1.78, 1.25, 1.75)] {
            for text in [
                "",
                "sit, both shy",
                "right wave, left hip, weight 0.7",
                "both cheer, weight -1",
            ] {
                let (rest, p) = posed(text, build);
                let bones = rest.fitted(build);
                for side in [1.0f32, -1.0] {
                    let m = Vec3::new(side, 1.0, 1.0);
                    let at = |q: Vec3| p.place(Hang::Arm(side), q * m).0;
                    let upper = (at(rest.elbow) - at(rest.shoulder)).length();
                    assert!((upper - (bones.elbow - bones.shoulder).length()).abs() < 0.01, "{text}");
                    // The hand is on the end of the sleeve.
                    let hand = p.place(Hang::Hand(side), Vec3::ZERO).0;
                    assert!((hand - at(rest.wrist)).length() < 0.3, "{text}: {hand}");
                    let foot = p.place(Hang::Foot(side), Vec3::ZERO).0;
                    assert!((foot.y - bones.ankle.y).abs() < 0.5, "{text}: {foot}");
                    let shin = p.place(Hang::Legs, rest.ankle * m).0;
                    assert!((shin - foot).length() < 0.5, "{text}: {shin} {foot}");
                }
            }
        }
    }

    #[test]
    fn trousers_do_not_tear_at_the_waist() {
        for text in ["sit", "walk 0.2", "chest 20 10 5, hips 0.1 -0.1 0", "weight 1"] {
            let (_, p) = posed(text, Vec3::new(1.78, 1.25, 1.75));
            for x in [-8.0f32, -0.3, 0.3, 8.0] {
                let at = |y: f32| p.place(Hang::Legs, Vec3::new(x, y, 2.0)).0;
                let line = crate::body::LEG_LINE;
                assert!((at(line - 0.01) - at(line + 0.01)).length() < 0.2, "{text} at {x}");
            }
        }
    }

    #[test]
    fn stances_mix_and_reject_what_they_do_not_know() {
        let (a, b) = (Stance::default(), Stance::read("both cheer, weight 1").unwrap());
        assert_eq!(a.mix(&a, 0.5).hips, a.hips);
        assert!((a.mix(&b, 1.0).arms[1].wrist - b.arms[1].wrist).length() < 1e-5);
        for name in GESTURES {
            Stance::read(&format!("left {name}")).unwrap();
        }
        for bad in ["left dance", "fly", "jump", "weight", "chest 1 2", "both", "feet"] {
            assert!(Stance::read(bad).is_err(), "{bad}");
        }
    }
}
